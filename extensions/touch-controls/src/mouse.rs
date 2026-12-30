//! What a control can do with the mouse in place of a key, and what a trackpad does. These stand in a layout where the name of a key does.

use serde::{Deserialize, Serialize};
use zohara_extension::{Button, Icon};

/// One thing of a mouse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Button(Button),
    /// A step of the wheel, to the right and down.
    Wheel(i32, i32),
}

pub const LEFT: &str = "Left click";
pub const RIGHT: &str = "Right click";

/// All of them, with their pictures.
pub const ACTS: [(&str, Act, &str); 9] = [
    (LEFT, Act::Button(Button::Left), "mouse-left"),
    (RIGHT, Act::Button(Button::Right), "mouse-right"),
    ("Middle click", Act::Button(Button::Middle), "mouse-middle"),
    ("Wheel up", Act::Wheel(0, -1), "wheel-up"),
    ("Wheel down", Act::Wheel(0, 1), "wheel-down"),
    ("Wheel left", Act::Wheel(-1, 0), "arrow-left"),
    ("Wheel right", Act::Wheel(1, 0), "arrow-right"),
    ("Back click", Act::Button(Button::Back), "arrow-back-up"),
    ("Next click", Act::Button(Button::Forward), "arrow-forward-up"),
];

pub fn act(name: &str) -> Option<Act> {
    ACTS.iter().find(|(n, ..)| *n == name).map(|(_, act, _)| *act)
}

pub fn icon(name: &str) -> Option<Icon> {
    ACTS.iter().find(|(n, ..)| *n == name).and_then(|(.., icon)| Icon::named(icon))
}

/// Where the click buttons of a trackpad are.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Side {
    #[default]
    Below,
    Above,
    /// One above the other, for a thumb.
    Left,
    Right,
}

impl Side {
    pub const ALL: [(Self, &str); 4] =
        [(Self::Below, "Below"), (Self::Above, "Above"), (Self::Left, "Left side"), (Self::Right, "Right side")];
}

/// What a tap on a trackpad does.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Tap {
    #[default]
    Left,
    Right,
    Nothing,
}

impl Tap {
    pub const ALL: [(Self, &str); 3] =
        [(Self::Left, "Left click"), (Self::Right, "Right click"), (Self::Nothing, "Nothing")];

    pub fn click(self) -> Option<&'static str> {
        match self {
            Self::Left => Some(LEFT),
            Self::Right => Some(RIGHT),
            Self::Nothing => None,
        }
    }
}

pub const SPEED: std::ops::RangeInclusive<f64> = 0.4..=5.0;

/// How one trackpad is set. Each has its own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pad {
    /// Which click buttons it has.
    pub left: bool,
    pub right: bool,
    pub side: Side,
    pub tap: Tap,
    /// What a tap with two fingers does.
    pub two: Tap,
    /// Two fingers turn the wheel.
    pub scroll: bool,
    /// The page follows the fingers, as on a phone.
    pub follows: bool,
    /// How far the pointer goes for one unit of the finger.
    pub speed: f64,
}

impl Default for Pad {
    fn default() -> Self {
        Self {
            left: true,
            right: true,
            side: Side::Below,
            tap: Tap::Left,
            two: Tap::Right,
            scroll: true,
            follows: true,
            speed: 1.6,
        }
    }
}

/// Its middle, from that of the whole trackpad, and its size.
pub type Piece = ((f64, f64), (f64, f64));

impl Pad {
    pub fn buttons(&self) -> Vec<&'static str> {
        [(self.left, LEFT), (self.right, RIGHT)].iter().filter(|(on, _)| *on).map(|(_, name)| *name).collect()
    }

    /// The pieces of a pad of this size: first the pad itself, then its buttons.
    pub fn pieces(&self, (w, h): (f64, f64)) -> Vec<Piece> {
        const GAP: f64 = 4.0;
        let many = f64::from(u8::from(self.left) + u8::from(self.right));
        if many == 0.0 {
            return vec![((0.0, 0.0), (w, h))];
        }
        // turned so that the buttons are below, and turned back at the end
        let lies = matches!(self.side, Side::Below | Side::Above);
        let (along, across) = if lies { (w, h) } else { (h, w) };
        let turn = if matches!(self.side, Side::Below | Side::Right) { 1.0 } else { -1.0 };
        let thick = (across * 0.28).clamp(26.0, 64.0);
        let long = (along - GAP * (many - 1.0)) / many;
        let place = |(a, b): (f64, f64)| if lies { (a, b * turn) } else { (b * turn, a) };
        let size = |(a, b): (f64, f64)| if lies { (a, b) } else { (b, a) };
        let mut all = vec![(place((0.0, -(thick + GAP) / 2.0)), size((along, across - thick - GAP)))];
        for n in 0..many as u8 {
            let a = -along / 2.0 + long / 2.0 + f64::from(n) * (long + GAP);
            all.push((place((a, (across - thick) / 2.0)), size((long, thick))));
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_no_keys_and_have_a_picture() {
        for (name, ..) in ACTS {
            assert!(zohara_extension::keys::code(name).is_none(), "{name}");
            assert!(icon(name).is_some() && name.chars().count() <= 12, "{name}");
        }
        assert_eq!((act(LEFT), act("W")), (Some(Act::Button(Button::Left)), None));
    }

    #[test]
    fn the_pieces_of_a_pad_lie_beside_each_other_in_it() {
        for (side, _) in Side::ALL {
            for (left, right) in [(false, false), (true, false), (false, true), (true, true)] {
                let pad = Pad { left, right, side, ..Pad::default() };
                let all = pad.pieces((200.0, 150.0));
                assert_eq!(all.len(), 1 + pad.buttons().len());
                let edges =
                    |((x, y), (w, h)): ((f64, f64), (f64, f64))| (x - w / 2.0, y - h / 2.0, x + w / 2.0, y + h / 2.0);
                for (n, one) in all.iter().enumerate() {
                    let a = edges(*one);
                    assert!(a.0 >= -100.01 && a.1 >= -75.01 && a.2 <= 100.01 && a.3 <= 75.01, "{side:?} {a:?}");
                    for other in &all[..n] {
                        let b = edges(*other);
                        assert!(a.0 >= b.2 || b.0 >= a.2 || a.1 >= b.3 || b.1 >= a.3, "{side:?} {a:?} {b:?}");
                    }
                }
            }
        }
        let below = Pad::default().pieces((200.0, 150.0));
        assert!(below[1].0.0 < 0.0 && below[2].0.0 > 0.0 && below[1].0.1 > 0.0, "left is left, and both are below");
        let above = Pad { side: Side::Above, ..Pad::default() }.pieces((200.0, 150.0));
        assert!(above[1].0.0 < 0.0 && above[1].0.1 < 0.0 && above[0].0.1 > 0.0);
        let aside = Pad { side: Side::Left, ..Pad::default() }.pieces((200.0, 150.0));
        assert!(aside[1].0.0 < 0.0 && aside[1].0.1 < aside[2].0.1, "the left one is the upper one");
    }
}
