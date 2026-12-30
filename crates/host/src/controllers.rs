//! `controller/1`: game controllers, through Linux's own files for them in `/dev/input`.
//!
//! Every keyboard and every mouse has a file there too. What a device is, is read from `/sys` before its file is opened, one that could be
//! a keyboard is never opened, and of a controller only the buttons and sticks named here are passed on: a number that is not in these
//! lists goes nowhere.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use evdev::Device;
use zohara_extension_protocol::controller::{Connected, Gone, Kind, Press, Pull, Side, Tilt};

/// What a controller did.
#[derive(Debug, Clone, PartialEq)]
pub enum Said {
    Connected(Connected),
    Gone(Gone),
    Down(Press),
    Up(Press),
    Tilt(Tilt),
    Pull(Pull),
}

// numbers in Linux's `input-event-codes.h`
const EV_KEY: u16 = 1;
const EV_ABS: u16 = 3;
const FIRST_OF_A_JOYSTICK: u16 = 0x120;
const SOUTH: u16 = 0x130;
const NORTH: u16 = 0x133;
const WEST: u16 = 0x134;
const LEFT_TRIGGER: u16 = 0x138;
const RIGHT_TRIGGER: u16 = 0x139;
/// The keys in the main block of a keyboard, with all letters.
const KEYBOARD: std::ops::RangeInclusive<u16> = 1..=88;
/// Pens, fingers and what else a drawing tablet knows.
const TABLET: std::ops::RangeInclusive<u16> = 0x140..=0x14f;

const X: u16 = 0;
const Y: u16 = 1;
const Z: u16 = 2;
const RX: u16 = 3;
const RY: u16 = 4;
const RZ: u16 = 5;
const GAS: u16 = 9;
const BRAKE: u16 = 10;
const HAT_X: u16 = 0x10;
const HAT_Y: u16 = 0x11;
const HAT2_X: u16 = 0x14;
const HAT2_Y: u16 = 0x15;

/// The buttons that are the same whatever driver a controller has.
const NAMED: [(u16, &str); 26] = [
    (SOUTH, "south"),
    (0x131, "east"),
    (0x132, "more-13"),
    (0x135, "more-14"),
    (0x136, "left-bumper"),
    (0x137, "right-bumper"),
    (0x13a, "select"),
    (0x13b, "start"),
    (0x13c, "guide"),
    (0x13d, "left-stick"),
    (0x13e, "right-stick"),
    (0x220, "up"),
    (0x221, "down"),
    (0x222, "left"),
    (0x223, "right"),
    // the paddles at the back: upper right, lower right, upper left, lower left. First as they were until Linux 6.17
    (0x2c4, "paddle-1"),
    (0x2c5, "paddle-2"),
    (0x2c6, "paddle-3"),
    (0x2c7, "paddle-4"),
    (0x225, "paddle-1"),
    (0x227, "paddle-2"),
    (0x224, "paddle-3"),
    (0x226, "paddle-4"),
    // the button for a picture or a recording
    (167, "share"),
    (0x12e, "more-13"),
    (0x12f, "more-14"),
];

const MORE: [&str; 12] = [
    "more-1", "more-2", "more-3", "more-4", "more-5", "more-6", "more-7", "more-8", "more-9", "more-10", "more-11",
    "more-12",
];

/// What `/sys` says about a device, without opening it.
#[derive(Debug, Clone, Default)]
pub struct About {
    pub name: String,
    pub vendor: u32,
    pub driver: String,
    pub keys: BTreeSet<u16>,
    pub axes: BTreeSet<u16>,
}

/// The numbers in a line of `/sys`: words of 64 bits, the highest first.
fn numbers(line: &str) -> BTreeSet<u16> {
    let words = line.split_whitespace().rev().map(|w| u64::from_str_radix(w, 16).unwrap_or(0));
    let bits = |(n, word): (usize, u64)| (0..64).filter(move |b| word >> b & 1 == 1).map(move |b| (n * 64 + b) as u16);
    words.enumerate().flat_map(bits).collect()
}

