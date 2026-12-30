//! What controls look like.

use std::collections::BTreeMap;
use std::sync::Mutex;

use ab_glyph::{Font, FontVec, PxScale, ScaleFont};
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, PixmapMut, Rect, Stroke, Transform};
use zohara_extension_protocol::overlay::{ARM, CUT, Color, Control, Icon, Look, Part, Shape, Style};

/// The system's usual typeface. None when there is none: controls then have no labels.
pub fn typeface() -> Option<FontVec> {
    let mut fonts = fontdb::Database::new();
    fonts.load_system_fonts();
    let families = [fontdb::Family::Name("Noto Sans"), fontdb::Family::SansSerif, fontdb::Family::Name("DejaVu Sans")];
    let query = fontdb::Query { families: &families, weight: fontdb::Weight::SEMIBOLD, ..Default::default() };
    // any at all is better than none
    let id = fonts.query(&query).or_else(|| fonts.faces().next().map(|f| f.id))?;
    fonts.with_face_data(id, |data, index| FontVec::try_from_vec_and_index(data.to_vec(), index).ok())?
}

type Rgb = (u8, u8, u8);

const INK: Rgb = (24, 26, 30);
const PAPER: Rgb = (240, 238, 232);

fn rgb(color: Color) -> Rgb {
    match color {
        Color::White => (250, 249, 246),
        Color::Red => (226, 74, 64),
        Color::Orange => (238, 134, 44),
        Color::Yellow => (240, 196, 60),
        Color::Green => (92, 176, 92),
        Color::Teal => (60, 170, 164),
        Color::Blue => (74, 140, 222),
        Color::Purple => (152, 108, 212),
        Color::Pink => (230, 118, 166),
        Color::Brown => (166, 120, 82),
    }
}

fn mix(a: Rgb, b: Rgb, part: f32) -> Rgb {
    let one = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * part).round() as u8;
    (one(a.0, b.0), one(a.1, b.1), one(a.2, b.2))
}

/// Whichever can be read on it.
fn on(face: Rgb) -> Rgb {
    let light = 0.3 * f32::from(face.0) + 0.59 * f32::from(face.1) + 0.11 * f32::from(face.2);
    if light > 128.0 { INK } else { PAPER }
}

/// What a control is painted with.
struct Paints {
    fill: Rgb,
    /// How much of it covers what is behind.
    cover: f64,
    edge: Rgb,
    /// Of the edge, in units.
    line: f32,
    ink: Rgb,
    /// How far the face stands out, in units, and the side of it.
    rise: f32,
    side: Rgb,
}

fn paints(c: &Control) -> Paints {
    let own = c.color.map(rgb);
    let pressed = c.look == Look::Pressed;
    let mut p = Paints { fill: INK, cover: c.opacity, edge: PAPER, line: 1.5, ink: PAPER, rise: 0.0, side: INK };
    match c.style {
        Style::Dark | Style::Outline => {
            let color = own.unwrap_or(PAPER);
            (p.edge, p.ink) = (color, color);
            if c.style == Style::Outline {
                (p.cover, p.line) = ((c.opacity * 0.35).max(0.12), 2.5);
            }
            if pressed {
                (p.fill, p.edge, p.ink, p.cover) = (color, INK, on(color), c.opacity);
            }
        }
        Style::Solid | Style::Raised => {
            p.fill = own.unwrap_or(if c.style == Style::Solid { PAPER } else { (84, 88, 98) });
            (p.edge, p.side) = (mix(p.fill, INK, 0.55), mix(p.fill, INK, 0.5));
            p.ink = on(p.fill);
            p.rise = if c.style == Style::Raised { 5.0 } else { 0.0 };
            // these are what they are by their colour, so there is more of it
            p.cover = c.opacity * 0.6 + 0.4;
            if pressed {
                p.fill = mix(p.fill, if p.ink == INK { INK } else { PAPER }, 0.25);
            }
        }
    }
    let sign = match c.look {
        Look::Marked => (242, 178, 62),
        Look::Warning => (230, 92, 74),
        Look::Plain | Look::Pressed => return p,
    };
    p.edge = sign;
    if c.style == Style::Dark && own.is_none() {
        p.ink = sign;
    } else {
        p.line = 3.0;
    }
    p
}

/// Red and blue change places: the screen wants them the other way round than the drawing library.
fn paint((r, g, b): Rgb, alpha: f64) -> Paint<'static> {
    let mut paint = Paint { anti_alias: true, ..Paint::default() };
    paint.set_color_rgba8(b, g, r, (alpha.clamp(0.0, 1.0) * 255.0).round() as u8);
    paint
}

