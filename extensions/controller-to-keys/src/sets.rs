//! What each button and stick does, in sets of which one is used at a time, and the file they are kept in.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use zohara_extension::controller::{BUTTONS, Side};

use crate::names;

pub const MOST_SETS: usize = 8;
pub const LONGEST_NAME: usize = 12;
/// How many keys one button presses together: Zohara allows four for each press.
pub const MOST_KEYS: usize = 4;
pub const SPEED: std::ops::RangeInclusive<f64> = 1.0..=20.0;
/// How far a stick goes before it counts. Below this Zohara does not take it as held.
pub const REST: std::ops::RangeInclusive<f64> = 0.1..=0.6;

/// The two that are not among the buttons of the API, because they say how far they are pulled.
pub const TRIGGERS: [&str; 2] = ["left-trigger", "right-trigger"];

/// What a button does with its keys while it is held.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Way {
    #[default]
    Hold,
    /// Down until the next press.
    Stays,
    /// Down and up, quickly, again and again.
    Repeats,
    /// Down for a moment, however long the button is.
    Once,
}

impl Way {
    pub const ALL: [(Self, &str); 4] =
        [(Self::Hold, "Hold"), (Self::Stays, "Stays down"), (Self::Repeats, "Repeats"), (Self::Once, "Once")];
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Action {
    /// Pressed together. None: the button does nothing.
    pub keys: Vec<String>,
    #[serde(default)]
    pub way: Way,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Job {
    #[default]
    Keys,
    Pointer,
    Wheel,
    Nothing,
}

impl Job {
    pub const ALL: [(Self, &str); 4] =
        [(Self::Keys, "Keys"), (Self::Pointer, "Pointer"), (Self::Wheel, "Wheel"), (Self::Nothing, "Nothing")];
}

/// What a stick does.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stick {
    pub job: Job,
    /// Up, left, down and right.
    pub keys: [String; 4],
    /// Only one of the four at a time.
    pub four: bool,
    /// Of the pointer or the wheel.
    pub speed: f64,
    /// Slower near the middle, for aiming.
    pub fine: bool,
    /// Up is down, as pilots have it.
    pub flip: bool,
    pub rest: f64,
}

pub const PLACES: [&str; 4] = ["Up", "Left", "Down", "Right"];
pub const WASD: [&str; 4] = ["W", "A", "S", "D"];

impl Default for Stick {
    fn default() -> Self {
        Self {
            job: Job::Keys,
            keys: WASD.map(String::from),
            four: false,
            speed: 6.0,
            fine: true,
            flip: false,
            rest: 0.3,
        }
    }
}

impl Stick {
    fn keys(keys: [&str; 4]) -> Self {
        Self { keys: keys.map(String::from), ..Self::default() }
    }

    fn pointer() -> Self {
        Self { job: Job::Pointer, rest: 0.12, ..Self::default() }
    }

    /// The numbers of the keys it presses when it is here.
    pub fn pressed(&self, (x, y): (f64, f64)) -> Vec<usize> {
        let far = x.hypot(y);
        if self.job != Job::Keys || far < self.rest {
            return Vec::new();
        }
        if self.four {
            let nearest = match (x.abs() > y.abs(), x < 0.0, y < 0.0) {
                (true, true, _) => 1,
                (true, false, _) => 3,
                (false, _, true) => 0,
                (false, _, false) => 2,
            };
            return vec![nearest];
        }
        // eight equal parts: a direction counts until 67.5 degrees away from it
        let far = far * 0.3827;
        [y < -far, x < -far, y > far, x > far].iter().enumerate().filter(|(_, hit)| **hit).map(|(n, _)| n).collect()
    }

