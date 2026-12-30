//! The pads a person has made, where their buttons are, and the file they are kept in.

use std::path::Path;

use serde::{Deserialize, Serialize};
use zohara_extension::{Color, Icon, Shape, Style};
use zohara_extension_pages::{Way, short};

use crate::ready::{PADS, Ready};

pub const SIZE: std::ops::RangeInclusive<f64> = 32.0..=110.0;
pub const OPACITY: std::ops::RangeInclusive<f64> = 0.2..=1.0;
pub const MOST_ACROSS: usize = 10;
pub const MOST_PADS: usize = 4;
/// Of all pads together. There has to be room for what is on the screen while they are changed.
pub const MOST_BUTTONS: usize = 40;
/// Between the buttons.
const GAP: f64 = 6.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Button {
    /// Up to 12 characters. Empty: the names of its keys.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// Pressed together, in this order.
    pub keys: Vec<String>,
    /// In place of the name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
    #[serde(default = "once")]
    pub way: Way,
}

fn once() -> Way {
    Way::Once
}

impl Button {
    pub fn ready((name, keys, icon, way): &Ready) -> Self {
        Self {
            name: (*name).into(),
            keys: keys.iter().map(|k| k.to_string()).collect(),
            icon: (!icon.is_empty()).then(|| (*icon).into()),
            color: None,
            way: *way,
        }
    }

    /// What stands on it if there is no picture.
    pub fn label(&self) -> String {
        if !self.name.is_empty() {
            return self.name.clone();
        }
        self.keys.iter().map(|k| short(k)).collect::<Vec<_>>().join("+").chars().take(12).collect()
    }

    fn makes_sense(&self) -> bool {
        (1..=4).contains(&self.keys.len()) && self.keys.iter().all(|k| zohara_extension::keys::code(k).is_some())
    }
}

/// The form of the buttons.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Form {
    #[default]
    Square,
    Round,
    Hexagon,
    Octagon,
}

impl Form {
    pub const ALL: [(Self, &str); 4] =
        [(Self::Square, "Square"), (Self::Round, "Round"), (Self::Hexagon, "Hexagon"), (Self::Octagon, "Octagon")];
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pad {
    /// The middle of its handle, as a part of the screen. The buttons go from there to where there is more room.
    pub x: f64,
    pub y: f64,
    pub buttons: Vec<Button>,
    /// How many buttons are next to each other. With one they are below each other, and the handle is above them.
    pub across: usize,
    pub size: f64,
    pub form: Form,
    /// Names on the buttons in place of pictures.
    pub names: bool,
    pub style: Style,
    pub opacity: f64,
    /// Only the handle is there.
    pub folded: bool,
    /// It folds up by itself after a button was used.
    pub folds: bool,
    /// The small button for changing things. Holding the handle does the same.
    pub changes: bool,
}

impl Default for Pad {
    fn default() -> Self {
        Self {
            // beside the scroll bars, where a thumb is
            x: 0.955,
            y: 0.2,
            buttons: Vec::new(),
            across: 1,
            size: 54.0,
            form: Form::Square,
            names: false,
            style: Style::Dark,
            opacity: 0.7,
            folded: false,
            folds: false,
            changes: true,
        }
    }
}

/// The middle of something and its size, on the screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Place {
    fn is_on(&self, screen: (f64, f64)) -> bool {
        let inside = |at: f64, long: f64, all: f64| at - long / 2.0 >= -0.01 && at + long / 2.0 <= all + 0.01;
        inside(self.x, self.w, screen.0) && inside(self.y, self.h, screen.1)
    }
}

/// Where everything of a pad is.
#[derive(Debug, Clone, PartialEq)]
pub struct Places {
    pub handle: Place,
    pub buttons: Vec<Place>,
    /// The small button at the other end.
    pub end: Place,
    /// The handle is beside the buttons, not above or below them.
    pub lies: bool,
}

impl Pad {
    pub fn ready(buttons: &[Ready]) -> Self {
        Self { buttons: buttons.iter().map(Button::ready).collect(), ..Self::default() }
    }

    pub fn shape(&self) -> Shape {
        match self.form {
            Form::Square => Shape::Box,
            Form::Round if self.names => Shape::Pill,
            Form::Round => Shape::Circle,
            Form::Hexagon => Shape::Hexagon,
            Form::Octagon => Shape::Octagon,
        }
    }

    /// A button of this pad, as a part of its size.
    fn cell(&self) -> (f64, f64) {
        if self.names { (1.8, 0.8) } else { (1.0, 1.0) }
    }

    /// How much of the screen its buttons cover.
    pub fn covers(&self) -> f64 {
        let (w, h) = self.cell();
        self.size * self.size * w * h * (self.buttons.len() + 1) as f64
    }

