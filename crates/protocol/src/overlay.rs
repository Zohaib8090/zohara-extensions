//! `overlay/1`: controls on the screen.

use serde::{Deserialize, Serialize};

pub const MOST_CONTROLS: usize = 64;
/// The most of the screen that controls may cover together.
pub const MOST_COVERED: f64 = 0.4;
const SIZE: std::ops::RangeInclusive<f64> = 24.0..=400.0;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Shape {
    Circle,
    #[default]
    Box,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Icon {
    Up,
    Down,
    Left,
    Right,
    Move,
    Menu,
    Close,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Look {
    #[default]
    Plain,
    Pressed,
    Marked,
    Warning,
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
}

impl Control {
    pub fn circle(id: &str, x: f64, y: f64, size: f64) -> Self {
        Self { shape: Shape::Circle, ..Self::square(id, x, y, size, size) }
    }

    /// A box with round corners.
    pub fn square(id: &str, x: f64, y: f64, w: f64, h: f64) -> Self {
        let (shape, look) = (Shape::Box, Look::Plain);
        Self { id: id.into(), x, y, w, h, shape, label: String::new(), icon: None, look, opacity: usual_opacity() }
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
        assert!(scene(vec![ok.clone(), ok.clone()]).check(full_hd).is_err(), "the same id twice");
        let many =
            |n: usize, size: f64| scene((0..n).map(|i| Control::circle(&i.to_string(), 0.5, 0.5, size)).collect());
        assert!(many(65, 24.0).check(full_hd).is_err());
        assert!(many(5, 400.0).check(full_hd).is_ok());
        assert!(many(6, 400.0).check(full_hd).is_err(), "more than 40% of the screen");
        assert!(many(5, 400.0).check(Some((1280.0, 720.0))).is_err());
    }

    #[test]
    fn controls_stay_on_the_screen() {
        let at = |x, y| Control::circle("a", x, y, 100.0).place((1000.0, 500.0));
        assert_eq!(at(0.5, 0.5), (450.0, 200.0, 100.0, 100.0));
        assert_eq!(at(0.0, 1.0), (0.0, 400.0, 100.0, 100.0));
        assert_eq!(Control::circle("a", 1.0, 1.0, 400.0).place((300.0, 200.0)), (0.0, 0.0, 300.0, 200.0));
    }
}