    /// How fast it moves things when it is here, each way from -1 to 1: nothing in the rest around the middle, and from its edge evenly
    /// up to the end, in every direction the same.
    pub fn drive(&self, (x, y): (f64, f64)) -> (f64, f64) {
        let far = x.hypot(y);
        if !matches!(self.job, Job::Pointer | Job::Wheel) || far < self.rest {
            return (0.0, 0.0);
        }
        let part = ((far - self.rest) / (1.0 - self.rest)).min(1.0);
        let fast = if self.fine { part * part } else { part };
        (x / far * fast, y / far * fast * if self.flip { -1.0 } else { 1.0 })
    }
}

/// How far a trigger has to be pulled, with what that is called.
pub const PULLS: [(f64, &str); 3] = [(0.15, "A little"), (0.5, "Halfway"), (0.9, "All the way")];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Set {
    pub name: String,
    /// By the button, with the two triggers. One that is not here does nothing.
    pub buttons: BTreeMap<String, Action>,
    #[serde(default)]
    pub left: Stick,
    #[serde(default)]
    pub right: Stick,
    #[serde(default = "usual_pull")]
    pub pull: f64,
}

fn usual_pull() -> f64 {
    PULLS[0].0
}

/// What people can begin with. The first is the one there is at the start.
pub const READY: [&str; 6] = ["Shooter", "Minecraft", "Racing", "Arrow keys", "Old games", "Desktop"];

impl Set {
    fn new(name: &str, left: Stick, right: Stick, buttons: &[(&str, &str)]) -> Self {
        let one =
            |(button, key): &(&str, &str)| (button.to_string(), Action { keys: vec![key.to_string()], way: Way::Hold });
        let mut buttons: BTreeMap<String, Action> = buttons.iter().map(one).collect();
        buttons.insert("guide".into(), Action { keys: vec![names::PAGE.into()], way: Way::Hold });
        Self { name: name.into(), buttons, left, right, pull: usual_pull() }
    }

    pub fn ready(name: &str) -> Option<Self> {
        let arrows = [("up", "Up"), ("left", "Left"), ("down", "Down"), ("right", "Right")];
        let numbers = [("up", "1"), ("left", "2"), ("down", "3"), ("right", "4")];
        let clicks = [("left-trigger", "Right click"), ("right-trigger", "Left click")];
        let menus = [("select", "Tab"), ("start", "Escape")];
        let (walk, look) = (Stick::default, Stick::pointer);
        let with = |more: &[(&'static str, &'static str)], rest: &[&[(&'static str, &'static str)]]| {
            [more.to_vec(), rest.concat()].concat()
        };
        Some(match name {
            "Shooter" => {
                let own = [
                    ("south", "Space"),
                    ("east", "C"),
                    ("west", "R"),
                    ("north", "E"),
                    ("left-bumper", "Q"),
                    ("right-bumper", "G"),
                    ("left-stick", "Shift"),
                    ("right-stick", "V"),
                ];
                Self::new(name, walk(), look(), &with(&own, &[&numbers, &clicks, &menus]))
            }
            "Minecraft" => {
                let own = [
                    ("south", "Space"),
                    ("east", "Shift"),
                    ("west", "Q"),
                    ("north", "E"),
                    ("left-bumper", "Wheel up"),
                    ("right-bumper", "Wheel down"),
                    ("left-stick", "Ctrl"),
                    ("right-stick", "Middle click"),
                    ("up", "F5"),
                    ("left", "F"),
                    ("down", "T"),
                    ("right", "L"),
                ];
                Self::new(name, walk(), look(), &with(&own, &[&clicks, &menus]))
            }
            "Racing" => {
                let own = [
                    ("right-trigger", "W"),
                    ("left-trigger", "S"),
                    ("south", "Space"),
                    ("east", "Shift"),
                    ("west", "R"),
                    ("north", "C"),
                    ("left-bumper", "Q"),
                    ("right-bumper", "E"),
                ];
                // steering is not to brake
                let wheel = Stick { four: true, rest: 0.25, ..walk() };
                Self::new(name, wheel, look(), &with(&own, &[&arrows, &menus]))
            }
            "Arrow keys" => {
                let own = [
                    ("south", "Space"),
                    ("east", "X"),
                    ("west", "Z"),
                    ("north", "C"),
                    ("left-bumper", "A"),
                    ("right-bumper", "S"),
                    ("left-trigger", "Shift"),
                    ("right-trigger", "Ctrl"),
                    ("select", "Escape"),
                    ("start", "Enter"),
                ];
                Self::new(name, Stick::keys(PLACES), look(), &with(&own, &[&arrows]))
            }
            "Old games" => {
                // the keys that emulators usually begin with
                let own = [
                    ("south", "Z"),
                    ("east", "X"),
                    ("west", "A"),
                    ("north", "S"),
                    ("left-bumper", "Q"),
                    ("right-bumper", "W"),
                    ("select", "Shift"),
                    ("start", "Enter"),
                ];
                let one_way = Stick { four: true, ..Stick::keys(PLACES) };
                Self::new(name, one_way, Stick { job: Job::Nothing, ..walk() }, &with(&own, &[&arrows]))
            }
            "Desktop" => {
                let own = [
                    ("south", "Left click"),
                    ("east", "Right click"),
                    ("west", "Backspace"),
                    ("north", "Tab"),
                    ("left-bumper", "Back click"),
                    ("right-bumper", "Next click"),
                    ("left-trigger", "Shift"),
                    ("right-trigger", "Ctrl"),
                    ("right-stick", "Middle click"),
                    ("select", "Escape"),
                    ("start", "Enter"),
                ];
                let wheel = Stick { job: Job::Wheel, ..look() };
                Self::new(name, look(), wheel, &with(&own, &[&arrows]))
            }
            _ => return None,
        })
    }

