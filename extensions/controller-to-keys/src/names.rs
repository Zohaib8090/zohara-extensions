//! What keys, clicks and the parts of a controller are called on a small button.

use zohara_extension::controller::Kind;
use zohara_extension::{Button, Color, Icon, Part};

/// What else a button can do than press keys. These stand where the name of a key does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Click(Button),
    /// A step of the wheel, to the right and down.
    Wheel(i32, i32),
    NextSet,
    Page,
}

pub const NEXT_SET: &str = "Next set";
pub const PAGE: &str = "This page";

/// All of them, with their pictures.
pub const ACTS: [(&str, Act, &str); 11] = [
    ("Left click", Act::Click(Button::Left), "mouse-left"),
    ("Right click", Act::Click(Button::Right), "mouse-right"),
    ("Middle click", Act::Click(Button::Middle), "mouse-middle"),
    ("Wheel up", Act::Wheel(0, -1), "wheel-up"),
    ("Wheel down", Act::Wheel(0, 1), "wheel-down"),
    ("Wheel left", Act::Wheel(-1, 0), "arrow-left"),
    ("Wheel right", Act::Wheel(1, 0), "arrow-right"),
    ("Back click", Act::Click(Button::Back), "arrow-back-up"),
    ("Next click", Act::Click(Button::Forward), "arrow-forward-up"),
    (NEXT_SET, Act::NextSet, "switch-horizontal"),
    (PAGE, Act::Page, "settings"),
];

pub fn act(name: &str) -> Option<Act> {
    ACTS.iter().find(|(n, ..)| *n == name).map(|(_, act, _)| *act)
}

pub fn is_known(name: &str) -> bool {
    act(name).is_some() || zohara_extension::keys::code(name).is_some()
}

/// A key in few letters.
pub fn short(key: &str) -> &str {
    match key {
        "Escape" => "Esc",
        "Backspace" => "Bksp",
        "CapsLock" => "Caps",
        "Insert" => "Ins",
        "Delete" => "Del",
        "PageUp" => "PgUp",
        "PageDown" => "PgDn",
        "Left click" => "LMB",
        "Right click" => "RMB",
        "Middle click" => "MMB",
        "Wheel up" => "WhUp",
        "Wheel down" => "WhDn",
        "Wheel left" => "WhLt",
        "Wheel right" => "WhRt",
        "Back click" => "Back",
        "Next click" => "Next",
        NEXT_SET => "Set",
        PAGE => "Page",
        other => other,
    }
}

/// The picture that says it better than the name does.
pub fn icon(key: &str) -> Option<Icon> {
    match key {
        "Up" => Some(Icon::UP),
        "Down" => Some(Icon::DOWN),
        "Left" => Some(Icon::LEFT),
        "Right" => Some(Icon::RIGHT),
        other => ACTS.iter().find(|(n, ..)| *n == other).and_then(|(.., icon)| Icon::named(icon)),
    }
}

/// Several keys in up to `most` letters.
pub fn together(keys: &[String], most: usize) -> String {
    let all: Vec<&str> = keys.iter().map(|k| short(k)).collect();
    let whole = all.join("+");
    if whole.chars().count() <= most {
        return whole;
    }
    let each = ((most + 1) / all.len().max(1)).saturating_sub(1).max(1);
    let less: Vec<String> = all.iter().map(|k| k.chars().take(each).collect()).collect();
    less.join("+").chars().take(most).collect()
}

/// What stands for these keys on one place of a control.
pub fn part(keys: &[String]) -> Part {
    match keys {
        [] => Part::Label("-".into()),
        [one] => icon(one).map_or_else(|| Part::Label(short(one).into()), Part::Icon),
        more => Part::Label(together(more, 5)),
    }
}

