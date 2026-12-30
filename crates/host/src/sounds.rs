//! Sounds for key presses: the files, picking one, mixing those that overlap, and the thread that plays them. An extension only names its
//! files; whether and when one of them is heard is decided here and told to nobody.

use std::collections::BTreeMap;
use std::hash::{BuildHasher, RandomState};
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::{Duration, Instant};

use libpulse_binding::def::BufferAttr;
use libpulse_binding::sample::{Format, Spec};
use libpulse_binding::stream::Direction;
use libpulse_simple_binding::Simple;
use zohara_extension_protocol::key_sounds::{Beat, Files, From, Kind, Use};

pub const RATE: u32 = 48_000;
/// Two seconds: a bell needs one.
const LONGEST: usize = RATE as usize * 2;
/// 5 ms. A sound begins with the next block.
const BLOCK: usize = RATE as usize / 200;
/// How far ahead of the ear the desktop's sound system may be, in blocks.
const AHEAD: u32 = 5;
/// Sounds at the same time; with more the oldest ends.
const MOST_AT_ONCE: usize = 24;
/// How long the sound system is kept open after the last key.
const STAYS: Duration = Duration::from_secs(8);
/// How long to leave a sound system alone that did not answer.
const PAUSE: Duration = Duration::from_secs(5);

type Wave = Arc<[f32]>;

/// Reads a WAV file: one channel, 16 bits, 48000 a second, and nothing else, so that there is little that a wrong file can do.
pub fn read_wave(bytes: &[u8]) -> Result<Wave, String> {
    let number = |at: usize, len: usize| -> Option<usize> {
        let part = bytes.get(at..at.checked_add(len)?)?;
        Some(part.iter().rev().fold(0, |n, b| n << 8 | usize::from(*b)))
    };
    if bytes.get(..4) != Some(b"RIFF") || bytes.get(8..12) != Some(b"WAVE") {
        return Err("this is no WAV file".into());
    }
    let (mut at, mut right) = (12, false);
    while let (Some(name), Some(len)) = (bytes.get(at..at + 4), number(at + 4, 4)) {
        let body = at + 8;
        match name {
            b"fmt " => {
                let is = [(0, 2), (2, 2), (4, 4), (14, 2)].map(|(from, len)| number(body + from, len));
                right = is == [Some(1), Some(1), Some(RATE as usize), Some(16)];
            }
            b"data" if right => {
                let data = body.checked_add(len).and_then(|end| bytes.get(body..end)).ok_or("the file is cut off")?;
                if data.len() / 2 > LONGEST {
                    return Err("a sound is two seconds at most".into());
                }
                let one = |b: &[u8]| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32768.0;
                return Ok(data.chunks_exact(2).map(one).collect());
            }
            b"data" => break,
            _ => {}
        }
        // parts begin at even places
        at = body.saturating_add(len).saturating_add(len % 2);
        if at > bytes.len() {
            break;
        }
    }
    Err("it has to have one channel, 16 bits and 48000 a second".into())
}

/// Numbers by chance, good enough to pick a sound.
struct Chance(u64);

impl Chance {
    fn new() -> Self {
        Self(RandomState::new().hash_one(0) | 1)
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// Any place in a list of `len` but `last`, when there is another.
    fn pick(&mut self, len: usize, last: Option<usize>) -> usize {
        match last {
            Some(last) if len > 1 => (last + 1 + (self.next() % (len as u64 - 1)) as usize) % len,
            _ => (self.next() % len as u64) as usize,
        }
    }
}

/// The sounds one extension chose, ready to be played.
pub struct Set {
    volume: f32,
    from: From,
    /// By down or up and the kind of key, and which one was last.
    sounds: [[(Vec<Wave>, Option<usize>); 3]; 2],
    chance: Chance,
}

fn place(kind: Kind) -> usize {
    match kind {
        Kind::Other => 0,
        Kind::Space => 1,
        Kind::Enter => 2,
    }
}

impl Set {
    /// Reads the files from the extension's folder. One that cannot be read is left out, and `say` is told why.
    pub fn read(folder: &Path, chosen: &Use, mut say: impl FnMut(String)) -> Self {
        let mut known: BTreeMap<String, Option<Wave>> = BTreeMap::new();
        let mut one = |name: &String| {
            let read = || read_file(folder, name).inspect_err(|e| say(format!("{name}: {e}"))).ok();
            known.entry(name.clone()).or_insert_with(read).clone()
        };
        let mut all = |files: &Files| {
            [&files.other, &files.space, &files.enter].map(|names| (names.iter().filter_map(&mut one).collect(), None))
        };
        let sounds = [all(&chosen.down), all(&chosen.up)];
        // as loud as it sounds to an ear, and not as the numbers have it
        let volume = (chosen.volume * chosen.volume) as f32;
        Self { volume, from: chosen.from, sounds, chance: Chance::new() }
    }