    pub fn stick(&self, side: Side) -> &Stick {
        if side == Side::Left { &self.left } else { &self.right }
    }

    pub fn stick_mut(&mut self, side: Side) -> &mut Stick {
        if side == Side::Left { &mut self.left } else { &mut self.right }
    }

    fn repair(&mut self) {
        let name: String = self.name.chars().filter(|c| !c.is_control()).take(LONGEST_NAME).collect();
        self.name = if name.trim().is_empty() { "Set".into() } else { name };
        self.buttons.retain(|button, _| BUTTONS.contains(&button.as_str()) || TRIGGERS.contains(&button.as_str()));
        for action in self.buttons.values_mut() {
            action.keys.retain(|k| names::is_known(k));
            action.keys.truncate(MOST_KEYS);
        }
        for stick in [&mut self.left, &mut self.right] {
            for (key, usual) in stick.keys.iter_mut().zip(WASD) {
                if !names::is_known(key) {
                    *key = usual.into();
                }
            }
            stick.speed = stick.speed.clamp(*SPEED.start(), *SPEED.end());
            stick.rest = stick.rest.clamp(*REST.start(), *REST.end());
        }
        self.pull = self.pull.clamp(PULLS[0].0, PULLS[2].0);
    }
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sets {
    pub sets: Vec<Set>,
    /// The one in use.
    #[serde(default)]
    pub now: usize,
    /// Whether the controller presses keys at all, or is left to the games that know it.
    #[serde(default = "yes")]
    pub on: bool,
    /// Whether other programs are not to hear the controller.
    #[serde(default)]
    pub alone: bool,
    /// Whether the small button at the top is there while a controller is connected.
    #[serde(default = "yes")]
    pub button: bool,
}

impl Default for Sets {
    fn default() -> Self {
        Self { sets: Set::ready(READY[0]).into_iter().collect(), now: 0, on: true, alone: false, button: true }
    }
}

impl Sets {
    pub fn set(&self) -> &Set {
        &self.sets[self.now]
    }

    pub fn set_mut(&mut self) -> &mut Set {
        &mut self.sets[self.now]
    }

    /// The ones kept in `file`, or the usual ones. A file that somebody spoiled is not a reason to do nothing.
    pub fn read(file: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(file) else { return Self::default() };
        match serde_json::from_str::<Self>(&text) {
            Ok(sets) => sets.repaired(),
            Err(e) => {
                eprintln!("{}: {e}. Using the usual set", file.display());
                Self::default()
            }
        }
    }

