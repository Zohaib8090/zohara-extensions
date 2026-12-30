//! The controls a person has made, and the file they are kept in.

use std::path::Path;

use serde::{Deserialize, Serialize};
use zohara_extension::{Color, Icon, Style};

use crate::kinds::{Kind, Way};
use crate::mouse::{self, Pad};

pub const SMALL: f64 = 40.0;
pub const LARGE: f64 = 240.0;
/// How much a control may be pulled out of the form of its kind, each way.
pub const STRETCH: std::ops::RangeInclusive<f64> = 0.5..=2.0;
/// How much larger or smaller all of the controls together may be.
pub const ALL: std::ops::RangeInclusive<f64> = 0.5..=2.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    /// The middle, as a part of the screen.
    pub x: f64,
    pub y: f64,
    pub size: f64,
    /// Wider and taller than its kind is, as a part of that.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub wide: f64,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub tall: f64,
    #[serde(default)]
    pub kind: Kind,
    /// Those a button presses together, or one for each place of its kind.
    pub keys: Vec<String>,
    #[serde(default)]
    pub way: Way,
    /// In place of the name of the key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default)]
    pub style: Style,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
    /// For a trackpad.
    #[serde(default, skip_serializing_if = "is_usual")]
    pub pad: Pad,
}

fn is_usual(pad: &Pad) -> bool {
    *pad == Pad::default()
}

fn one() -> f64 {
    1.0
}

fn is_one(v: &f64) -> bool {
    *v == 1.0
}

impl Item {
    pub fn new(kind: Kind) -> Self {
        let (keys, size) = (kind.keys(), kind.size());
        Self {
            x: 0.5,
            y: 0.5,
            size,
            wide: 1.0,
            tall: 1.0,
            kind,
            keys,
            way: Way::Hold,
            icon: None,
            style: Style::default(),
            color: None,
            pad: Pad::default(),
        }
    }

    /// Makes it another kind. Keys that still make sense stay.
    pub fn become_a(&mut self, kind: Kind) {
        if self.kind.places().len() != kind.places().len() || (self.kind == Kind::Trackpad) != (kind == Kind::Trackpad)
        {
            self.keys = kind.keys();
            (self.size, self.wide, self.tall) = (kind.size(), 1.0, 1.0);
        }
        self.kind = kind;
    }

    /// How many controls on the screen it is.
    pub fn pieces(&self) -> usize {
        if self.kind == Kind::Trackpad { 1 + self.pad.buttons().len() } else { 1 }
    }

    pub fn way(&self) -> Way {
        match self.kind {
            Kind::Switch => Way::Stays,
            // its buttons are held as long as the finger is there
            Kind::Trackpad => Way::Hold,
            _ => self.way,
        }
    }

    /// Width and height, before what is for all controls.
    pub fn form(&self) -> (f64, f64) {
        let (w, h) = self.kind.form();
        (w * self.size * self.wide, h * self.size * self.tall)
    }

    fn makes_sense(&self) -> bool {
        let known = |key: &String| zohara_extension::keys::code(key).is_some() || mouse::act(key).is_some();
        let right = match self.kind.places().len() {
            0 if self.kind == Kind::Trackpad => self.keys.is_empty(),
            0 => (1..=4).contains(&self.keys.len()),
            n => self.keys.len() == n,
        };
        right && self.keys.iter().all(known)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    pub items: Vec<Item>,
    /// How strongly the controls cover what is behind them.
    pub opacity: f64,
    /// How large all of them are, as a part of their own size.
    #[serde(default = "one")]
    pub all: f64,
}

impl Default for Layout {
    /// What most games with a keyboard need.
    fn default() -> Self {
        let key = |x, y, size, key: &str| Item { x, y, size, keys: vec![key.into()], ..Item::new(Kind::Round) };
        let items = vec![
            Item { x: 0.13, y: 0.74, ..Item::new(Kind::Stick) },
            key(0.93, 0.80, 88.0, "Space"),
            key(0.85, 0.88, 68.0, "Ctrl"),
            key(0.86, 0.68, 68.0, "E"),
            key(0.94, 0.60, 68.0, "R"),
            key(0.05, 0.50, 64.0, "Shift"),
            key(0.05, 0.12, 56.0, "Escape"),
        ];
        Self { items, opacity: 0.45, all: 1.0 }
    }
}

impl Layout {
    /// Whether there is room for this many more pieces, of a new control or of one that is there.
    pub fn has_room(&self, more: usize) -> bool {
        self.items.iter().map(Item::pieces).sum::<usize>() + more <= MOST_PIECES
    }