impl About {
    /// `folder` is `/sys/class/input/event7`.
    pub fn read(folder: &Path) -> Option<Self> {
        let text = |name: &str| std::fs::read_to_string(folder.join("device").join(name)).map(|t| t.trim().to_owned());
        let driver = std::fs::read_link(folder.join("device/device/driver")).ok();
        let name: String = text("name").ok()?.chars().filter(|c| !c.is_control()).take(80).collect();
        Some(Self {
            name,
            vendor: text("id/vendor").ok().and_then(|v| u32::from_str_radix(&v, 16).ok()).unwrap_or(0),
            driver: driver.and_then(|d| Some(d.file_name()?.to_str()?.to_owned())).unwrap_or_default(),
            keys: numbers(&text("capabilities/key").ok()?),
            axes: numbers(&text("capabilities/abs").ok()?),
        })
    }

    pub fn is_controller(&self) -> bool {
        let has = |all: std::ops::RangeInclusive<u16>| self.keys.range(all).next().is_some();
        let buttons = self.keys.contains(&SOUTH) || has(FIRST_OF_A_JOYSTICK..=0x12f);
        let ways = self.axes.contains(&X) && self.axes.contains(&Y)
            || self.axes.contains(&HAT_X) && self.axes.contains(&HAT_Y)
            || self.keys.contains(&0x220);
        buttons && ways && !has(KEYBOARD) && !has(TABLET)
    }

    fn kind(&self) -> Kind {
        match self.vendor {
            0x045e => Kind::Xbox,
            0x054c => Kind::Playstation,
            0x057e => Kind::Nintendo,
            _ if self.driver == "xpad" => Kind::Xbox,
            _ => Kind::Other,
        }
    }