    /// The sound for what a key did, if there is one, and how loud.
    pub fn sound(&mut self, beat: Beat) -> Option<(Wave, f32)> {
        let hears = match self.from {
            From::Both => true,
            From::Screen => beat.screen,
            From::Real => !beat.screen,
        };
        if !hears || self.volume == 0.0 {
            return None;
        }
        let of = &mut self.sounds[usize::from(!beat.down)];
        let own = place(beat.kind);
        // a key without a sound of its own sounds as the others do
        let (waves, last) = &mut of[if of[own].0.is_empty() { 0 } else { own }];
        if waves.is_empty() {
            return None;
        }
        let n = self.chance.pick(waves.len(), *last);
        *last = Some(n);
        // by chance alone: nobody can hear from it which key it was
        let louder = 0.9 + (self.chance.next() % 1000) as f32 / 5000.0;
        Some((waves[n].clone(), self.volume * louder))
    }
}

fn read_file(folder: &Path, name: &str) -> Result<Wave, String> {
    let real = |p: &Path| std::fs::canonicalize(p).map_err(|e| e.to_string());
    let (folder, file) = (real(folder)?, real(&folder.join(name))?);
    // a link must not lead to a file of the person's
    if !file.starts_with(&folder) {
        return Err("it is not in the extension's folder".into());
    }
    let about = std::fs::metadata(&file).map_err(|e| e.to_string())?;
    if !about.is_file() || about.len() > LONGEST as u64 * 2 + 4096 {
        return Err("it is no file, or too long".into());
    }
    read_wave(&std::fs::read(&file).map_err(|e| e.to_string())?)
}

#[derive(Default)]
struct Mixer {
    /// The sound, how much of it was heard, and how loud.
    now: Vec<(Wave, usize, f32)>,
}

impl Mixer {
    fn add(&mut self, wave: Wave, loud: f32) {
        if self.now.len() >= MOST_AT_ONCE {
            self.now.remove(0);
        }
        self.now.push((wave, 0, loud));
    }

    /// The next block. Together they never go over what a loudspeaker takes: from 0.8 on it bends.
    fn next(&mut self) -> [i16; BLOCK] {
        let mut sum = [0.0f32; BLOCK];
        for (wave, heard, loud) in &mut self.now {
            let rest = &wave[*heard..];
            sum.iter_mut().zip(rest).for_each(|(s, w)| *s += w * *loud);
            *heard += rest.len().min(BLOCK);
        }
        self.now.retain(|(wave, heard, _)| *heard < wave.len());
        sum.map(|v| {
            let over = (v.abs() - 0.8).max(0.0);
            let v = if over > 0.0 { v.signum() * (0.8 + 0.2 * (over / 0.2).tanh()) } else { v };
            (v * 32767.0) as i16
        })
    }
}

/// Plays sounds on a thread of its own, so that nothing else waits for the sound system. That is asked for when the first key is pressed
/// and let go a little after the last one, so that it can rest.
pub struct Player {
    to: Sender<(Wave, f32)>,
}

impl Player {
    pub fn start() -> Self {
        let (to, sounds) = channel();
        std::thread::spawn(move || while play(&sounds) {});
        Self { to }
    }

