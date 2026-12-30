//! What extensions share that let people choose keys, pictures and colours on the screen: rows of buttons, the pages to choose from, and
//! holding the right keys down.

use std::path::Path;

use serde::{Deserialize, Serialize};
use zohara_extension::{Color, Control, Icon, Look, Style, icons, keys};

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

/// The rows of the two pages for choosing a key.
pub const USUAL: [&[&str]; 5] = [
    &["1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "Backspace"],
    &["Tab", "Q", "W", "E", "R", "T", "Y", "U", "I", "O", "P"],
    &["Shift", "A", "S", "D", "F", "G", "H", "J", "K", "L", "Enter"],
    &["Ctrl", "Z", "X", "C", "V", "B", "N", "M", ",", ".", "Up"],
    &["Alt", "Escape", "Space", "Left", "Down", "Right"],
];
pub const RARER: [&[&str]; 4] = [
    &["F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11"],
    &["F12", "-", "=", "[", "]", ";", "'", "`", "\\", "/", "CapsLock"],
    &["Insert", "Delete", "Home", "End", "PageUp", "PageDown"],
    &["Shift", "Ctrl", "Alt"],
];

pub const STYLES: [(Style, &str); 4] =
    [(Style::Dark, "Dark"), (Style::Solid, "Solid"), (Style::Outline, "Outline"), (Style::Raised, "Raised")];

pub const COLORS: [(Option<Color>, &str); 11] = [
    (None, "none"),
    (Some(Color::White), "white"),
    (Some(Color::Red), "red"),
    (Some(Color::Orange), "orange"),
    (Some(Color::Yellow), "yellow"),
    (Some(Color::Green), "green"),
    (Some(Color::Teal), "teal"),
    (Some(Color::Blue), "blue"),
    (Some(Color::Purple), "purple"),
    (Some(Color::Pink), "pink"),
    (Some(Color::Brown), "brown"),
];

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
        other => other,
    }
}

/// The picture that says it better than the name does.
pub fn arrow(key: &str) -> Option<Icon> {
    match key {
        "Up" => Some(Icon::UP),
        "Down" => Some(Icon::DOWN),
        "Left" => Some(Icon::LEFT),
        "Right" => Some(Icon::RIGHT),
        _ => None,
    }
}

/// How something to choose looks.
pub fn marked(yes: bool) -> Look {
    if yes { Look::Marked } else { Look::Plain }
}

/// Places things in rows between the top buttons and the bottom of the screen.
pub struct Grid {
    pub screen: (f64, f64),
    pub across: usize,
    pub cell: (f64, f64),
    pub top: f64,
}

impl Grid {
    /// Where the middle of the cell is, as a part of the screen.
    pub fn at(&self, n: usize) -> (f64, f64) {
        let (column, row) = ((n % self.across) as f64, (n / self.across) as f64);
        let x = 0.5 + (column - (self.across as f64 - 1.0) / 2.0) * self.cell.0 / self.screen.0;
        (x.clamp(0.0, 1.0), ((self.top + (row + 0.5) * self.cell.1) / self.screen.1).clamp(0.0, 1.0))
    }
}

/// Buttons next to each other around the middle: id, label, width and look.
pub fn bar(screen: (f64, f64), y: f64, buttons: &[(&str, &str, f64, Look)]) -> Vec<Control> {
    const GAP: f64 = 8.0;
    let all: f64 = buttons.iter().map(|b| b.2 + GAP).sum::<f64>() - GAP;
    let shrink = ((screen.0 - 16.0) / all).min(1.0);
    let mut x = (screen.0 - all * shrink) / 2.0;
    let mut one = |(id, label, w, look): &(&str, &str, f64, Look)| {
        let w = w * shrink;
        let c = Control::square(id, (x + w / 2.0) / screen.0, y / screen.1, w, 38.0);
        x += w + GAP * shrink;
        c.label(label).look(*look).opacity(0.9)
    };
    buttons.iter().map(&mut one).collect()
}

/// What there is to choose in one row: id, name and look.
pub type Choices = Vec<(String, String, Look)>;