    /// Where the handle is, with all of it on the screen, when it is this large.
    fn handle(&self, screen: (f64, f64), (w, h): (f64, f64)) -> Place {
        let on = |at: f64, long: f64, all: f64| (at * all).clamp(long / 2.0, (all - long / 2.0).max(long / 2.0));
        Place { x: on(self.x, w, screen.0), y: on(self.y, h, screen.1), w, h }
    }

    pub fn folded(&self, screen: (f64, f64), scale: f64) -> Place {
        let size = (self.size * scale * 0.85).max(36.0);
        self.handle(screen, (size, size))
    }

    /// Everything on the screen: in the form the person wants if there is room, with other rows if not, and smaller if that does not help.
    pub fn places(&self, screen: (f64, f64), scale: f64) -> Places {
        let many = self.buttons.len().max(1);
        let mut smallest = None;
        for step in 0..8 {
            let size = self.size * scale * (1.0 - f64::from(step) * 0.1);
            let lying = (2..=self.across.min(many)).rev().map(|c| (true, c));
            // one below the other as wanted, and more next to each other only where the screen is too low
            let standing = (1..=if self.across == 1 { 4 } else { 1 }).map(|c| (false, c));
            // a wide pad with one button still lies
            let single = (self.across > 1 && many == 1).then_some((true, 1));
            for (lies, across) in single.into_iter().chain(lying).chain(standing) {
                let places = self.laid(screen, size, lies, across);
                if places.buttons.iter().chain([&places.handle, &places.end]).all(|p| p.is_on(screen)) {
                    return places;
                }
                smallest = Some(places);
            }
        }
        smallest.expect("there was at least one")
    }

    fn laid(&self, screen: (f64, f64), size: f64, lies: bool, across: usize) -> Places {
        let (w, h) = ((self.cell().0 * size).max(24.0), (self.cell().1 * size).max(24.0));
        let thin = (size * 0.5).max(24.0);
        let handle = self.handle(screen, if lies { (thin, h) } else { (w, thin) });
        // to where there is more room
        let toward = |at: f64, all: f64| if at <= all / 2.0 { 1.0 } else { -1.0 };
        let (dx, dy) = (toward(handle.x, screen.0), toward(handle.y, screen.1));
        let rows = self.buttons.len().div_ceil(across);
        let (columns, step) = (if rows == 0 { 0 } else { across }, (w + GAP, h + GAP));
        // from the handle to the middle of the first button
        let first = if lies { (thin + w, h) } else { (w, thin + h) };
        let begin = if lies { (first.0 / 2.0 + GAP, 0.0) } else { (0.0, first.1 / 2.0 + GAP) };
        let one = |n: usize| {
            // the first one is always at the left and above, on whichever side of the handle that is
            let (column, row) = (n % across, n / across);
            let column = if dx > 0.0 { column } else { columns - 1 - column } as f64;
            let row = if dy > 0.0 { row } else { rows - 1 - row } as f64;
            let (x, y) = (begin.0 + column * step.0, begin.1 + row * step.1);
            Place { x: handle.x + dx * x, y: handle.y + dy * y, w, h }
        };
        let far = |many: usize, step: f64| thin + GAP + many as f64 * step;
        let end = if lies {
            Place { x: handle.x + dx * far(columns, step.0), ..handle }
        } else {
            Place { y: handle.y + dy * far(rows, step.1), ..handle }
        };
        Places { handle, buttons: (0..self.buttons.len()).map(one).collect(), end, lies }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    pub pads: Vec<Pad>,
}

impl Default for Layout {
    fn default() -> Self {
        Self { pads: vec![Pad::ready(PADS[0].1)] }
    }
}

impl Layout {
    pub fn has_room(&self) -> bool {
        self.pads.iter().map(|p| p.buttons.len()).sum::<usize>() < MOST_BUTTONS
    }

    /// The one kept in `file`, or the usual one. A file that somebody spoiled is not a reason to have no pad.
    pub fn read(file: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(file) else { return Self::default() };
        match serde_json::from_str::<Self>(&text) {
            Ok(layout) => layout.repaired(),
            Err(e) => {
                eprintln!("{}: {e}. Using the usual pad", file.display());
                Self::default()
            }
        }
    }

