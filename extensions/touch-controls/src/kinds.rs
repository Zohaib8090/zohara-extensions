//! The kinds of controls there are, what they look like and what their keys are for.

use serde::{Deserialize, Serialize};
use zohara_extension::Shape;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    #[default]
    Round,
    Square,
    Wide,
    Tall,
    Diamond,
    Hexagon,
    Octagon,
    Shield,
    LeftTrigger,
    RightTrigger,
    Pedal,
    Switch,
    Stick,
    FourWays,
    Cross,
    Swipe,
    FourButtons,
    KeyRow,
    Wheel,
    Side,
    Throttle,
    Rocker,
    /// Moves the pointer.
    Trackpad,
}

/// Round buttons that are ready with what people look for by name: the clicks of a mouse and its wheel.
pub const READY: [(&str, &str); 4] = [
    ("Left button", crate::mouse::LEFT),
    ("Right button", crate::mouse::RIGHT),
    ("Scroll up", "Wheel up"),
    ("Scroll down", "Wheel down"),
];

/// What a button does with its keys while a finger is on it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Way {
    /// Down as long as the finger is.
    #[default]
    Hold,
    /// Down until the next touch.
    Stays,
    /// Down and up, quickly, again and again.
    Repeats,
    /// Down for a moment, however long the finger is.
    Once,
}

impl Way {
    pub const ALL: [(Self, &str); 4] =
        [(Self::Hold, "Hold"), (Self::Stays, "Stays down"), (Self::Repeats, "Repeats"), (Self::Once, "Once")];
}

impl Kind {
    /// All of them with the names on the page where they are chosen.
    pub const ALL: [(Self, &str); 23] = [
        (Self::Round, "Round"),
        (Self::Square, "Square"),
        (Self::Wide, "Wide"),
        (Self::Tall, "Tall"),
        (Self::Diamond, "Diamond"),
        (Self::Hexagon, "Hexagon"),
        (Self::Octagon, "Octagon"),
        (Self::Shield, "Shield"),
        (Self::LeftTrigger, "L trigger"),
        (Self::RightTrigger, "R trigger"),
        (Self::Pedal, "Pedal"),
        (Self::Switch, "Switch"),
        (Self::Stick, "Stick"),
        (Self::FourWays, "4-way stick"),
        (Self::Cross, "D-pad"),
        (Self::Swipe, "Swipe pad"),
        (Self::FourButtons, "4 buttons"),
        (Self::KeyRow, "Key row"),
        (Self::Wheel, "Wheel"),
        (Self::Side, "Side slider"),
        (Self::Throttle, "Throttle"),
        (Self::Rocker, "Rocker"),
        (Self::Trackpad, "Trackpad"),
    ];

    pub fn shape(self) -> Shape {
        match self {
            Self::Round => Shape::Circle,
            Self::Square | Self::Swipe | Self::Trackpad => Shape::Box,
            Self::Wide | Self::Tall => Shape::Pill,
            Self::Diamond => Shape::Diamond,
            Self::Hexagon => Shape::Hexagon,
            Self::Octagon => Shape::Octagon,
            Self::Shield => Shape::Shield,
            Self::LeftTrigger => Shape::TriggerLeft,
            Self::RightTrigger => Shape::TriggerRight,
            Self::Pedal => Shape::Pedal,
            Self::Switch => Shape::Switch,
            Self::Stick => Shape::Stick,
            Self::FourWays => Shape::Gate,
            Self::Cross => Shape::Cross,
            Self::FourButtons => Shape::Four,
            Self::KeyRow => Shape::Row,
            Self::Wheel => Shape::Wheel,
            Self::Side | Self::Throttle => Shape::Slider,
            Self::Rocker => Shape::Rocker,
        }
    }

    /// Width and height of one of size 1.
    pub fn form(self) -> (f64, f64) {
        match self {
            Self::Wide => (1.7, 0.8),
            Self::Tall => (0.8, 1.7),
            Self::Hexagon => (1.15, 1.0),
            Self::Shield => (0.95, 1.1),
            Self::LeftTrigger | Self::RightTrigger => (1.5, 0.8),
            Self::Pedal => (0.8, 1.3),
            Self::Switch => (1.4, 0.75),
            Self::KeyRow => (2.6, 0.7),
            Self::Side => (2.2, 0.7),
            Self::Throttle => (0.7, 2.2),
            Self::Trackpad => (1.4, 1.1),
            Self::Rocker => (0.8, 1.7),
            _ => (1.0, 1.0),
        }
    }

