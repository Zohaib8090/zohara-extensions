//! Draws the boxes of `text/1`. Writing here comes from anybody, in any language: it needs letters that join, both directions and emoji, which
//! the short labels in `draw` do not.

use cosmic_text::fontdb::Database;
use cosmic_text::{
    Attrs, Buffer, CacheKey, Color, Fallback, Family, FontSystem, Metrics, PlatformFallback, Shaping, SwashCache,
    SwashContent, Weight,
};
use unicode_script::Script;
use zohara_extension_protocol::text::{Colour, Hold, TextBox};

type Rgb = [u8; 3];

const INK: Rgb = [24, 26, 30];
const PAPER: Rgb = [240, 238, 232];
const QUIET: Rgb = [176, 174, 168];
/// Between the edge of a box and its writing.
const SPACE: f32 = 9.0;
const ROW: f32 = 1.32;
/// Pictures of letters that are kept. Whoever writes decides which letters there are, so there has to be an end.
const MOST_KEPT: usize = 4000;

fn colour(of: Colour) -> Rgb {
    match of {
        Colour::Plain => PAPER,
        Colour::Amber => [242, 178, 62],
        Colour::Green => [152, 202, 118],
        Colour::Blue => [126, 182, 236],
        Colour::Coral => [240, 138, 116],
        Colour::Violet => [198, 168, 240],
        Colour::Teal => [104, 204, 192],
    }
}

/// Emoji in colour, before a typeface that has them in black and white.
struct EmojiFirst;

impl Fallback for EmojiFirst {
    fn common_fallback(&self) -> &[&'static str] {
        &[
            "Noto Color Emoji",
            "Noto Sans",
            "DejaVu Sans",
            "FreeSans",
            "Noto Sans Symbols",
            "Noto Sans Symbols2",
            "Noto Sans Math",
        ]
    }

    fn forbidden_fallback(&self) -> &[&'static str] {
        PlatformFallback.forbidden_fallback()
    }

    fn script_fallback(&self, script: Script, locale: &str) -> &[&'static str] {
        PlatformFallback.script_fallback(script, locale)
    }
}

/// Somewhere to draw: four bytes for each pixel, blue first, and the colours already multiplied by how solid they are.
pub struct Canvas<'a> {
    pub data: &'a mut [u8],
    pub across: usize,
    pub down: usize,
}

impl Canvas<'_> {
    /// Puts a colour over what is there. `a` is from 0 to 1.
    fn put(&mut self, x: i32, y: i32, [r, g, b]: Rgb, a: f32) {
        if x < 0 || y < 0 || x as usize >= self.across || y as usize >= self.down || a <= 0.0 {
            return;
        }
        let at = (y as usize * self.across + x as usize) * 4;
        for (byte, new) in self.data[at..at + 4].iter_mut().zip([b, g, r, 255]) {
            *byte = (f32::from(new) * a + f32::from(*byte) * (1.0 - a)).round() as u8;
        }
    }

    fn rounded(&mut self, (x, y, w, h): (f32, f32, f32, f32), r: f32, colour: Rgb, a: f32) {
        for py in y.floor() as i32..(y + h).ceil() as i32 {
            for px in x.floor() as i32..(x + w).ceil() as i32 {
                // how far the middle of the pixel is outside the shape
                let (cx, cy) = (px as f32 + 0.5, py as f32 + 0.5);
                let dx = (x + r - cx).max(cx - (x + w - r)).max(0.0);
                let dy = (y + r - cy).max(cy - (y + h - r)).max(0.0);
                let covered = (r - dx.hypot(dy) + 0.5).clamp(0.0, 1.0);
                self.put(px, py, colour, covered * a);
            }
        }
    }
}

/// Writes. It holds the system's typefaces, so there is one, made when the first box is shown.
pub struct Writer {
    fonts: FontSystem,
    letters: SwashCache,
    family: Option<&'static str>,
}

impl Default for Writer {
    fn default() -> Self {
        let mut found = Database::new();
        found.load_system_fonts();
        Self::with(found)
    }
}

