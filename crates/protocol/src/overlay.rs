//! `overlay/1`: controls on the screen.

use serde::{Deserialize, Serialize};

pub use crate::icons::Icon;

pub const MOST_CONTROLS: usize = 64;
/// The most of the screen that controls may cover together.
pub const MOST_COVERED: f64 = 0.4;
const SIZE: std::ops::RangeInclusive<f64> = 24.0..=400.0;

/// What a control is drawn as. All but the first two came with version 0.2 of Zohara Extensions.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Shape {
    Circle,
    #[default]
    Box,
    /// Round at both ends.
    Pill,
    Diamond,
    Hexagon,
    Octagon,
    Shield,
    /// The shoulder buttons of a gamepad.
    TriggerLeft,
    TriggerRight,
    /// Of a car.
    Pedal,
    /// A plate with a knob on it, which is where `at` says.
    Stick,
    /// The same, on a plate that shows four ways.
    Gate,
    /// The cross of a gamepad. `at` says which arm is down.
    Cross,
    /// Four round buttons: up, left, down and right.
    Four,
    /// Up to four places next to each other.
    Row,
    /// Two halves, one above the other.
    Rocker,
    /// A steering wheel, turned by the first number of `at`.
    Wheel,
    /// A knob on a rail along the longer side.
    Slider,
    /// A switch: over to the right when the first number of `at` is above 0.
    Switch,
}

impl Shape {
    /// How far one of this size reaches to each side at a height from -1 (top) to 1, as a part of half its width. This is where it takes touches.
    pub fn reach(self, v: f64, (w, h): (f64, f64)) -> f64 {
        let v = v.clamp(-1.0, 1.0);
        let round = (1.0 - v * v).sqrt();
        match self {
            Self::Circle | Self::Stick | Self::Wheel | Self::Four => round,
            Self::Pill | Self::Slider | Self::Switch => {
                let end = w.min(h) / 2.0;
                let into = (v.abs() * h / 2.0 - (h / 2.0 - end)).max(0.0);
                1.0 - (end - (end * end - into * into).max(0.0).sqrt()) / (w / 2.0)
            }
            Self::Diamond => 1.0 - v.abs(),
            Self::Hexagon => 1.0 - v.abs() * 0.5,
            Self::Octagon | Self::Gate => (1.0 + CUT - v.abs()).min(1.0),
            Self::Shield => {
                if v > 0.1 {
                    1.0 - ((v - 0.1) / 0.9).powi(2)
                } else {
                    1.0
                }
            }
            Self::Cross => {
                if v.abs() <= ARM {
                    1.0
                } else {
                    ARM
                }
            }
            _ => 1.0,
        }
    }

    /// How many places for `parts` it has.
    pub fn places(self) -> usize {
        match self {
            Self::Cross | Self::Four | Self::Row | Self::Gate | Self::Stick => 4,
            Self::Rocker | Self::Wheel | Self::Slider => 2,
            _ => 0,
        }
    }
}

