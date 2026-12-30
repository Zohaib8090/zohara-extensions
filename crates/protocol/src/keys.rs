//! `keys/1`: the keys that can be pressed, named by where they are on a US keyboard.

use serde::{Deserialize, Serialize};

/// What `press` and `release` carry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Press {
    pub key: String,
}

pub const SHIFT: u32 = 42;
pub const CTRL: u32 = 29;
pub const ALT: u32 = 56;

/// Every key, with its number in Linux's `input-event-codes.h`. Super, Print, Power and the like are left out on purpose.
pub const KEYS: [(&str, u32); 78] = [
    ("Escape", 1),
    ("1", 2),
    ("2", 3),
    ("3", 4),
    ("4", 5),
    ("5", 6),
    ("6", 7),
    ("7", 8),
    ("8", 9),
    ("9", 10),
    ("0", 11),
    ("-", 12),
    ("=", 13),
    ("Backspace", 14),
    ("Tab", 15),
    ("Q", 16),
    ("W", 17),
    ("E", 18),
    ("R", 19),
    ("T", 20),
    ("Y", 21),
    ("U", 22),
    ("I", 23),
    ("O", 24),
    ("P", 25),
    ("[", 26),
    ("]", 27),
    ("Enter", 28),
    ("Ctrl", CTRL),
    ("A", 30),
    ("S", 31),
    ("D", 32),
    ("F", 33),
    ("G", 34),
    ("H", 35),
    ("J", 36),
    ("K", 37),
    ("L", 38),
    (";", 39),
    ("'", 40),
    ("`", 41),
    ("Shift", SHIFT),
    ("\\", 43),
    ("Z", 44),
    ("X", 45),
    ("C", 46),
    ("V", 47),
    ("B", 48),
    ("N", 49),
    ("M", 50),
    (",", 51),
    (".", 52),
    ("/", 53),
    ("Alt", ALT),
    ("Space", 57),
    ("CapsLock", 58),
    ("F1", 59),
    ("F2", 60),
    ("F3", 61),
    ("F4", 62),
    ("F5", 63),
    ("F6", 64),
    ("F7", 65),
    ("F8", 66),
    ("F9", 67),
    ("F10", 68),
    ("F11", 87),
    ("F12", 88),
    ("Home", 102),
    ("Up", 103),
    ("PageUp", 104),
    ("Left", 105),
    ("Right", 106),
    ("End", 107),
    ("Down", 108),
    ("PageDown", 109),
    ("Insert", 110),
    ("Delete", 111),
];

pub fn code(name: &str) -> Option<u32> {
    KEYS.iter().find(|(n, _)| *n == name).map(|(_, code)| *code)
}

/// What Ctrl+Alt does with these belongs to the system: ending the session, or going to a console.
pub fn is_the_systems(held: impl Fn(u32) -> bool, pressed: u32) -> bool {
    let ends = |key: u32| matches!(key, 14 | 59..=68 | 87 | 88 | 111);
    let down = |key: u32| key == pressed || held(key);
    // the last of the three completes it, whichever that is
    down(CTRL) && down(ALT) && KEYS.iter().any(|(_, key)| ends(*key) && down(*key))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_numbers() {
        assert_eq!((code("W"), code("Delete"), code("F12"), code("Up")), (Some(17), Some(111), Some(88), Some(103)));
        for no in ["Super", "w", "Print", "Power", "", "F13", "SysRq"] {
            assert_eq!(code(no), None, "{no}");
        }
        let numbers: std::collections::HashSet<u32> = KEYS.iter().map(|(_, code)| *code).collect();
        assert_eq!(numbers.len(), KEYS.len(), "no number twice");
    }

    #[test]
    fn combinations_of_the_system() {
        let refused = |held: &[u32], key: &str| is_the_systems(|k| held.contains(&k), code(key).unwrap());
        assert!(refused(&[CTRL, ALT], "Backspace"));
        assert!(refused(&[CTRL, ALT], "F3"));
        assert!(refused(&[CTRL, 111], "Alt"), "in any order");
        assert!(!refused(&[CTRL, ALT], "T"));
        assert!(!refused(&[ALT], "F4"));
        assert!(!refused(&[CTRL], "Backspace"));
    }
}