    pub fn play(&self, wave: Wave, loud: f32) {
        let _ = self.to.send((wave, loud));
    }
}

fn open() -> Result<Simple, String> {
    let spec = Spec { format: Format::S16le, channels: 1, rate: RATE };
    let block = BLOCK as u32 * 2;
    let left = u32::MAX;
    let attr = BufferAttr { maxlength: left, tlength: block * AHEAD, prebuf: left, minreq: block, fragsize: left };
    Simple::new(None, "Zohara Extensions", Direction::Playback, None, "Key sounds", &spec, None, Some(&attr))
        .map_err(|e| format!("{e}"))
}

/// Waits for a sound, and plays until it is quiet for a while. Whether to go on.
fn play(sounds: &Receiver<(Wave, f32)>) -> bool {
    let Ok((wave, loud)) = sounds.recv() else { return false };
    let mut mixer = Mixer::default();
    mixer.add(wave, loud);
    let failed = |e: String| {
        eprintln!("zohara-extensions: the sound system does not play key sounds: {e}");
        std::thread::sleep(PAUSE);
        // those of the meantime are not played late
        while sounds.try_recv().is_ok() {}
        true
    };
    let out = match open() {
        Ok(out) => out,
        Err(e) => return failed(e),
    };
    let mut last = Instant::now();
    while last.elapsed() < STAYS {
        loop {
            match sounds.try_recv() {
                Ok((wave, loud)) => {
                    mixer.add(wave, loud);
                    last = Instant::now();
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return false,
            }
        }
        let block: Vec<u8> = mixer.next().iter().flat_map(|v| v.to_le_bytes()).collect();
        // this waits until there is room, which keeps the time
        if let Err(e) = out.write(&block) {
            return failed(format!("{e}"));
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn file(rate: u32, channels: u16, samples: &[i16]) -> Vec<u8> {
        let mut out = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0".to_vec();
        out.extend(channels.to_le_bytes());
        out.extend(rate.to_le_bytes());
        out.extend((rate * 2).to_le_bytes());
        out.extend([2, 0, 16, 0]);
        // a part that is passed over, of an odd length
        out.extend(b"LIST\x03\0\0\0abc\0data");
        out.extend((samples.len() as u32 * 2).to_le_bytes());
        out.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
        out
    }

    #[test]
    fn only_the_one_kind_of_file() {
        let good = file(RATE, 1, &[0, 16384, -32768]);
        assert_eq!(&read_wave(&good).unwrap()[..], [0.0, 0.5, -1.0]);
        for cut in 0..good.len() {
            assert!(read_wave(&good[..cut]).is_err(), "{cut}");
        }
        assert!(read_wave(&file(44100, 1, &[0])).is_err() && read_wave(&file(RATE, 2, &[0])).is_err());
        assert!(read_wave(&file(RATE, 1, &vec![0; LONGEST + 1])).is_err());
        let mut endless = good.clone();
        endless[16..20].fill(255);
        assert!(read_wave(&endless).is_err());
    }

    fn set(name: &str, chosen: serde_json::Value) -> (Set, Vec<String>) {
        let folder = std::env::temp_dir().join(format!("zohara-sounds-{name}-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("in")).unwrap();
        for n in 1..=4 {
            std::fs::write(folder.join(format!("in/{n}.wav")), file(RATE, 1, &[n * 1000])).unwrap();
        }
        std::fs::write(folder.join("outside.wav"), file(RATE, 1, &[9])).unwrap();
        let _ = std::os::unix::fs::symlink("../outside.wav", folder.join("in/link.wav"));
        let mut said = Vec::new();
        let set = Set::read(&folder.join("in"), &serde_json::from_value(chosen).unwrap(), |e| said.push(e));
        std::fs::remove_dir_all(&folder).unwrap();
        (set, said)
    }

    fn beat(line: &[u8]) -> Beat {
        Beat::read(line).unwrap()
    }

    fn which(found: Option<(Wave, f32)>) -> i32 {
        found.map_or(0, |(wave, _)| (wave[0] * 32.768).round() as i32)
    }

    #[test]
    fn the_sound_for_a_key() {
        let chosen = json!({"volume": 0.5, "from": "screen", "up": {"other": ["4.wav"]},
            "down": {"other": ["1.wav", "2.wav", "gone.wav", "link.wav"], "space": ["3.wav"]}});
        let (mut set, said) = set("key", chosen);
        assert_eq!(said.len(), 2, "{said:?}");
        assert!(said[1].contains("not in the extension's folder"));
        assert_eq!(which(set.sound(beat(b"+or"))), 0, "not from a real keyboard");
        let heard: Vec<i32> = (0..20).map(|_| which(set.sound(beat(b"+os")))).collect();
        assert!(heard.windows(2).all(|w| w[0] != w[1] && w[0] + w[1] == 3), "never the same twice: {heard:?}");
        assert_eq!(which(set.sound(beat(b"+ss"))), 3);
        assert!([1, 2].contains(&which(set.sound(beat(b"+es")))), "Enter has none of its own");
        assert_eq!(which(set.sound(beat(b"-ss"))), 4);
        let loud = set.sound(beat(b"+os")).unwrap().1;
        assert!((0.225..=0.275).contains(&loud), "half as loud to the ear: {loud}");
    }

    #[test]
    fn sounds_overlap_and_stay_in_bounds() {
        let mut m = Mixer::default();
        m.add(vec![0.5; BLOCK + 10].into(), 1.0);
        assert_eq!(m.next()[0], 16383);
        m.add(vec![0.25; 5].into(), 1.0);
        let second = m.next();
        assert_eq!((second[0], second[5], second[10]), (24575, 16383, 0));
        assert!(m.now.is_empty());
        (0..100).for_each(|_| m.add(vec![1.0; BLOCK * 2].into(), 1.0));
        assert_eq!(m.now.len(), MOST_AT_ONCE);
        assert!(m.next().iter().all(|v| (32000..=32767).contains(v)));
    }
}
