//! `pointer/1`: the mouse, as an extension may use it.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Button {
    Left,
    Right,
    Middle,
    /// The two at the side of a mouse.
    Back,
    Forward,
}

impl Button {
    pub const ALL: [Self; 5] = [Self::Left, Self::Right, Self::Middle, Self::Back, Self::Forward];

    /// Its number in Linux's `input-event-codes.h`. No key has one of these.
    pub fn code(self) -> u32 {
        match self {
            Self::Left => 0x110,
            Self::Right => 0x111,
            Self::Middle => 0x112,
            Self::Back => 0x113,
            Self::Forward => 0x114,
        }
    }
}

/// Whether a number is one of a button and not of a key.
pub fn is_button(code: u32) -> bool {
    Button::ALL.iter().any(|b| b.code() == code)
}

/// What `press` and `release` carry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Press {
    pub button: Button,
}

/// The farthest one `move` goes, each way.
pub const FARTHEST: f64 = 1000.0;
/// The most steps of the wheel in one `scroll`.
pub const MOST_STEPS: i32 = 10;

/// What `move` carries: how far, in the desktop's units, to the right and down.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Move {
    pub x: f64,
    pub y: f64,
}

impl Move {
    pub fn check(self) -> Result<Self, String> {
        // written this way round, so that a value that is no number fails
        if self.x.abs() <= FARTHEST && self.y.abs() <= FARTHEST {
            return Ok(self);
        }
        Err(format!("one move goes {FARTHEST} at most"))
    }
}

/// What `scroll` carries: steps of the wheel, to the right and down.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scroll {
    #[serde(default)]
    pub x: i32,
    #[serde(default)]
    pub y: i32,
}

impl Scroll {
    pub fn check(self) -> Result<Self, String> {
        let few = -MOST_STEPS..=MOST_STEPS;
        if few.contains(&self.x) && few.contains(&self.y) {
            return Ok(self);
        }
        Err(format!("one scroll is {MOST_STEPS} steps at most"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounds() {
        assert!(Move { x: -1000.0, y: 0.5 }.check().is_ok());
        assert!(Move { x: f64::NAN, y: 0.0 }.check().is_err() && Move { x: 0.0, y: 1001.0 }.check().is_err());
        assert!(Scroll { x: 0, y: -10 }.check().is_ok() && Scroll { x: i32::MIN, y: 0 }.check().is_err());
        assert!(crate::keys::KEYS.iter().all(|(_, code)| !is_button(*code)), "no number is both");
        assert!(serde_json::from_str::<Press>(r#"{"button":"left"}"#).is_ok());
    }
}