/// A row for each thing that can be set, with its title at the left.
pub fn table(screen: (f64, f64), rows: &[(&str, Choices)]) -> Vec<Control> {
    let step = ((screen.1 - 70.0) / rows.len() as f64).min(62.0);
    let row = |(i, (title, choices)): (usize, &(&str, Choices))| {
        let id = format!("title {title}");
        let mut row = vec![(id.as_str(), *title, 112.0, Look::Pressed)];
        row.extend(choices.iter().map(|(id, name, look)| (id.as_str(), name.as_str(), 112.0, *look)));
        bar(screen, 62.0 + step * (i as f64 + 0.5), &row)
    };
    rows.iter().enumerate().flat_map(row).collect()
}

/// The colours as dots next to each other. The id of each is `color` and its name.
pub fn colors(screen: (f64, f64), y: f64, chosen: Option<Color>) -> Vec<Control> {
    let cell = ((screen.0 - 16.0) / COLORS.len() as f64).min(64.0);
    let one = |(i, (color, name)): (usize, &(Option<Color>, &str))| {
        let x = 0.5 + (i as f64 - (COLORS.len() as f64 - 1.0) / 2.0) * cell / screen.0;
        let c = Control::circle(&format!("color {name}"), x, y, cell - 12.0);
        let c = if color.is_some() { c.style(Style::Solid, *color) } else { c.icon(Icon::CLOSE) };
        c.look(marked(chosen == *color)).opacity(0.9)
    };
    COLORS.iter().enumerate().map(one).collect()
}