impl Writer {
    fn with(found: Database) -> Self {
        let there = |name: &&str| found.faces().any(|f| f.families.iter().any(|(family, _)| family == name));
        let family = ["Noto Sans", "DejaVu Sans"].into_iter().find(there);
        let locale = std::env::var("LANG").unwrap_or_default();
        let locale = locale.split('.').next().unwrap_or_default().replace('_', "-");
        let fonts = FontSystem::new_with_locale_and_db_and_fallback(locale, found, EmojiFirst);
        Self { fonts, letters: SwashCache::new(), family }
    }

    /// Lays out one piece of writing, `width` pixels wide.
    fn lay(&mut self, parts: &[(&str, Rgb, Weight)], size: f32, width: f32) -> Buffer {
        let usual = Attrs::new().family(self.family.map_or(Family::SansSerif, Family::Name));
        let mut buffer = Buffer::new_empty(Metrics::new(size, (size * ROW).round()));
        buffer.set_size(Some(width), None);
        let spans = parts
            .iter()
            .map(|(text, [r, g, b], weight)| (*text, usual.clone().color(Color::rgb(*r, *g, *b)).weight(*weight)));
        buffer.set_rich_text(spans, &usual, Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.fonts, false);
        buffer
    }

    fn write(&mut self, canvas: &mut Canvas<'_>, buffer: &Buffer, (x, y): (f32, f32), rows: usize, s: f32) {
        for run in buffer.layout_runs().take(rows) {
            for glyph in run.glyphs {
                let at = glyph.physical((x, y + run.line_y), 1.0);
                let ink = glyph.color_opt.map_or(PAPER, |c| [c.r(), c.g(), c.b()]);
                // a dark edge, so that it can be read over a bright game too
                let edge = s.round().max(1.0) as i32;
                for (dx, dy) in [(0, edge), (edge, 0), (0, -edge), (-edge, 0)] {
                    self.letter(canvas, at.cache_key, (at.x + dx, at.y + dy), INK, 0.55, true);
                }
                self.letter(canvas, at.cache_key, (at.x, at.y), ink, 1.0, false);
            }
        }
    }

    fn letter(&mut self, canvas: &mut Canvas<'_>, key: CacheKey, (x, y): (i32, i32), ink: Rgb, a: f32, edge: bool) {
        if self.letters.image_cache.len() > MOST_KEPT {
            self.letters.image_cache.clear();
        }
        let Some(image) = self.letters.get_image(&mut self.fonts, key) else { return };
        let (left, top, width) = (x + image.placement.left, y - image.placement.top, image.placement.width.max(1));
        let place = |i: usize| (left + (i as u32 % width) as i32, top + (i as u32 / width) as i32);
        match image.content {
            SwashContent::Mask => {
                for (i, covered) in image.data.iter().enumerate() {
                    let (px, py) = place(i);
                    canvas.put(px, py, ink, f32::from(*covered) / 255.0 * a);
                }
            }
            // an emoji has its own colours and needs no edge
            SwashContent::Color if !edge => {
                for (i, p) in image.data.as_chunks::<4>().0.iter().enumerate() {
                    let (px, py) = place(i);
                    canvas.put(px, py, [p[0], p[1], p[2]], f32::from(p[3]) / 255.0);
                }
            }
            _ => {}
        }
    }