    /// The one kept in `file`, or the usual one. A file that somebody spoiled is not a reason to have no controls.
    pub fn read(file: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(file) else { return Self::default() };
        match serde_json::from_str::<Self>(&text) {
            Ok(layout) => layout.repaired(),
            Err(e) => {
                eprintln!("{}: {e}. Using the usual controls", file.display());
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

    /// Values out of bounds would make Zohara refuse all of the controls.
    fn repaired(mut self) -> Self {
        self.items.retain(Item::makes_sense);
        self.items.truncate(MOST);
        let mut pieces = 0;
        self.items.retain(|i| {
            pieces += i.pieces();
            pieces <= MOST_PIECES
        });
        for i in &mut self.items {
            (i.x, i.y, i.size) = (i.x.clamp(0.0, 1.0), i.y.clamp(0.0, 1.0), i.size.clamp(SMALL, LARGE));
            (i.wide, i.tall) =
                (i.wide.clamp(*STRETCH.start(), *STRETCH.end()), i.tall.clamp(*STRETCH.start(), *STRETCH.end()));
            i.pad.speed = i.pad.speed.clamp(*mouse::SPEED.start(), *mouse::SPEED.end());
            i.icon = i.icon.take().filter(|name| Icon::named(name).is_some());
        }
        self.opacity = self.opacity.clamp(0.2, 1.0);
        self.all = self.all.clamp(*ALL.start(), *ALL.end());
        self
    }
}

/// So many that a screen is full, and few enough that there is room for the rest that Zohara allows.
pub const MOST: usize = 24;
/// The same for the pieces of them.
pub const MOST_PIECES: usize = 44;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_comes_back_as_it_was_and_a_spoiled_one_does_no_harm() {
        let file = std::env::temp_dir().join(format!("zohara-layout-{}.json", std::process::id()));
        let mut layout = Layout::default();
        layout.items[1].keys = vec!["Ctrl".into(), "C".into()];
        layout.items[2].become_a(Kind::Wheel);
        (layout.items[3].icon, layout.items[3].color) = (Some("sword".into()), Some(Color::Red));
        (layout.items[3].wide, layout.all) = (1.5, 0.75);
        layout.items[4].become_a(Kind::Trackpad);
        (layout.items[4].pad.left, layout.items[4].pad.speed) = (false, 2.5);
        layout.items[5].keys = vec!["Right click".into()];
        layout.write(&file);
        assert_eq!(Layout::read(&file), layout);
        std::fs::write(&file, "{\"items\":[").unwrap();
        assert_eq!(Layout::read(&file), Layout::default());
        std::fs::write(
            &file,
            r#"{"opacity":9,"items":[{"x":7,"y":0.5,"size":1,"keys":["W"],"icon":"password"},
            {"x":0,"y":0,"size":60,"keys":["Super"]},
            {"x":0,"y":0,"size":60,"kind":"cross","keys":["W"]}]}"#,
        )
        .unwrap();
        let repaired = Layout::read(&file);
        assert_eq!(
            (repaired.items.len(), repaired.items[0].x, repaired.items[0].size, repaired.opacity),
            (1, 1.0, SMALL, 1.0)
        );
        std::fs::remove_file(&file).unwrap();
    }
}