    /// The buttons it has, by their numbers.
    fn buttons(&self) -> BTreeMap<u16, &'static str> {
        // some drivers go by where a button is, as they should. The others give the numbers of X and Y by the letter, and X is the left one
        // of the four only as long as nobody thinks of a Nintendo controller
        let by_place = ["playstation", "sony", "nintendo"].contains(&self.driver.as_str());
        let mut all: BTreeMap<u16, &'static str> = NAMED.into_iter().collect();
        all.insert(NORTH, if by_place { "north" } else { "west" });
        all.insert(WEST, if by_place { "west" } else { "north" });
        all.extend((FIRST_OF_A_JOYSTICK..).zip(MORE));
        all.retain(|code, _| self.keys.contains(code));
        all
    }

    /// What its axes are for.
    fn axes(&self) -> BTreeMap<u16, Axis> {
        let has = |code: u16| self.axes.contains(&code);
        let mut all = BTreeMap::new();
        let mut pair = |codes: (u16, u16), axes: (Axis, Axis)| {
            all.insert(codes.0, axes.0);
            all.insert(codes.1, axes.1);
        };
        pair((X, Y), (Axis::Across(Side::Left), Axis::Along(Side::Left)));
        pair((HAT_X, HAT_Y), (Axis::Ways("left", "right"), Axis::Ways("up", "down")));
        let triggers = (Axis::Trigger(Side::Left), Axis::Trigger(Side::Right));
        let right = (Axis::Across(Side::Right), Axis::Along(Side::Right));
        if has(RX) && has(RY) {
            pair((RX, RY), right);
            pair(if has(Z) && has(RZ) { (Z, RZ) } else { (HAT2_Y, HAT2_X) }, triggers);
        } else {
            // without those two, the second stick is here: Xbox controllers over Bluetooth, and many without a name
            pair((Z, RZ), right);
            pair((BRAKE, GAS), triggers);
        }
        all.retain(|code, _| has(*code));
        all
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Axis {
    Across(Side),
    Along(Side),
    Trigger(Side),
    /// The cross, as two buttons.
    Ways(&'static str, &'static str),
}

/// Makes what Linux says about one controller into what an extension hears.
#[derive(Debug)]
pub struct Reader {
    number: u32,
    buttons: BTreeMap<u16, &'static str>,
    /// With the smallest and the largest number of each.
    axes: BTreeMap<u16, (Axis, i32, i32)>,
    /// The two that have no axis are pulled wholly or not at all.
    triggers: BTreeMap<u16, Side>,
    down: BTreeSet<&'static str>,
    sticks: BTreeMap<Side, (f64, f64)>,
    pulls: BTreeMap<Side, f64>,
    /// Those that moved since `take`.
    moved: BTreeSet<Side>,
    pulled: BTreeSet<Side>,
    said: Vec<Said>,
}

/// In hundredths: a stick is never quite still, and nobody can feel less.
fn rounded(v: f64) -> f64 {
    // and no -0
    (v.clamp(-1.0, 1.0) * 100.0).round() / 100.0 + 0.0
}

impl Reader {
    /// `ranges` gives the smallest and the largest number of an axis.
    pub fn new(number: u32, device: &About, ranges: impl Fn(u16) -> Option<(i32, i32)>) -> Self {
        let range = |(code, axis)| Some((code, (axis, ranges(code)?.0, ranges(code)?.1)));
        let axes: BTreeMap<_, _> =
            device.axes().into_iter().filter_map(range).filter(|(_, (_, least, most))| least < most).collect();
        let has_axis = |side| axes.values().any(|(a, ..)| *a == Axis::Trigger(side));
        let triggers = [(LEFT_TRIGGER, Side::Left), (RIGHT_TRIGGER, Side::Right)];
        let triggers = triggers.into_iter().filter(|(code, side)| device.keys.contains(code) && !has_axis(*side));
        Self {
            number,
            buttons: device.buttons(),
            triggers: triggers.collect(),
            axes,
            down: BTreeSet::new(),
            sticks: BTreeMap::new(),
            pulls: BTreeMap::new(),
            moved: BTreeSet::new(),
            pulled: BTreeSet::new(),
            said: Vec::new(),
        }
    }

    pub fn connected(&self, device: &About) -> Connected {
        let sides = |is: &dyn Fn(Side) -> bool| [Side::Left, Side::Right].into_iter().filter(|s| is(*s)).collect();
        let axis = |wanted: Axis| self.axes.values().any(|(a, ..)| *a == wanted);
        let mut buttons: BTreeSet<&str> = self.buttons.values().copied().collect();
        for (axis, ..) in self.axes.values() {
            if let Axis::Ways(less, more) = axis {
                buttons.extend([less, more]);
            }
        }
        Connected {
            controller: self.number,
            name: device.name.clone(),
            kind: device.kind(),
            buttons: buttons.into_iter().map(String::from).collect(),
            sticks: sides(&|s| axis(Axis::Across(s)) && axis(Axis::Along(s))),
            triggers: sides(&|s| axis(Axis::Trigger(s)) || self.triggers.values().any(|t| *t == s)),
        }
    }

    fn press(&mut self, button: &'static str, down: bool) {
        // one that was down before anybody listened does not go up either
        let changed = if down { self.down.insert(button) } else { self.down.remove(button) };
        if changed {
            let press = Press { controller: self.number, button: button.into() };
            self.said.push(if down { Said::Down(press) } else { Said::Up(press) });
        }
    }

    pub fn hear(&mut self, event: u16, code: u16, value: i32) {
        match event {
            // 2 is a key that repeats
            EV_KEY if value == 2 => {}
            EV_KEY => {
                if let Some(button) = self.buttons.get(&code) {
                    self.press(button, value == 1);
                } else if let Some(side) = self.triggers.get(&code).copied() {
                    self.pulls.insert(side, f64::from(value));
                    self.pulled.insert(side);
                }
            }
            EV_ABS => {
                let Some((axis, least, most)) = self.axes.get(&code).copied() else { return };
                let (value, least, most) = (f64::from(value), f64::from(least), f64::from(most));
                let part = (value - least) / (most - least);
                match axis {
                    Axis::Ways(less, more) => {
                        let at = part * 2.0 - 1.0;
                        // let go of the one before the other goes down
                        let (less, more) = ((less, at < -0.5), (more, at > 0.5));
                        let order = if less.1 { [more, less] } else { [less, more] };
                        order.into_iter().for_each(|(button, down)| self.press(button, down));
                    }
                    Axis::Trigger(side) => {
                        let to = rounded(part.max(0.0));
                        if self.pulls.insert(side, to).unwrap_or(0.0) != to {
                            self.pulled.insert(side);
                        }
                    }
                    Axis::Across(side) | Axis::Along(side) => {
                        let at = self.sticks.entry(side).or_default();
                        let one = if matches!(axis, Axis::Across(_)) { &mut at.0 } else { &mut at.1 };
                        let to = rounded(part * 2.0 - 1.0);
                        if std::mem::replace(one, to) != to {
                            self.moved.insert(side);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    /// What there is to say. A stick that moved in many steps is said once, with where it is now.
    pub fn take(&mut self) -> Vec<Said> {
        let mut said = std::mem::take(&mut self.said);
        let controller = self.number;
        for stick in std::mem::take(&mut self.moved) {
            let (x, y) = self.sticks[&stick];
            said.push(Said::Tilt(Tilt { controller, stick, x, y }));
        }
        for trigger in std::mem::take(&mut self.pulled) {
            said.push(Said::Pull(Pull { controller, trigger, to: self.pulls[&trigger] }));
        }
        said
    }
}

struct Open {
    file: String,
    device: Device,
    reader: Reader,
}

/// The controllers that are listened to now.
pub struct Controllers {
    /// `/dev/input` and `/sys/class/input`.
    files: PathBuf,
    about: PathBuf,
    open: BTreeMap<u32, Open>,
    /// Whether anybody wants them, and wants them alone.
    wants: Option<bool>,
    /// Files that could not be opened, so that each is written about once.
    failed: BTreeSet<String>,
}

pub const FILES: &str = "/dev/input";

impl Default for Controllers {
    fn default() -> Self {
        Self {
            files: FILES.into(),
            about: "/sys/class/input".into(),
            open: BTreeMap::new(),
            wants: None,
            failed: BTreeSet::new(),
        }
    }
}

impl Controllers {
    /// Whether anybody listens, and if so whether other programs are not to. Without a listener no controller is open.
    pub fn want(&mut self, wants: Option<bool>) {
        self.wants = wants;
        match wants {
            None => {
                // whoever else still has the line to it must not keep it from others
                self.open.values_mut().for_each(|o| hold(&mut o.device, false));
                self.open.clear();
                self.failed.clear();
            }
            Some(alone) => self.open.values_mut().for_each(|o| hold(&mut o.device, alone)),
        }
    }

    /// Opens the controllers that are there and not open yet. Gives their numbers and what to say about them.
    pub fn look(&mut self) -> Vec<(u32, Said)> {
        let Some(alone) = self.wants else { return Vec::new() };
        let entries = std::fs::read_dir(&self.files).into_iter().flatten().flatten();
        let mut names: Vec<String> = entries.filter_map(|e| e.file_name().into_string().ok()).collect();
        names.retain(|n| n.strip_prefix("event").is_some_and(|n| n.parse::<u32>().is_ok()));
        names.sort_by_key(|n| (n.len(), n.clone()));
        self.failed.retain(|n| names.contains(n));
        let mut new = Vec::new();
        for file in names {
            if self.open.values().any(|o| o.file == file) {
                continue;
            }
            let Some(about) = About::read(&self.about.join(&file)).filter(About::is_controller) else { continue };
            let opened = Device::open(self.files.join(&file)).and_then(|d| d.set_nonblocking(true).map(|()| d));
            let mut device = match opened {
                Ok(device) => device,
                // right after it was plugged in it is not for this person yet; that comes a moment later, and another look with it
                Err(e) => {
                    if self.failed.insert(file) {
                        eprintln!("zohara-extensions: the controller {}: {e}", about.name);
                    }
                    continue;
                }
            };
            let number = (1..).find(|n| !self.open.contains_key(n)).expect("there are not that many");
            let ranges: BTreeMap<u16, (i32, i32)> = device
                .get_absinfo()
                .map(|all| all.map(|(axis, i)| (axis.0, (i.minimum(), i.maximum()))).collect())
                .unwrap_or_default();
            let reader = Reader::new(number, &about, |code| ranges.get(&code).copied());
            hold(&mut device, alone);
            new.push((number, Said::Connected(reader.connected(&about))));
            self.failed.remove(&file);
            self.open.insert(number, Open { file, device, reader });
        }
        new
    }

    /// For the event loop, to wait on.
    pub fn line(&self, number: u32) -> Option<std::os::fd::OwnedFd> {
        use std::os::fd::AsFd;
        self.open.get(&number)?.device.as_fd().try_clone_to_owned().ok()
    }

    /// What a controller did. The second value is whether it is gone.
    pub fn read(&mut self, number: u32) -> (Vec<Said>, bool) {
        let Some(open) = self.open.get_mut(&number) else { return (Vec::new(), true) };
        let gone = match open.device.fetch_events() {
            Ok(events) => {
                events.for_each(|e| open.reader.hear(e.event_type().0, e.code(), e.value()));
                false
            }
            Err(e) => !matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted),
        };
        let mut said = open.reader.take();
        if gone {
            self.open.remove(&number);
            said.push(Said::Gone(Gone { controller: number }));
        }
        (said, gone)
    }
}

/// Takes a controller away from other programs, or gives it back.
fn hold(device: &mut Device, alone: bool) {
    let done = match (alone, device.is_grabbed()) {
        (true, false) => device.grab(),
        (false, true) => device.ungrab(),
        _ => Ok(()),
    };
    if let Err(e) = done {
        eprintln!("zohara-extensions: another program has this controller for itself: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As Linux's `xpad` describes an Xbox 360 controller.
    fn xbox() -> About {
        About {
            name: "Microsoft X-Box 360 pad".into(),
            vendor: 0x045e,
            driver: "xpad".into(),
            keys: numbers("7cdb000000000000 0 0 0 0"),
            axes: numbers("3003f"),
        }
    }

    fn usual(code: u16) -> Option<(i32, i32)> {
        Some(match code {
            Z | RZ | BRAKE | GAS => (0, 255),
            HAT_X..=0x17 => (-1, 1),
            _ => (-32768, 32767),
        })
    }

    fn press(controller: u32, button: &str) -> Press {
        Press { controller, button: button.into() }
    }

    #[test]
    fn numbers_of_sys() {
        assert_eq!(numbers("3003f").into_iter().collect::<Vec<_>>(), [0, 1, 2, 3, 4, 5, 16, 17]);
        assert_eq!(numbers("1 0 8000000000000000").into_iter().collect::<Vec<_>>(), [63, 128]);
        assert!(numbers("").is_empty() && numbers("nonsense").is_empty());
        let keys: Vec<u16> = xbox().keys.into_iter().collect();
        assert_eq!(keys, [0x130, 0x131, 0x133, 0x134, 0x136, 0x137, 0x13a, 0x13b, 0x13c, 0x13d, 0x13e]);
    }

    #[test]
    fn only_controllers() {
        assert!(xbox().is_controller());
        let without = |change: &dyn Fn(&mut About)| {
            let mut d = xbox();
            change(&mut d);
            d.is_controller()
        };
        assert!(!without(&|d| d.keys.clear()), "sensors of movement");
        assert!(!without(&|d| d.axes.clear()), "a remote control");
        // whatever else it may be, it can hear somebody type
        for key in [30, 57, 28] {
            assert!(!without(&|d| assert!(d.keys.insert(key))), "{key}");
        }
        assert!(!without(&|d| assert!(d.keys.insert(0x14a))), "a tablet or a touchpad");
        assert!(without(&|d| assert!(d.keys.insert(167))), "the button of a new Xbox controller for pictures");
        let keyboard = About { keys: (1..=248).collect(), ..About::default() };
        let mouse = About { keys: (0x110..=0x117).collect(), ..About::default() };
        assert!(!keyboard.is_controller() && !mouse.is_controller());
        let stick = About { keys: (0x120..=0x12b).collect(), axes: [0, 1, 2, 5, 16, 17].into(), ..About::default() };
        assert!(stick.is_controller());
    }

    #[test]
    fn what_an_xbox_controller_says() {
        let mut r = Reader::new(1, &xbox(), usual);
        let c = r.connected(&xbox());
        assert_eq!((c.controller, c.kind, c.sticks.len(), c.triggers.len()), (1, Kind::Xbox, 2, 2));
        let mut expected = vec!["south", "east", "west", "north", "up", "down", "left", "right"];
        expected.extend(["left-bumper", "right-bumper", "left-stick", "right-stick", "select", "start", "guide"]);
        expected.sort_unstable();
        assert_eq!(c.buttons, expected);

        r.hear(EV_KEY, SOUTH, 1);
        r.hear(EV_KEY, SOUTH, 2);
        r.hear(EV_KEY, SOUTH, 0);
        // the letter X, which is at the left
        r.hear(EV_KEY, NORTH, 1);
        let (south, west) = (press(1, "south"), press(1, "west"));
        assert_eq!(r.take(), [Said::Down(south.clone()), Said::Up(south), Said::Down(west)]);
        r.hear(EV_KEY, 0x131, 0);
        r.hear(EV_KEY, 30, 1);
        r.hear(EV_ABS, 40, 1);
        r.hear(4, 4, 7);
        assert_eq!(r.take(), [], "one that was not down, and what is no part of a controller");

        r.hear(EV_ABS, HAT_X, -1);
        r.hear(EV_ABS, HAT_X, 1);
        let (left, right) = (press(1, "left"), press(1, "right"));
        assert_eq!(r.take(), [Said::Down(left.clone()), Said::Up(left), Said::Down(right)]);

        for at in [100, 9000, 16384, 32767] {
            r.hear(EV_ABS, X, at);
        }
        r.hear(EV_ABS, Y, -32768);
        r.hear(EV_ABS, RX, 60);
        r.hear(EV_ABS, RZ, 51);
        let tilt = Tilt { controller: 1, stick: Side::Left, x: 1.0, y: -1.0 };
        let pull = Pull { controller: 1, trigger: Side::Right, to: 0.2 };
        assert_eq!(r.take(), [Said::Tilt(tilt), Said::Pull(pull)], "once, and a tremble not at all");
    }

    #[test]
    fn others_have_their_own_ways() {
        // where a button is, and not its letter
        let mut d = About { driver: "playstation".into(), vendor: 0x054c, ..xbox() };
        d.keys.extend([LEFT_TRIGGER, RIGHT_TRIGGER]);
        let mut r = Reader::new(2, &d, |code| if code < 16 { Some((0, 255)) } else { usual(code) });
        assert_eq!(r.connected(&d).kind, Kind::Playstation);
        r.hear(EV_KEY, NORTH, 1);
        assert_eq!(r.take(), [Said::Down(press(2, "north"))]);
        r.hear(EV_KEY, LEFT_TRIGGER, 1);
        r.hear(EV_ABS, X, 128);
        assert_eq!(r.take(), [], "its trigger says how far, and 128 of 255 is the middle");

        // triggers that are only buttons
        d.axes = [X, Y, RX, RY, HAT_X, HAT_Y].into();
        (d.driver, d.vendor) = ("nintendo".into(), 0x057e);
        let mut r = Reader::new(1, &d, usual);
        assert_eq!(r.connected(&d).triggers, [Side::Left, Side::Right]);
        r.hear(EV_KEY, RIGHT_TRIGGER, 1);
        assert_eq!(r.take(), [Said::Pull(Pull { controller: 1, trigger: Side::Right, to: 1.0 })]);

        // over Bluetooth
        d.axes = [X, Y, Z, RZ, GAS, BRAKE, HAT_X, HAT_Y].into();
        d.driver = "microsoft".into();
        let mut r = Reader::new(1, &d, usual);
        r.hear(EV_ABS, Z, 0);
        r.hear(EV_ABS, GAS, 255);
        assert!(matches!(
            r.take()[..],
            [Said::Tilt(Tilt { stick: Side::Right, .. }), Said::Pull(Pull { trigger: Side::Right, .. })]
        ));
    }

    #[test]
    fn an_axis_without_a_range_is_left_out() {
        let r = Reader::new(1, &xbox(), |code| if code == RX { Some((0, 0)) } else { usual(code) });
        assert_eq!(r.connected(&xbox()).sticks, [Side::Left]);
    }
}