/// Half the thickness of a cross, as a part of half its width.
pub const ARM: f64 = 0.36;
/// How much of an edge of an octagon is left, as a part of half its width.
pub const CUT: f64 = 0.4142;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Look {
    #[default]
    Plain,
    Pressed,
    Marked,
    Warning,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Style {
    /// Dark, with a thin edge.
    #[default]
    Dark,
    /// All of it in its colour.
    Solid,
    /// Nearly clear, with a strong edge.
    Outline,
    /// Stands out, and goes down when it is pressed.
    Raised,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Color {
    White,
    Red,
    Orange,
    Yellow,
    Green,
    Teal,
    Blue,
    Purple,
    Pink,
    Brown,
}

/// What stands on one place of a control that has several.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Part {
    /// Up to 5 characters.
    Label(String),
    Icon(Icon),
}

fn usual_opacity() -> f64 {
    0.6
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Control {
    pub id: String,
    /// The middle, as a part of the screen.
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    #[serde(default)]
    pub shape: Shape,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<Icon>,
    #[serde(default)]
    pub look: Look,
    #[serde(default = "usual_opacity")]
    pub opacity: f64,
    #[serde(default, skip_serializing_if = "is_usual")]
    pub style: Style,
    /// Left out: the colours of the desktop's own bar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
    /// What stands on the places of a shape that has several, in the order up, left, down, right.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<Part>,
    /// Where the part that moves is, to the right and down, each from -1 to 1.
    #[serde(default, skip_serializing_if = "is_usual")]
    pub at: (f64, f64),
}

fn is_usual<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

impl Control {
    pub fn circle(id: &str, x: f64, y: f64, size: f64) -> Self {
        Self { shape: Shape::Circle, ..Self::square(id, x, y, size, size) }
    }

    /// A box with round corners.
    pub fn square(id: &str, x: f64, y: f64, w: f64, h: f64) -> Self {
        Self {
            id: id.into(),
            x,
            y,
            w,
            h,
            shape: Shape::Box,
            label: String::new(),
            icon: None,
            look: Look::Plain,
            opacity: usual_opacity(),
            style: Style::default(),
            color: None,
            parts: Vec::new(),
            at: (0.0, 0.0),
        }
    }

    pub fn label(mut self, label: &str) -> Self {
        self.label = label.into();
        self
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn look(mut self, look: Look) -> Self {
        self.look = look;
        self
    }

    pub fn opacity(mut self, opacity: f64) -> Self {
        self.opacity = opacity;
        self
    }

    pub fn shape(mut self, shape: Shape) -> Self {
        self.shape = shape;
        self
    }

    pub fn style(mut self, style: Style, color: Option<Color>) -> Self {
        (self.style, self.color) = (style, color);
        self
    }

    pub fn parts(mut self, parts: Vec<Part>) -> Self {
        self.parts = parts;
        self
    }

    pub fn at(mut self, x: f64, y: f64) -> Self {
        self.at = (x, y);
        self
    }

    /// Left, top, width and height on a screen of this size; always wholly on it.
    pub fn place(&self, screen: (f64, f64)) -> (f64, f64, f64, f64) {
        let (w, h) = (self.w.min(screen.0), self.h.min(screen.1));
        let left = (self.x * screen.0 - w / 2.0).clamp(0.0, screen.0 - w);
        let top = (self.y * screen.1 - h / 2.0).clamp(0.0, screen.1 - h);
        (left, top, w, h)
    }

    fn check(&self) -> Result<(), String> {
        let id = &self.id;
        if id.is_empty() || id.chars().count() > 32 || id.chars().any(char::is_control) {
            return Err("an id has 1 to 32 characters".into());
        }
        // written this way round, so that a value that is no number fails
        if !(0.0..=1.0).contains(&self.x) || !(0.0..=1.0).contains(&self.y) {
            return Err(format!("{id}: x and y are from 0 to 1"));
        }
        if !SIZE.contains(&self.w) || !SIZE.contains(&self.h) {
            return Err(format!("{id}: w and h are from {} to {}", SIZE.start(), SIZE.end()));
        }
        if !(0.2..=1.0).contains(&self.opacity) {
            return Err(format!("{id}: opacity is from 0.2 to 1"));
        }
        if self.label.chars().count() > 12 || self.label.chars().any(char::is_control) {
            return Err(format!("{id}: a label has up to 12 characters"));
        }
        if !(-1.0..=1.0).contains(&self.at.0) || !(-1.0..=1.0).contains(&self.at.1) {
            return Err(format!("{id}: the numbers of at are from -1 to 1"));
        }
        if self.parts.len() > self.shape.places() {
            return Err(format!("{id}: this shape has places for {} parts", self.shape.places()));
        }
        let wrong = |p: &Part| matches!(p, Part::Label(l) if l.chars().count() > 5 || l.chars().any(char::is_control));
        if self.parts.iter().any(wrong) {
            return Err(format!("{id}: the label of a part has up to 5 characters"));
        }
        Ok(())
    }
}

/// What `show` carries.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    pub controls: Vec<Control>,
}

impl Scene {
    pub fn check(&self, screen: Option<(f64, f64)>) -> Result<(), String> {
        if self.controls.len() > MOST_CONTROLS {
            return Err(format!("more than {MOST_CONTROLS} controls"));
        }
        let mut ids = std::collections::HashSet::new();
        for c in &self.controls {
            c.check()?;
            if !ids.insert(&c.id) {
                return Err(format!("two controls are called {}", c.id));
            }
        }
        if screen.is_some_and(|screen| !self.fits(screen)) {
            return Err(format!("the controls cover more than {}% of the screen", MOST_COVERED * 100.0));
        }
        Ok(())
    }

    /// Whether it leaves enough of a screen of this size free. Controls that overlap count twice.
    pub fn fits(&self, screen: (f64, f64)) -> bool {
        let covered: f64 = self.controls.iter().map(|c| c.w * c.h).sum();
        covered <= screen.0 * screen.1 * MOST_COVERED
    }
}

/// What `down`, `move` and `up` carry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Touch {
    pub control: String,
    pub touch: u32,
    /// From where the middle of the control was when the finger went down.
    pub x: f64,
    pub y: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(controls: Vec<Control>) -> Scene {
        Scene { controls }
    }

    #[test]
    fn what_is_refused() {
        let ok = Control::circle("a", 0.5, 0.5, 80.0);
        let full_hd = Some((1920.0, 1080.0));
        assert_eq!(scene(vec![ok.clone()]).check(full_hd), Ok(()));
        let change = |f: fn(&mut Control)| {
            let mut c = ok.clone();
            f(&mut c);
            scene(vec![c]).check(full_hd)
        };
        assert!(change(|c| c.opacity = 0.1).is_err(), "invisible");
        assert!(change(|c| c.x = f64::NAN).is_err());
        assert!(change(|c| c.w = f64::INFINITY).is_err());
        assert!(change(|c| c.w = 4000.0).is_err());
        assert!(change(|c| c.label = "Type your password".into()).is_err());
        assert!(change(|c| c.id.clear()).is_err());
        assert!(change(|c| c.at.1 = f64::NAN).is_err());
        assert!(change(|c| c.parts = vec![Part::Icon(Icon::UP)]).is_err(), "a circle has no places");
        let cross = |part: &str| {
            Control::square("a", 0.5, 0.5, 90.0, 90.0).shape(Shape::Cross).parts(vec![Part::Label(part.into())])
        };
        assert!(scene(vec![cross("Shift")]).check(full_hd).is_ok());
        assert!(scene(vec![cross("a whole line")]).check(full_hd).is_err());
        assert!(scene(vec![ok.clone(), ok.clone()]).check(full_hd).is_err(), "the same id twice");
        let many =
            |n: usize, size: f64| scene((0..n).map(|i| Control::circle(&i.to_string(), 0.5, 0.5, size)).collect());
        assert!(many(65, 24.0).check(full_hd).is_err());
        assert!(many(5, 400.0).check(full_hd).is_ok());
        assert!(many(6, 400.0).check(full_hd).is_err(), "more than 40% of the screen");
        assert!(many(5, 400.0).check(Some((1280.0, 720.0))).is_err());
    }

    #[test]
    fn what_an_extension_from_before_sends_means_the_same() {
        let old = r#"{"controls":[{"id":"a","x":0.5,"y":0.5,"w":80,"h":80,"shape":"circle","icon":"up","look":"marked","opacity":0.5}]}"#;
        let new: Scene = serde_json::from_str(old).unwrap();
        let same = Control::circle("a", 0.5, 0.5, 80.0).icon(Icon::UP).look(Look::Marked).opacity(0.5);
        assert_eq!(new.controls, std::slice::from_ref(&same));
        assert!(!serde_json::to_string(&same).unwrap().contains("style"), "and nothing new is said without need");
        assert!(serde_json::from_str::<Scene>(&old.replace("up", "password")).is_err());
    }

    #[test]
    fn controls_stay_on_the_screen() {
        let at = |x, y| Control::circle("a", x, y, 100.0).place((1000.0, 500.0));
        assert_eq!(at(0.5, 0.5), (450.0, 200.0, 100.0, 100.0));
        assert_eq!(at(0.0, 1.0), (0.0, 400.0, 100.0, 100.0));
        assert_eq!(Control::circle("a", 1.0, 1.0, 400.0).place((300.0, 200.0)), (0.0, 0.0, 300.0, 200.0));
    }
}