    /// Values out of bounds would make Zohara refuse all of the controls.
    fn repaired(mut self) -> Self {
        self.pads.truncate(MOST_PADS);
        let mut left = MOST_BUTTONS;
        for p in &mut self.pads {
            p.buttons.retain(Button::makes_sense);
            p.buttons.truncate(left);
            left -= p.buttons.len();
            for b in &mut p.buttons {
                b.name = b.name.chars().filter(|c| !c.is_control()).take(12).collect();
                b.icon = b.icon.take().filter(|name| Icon::named(name).is_some());
            }
            (p.x, p.y) = (p.x.clamp(0.0, 1.0), p.y.clamp(0.0, 1.0));
            p.size = p.size.clamp(*SIZE.start(), *SIZE.end());
            p.opacity = p.opacity.clamp(*OPACITY.start(), *OPACITY.end());
            p.across = p.across.clamp(1, MOST_ACROSS);
        }
        // without any there would be no way to make one
        if self.pads.is_empty() { Self::default() } else { self }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ready::GROUPS;

    #[track_caller]
    fn check(pad: &Pad, screen: (f64, f64)) -> Places {
        let places = pad.places(screen, 1.0);
        let all: Vec<Place> = places.buttons.iter().chain([&places.handle, &places.end]).copied().collect();
        for (n, a) in all.iter().enumerate() {
            assert!(a.is_on(screen), "{screen:?} {n} of {pad:?}: {a:?}");
            for b in &all[..n] {
                let apart = (a.x - b.x).abs() >= (a.w + b.w) / 2.0 || (a.y - b.y).abs() >= (a.h + b.h) / 2.0;
                assert!(apart, "{screen:?} {n} of {pad:?}: {a:?} and {b:?}");
            }
        }
        places
    }

    #[test]
    fn a_pad_is_wholly_on_the_screen_wherever_its_handle_is() {
        for screen in [(800.0, 480.0), (1280.0, 720.0), (800.0, 1280.0), (3840.0, 2160.0)] {
            for (x, y) in [(0.0, 0.0), (0.5, 0.5), (1.0, 0.3), (0.5, 1.0), (1.0, 1.0), (0.2, 0.6)] {
                for across in 1..=MOST_ACROSS {
                    for (many, names) in [(0, false), (1, true), (6, false), (6, true), (16, false)] {
                        let buttons = GROUPS[0].1[..many].iter().map(Button::ready).collect();
                        check(&Pad { x, y, across, names, buttons, ..Pad::default() }, screen);
                    }
                }
            }
        }
    }

    #[test]
    fn the_first_button_is_the_first_to_read() {
        let mut pad = Pad::ready(PADS[0].1);
        for (x, y) in [(0.1, 0.1), (0.9, 0.9), (0.1, 0.9)] {
            (pad.x, pad.y, pad.across) = (x, y, 1);
            let p = check(&pad, (1280.0, 720.0));
            assert!(!p.lies && p.buttons[0].y < p.buttons[5].y && p.buttons[0].x == p.buttons[5].x);
            pad.across = 3;
            let p = check(&pad, (1280.0, 720.0));
            assert!(p.lies && p.buttons[0].x < p.buttons[2].x && p.buttons[0].y == p.buttons[2].y);
            assert!(p.buttons[3].y > p.buttons[0].y);
        }
    }

    #[test]
    fn a_file_comes_back_as_it_was_and_a_spoiled_one_does_no_harm() {
        let file = std::env::temp_dir().join(format!("zohara-pads-{}.json", std::process::id()));
        let mut layout = Layout::default();
        layout.pads.push(Pad { across: 3, names: true, folded: true, ..Pad::ready(PADS[2].1) });
        layout.pads[0].buttons[1].color = Some(Color::Teal);
        zohara_extension_pages::keep(&file, &layout);
        assert_eq!(Layout::read(&file), layout);
        std::fs::write(&file, "{\"pads\":[").unwrap();
        assert_eq!(Layout::read(&file), Layout::default());
        std::fs::write(&file, "{\"pads\":[]}").unwrap();
        assert_eq!(Layout::read(&file), Layout::default());
        std::fs::write(
            &file,
            r#"{"pads":[{"x":7,"size":1,"across":0,"opacity":0,"buttons":[{"keys":["Super"]},{"keys":[]},
            {"keys":["Ctrl","C"],"icon":"password","name":"Much too long for it"}]}]}"#,
        )
        .unwrap();
        let pad = &Layout::read(&file).pads[0];
        assert_eq!((pad.x, pad.size, pad.across, pad.opacity, pad.buttons.len()), (1.0, 32.0, 1, 0.2, 1));
        assert_eq!((pad.buttons[0].icon.as_deref(), pad.buttons[0].name.as_str()), (None, "Much too lon"));
        assert_eq!(pad.buttons[0].way, Way::Once);
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn a_button_without_a_name_says_its_keys() {
        let keys = |keys: &[&str]| Button {
            name: String::new(),
            keys: keys.iter().map(|k| k.to_string()).collect(),
            ..Button::ready(&PADS[0].1[0])
        };
        assert_eq!(keys(&["Ctrl", "K"]).label(), "Ctrl+K");
        assert_eq!(keys(&["Ctrl", "Shift", "Backspace"]).label(), "Ctrl+Shift+B");
    }
}