/// The name of a button as it is printed on the controller, in up to 12 letters and in up to 5.
pub fn printed(kind: Kind, button: &str) -> (String, String) {
    let row = match kind {
        Kind::Xbox | Kind::Other => 0,
        Kind::Playstation => 1,
        Kind::Nintendo => 2,
    };
    let names: [(&str, &str); 3] = match button {
        "south" => [("A", "A"), ("Cross", "Cross"), ("B", "B")],
        "east" => [("B", "B"), ("Circle", "Circ"), ("A", "A")],
        "west" => [("X", "X"), ("Square", "Sqr"), ("Y", "Y")],
        "north" => [("Y", "Y"), ("Triangle", "Tri"), ("X", "X")],
        "left-bumper" => [("LB", "LB"), ("L1", "L1"), ("L", "L")],
        "right-bumper" => [("RB", "RB"), ("R1", "R1"), ("R", "R")],
        "left-trigger" => [("LT", "LT"), ("L2", "L2"), ("ZL", "ZL")],
        "right-trigger" => [("RT", "RT"), ("R2", "R2"), ("ZR", "ZR")],
        "left-stick" => [("Press left", "L3"); 3],
        "right-stick" => [("Press right", "R3"); 3],
        "select" => [("View", "View"), ("Create", "Crea"), ("Minus", "-")],
        "start" => [("Menu", "Menu"), ("Options", "Opt"), ("Plus", "+")],
        "guide" => [("Guide", "Guide"), ("PS", "PS"), ("Home", "Home")],
        "share" => [("Share", "Share"), ("Share", "Share"), ("Capture", "Capt")],
        "up" => [("Cross up", "Up"); 3],
        "down" => [("Cross down", "Down"); 3],
        "left" => [("Cross left", "Left"); 3],
        "right" => [("Cross right", "Right"); 3],
        other => {
            let (word, letter) = if other.starts_with("paddle") { ("Paddle", "P") } else { ("Button", "") };
            let number = other.rsplit('-').next().unwrap_or(other);
            return (format!("{word} {number}"), format!("{letter}{number}"));
        }
    };
    let (long, short) = names[row];
    (long.into(), short.into())
}

/// The colours that people know the four buttons by.
pub fn color(kind: Kind, button: &str) -> Option<Color> {
    let four = match kind {
        Kind::Xbox | Kind::Other => [Color::Green, Color::Red, Color::Blue, Color::Yellow],
        Kind::Playstation => [Color::Blue, Color::Red, Color::Pink, Color::Green],
        Kind::Nintendo => return None,
    };
    ["south", "east", "west", "north"].iter().position(|b| *b == button).map(|n| four[n])
}

#[cfg(test)]
mod tests {
    use super::*;
    use zohara_extension::controller::BUTTONS;

    #[test]
    fn names_fit_where_they_stand() {
        for (name, ..) in ACTS {
            assert!(zohara_extension::keys::code(name).is_none() && icon(name).is_some(), "{name}");
            assert!(name.chars().count() <= 12 && short(name).chars().count() <= 5, "{name}");
        }
        for (key, _) in zohara_extension::keys::KEYS {
            assert!(short(key).chars().count() <= 5, "{key}");
        }
        for kind in [Kind::Xbox, Kind::Playstation, Kind::Nintendo, Kind::Other] {
            let mut seen = std::collections::HashSet::new();
            for button in BUTTONS.iter().copied().chain(["left-trigger", "right-trigger"]) {
                let (long, short) = printed(kind, button);
                assert!(long.chars().count() <= 12 && short.chars().count() <= 5, "{long} {short}");
                assert!(seen.insert(long.clone()), "{long} twice");
            }
        }
    }

    #[test]
    fn several_keys_on_a_small_button() {
        let keys = |all: &[&str]| all.iter().map(|k| k.to_string()).collect::<Vec<_>>();
        assert_eq!(together(&keys(&["Ctrl", "C"]), 12), "Ctrl+C");
        assert_eq!(together(&keys(&["Ctrl", "C"]), 5), "Ct+C");
        assert_eq!(together(&keys(&["Ctrl", "Shift", "Alt", "Escape"]), 5).chars().count(), 5);
        assert_eq!(part(&[]), Part::Label("-".into()));
    }
}