/// A box with its own radius at each corner, from the upper left one clockwise.
fn corners(x: f32, y: f32, w: f32, h: f32, r: [f32; 4]) -> Option<Path> {
    // how far a curve's handles reach to look like a quarter of a circle
    const K: f32 = 1.0 - 0.5523;
    let [a, b, c, d] = r.map(|r| r.min(w / 2.0).min(h / 2.0).max(0.0));
    let (right, bottom) = (x + w, y + h);
    let mut p = PathBuilder::new();
    p.move_to(x + a, y);
    p.line_to(right - b, y);
    p.cubic_to(right - b * K, y, right, y + b * K, right, y + b);
    p.line_to(right, bottom - c);
    p.cubic_to(right, bottom - c * K, right - c * K, bottom, right - c, bottom);
    p.line_to(x + d, bottom);
    p.cubic_to(x + d * K, bottom, x, bottom - d * K, x, bottom - d);
    p.line_to(x, y + a);
    p.cubic_to(x, y + a * K, x + a * K, y, x + a, y);
    p.close();
    p.finish()
}

fn round((x, y): (f32, f32), r: f32) -> Option<Path> {
    PathBuilder::from_circle(x, y, r)
}

fn lines(points: &[&[(f32, f32)]], close: bool) -> Option<Path> {
    let mut p = PathBuilder::new();
    for line in points {
        for (i, (x, y)) in line.iter().enumerate() {
            if i == 0 { p.move_to(*x, *y) } else { p.line_to(*x, *y) }
        }
        if close {
            p.close();
        }
    }
    p.finish()
}

/// The path of an icon, made once.
fn icon(which: Icon) -> Option<Path> {
    static MADE: Mutex<BTreeMap<&str, Option<Path>>> = Mutex::new(BTreeMap::new());
    let mut made = MADE.lock().ok()?;
    made.entry(which.name()).or_insert_with(|| svg(which.path())).clone()
}

/// Reads `M`, `L`, `C` and `Z`, which is all that `scripts/icons.py` writes.
fn svg(path: &str) -> Option<Path> {
    let mut p = PathBuilder::new();
    let ends = path.char_indices().skip(1).filter(|(_, c)| c.is_ascii_uppercase()).map(|(i, _)| i).chain([path.len()]);
    let mut from = 0;
    for end in ends {
        let (letter, rest) = path[from..end].split_at_checked(1)?;
        from = end;
        let n: Vec<f32> = rest.split_whitespace().map(str::parse).collect::<Result<_, _>>().ok()?;
        match (letter, &n[..]) {
            ("M", [x, y]) => p.move_to(*x, *y),
            ("L", [x, y]) => p.line_to(*x, *y),
            ("C", [a, b, c, d, x, y]) => p.cubic_to(*a, *b, *c, *d, *x, *y),
            ("Z", []) => p.close(),
            _ => return None,
        }
    }
    p.finish()
}

/// The outside of a control in a box.
fn outside(shape: Shape, (x, y, w, h): (f32, f32, f32, f32), s: f32) -> Option<Path> {
    let (cx, cy, rx, ry) = (x + w / 2.0, y + h / 2.0, w / 2.0, h / 2.0);
    let least = w.min(h);
    let many = |points: &[(f64, f64)]| {
        let points: Vec<_> = points.iter().map(|(u, v)| (cx + *u as f32 * rx, cy + *v as f32 * ry)).collect();
        lines(&[&points], true)
    };
    match shape {
        Shape::Circle | Shape::Stick | Shape::Wheel | Shape::Four => {
            Rect::from_xywh(x, y, w, h).and_then(PathBuilder::from_oval)
        }
        Shape::Box | Shape::Rocker | Shape::Row => corners(x, y, w, h, [(least * 0.22).min(14.0 * s); 4]),
        Shape::Pill | Shape::Slider | Shape::Switch => corners(x, y, w, h, [least / 2.0; 4]),
        Shape::TriggerLeft => corners(x, y, w, h, [least * 0.42, least * 0.18, least * 0.12, least * 0.12]),
        Shape::TriggerRight => corners(x, y, w, h, [least * 0.18, least * 0.42, least * 0.12, least * 0.12]),
        Shape::Pedal => corners(x, y, w, h, [least * 0.14, least * 0.14, least * 0.3, least * 0.3]),
        Shape::Diamond => many(&[(0.0, -1.0), (1.0, 0.0), (0.0, 1.0), (-1.0, 0.0)]),
        Shape::Hexagon => many(&[(-0.5, -1.0), (0.5, -1.0), (1.0, 0.0), (0.5, 1.0), (-0.5, 1.0), (-1.0, 0.0)]),
        Shape::Octagon | Shape::Gate => {
            let c = CUT;
            many(&[(-c, -1.0), (c, -1.0), (1.0, -c), (1.0, c), (c, 1.0), (-c, 1.0), (-1.0, c), (-1.0, -c)])
        }
        Shape::Cross => {
            let a = ARM;
            let half = [(-a, -1.0), (a, -1.0), (a, -a), (1.0, -a), (1.0, a), (a, a)];
            many(&half.into_iter().chain(half.map(|(u, v)| (-u, -v))).collect::<Vec<_>>())
        }
        Shape::Shield => {
            let steps = (0..=24).map(|n| -1.0 + f64::from(n) / 12.0);
            let right: Vec<_> = steps.map(|v| (shape.reach(v, (1.0, 1.0)), v)).collect();
            many(&right.iter().copied().chain(right.iter().rev().map(|(u, v)| (-u, *v))).collect::<Vec<_>>())
        }
    }
}

