//! The controls a person has made, and the file they are kept in.

use std::path::Path;

use serde::{Deserialize, Serialize};

pub const SMALL: f64 = 56.0;
pub const LARGE: f64 = 150.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    /// The middle, as a part of the screen.
    pub x: f64,
    pub y: f64,
    pub size: f64,
    pub does: Does,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Does {
    /// Presses these keys together.
    Keys(Vec<String>),
    /// A stick: up, left, down and right.
    Stick([String; 4]),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    pub items: Vec<Item>,
    /// How strongly the controls cover what is behind them.
    pub opacity: f64,
}

pub fn wasd() -> [String; 4] {
    ["W", "A", "S", "D"].map(String::from)
}

pub fn arrows() -> [String; 4] {
    ["Up", "Left", "Down", "Right"].map(String::from)
}

impl Default for Layout {
    /// What most games with a keyboard need.
    fn default() -> Self {
        let key = |x, y, size, key: &str| Item { x, y, size, does: Does::Keys(vec![key.into()]) };
        let items = vec![
            Item { x: 0.13, y: 0.74, size: LARGE, does: Does::Stick(wasd()) },
            key(0.93, 0.80, 88.0, "Space"),
            key(0.85, 0.88, 68.0, "Ctrl"),
            key(0.86, 0.68, 68.0, "E"),
            key(0.94, 0.60, 68.0, "R"),
            key(0.05, 0.50, 64.0, "Shift"),
            key(0.05, 0.12, SMALL, "Escape"),
        ];
        Self { items, opacity: 0.45 }
    }
}

impl Layout {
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
        let known = |key: &String| zohara_extension::keys::code(key).is_some();
        self.items.retain(|i| match &i.does {
            Does::Keys(keys) => !keys.is_empty() && keys.iter().all(known),
            Does::Stick(keys) => keys.iter().all(known),
        });
        self.items.truncate(MOST);
        for i in &mut self.items {
            (i.x, i.y, i.size) = (i.x.clamp(0.0, 1.0), i.y.clamp(0.0, 1.0), i.size.clamp(SMALL, LARGE));
        }
        self.opacity = self.opacity.clamp(0.2, 1.0);
        self
    }
}

/// So many that a screen is full, and few enough that there is room for the rest that Zohara allows.
pub const MOST: usize = 24;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_comes_back_as_it_was_and_a_spoiled_one_does_no_harm() {
        let file = std::env::temp_dir().join(format!("zohara-layout-{}.json", std::process::id()));
        let mut layout = Layout::default();
        layout.items[1].does = Does::Keys(vec!["Ctrl".into(), "C".into()]);
        layout.write(&file);
        assert_eq!(Layout::read(&file), layout);
        std::fs::write(&file, "{\"items\":[").unwrap();
        assert_eq!(Layout::read(&file), Layout::default());
        std::fs::write(
            &file,
            r#"{"opacity":9,"items":[{"x":7,"y":0.5,"size":1,"does":{"keys":["W"]}},
            {"x":0,"y":0,"size":60,"does":{"keys":["Super"]}}]}"#,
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
