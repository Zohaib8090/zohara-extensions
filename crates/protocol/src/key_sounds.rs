//! `key-sounds/1`: a sound for each key press. The extension says once which sounds; the host plays them. Nothing ever goes back to the
//! extension, not even that a key went down.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

/// Which keyboards make a sound.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum From {
    #[default]
    Both,
    /// The one on the screen.
    Screen,
    /// A real one.
    Real,
}

/// Files in the extension's own folder, by the kind of key. One of the list is picked by chance each time.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Files {
    pub other: Vec<String>,
    /// Empty: the same as the others.
    pub space: Vec<String>,
    pub enter: Vec<String>,
}

impl Files {
    pub fn all(&self) -> impl Iterator<Item = &String> {
        self.other.iter().chain(&self.space).chain(&self.enter)
    }
}

/// What `use` carries.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Use {
    /// 0 to 1.
    pub volume: f64,
    #[serde(default)]
    pub from: From,
    /// When a key goes down, and when it comes up.
    pub down: Files,
    #[serde(default)]
    pub up: Files,
}

/// The most different files in one `use`.
pub const MOST_FILES: usize = 64;

/// `sounds/wood/1.wav`: a way down from the extension's folder, and never out of it.
pub fn is_file_name(name: &str) -> bool {
    let plain = |p: &str| {
        !p.is_empty()
            && !p.starts_with('.')
            && p.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    };
    name.len() <= 100 && name.ends_with(".wav") && name.split('/').all(plain)
}

impl Use {
    pub fn check(self) -> Result<Self, String> {
        // written this way round, so that a value that is no number fails
        if !(0.0..=1.0).contains(&self.volume) {
            return Err("volume is from 0 to 1".into());
        }
        let files: BTreeSet<&String> = self.down.all().chain(self.up.all()).collect();
        if files.len() > MOST_FILES {
            return Err(format!("at most {MOST_FILES} files"));
        }
        if let Some(bad) = files.into_iter().find(|f| !is_file_name(f)) {
            return Err(format!("{bad:?} is not the name of a .wav file in the extension's folder"));
        }
        Ok(self)
    }
}

/// All that the desktop tells the host about a key. There is no more to it on purpose: which key it was stays in the desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Beat {
    pub down: bool,
    pub kind: Kind,
    /// It was one of the keyboard on the screen.
    pub screen: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Space,
    Enter,
    /// Every other key alike.
    Other,
}

impl Beat {
    /// The three letters the desktop writes: `+or` is another key going down on a real keyboard. `zohara-desktop` writes them in
    /// `compositor/src/session/key_line.rs`.
    pub fn read(line: &[u8]) -> Option<Self> {
        let [way, kind, keyboard] = line else { return None };
        Some(Self {
            down: match way {
                b'+' => true,
                b'-' => false,
                _ => return None,
            },
            kind: match kind {
                b's' => Kind::Space,
                b'e' => Kind::Enter,
                b'o' => Kind::Other,
                _ => return None,
            },
            screen: match keyboard {
                b's' => true,
                b'r' => false,
                _ => return None,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn check(with: Value) -> Result<Use, String> {
        serde_json::from_value::<Use>(with).map_err(|e| e.to_string())?.check()
    }

    #[test]
    fn what_can_be_used() {
        let good = check(json!({"volume": 0.5, "down": {"other": ["sounds/wood/1.wav"]}})).unwrap();
        assert_eq!((good.from, good.up.all().count()), (From::Both, 0));
        assert!(check(json!({"volume": 0, "from": "screen", "down": {}, "up": {"enter": ["a.wav"]}})).is_ok());
        for bad in ["../a.wav", "/etc/a.wav", "a/../b.wav", "a//b.wav", ".hidden.wav", "a.ogg", "a b.wav", ""] {
            assert!(check(json!({"volume": 0.5, "down": {"other": [bad]}})).is_err(), "{bad}");
        }
        assert!(check(json!({"volume": 1.1, "down": {}})).is_err());
        assert!(check(json!({"volume": 1, "down": {"a": ["a.wav"]}})).is_err(), "there is no kind of key for a letter");
        let many: Vec<String> = (0..65).map(|n| format!("{n}.wav")).collect();
        assert!(check(json!({"volume": 1, "down": {"other": many}})).is_err());
    }

    #[test]
    fn what_the_desktop_says() {
        assert_eq!(Beat::read(b"+or"), Some(Beat { down: true, kind: Kind::Other, screen: false }));
        assert_eq!(Beat::read(b"-es"), Some(Beat { down: false, kind: Kind::Enter, screen: true }));
        for bad in [&b""[..], b"+", b"+o", b"+ar", b"+orx", b"30r", b"+ox"] {
            assert_eq!(Beat::read(bad), None);
        }
    }
}
