//! `text/1`: boxes with writing on the screen. They only show: touches and clicks go through them to the program below.

use serde::{Deserialize, Serialize};

pub const MOST_BOXES: usize = 4;
pub const MOST_LINES: usize = 40;
/// The most of the screen that boxes with writing may cover together.
pub const MOST_COVERED: f64 = 0.25;
const WIDTH: std::ops::RangeInclusive<f64> = 120.0..=800.0;
const HEIGHT: std::ops::RangeInclusive<f64> = 40.0..=1000.0;
const SIZE: std::ops::RangeInclusive<f64> = 11.0..=32.0;
const LONGEST_LEAD: usize = 40;
const LONGEST_TEXT: usize = 300;

/// The colours that a `lead` can have. All of them can be read on the box, which is always dark.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Colour {
    #[default]
    Plain,
    Amber,
    Green,
    Blue,
    Coral,
    Violet,
    Teal,
}

/// Which edge of the box stays where it is while there is little in it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Hold {
    #[default]
    Top,
    Bottom,
}

/// One piece of writing. It is broken into as many rows as it needs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Line {
    /// Strong words at the start, such as who says it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub lead: String,
    #[serde(default)]
    pub colour: Colour,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
}

impl Line {
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into(), ..Self::default() }
    }
}

fn usual_size() -> f64 {
    15.0
}

fn usual_opacity() -> f64 {
    0.5
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextBox {
    /// The middle, as a part of the screen.
    pub x: f64,
    pub y: f64,
    pub w: f64,
    /// The most it may be high. It is only as high as its lines need.
    pub h: f64,
    #[serde(default)]
    pub hold: Hold,
    /// Of the letters.
    #[serde(default = "usual_size")]
    pub size: f64,
    /// Of what is behind the letters. The letters themselves are always solid.
    #[serde(default = "usual_opacity")]
    pub opacity: f64,
    /// The oldest first. When there is no room for all, the first ones are left out.
    pub lines: Vec<Line>,
}

impl TextBox {
    /// Left, top, width and height on a screen of this size, when it is full; always wholly on it.
    pub fn place(&self, screen: (f64, f64)) -> (f64, f64, f64, f64) {
        let (w, h) = (self.w.min(screen.0), self.h.min(screen.1));
        let left = (self.x * screen.0 - w / 2.0).clamp(0.0, screen.0 - w);
        let top = (self.y * screen.1 - h / 2.0).clamp(0.0, screen.1 - h);
        (left, top, w, h)
    }

    fn check(&self) -> Result<(), String> {
        // written this way round, so that a value that is no number fails
        if !(0.0..=1.0).contains(&self.x) || !(0.0..=1.0).contains(&self.y) {
            return Err("x and y are from 0 to 1".into());
        }
        if !WIDTH.contains(&self.w) || !HEIGHT.contains(&self.h) {
            let (w, h) = (WIDTH, HEIGHT);
            return Err(format!("w is from {} to {} and h from {} to {}", w.start(), w.end(), h.start(), h.end()));
        }
        if !SIZE.contains(&self.size) {
            return Err(format!("size is from {} to {}", SIZE.start(), SIZE.end()));
        }
        if !(0.2..=1.0).contains(&self.opacity) {
            return Err("opacity is from 0.2 to 1".into());
        }
        if self.lines.len() > MOST_LINES {
            return Err(format!("more than {MOST_LINES} lines"));
        }
        for line in &self.lines {
            if line.lead.chars().count() > LONGEST_LEAD || line.text.chars().count() > LONGEST_TEXT {
                return Err(format!("a lead has up to {LONGEST_LEAD} characters and a text up to {LONGEST_TEXT}"));
            }
            if line.lead.chars().chain(line.text.chars()).any(is_unfit) {
                return Err("a line has characters that cannot be shown".into());
            }
        }
        Ok(())
    }
}

/// Characters that are not for reading: line ends and other controls, and those that turn the direction of the writing around them, with which
/// one line could be made to look like another.
pub fn is_unfit(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{2028}' | '\u{2029}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
}

/// What `show` carries.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Page {
    pub boxes: Vec<TextBox>,
}

impl Page {
    pub fn check(&self, screen: Option<(f64, f64)>) -> Result<(), String> {
        if self.boxes.len() > MOST_BOXES {
            return Err(format!("more than {MOST_BOXES} boxes"));
        }
        self.boxes.iter().try_for_each(TextBox::check)?;
        if screen.is_some_and(|screen| !self.fits(screen)) {
            return Err(format!("the boxes cover more than {}% of the screen", MOST_COVERED * 100.0));
        }
        Ok(())
    }

    /// Whether it leaves enough of a screen of this size free.
    pub fn fits(&self, screen: (f64, f64)) -> bool {
        self.boxes.iter().map(|b| b.w * b.h).sum::<f64>() <= screen.0 * screen.1 * MOST_COVERED
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one() -> TextBox {
        serde_json::from_str(r#"{"x":0.9,"y":0.2,"w":300,"h":400,"lines":[{"lead":"A","text":"b"}]}"#).unwrap()
    }

    #[test]
    fn what_is_refused() {
        let full_hd = Some((1920.0, 1080.0));
        let page = |boxes: Vec<TextBox>| Page { boxes }.check(full_hd);
        assert_eq!(page(vec![one()]), Ok(()));
        let changes: [fn(&mut TextBox); 12] = [
            |b| b.x = f64::NAN,
            |b| b.y = 1.1,
            |b| b.w = 5000.0,
            |b| b.h = 10.0,
            |b| b.size = 90.0,
            |b| b.opacity = 0.0,
            |b| b.lines = vec![Line::new("a"); 41],
            |b| b.lines[0].text = "a".repeat(301),
            |b| b.lines[0].lead = "a".repeat(41),
            |b| b.lines[0].text = "two\nlines".into(),
            |b| b.lines[0].text = "turned \u{202e}round".into(),
            |b| b.lines[0].lead = "\u{2067}a".into(),
        ];
        for (i, change) in changes.iter().enumerate() {
            let mut b = one();
            change(&mut b);
            assert!(page(vec![b]).is_err(), "change {i}");
        }
        assert!(page(vec![one(); 5]).is_err(), "too many");
        assert!(page(vec![one(); 4]).is_ok());
        assert!(Page { boxes: vec![one(); 2] }.check(Some((800.0, 600.0))).is_err(), "too much of a small screen");
    }

    #[test]
    fn all_languages_and_joined_emoji_are_fine() {
        let mut b = one();
        b.lines = ["سلام، کیا حال ہے؟", "सही है भाई", "👨‍👩‍👧 ❤️", "می‌خواهم"].map(Line::new).to_vec();
        assert_eq!(Page { boxes: vec![b] }.check(None), Ok(()));
    }
}