    /// Draws the boxes for a screen of `size`, `scale` pixels to a unit. `name` is written on each, so that everybody can see whose it is.
    pub fn boxes(&mut self, canvas: &mut Canvas<'_>, boxes: &[TextBox], name: &str, size: (f64, f64), scale: i32) {
        let s = scale as f32;
        for b in boxes {
            let (x, y, w, h) = b.place(size);
            let (x, y, w, h) = (x as f32 * s, y as f32 * s, w as f32 * s, h as f32 * s);
            let (space, letters) = (SPACE * s, b.size as f32 * s);
            let width = (w - 2.0 * space).max(1.0);
            let title = self.lay(&[(name, QUIET, Weight::NORMAL)], (letters * 0.8).max(11.0 * s), width);
            let head = title.metrics().line_height;
            let between = (letters * 0.25).round();

            // from the newest back, as many as there is room for
            let mut room = h - 2.0 * space - head;
            let mut shown: Vec<(Buffer, usize)> = Vec::new();
            for line in b.lines.iter().rev() {
                let gap = if line.lead.is_empty() || line.text.is_empty() { "" } else { "  " };
                let parts = [
                    (line.lead.as_str(), colour(line.colour), Weight::BOLD),
                    (gap, PAPER, Weight::NORMAL),
                    (line.text.as_str(), PAPER, Weight::NORMAL),
                ];
                let laid = self.lay(&parts, letters, width);
                let (rows, row) = (laid.layout_runs().count(), laid.metrics().line_height);
                let fit = (((room - between) / row).floor().max(0.0) as usize).min(rows);
                // half a message says little, but if the newest alone is too long, its start is better than nothing
                if fit < rows && !shown.is_empty() || fit == 0 {
                    break;
                }
                room -= between + fit as f32 * row;
                shown.push((laid, fit));
            }

            let high = h - room.max(0.0);
            let top = if b.hold == Hold::Top { y } else { y + h - high };
            canvas.rounded((x, top, w, high), 7.0 * s, INK, b.opacity as f32);
            // the name is at the edge that stays
            let name_at = if b.hold == Hold::Top { top + space } else { top + high - space - head };
            self.write(canvas, &title, (x + space, name_at), 1, s);
            let mut at = if b.hold == Hold::Top { top + space + head + between } else { top + space };
            for (laid, rows) in shown.iter().rev() {
                self.write(canvas, laid, (x + space, at), *rows, s);
                at += *rows as f32 * laid.metrics().line_height + between;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zohara_extension_protocol::text::Line;

    fn drawn(lines: &[Line], hold: Hold) -> Vec<u8> {
        let b = TextBox { x: 0.5, y: 0.5, w: 200.0, h: 160.0, hold, size: 14.0, opacity: 1.0, lines: lines.to_vec() };
        let mut data = vec![0; 300 * 200 * 4];
        Writer::default().boxes(
            &mut Canvas { data: &mut data, across: 300, down: 200 },
            &[b],
            "Test",
            (300.0, 200.0),
            1,
        );
        data
    }

    /// The first and the last row of pixels with something on them.
    fn high(data: &[u8]) -> (usize, usize) {
        let mut rows = (0..200).filter(|y| data[y * 1200..][..1200].iter().any(|b| *b > 0));
        (rows.next().unwrap(), rows.next_back().unwrap())
    }

    #[test]
    fn a_box_is_as_high_as_its_lines_and_never_higher_than_asked() {
        let few = [Line::new("one"), Line::new("two")];
        let ((top, end), (low_top, low_end)) = (high(&drawn(&few, Hold::Top)), high(&drawn(&few, Hold::Bottom)));
        assert_eq!((top, low_end), (20, 179));
        assert!(end < 120 && low_top > 80, "{end} {low_top}");
        let long = vec![Line::new("many words that go on and on ".repeat(9)); 9];
        for hold in [Hold::Top, Hold::Bottom] {
            let data = drawn(&long, hold);
            let (first, last) = high(&data);
            assert!(first >= 20 && last < 180);
            let beside = |x: usize| (0..200).any(|y| data[(y * 300 + x) * 4 + 3] > 0);
            assert!(!(0..50).any(beside) && !(250..300).any(beside));
        }
    }

    #[test]
    fn the_newest_is_shown_when_there_is_no_room_for_all() {
        let mut lines = vec![Line::new("an old one"); 30];
        let before = drawn(&lines, Hold::Top);
        lines[0] = Line::new("changed, but nobody sees it");
        assert!(before == drawn(&lines, Hold::Top));
        lines[29] = Line::new("changed");
        assert!(before != drawn(&lines, Hold::Top));
    }

    #[test]
    fn anything_can_be_written() {
        for text in ["", " ", "سلام، کیا حال ہے؟", "सही है भाई", "👨‍👩‍👧 ❤️", "\u{10ffff}", &"W".repeat(300), &"g̵̛̬".repeat(60)]
        {
            let line = Line { lead: "علی".into(), colour: Colour::Teal, text: text.into() };
            let data = drawn(&[line], Hold::Bottom);
            assert!(high(&data).1 < 180, "{text}");
        }
    }
}