/// The page with one group of pictures. A picture is `icon` and its name, none is `icon ` alone, and a group is `group` and its number.
pub fn pictures(screen: (f64, f64), chosen: Option<&str>, group: usize) -> Vec<Control> {
    let mut all = bar(
        screen,
        27.0,
        &[("back", "Back", 90.0, Look::Pressed), ("icon ", "No icon", 92.0, marked(chosen.is_none()))],
    );
    let ids: Vec<String> = (0..icons::groups().len()).map(|n| format!("group {n}")).collect();
    let tab = |(n, g): (usize, &'static icons::Group)| (ids[n].as_str(), g.name, 92.0, marked(n == group));
    all.extend(bar(screen, 73.0, &icons::groups().iter().enumerate().map(tab).collect::<Vec<_>>()));
    let top = 100.0;
    let cell = ((screen.0 - 16.0) / 10.0).min((screen.1 - top - 8.0) / 4.0).min(92.0);
    // all of them together may not cover too much
    let size = (cell - 8.0).min((screen.0 * screen.1 * 0.27 / 40.0).sqrt()).max(24.0);
    let top = top + ((screen.1 - top - 8.0 - cell * 4.0) / 2.0).max(0.0);
    let grid = Grid { screen, across: 10, cell: (cell, cell), top };
    for (i, icon) in icons::groups()[group].icons.iter().enumerate() {
        let (x, y) = grid.at(i);
        let c = Control::square(&format!("icon {}", icon.name()), x, y, size, size);
        all.push(c.icon(*icon).look(marked(chosen == Some(icon.name()))).opacity(0.9));
    }
    all
}

/// Keys to choose from in rows, as on a keyboard. The id of each is `key` and its name.
pub fn keyboard(screen: (f64, f64), rows: &[&[&str]], is_chosen: impl Fn(&str) -> bool) -> Vec<Control> {
    let mut all = Vec::new();
    // as large as the screen has room for, but the size of a finger
    let across = (screen.0 / 14.5).clamp(28.0, 76.0);
    let down = (screen.1 * 0.55 / 5.0).clamp(28.0, 60.0);
    let first = (screen.1 * 0.58).max(100.0 + down * 2.5);
    for (row, keys) in rows.iter().enumerate() {
        for (column, key) in keys.iter().enumerate() {
            let x = 0.5 + (column as f64 - 5.0) * across / screen.0;
            let y = (first + (row as f64 - 2.0) * down) / screen.1;
            let (w, h) = ((across - 6.0).max(24.0), (down - 6.0).max(24.0));
            let c = Control::square(&format!("key {key}"), x.clamp(0.0, 1.0), y.clamp(0.0, 1.0), w, h);
            let c = match arrow(key) {
                Some(icon) => c.icon(icon),
                None => c.label(short(key)),
            };
            all.push(c.look(marked(is_chosen(key))).opacity(0.9));
        }
    }
    all
}

/// Makes the controls whose id begins with `these` smaller, if all of them together would cover too much of the screen.
pub fn make_room(all: &mut [Control], screen: (f64, f64), these: &str) {
    let area = |c: &Control| c.w * c.h;
    let (small, rest): (Vec<_>, Vec<_>) = all.iter().partition(|c| c.id.starts_with(these));
    let free = screen.0 * screen.1 * 0.39 - rest.into_iter().map(area).sum::<f64>();
    let shrink = (free / small.into_iter().map(area).sum::<f64>()).clamp(0.01, 1.0).sqrt();
    for c in all.iter_mut().filter(|c| c.id.starts_with(these)) {
        (c.w, c.h) = ((c.w * shrink).max(24.0), (c.h * shrink).max(24.0));
    }
}

/// Shift, Ctrl and Alt are added to the key or taken away; any other key takes the place of the one before.
pub fn toggle(keys: &mut Vec<String>, key: &str) {
    let modifier = |k: &str| matches!(k, "Shift" | "Ctrl" | "Alt");
    if modifier(key) {
        if keys.iter().any(|k| k == key) {
            // a control with no key at all would do nothing
            if keys.len() > 1 {
                keys.retain(|k| k != key);
            }
        } else {
            keys.insert(0, key.into());
        }
    } else {
        // only a modifier until now: it may have been meant alone, and stays with the new key
        keys.retain(|k| modifier(k));
        keys.push(key.into());
    }
}

/// Whether Zohara keeps these keys together for itself, and refuses the last of them.
pub fn is_the_systems(all: &[String]) -> bool {
    let codes: Vec<u32> = all.iter().filter_map(|k| keys::code(k)).collect();
    codes.last().is_some_and(|last| keys::is_the_systems(|k| codes.contains(&k), *last))
}

/// The keys that are down, in the order they went down.
#[derive(Debug, Default)]
pub struct Held(Vec<String>);

impl Held {
    pub fn keys(&self) -> &[String] {
        &self.0
    }

    /// What has to go up (`false`) and down (`true`) for these to be the ones that are down. Letting go goes backwards: Ctrl after C.
    pub fn become_these(&mut self, wanted: &[String]) -> Vec<(String, bool)> {
        let mut what: Vec<_> =
            self.0.iter().rev().filter(|k| !wanted.contains(k)).map(|k| (k.clone(), false)).collect();
        self.0.retain(|k| wanted.contains(k));
        for key in wanted {
            if !self.0.contains(key) {
                self.0.push(key.clone());
                what.push((key.clone(), true));
            }
        }
        what
    }
}

/// Writes what a person has set. The file is never there by half.
pub fn keep(file: &Path, what: &impl Serialize) {
    let new = file.with_extension("new");
    let text = serde_json::to_string_pretty(what).expect("plain values");
    if let Err(e) = std::fs::write(&new, text).and_then(|()| std::fs::rename(&new, file)) {
        eprintln!("{}: {e}", file.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn these(keys: &[&str]) -> Vec<String> {
        keys.iter().map(|k| k.to_string()).collect()
    }

    #[test]
    fn keys_go_up_backwards_and_only_once() {
        let mut held = Held::default();
        let all = |what: Vec<(String, bool)>| {
            what.iter().map(|(k, down)| format!("{}{k}", if *down { '+' } else { '-' })).collect::<Vec<_>>().join(" ")
        };
        assert_eq!(all(held.become_these(&these(&["Ctrl", "C"]))), "+Ctrl +C");
        assert_eq!(all(held.become_these(&these(&["Ctrl", "V", "Ctrl"]))), "-C +V");
        assert_eq!(held.keys(), ["Ctrl", "V"]);
        assert_eq!(all(held.become_these(&[])), "-V -Ctrl");
    }

    #[test]
    fn a_control_never_ends_up_without_a_key() {
        let mut keys = these(&["Shift"]);
        toggle(&mut keys, "Shift");
        assert_eq!(keys, ["Shift"]);
        toggle(&mut keys, "A");
        toggle(&mut keys, "Ctrl");
        toggle(&mut keys, "B");
        assert_eq!(keys, ["Ctrl", "Shift", "B"]);
    }

    #[test]
    fn keys_that_zohara_keeps() {
        assert!(is_the_systems(&these(&["Ctrl", "Alt", "Delete"])));
        assert!(!is_the_systems(&these(&["Ctrl", "Alt", "T"])) && !is_the_systems(&[]));
    }

    #[test]
    fn every_key_offered_can_be_pressed() {
        for key in USUAL.iter().chain(&RARER).flat_map(|r| r.iter()) {
            assert!(keys::code(key).is_some(), "{key}");
            assert!(short(key).chars().count() <= 5, "{key}");
        }
    }
}
