//! `controller/1`: game controllers, as an extension hears them.

use serde::{Deserialize, Serialize};

/// Every button, by where it is and not by what is printed on it: `south` is A on one controller and a cross or B on others. The ones
/// from `more-1` on are those of controllers that do not say where theirs are.
pub const BUTTONS: [&str; 34] = [
    "south",
    "east",
    "west",
    "north",
    "up",
    "down",
    "left",
    "right",
    "left-bumper",
    "right-bumper",
    "left-stick",
    "right-stick",
    "select",
    "start",
    "guide",
    "share",
    "paddle-1",
    "paddle-2",
    "paddle-3",
    "paddle-4",
    "more-1",
    "more-2",
    "more-3",
    "more-4",
    "more-5",
    "more-6",
    "more-7",
    "more-8",
    "more-9",
    "more-10",
    "more-11",
    "more-12",
    "more-13",
    "more-14",
];

/// The one in [`BUTTONS`] with this name.
pub fn button(name: &str) -> Option<&'static str> {
    BUTTONS.iter().find(|b| **b == name).copied()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Side {
    Left,
    Right,
}

/// Whose controller it is made like, for what stands on its buttons.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Xbox,
    Playstation,
    Nintendo,
    #[default]
    #[serde(other)]
    Other,
}

/// What `listen` carries.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Listen {
    /// Other programs do not hear the controllers meanwhile.
    #[serde(default)]
    pub alone: bool,
}

/// What `connected` carries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Connected {
    /// Its number for as long as it is connected.
    pub controller: u32,
    pub name: String,
    #[serde(default)]
    pub kind: Kind,
    pub buttons: Vec<String>,
    pub sticks: Vec<Side>,
    pub triggers: Vec<Side>,
}

/// What `gone` carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gone {
    pub controller: u32,
}

/// What `down` and `up` carry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Press {
    pub controller: u32,
    pub button: String,
}

/// What `tilt` carries: where a stick is, to the right and down, each from -1 to 1.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Tilt {
    pub controller: u32,
    pub stick: Side,
    pub x: f64,
    pub y: f64,
}

/// What `pull` carries: how far a trigger is pulled, from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Pull {
    pub controller: u32,
    pub trigger: Side,
    pub to: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!((button("south"), button("A"), button("")), (Some("south"), None, None));
        let once: std::collections::HashSet<_> = BUTTONS.iter().collect();
        assert_eq!(once.len(), BUTTONS.len());
        assert!(BUTTONS.iter().all(|b| crate::keys::code(b).is_none()), "no button is called like a key");
    }

    #[test]
    fn a_kind_from_later_is_another_one() {
        assert_eq!(serde_json::from_str::<Kind>("\"nintendo\"").unwrap(), Kind::Nintendo);
        assert_eq!(serde_json::from_str::<Kind>("\"toaster\"").unwrap(), Kind::Other);
    }
}