/// Everything that is needed to draw one control.
struct Brush<'a, 'b> {
    pixels: &'a mut PixmapMut<'b>,
    font: Option<&'a FontVec>,
    s: f32,
}

impl Brush<'_, '_> {
    fn fill(&mut self, path: Option<Path>, color: Rgb, alpha: f64) {
        if let Some(path) = path {
            self.pixels.fill_path(&path, &paint(color, alpha), FillRule::Winding, Transform::identity(), None);
        }
    }

    fn line(&mut self, path: Option<Path>, color: Rgb, alpha: f64, width: f32) {
        let pen = Stroke { width, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() };
        if let Some(path) = path {
            self.pixels.stroke_path(&path, &paint(color, alpha), &pen, Transform::identity(), None);
        }
    }

    /// An icon with its middle here, `size` pixels wide.
    fn icon(&mut self, which: Icon, (x, y): (f32, f32), size: f32, color: Rgb, alpha: f64) {
        let k = size / 24.0;
        let pen = Stroke {
            width: 2.0_f32.max(1.5 * self.s / k),
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        if let Some(path) = icon(which) {
            let there = Transform::from_row(k, 0.0, 0.0, k, x - size / 2.0, y - size / 2.0);
            self.pixels.stroke_path(&path, &paint(color, alpha), &pen, there, None);
        }
    }

    fn part(&mut self, part: &Part, at: (f32, f32), size: f32, color: Rgb, alpha: f64) {
        match part {
            Part::Icon(which) => self.icon(*which, at, size, color, alpha),
            Part::Label(text) => {
                if let Some(font) = self.font {
                    label(self.pixels, font, text, at, (size * 1.3, size * 0.8), color, alpha);
                }
            }
        }
    }
}

/// Draws the controls for a screen of `size` onto empty pixels, `scale` of them to a unit.
pub fn controls(
    pixels: &mut PixmapMut<'_>,
    controls: &[Control],
    size: (f64, f64),
    scale: i32,
    font: Option<&FontVec>,
) {
    let mut brush = Brush { pixels, font, s: scale as f32 };
    for c in controls {
        one(&mut brush, c, size);
    }
}

fn one(b: &mut Brush<'_, '_>, c: &Control, size: (f64, f64)) {
    let s = b.s;
    let (x, y, w, h) = c.place(size);
    let (x, mut y, w, mut h) = (x as f32 * s, y as f32 * s, w as f32 * s, h as f32 * s);
    let p = paints(c);
    let line = p.line * s;
    let inner = |y: f32, h: f32| (x + line / 2.0, y + line / 2.0, w - line, h - line);
    // the edge and the label stay readable on a control that is nearly clear
    let strong = c.opacity * 0.5 + 0.5;
    if p.rise > 0.0 {
        let rise = (p.rise * s).min(h * 0.12);
        h -= rise;
        b.fill(outside(c.shape, inner(y + rise, h), s), p.side, p.cover);
        if c.look == Look::Pressed {
            y += rise * 0.8;
        }
    }
    let shape = outside(c.shape, inner(y, h), s);
    b.fill(shape.clone(), p.fill, p.cover);
    b.line(shape, p.edge, strong * if p.line > 2.0 { 0.95 } else { 0.7 }, line);

    let (cx, cy, least) = (x + w / 2.0, y + h / 2.0, w.min(h));
    let at = (c.at.0 as f32, c.at.1 as f32);
    // up, left, down and right, this far from the middle
    let round_about = |far: f32| [(cx, cy - far), (cx - far, cy), (cx, cy + far), (cx + far, cy)];
    let arrows = [Icon::UP, Icon::LEFT, Icon::DOWN, Icon::RIGHT];
    let part = |n: usize, usual: Icon| c.parts.get(n).cloned().unwrap_or(Part::Icon(usual));
    // which of the four `at` points to
    let toward = |n: usize| [at.1 < -0.3, at.0 < -0.3, at.1 > 0.3, at.0 > 0.3][n];
    match c.shape {
        Shape::Stick | Shape::Gate => {
            for (n, to) in round_about(least * 0.41).into_iter().enumerate() {
                if c.shape == Shape::Gate || !c.parts.is_empty() {
                    b.part(&part(n, arrows[n]), to, least * 0.13, p.ink, strong * if toward(n) { 1.0 } else { 0.6 });
                }
            }
            let long = at.0.hypot(at.1).max(1.0);
            let knob = (cx + at.0 / long * least * 0.24, cy + at.1 / long * least * 0.24);
            b.fill(round(knob, least * 0.23), mix(p.fill, p.ink, 0.3), strong);
            b.line(round(knob, least * 0.23), p.ink, strong * 0.8, line);
            b.line(round(knob, least * 0.14), p.ink, strong * 0.35, line);
        }
        Shape::Cross => {
            for (n, to) in round_about(least * 0.35).into_iter().enumerate() {
                if toward(n) {
                    b.fill(round(to, least * 0.14), p.ink, strong);
                }
                b.part(&part(n, arrows[n]), to, least * 0.19, if toward(n) { on(p.ink) } else { p.ink }, strong);
            }
        }
        Shape::Four => {
            for (n, to) in round_about(least * 0.3).into_iter().enumerate() {
                let button = round(to, least * 0.17);
                b.fill(button.clone(), if toward(n) { p.ink } else { mix(p.fill, p.ink, 0.2) }, strong);
                b.line(button, p.ink, strong * 0.7, line);
                b.part(&part(n, arrows[n]), to, least * 0.18, if toward(n) { on(p.ink) } else { p.ink }, strong);
            }
        }
        Shape::Row => {
            let many = c.parts.len().max(1);
            let wide = w / many as f32;
            for (n, part) in c.parts.iter().enumerate() {
                let to = (x + wide * (n as f32 + 0.5), cy);
                // the first number of `at` goes over the whole of it
                let down = c.look == Look::Pressed && ((at.0 + 1.0) / 2.0 * many as f32) as usize == n;
                if down {
                    let r = [least * 0.16; 4];
                    b.fill(corners(to.0 - wide * 0.42, y + h * 0.1, wide * 0.84, h * 0.8, r), p.ink, strong);
                }
                b.part(part, to, wide.min(h) * 0.42, if down { on(p.ink) } else { p.ink }, strong);
                if n > 0 {
                    let edge = to.0 - wide / 2.0;
                    b.line(lines(&[&[(edge, y + h * 0.2), (edge, y + h * 0.8)]], false), p.ink, strong * 0.4, line);
                }
            }
        }
        Shape::Rocker => {
            for (n, to) in [(cx, y + h * 0.25), (cx, y + h * 0.75)].into_iter().enumerate() {
                let down = if n == 0 { at.1 < -0.3 } else { at.1 > 0.3 };
                if down {
                    b.fill(round(to, least * 0.34), p.ink, strong);
                }
                let usual = [Icon::UP, Icon::DOWN][n];
                b.part(&part(n, usual), to, least * 0.4, if down { on(p.ink) } else { p.ink }, strong);
            }
            b.line(lines(&[&[(x + w * 0.2, cy), (x + w * 0.8, cy)]], false), p.ink, strong * 0.4, line);
        }
        Shape::Wheel => {
            let turn = at.0 * std::f32::consts::FRAC_PI_2;
            let to = |angle: f32, far: f32| {
                (cx + (angle + turn).sin() * far * least, cy - (angle + turn).cos() * far * least)
            };
            b.line(round((cx, cy), least * 0.4), p.ink, strong, least * 0.075);
            for angle in [-1.75_f32, 1.75, std::f32::consts::PI] {
                b.line(lines(&[&[to(angle, 0.17), to(angle, 0.327)]], false), p.ink, strong, least * 0.07);
            }
            b.fill(round((cx, cy), least * 0.13), p.ink, strong);
            // what is up when it is straight
            b.line(lines(&[&[to(-0.1, 0.4), to(0.1, 0.4)]], false), p.fill, strong, least * 0.05);
        }
        Shape::Slider => {
            let lying = w >= h;
            let far = (w.max(h) - least) / 2.0;
            let ends = if lying { [(cx - far, cy), (cx + far, cy)] } else { [(cx, cy - far), (cx, cy + far)] };
            // the rail stops before what stands at its ends
            let near = |(ex, ey): (f32, f32)| (cx + (ex - cx) * 0.55, cy + (ey - cy) * 0.55);
            b.line(lines(&[&ends.map(near)], false), p.ink, strong * 0.3, least * 0.1);
            let usual = if lying { [Icon::LEFT, Icon::RIGHT] } else { [Icon::UP, Icon::DOWN] };
            for (n, to) in ends.into_iter().enumerate() {
                b.part(&part(n, usual[n]), to, least * 0.36, p.ink, strong * 0.8);
            }
            let knob = if lying { (cx + at.0 * far, cy) } else { (cx, cy + at.1 * far) };
            b.fill(round(knob, least * 0.36), p.ink, strong);
            b.line(round(knob, least * 0.36), p.fill, strong, line);
        }
        Shape::Switch => {
            let side = if at.0 > 0.0 { 1.0 } else { -1.0 };
            let knob = (cx + side * (w - h) / 2.0, cy);
            b.fill(round(knob, h * 0.36), p.ink, strong);
            // what it is for stands on the free side
            let free = (cx - side * h * 0.36, cy);
            match c.icon {
                Some(which) => b.icon(which, free, h * 0.5, p.ink, strong),
                None => b.part(&Part::Label(c.label.clone()), free, h * 0.45, p.ink, strong),
            }
        }
        _ => {
            if c.shape == Shape::Pedal {
                for n in [0.22, 0.78] {
                    let up = y + h * n;
                    b.line(
                        lines(&[&[(x + w * 0.24, up), (x + w * 0.76, up)]], false),
                        p.ink,
                        strong * 0.45,
                        line * 1.6,
                    );
                }
            }
            if let Some(which) = c.icon {
                b.icon(which, (cx, cy), least * 0.56, p.ink, strong);
            } else if let Some(font) = b.font {
                // less room where the sides come together
                let room = if matches!(c.shape, Shape::Diamond | Shape::Hexagon) { 0.62 } else { 0.84 };
                label(b.pixels, font, &c.label, (cx, cy), (w * room, h * 0.36), p.ink, strong);
            }
        }
    }
}

/// Text around a middle, as large as fits in `room`.
fn label(
    pixels: &mut PixmapMut<'_>,
    font: &FontVec,
    text: &str,
    middle: (f32, f32),
    room: (f32, f32),
    ink: Rgb,
    alpha: f64,
) {
    let width = |size: f32| {
        let f = font.as_scaled(PxScale::from(size));
        text.chars().map(|c| f.h_advance(f.glyph_id(c))).sum::<f32>()
    };
    let wide = width(room.1);
    if wide <= 0.0 {
        return;
    }
    let size = if wide > room.0 { room.1 * room.0 / wide } else { room.1 };
    let f = font.as_scaled(PxScale::from(size));
    // capitals are what labels mostly are: they stand in the middle, not the whole line with its tails
    let capital = f.outline_glyph(f.scaled_glyph('H')).map_or(size * 0.7, |g| g.px_bounds().height());
    let mut x = middle.0 - width(size) / 2.0;
    let base = middle.1 + capital / 2.0;
    let (across, down) = (pixels.width() as i32, pixels.height() as i32);
    let data = pixels.data_mut();
    for c in text.chars() {
        let mut glyph = f.scaled_glyph(c);
        glyph.position = ab_glyph::point(x, base);
        x += f.h_advance(glyph.id);
        let Some(outline) = f.outline_glyph(glyph) else { continue };
        let corner = outline.px_bounds().min;
        outline.draw(|gx, gy, covered| {
            let (px, py) = (corner.x as i32 + gx as i32, corner.y as i32 + gy as i32);
            if px < 0 || py < 0 || px >= across || py >= down {
                return;
            }
            let a = covered.clamp(0.0, 1.0) * alpha as f32;
            let at = ((py * across + px) * 4) as usize;
            for (byte, new) in data[at..at + 4].iter_mut().zip([ink.2, ink.1, ink.0, 255]) {
                *byte = (f32::from(new) * a + f32::from(*byte) * (1.0 - a)).round() as u8;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_controls_are_drawn() {
        let mut data = vec![0u8; 400 * 200 * 4];
        let mut pixels = PixmapMut::from_bytes(&mut data, 400, 200).unwrap();
        let one = [Control::circle("a", 0.5, 0.5, 100.0).label("W").opacity(1.0)];
        controls(&mut pixels, &one, (400.0, 200.0), 1, typeface().as_ref());
        let at = |x: usize, y: usize| -> [u8; 4] { data[(y * 400 + x) * 4..][..4].try_into().unwrap() };
        assert_eq!(at(10, 10), [0; 4]);
        assert_eq!(at(152, 52), [0; 4], "the corner of a circle is empty");
        assert_eq!(at(200, 60), [30, 26, 24, 255], "blue first");
        // with double the pixels the middle is elsewhere
        let mut data = vec![0u8; 800 * 400 * 4];
        let mut pixels = PixmapMut::from_bytes(&mut data, 800, 400).unwrap();
        controls(&mut pixels, &one, (400.0, 200.0), 2, None);
        assert_eq!(data[(200 * 800 + 400) * 4 + 3], 255);
    }

    const SHAPES: [Shape; 19] = [
        Shape::Circle,
        Shape::Box,
        Shape::Pill,
        Shape::Diamond,
        Shape::Hexagon,
        Shape::Octagon,
        Shape::Shield,
        Shape::TriggerLeft,
        Shape::TriggerRight,
        Shape::Pedal,
        Shape::Stick,
        Shape::Gate,
        Shape::Cross,
        Shape::Four,
        Shape::Row,
        Shape::Rocker,
        Shape::Wheel,
        Shape::Slider,
        Shape::Switch,
    ];

    /// What can be seen can be touched, and what can be touched can be seen.
    #[test]
    fn a_shape_is_drawn_where_it_takes_touches() {
        for shape in SHAPES {
            for (w, h) in [(120.0, 120.0), (180.0, 90.0)] {
                let mut data = vec![0u8; 200 * 200 * 4];
                let mut pixels = PixmapMut::from_bytes(&mut data, 200, 200).unwrap();
                let c = Control::square("a", 0.5, 0.5, w, h).shape(shape).at(1.0, -1.0);
                controls(&mut pixels, &[c], (200.0, 200.0), 1, None);
                let mut wrong = 0;
                for y in 0..200 {
                    for x in 0..200 {
                        let (u, v) = ((x as f64 + 0.5 - 100.0) / w * 2.0, (y as f64 + 0.5 - 100.0) / h * 2.0);
                        let touch = v.abs() <= 1.0 && u.abs() <= shape.reach(v, (w, h));
                        wrong += usize::from(touch != (data[(y * 200 + x) * 4 + 3] > 40));
                    }
                }
                // round corners take touches a little beyond their edge
                assert!((wrong as f64) < w * h * 0.06, "{shape:?} {w}x{h}: {wrong}");
            }
        }
    }

    #[test]
    fn every_icon_can_be_drawn_in_its_square() {
        for i in zohara_extension_protocol::icons::groups().iter().flat_map(|g| &g.icons) {
            let bounds = svg(i.path()).unwrap_or_else(|| panic!("{i:?}")).bounds();
            assert!(bounds.left() >= 0.9 && bounds.top() >= 0.9, "{i:?} {bounds:?}");
            assert!(bounds.right() <= 23.1 && bounds.bottom() <= 23.1, "{i:?} {bounds:?}");
        }
    }

    #[test]
    fn labels_stay_inside() {
        let Some(font) = typeface() else { return };
        let mut data = vec![0u8; 300 * 100 * 4];
        let mut pixels = PixmapMut::from_bytes(&mut data, 300, 100).unwrap();
        label(&mut pixels, &font, "WWWWWWWWWWWW", (150.0, 50.0), (80.0, 30.0), (255, 255, 255), 1.0);
        let inked = |x: usize| (0..100).any(|y| data[(y * 300 + x) * 4 + 3] > 0);
        assert!(inked(150) && !(0..105).any(inked) && !(195..300).any(inked));
    }
}