    pub fn write(&self, file: &Path) {
        let new = file.with_extension("new");
        let text = serde_json::to_string_pretty(self).expect("plain values");
        if let Err(e) = std::fs::write(&new, text).and_then(|()| std::fs::rename(&new, file)) {
            eprintln!("{}: {e}", file.display());
        }
    }

    fn repaired(mut self) -> Self {
        self.sets.truncate(MOST_SETS);
        self.sets.iter_mut().for_each(Set::repair);
        if self.sets.is_empty() {
            self.sets = Self::default().sets;
        }
        self.now = self.now.min(self.sets.len() - 1);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ready_ones_need_no_repair() {
        for name in READY {
            let set = Set::ready(name).unwrap();
            let mut same = set.clone();
            same.repair();
            assert_eq!(set, same, "{name}");
            assert!(set.buttons.len() >= 9, "{name}");
        }
        assert!(Set::ready("Chess").is_none());
    }

    #[test]
    fn a_file_comes_back_as_it_was_and_a_spoiled_one_does_no_harm() {
        let file = std::env::temp_dir().join(format!("zohara-sets-{}.json", std::process::id()));
        let mut sets = Sets { alone: true, ..Sets::default() };
        sets.sets.extend(Set::ready("Desktop"));
        sets.now = 1;
        sets.set_mut().buttons.get_mut("south").unwrap().way = Way::Repeats;
        sets.write(&file);
        assert_eq!(Sets::read(&file), sets);
        std::fs::write(&file, "{\"sets\":[").unwrap();
        assert_eq!(Sets::read(&file), Sets::default());
        std::fs::write(&file, r#"{"sets":[],"now":7}"#).unwrap();
        assert_eq!(Sets::read(&file), Sets::default());
        let spoiled = r#"{"now":3,"sets":[{"name":"","pull":7,"left":{"speed":900,"rest":0,"keys":["Super","A","S","D"]},
            "buttons":{"south":{"keys":["Super","W","Q","E","R","T"]},"nose":{"keys":["W"]}}}]}"#;
        std::fs::write(&file, spoiled).unwrap();
        let sets = Sets::read(&file);
        let set = sets.set();
        assert_eq!((set.name.as_str(), set.buttons.len(), set.buttons["south"].keys.len()), ("Set", 1, 4));
        assert_eq!((set.left.speed, set.left.rest, set.left.keys[0].as_str(), set.pull), (20.0, 0.1, "W", 0.9));
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn where_a_stick_presses_what() {
        let mut s = Stick::default();
        let empty: [usize; 0] = [];
        assert_eq!(s.pressed((0.1, -0.2)), empty);
        assert_eq!(s.pressed((0.0, -0.9)), [0]);
        assert_eq!(s.pressed((0.6, 0.6)), [2, 3]);
        assert_eq!(s.pressed((-1.0, 0.2)), [1], "nearly straight is straight");
        s.four = true;
        assert_eq!(s.pressed((0.6, 0.59)), [3], "never two");
        assert_eq!(s.drive((1.0, 0.0)), (0.0, 0.0), "it has other things to do");
    }

    #[test]
    fn how_a_stick_moves_the_pointer() {
        let mut s = Stick { fine: false, rest: 0.2, ..Stick::pointer() };
        assert_eq!(s.drive((0.1, 0.1)), (0.0, 0.0));
        assert_eq!(s.drive((-1.0, 0.0)), (-1.0, 0.0));
        // from nothing at the edge of the rest, without a jump
        assert!(s.drive((0.21, 0.0)).0 < 0.02 && (s.drive((0.6, 0.0)).0 - 0.5).abs() < 1e-9);
        // a stick that goes further in the corners is not faster there
        let corner = s.drive((1.0, 1.0));
        assert!((corner.0.hypot(corner.1) - 1.0).abs() < 1e-9);
        s.fine = true;
        assert!((s.drive((0.6, 0.0)).0 - 0.25).abs() < 1e-9);
        s.flip = true;
        assert_eq!(s.drive((0.0, 1.0)), (0.0, -1.0));
        assert_eq!(s.pressed((0.0, 1.0)), [0; 0]);
    }
}