    /// What its keys are for. A button has none of these: it presses all of its keys together.
    pub fn places(self) -> &'static [&'static str] {
        match self {
            Self::Stick | Self::FourWays | Self::Cross | Self::Swipe | Self::FourButtons => {
                &["Up", "Left", "Down", "Right"]
            }
            Self::KeyRow => &["1st", "2nd", "3rd", "4th"],
            Self::Wheel | Self::Side => &["Left", "Right"],
            Self::Throttle | Self::Rocker => &["Up", "Down"],
            _ => &[],
        }
    }

    /// The keys a new one has.
    pub fn keys(self) -> Vec<String> {
        let keys: &[&str] = match self {
            Self::Stick | Self::FourWays => &["W", "A", "S", "D"],
            Self::Cross | Self::Swipe => &["Up", "Left", "Down", "Right"],
            Self::FourButtons => &["R", "Q", "Space", "E"],
            Self::KeyRow => &["1", "2", "3", "4"],
            Self::Wheel | Self::Side => &["A", "D"],
            Self::Throttle => &["W", "S"],
            Self::Rocker => &["PageUp", "PageDown"],
            Self::Trackpad => &[],
            _ => &["F"],
        };
        keys.iter().map(|k| k.to_string()).collect()
    }

    /// The size a new one has.
    pub fn size(self) -> f64 {
        match self {
            Self::Stick | Self::FourWays | Self::Cross | Self::Swipe | Self::FourButtons | Self::Wheel => 150.0,
            Self::KeyRow | Self::Side | Self::Throttle => 88.0,
            Self::Trackpad => 170.0,
            _ => 72.0,
        }
    }

    /// Whether a picture can stand on it.
    pub fn has_icon(self) -> bool {
        self.places().is_empty() || self == Self::Swipe
    }
}

/// Which of the keys a finger here presses, by their number. `x` and `y` are from the middle, and `half` is half the width and height.
pub fn pressed(kind: Kind, (x, y): (f64, f64), half: (f64, f64)) -> Vec<usize> {
    /// How far from the middle of a stick it begins to count, as a part of the way to its edge.
    const REST: f64 = 0.24;
    // from -1 to 1 each way, so that it is the same on one that was pulled wide
    let (x, y) = (x / half.0, y / half.1);
    let far = x.hypot(y);
    let rests = far < REST;
    let nearest = || {
        if x.abs() > y.abs() {
            if x < 0.0 { 1 } else { 3 }
        } else if y < 0.0 {
            0
        } else {
            2
        }
    };
    // the two ends of something long, with a rest between them
    let ends = |v: f64, rest: f64| match v {
        v if v < -rest => vec![0],
        v if v > rest => vec![1],
        _ => vec![],
    };
    match kind {
        Kind::Stick | Kind::Cross if !rests => {
            // eight equal parts: a direction counts until 67.5 degrees away from it
            let far = far * 0.3827;
            [y < -far, x < -far, y > far, x > far].iter().enumerate().filter(|(_, hit)| **hit).map(|(n, _)| n).collect()
        }
        Kind::FourWays | Kind::FourButtons if !rests => vec![nearest()],
        Kind::KeyRow => vec![(((x + 1.0) / 2.0 * 4.0).floor().clamp(0.0, 3.0)) as usize],
        Kind::Wheel | Kind::Side => ends(x, 0.25),
        Kind::Throttle => ends(y, 0.33),
        Kind::Rocker => ends(y, 0.0),
        _ => vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_is_there_once_and_makes_sense() {
        for (n, (kind, name)) in Kind::ALL.iter().enumerate() {
            assert!(Kind::ALL[..n].iter().all(|(k, other)| k != kind && other != name), "{name} twice");
            assert!(name.chars().count() <= 12, "{name}");
            let (places, keys) = (kind.places().len(), kind.keys());
            assert_eq!(keys.len(), if *kind == Kind::Trackpad { 0 } else { places.max(1) }, "{name}");
            assert!(keys.iter().all(|k| zohara_extension::keys::code(k).is_some()), "{name}");
            assert!(places <= kind.shape().places() || *kind == Kind::Swipe, "{name}");
        }
    }

    #[test]
    fn where_a_finger_presses_what() {
        let at = |kind, x, y| pressed(kind, (x, y), (50.0, 50.0));
        assert_eq!(at(Kind::Stick, 0.0, -40.0), [0]);
        assert_eq!(at(Kind::Stick, 30.0, -30.0), [0, 3]);
        assert_eq!(at(Kind::Stick, 3.0, 3.0), [0; 0]);
        assert_eq!(at(Kind::FourWays, 30.0, -29.0), [3], "never two");
        assert_eq!(at(Kind::FourButtons, -30.0, 5.0), [1]);
        assert_eq!([-45.0, -10.0, 10.0, 400.0].map(|x| at(Kind::KeyRow, x, 0.0)[0]), [0, 1, 2, 3]);
        assert_eq!([-20.0, 0.0, 20.0].map(|x| at(Kind::Wheel, x, 0.0).first().copied()), [Some(0), None, Some(1)]);
        assert_eq!(at(Kind::Rocker, 0.0, 1.0), [1]);
        assert_eq!(at(Kind::Throttle, 0.0, 10.0), [0; 0]);
        assert_eq!(at(Kind::Round, 30.0, 0.0), [0; 0]);
        assert_eq!(pressed(Kind::Stick, (60.0, -30.0), (100.0, 50.0)), [0, 3], "one twice as wide as high");
    }
}
