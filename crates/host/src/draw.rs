//! What controls look like.

use ab_glyph::{Font, FontVec, PxScale, ScaleFont};
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, PixmapMut, Rect, Stroke, Transform};
use zohara_extension_protocol::overlay::{Control, Icon, Look, Shape};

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

/// Fill, edge, and label with icon.
fn colours(look: Look) -> (Rgb, Rgb, Rgb) {
    const INK: Rgb = (24, 26, 30);
    const PAPER: Rgb = (240, 238, 232);
    match look {
        Look::Plain => (INK, PAPER, PAPER),
        Look::Pressed => (PAPER, INK, INK),
        Look::Marked => (INK, (242, 178, 62), (242, 178, 62)),
        Look::Warning => (INK, (230, 92, 74), (230, 92, 74)),
    }
}

/// Red and blue change places: the screen wants them the other way round than the drawing library.
fn paint((r, g, b): Rgb, alpha: f64) -> Paint<'static> {
    let mut paint = Paint { anti_alias: true, ..Paint::default() };
    paint.set_color_rgba8(b, g, r, (alpha.clamp(0.0, 1.0) * 255.0).round() as u8);
    paint
}

fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    // how far a curve's handles reach to look like a quarter of a circle
    let k = r * 0.5523;
    let mut p = PathBuilder::new();
    p.move_to(x + r, y);
    p.line_to(x + w - r, y);
    p.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    p.line_to(x + w, y + h - r);
    p.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    p.line_to(x + r, y + h);
    p.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    p.line_to(x, y + r);
    p.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    p.close();
    p.finish()
}

fn icon(which: Icon, (cx, cy): (f32, f32), size: f32) -> Option<Path> {
    let s = size;
    let mut p = PathBuilder::new();
    let mut lines = |points: &[&[(f32, f32)]]| {
        for line in points {
            for (i, (x, y)) in line.iter().enumerate() {
                let at = (cx + x * s, cy + y * s);
                if i == 0 { p.move_to(at.0, at.1) } else { p.line_to(at.0, at.1) }
            }
        }
    };
    match which {
        Icon::Up => lines(&[&[(-0.8, 0.4), (0.0, -0.4), (0.8, 0.4)]]),
        Icon::Down => lines(&[&[(-0.8, -0.4), (0.0, 0.4), (0.8, -0.4)]]),
        Icon::Left => lines(&[&[(0.4, -0.8), (-0.4, 0.0), (0.4, 0.8)]]),
        Icon::Right => lines(&[&[(-0.4, -0.8), (0.4, 0.0), (-0.4, 0.8)]]),
        Icon::Move => lines(&[
            &[(-0.3, -0.7), (0.0, -1.0), (0.3, -0.7)],
            &[(-0.3, 0.7), (0.0, 1.0), (0.3, 0.7)],
            &[(-0.7, -0.3), (-1.0, 0.0), (-0.7, 0.3)],
            &[(0.7, -0.3), (1.0, 0.0), (0.7, 0.3)],
        ]),
        Icon::Menu => {
            lines(&[&[(-0.8, -0.55), (0.8, -0.55)], &[(-0.8, 0.0), (0.8, 0.0)], &[(-0.8, 0.55), (0.8, 0.55)]])
        }
        Icon::Close => lines(&[&[(-0.6, -0.6), (0.6, 0.6)], &[(0.6, -0.6), (-0.6, 0.6)]]),
    }
    p.finish()
}

/// Draws the controls for a screen of `size` onto empty pixels, `scale` of them to a unit.
pub fn controls(
    pixels: &mut PixmapMut<'_>,
    controls: &[Control],
    size: (f64, f64),
    scale: i32,
    font: Option<&FontVec>,
) {
    let s = scale as f32;
    for c in controls {
        let (x, y, w, h) = c.place(size);
        let (x, y, w, h) = (x as f32 * s, y as f32 * s, w as f32 * s, h as f32 * s);
        let (fill, edge, ink) = colours(c.look);
        let line = 1.5 * s;
        let half = line / 2.0;
        let shape = match c.shape {
            Shape::Circle => Rect::from_xywh(x + half, y + half, w - line, h - line).and_then(PathBuilder::from_oval),
            Shape::Box => rounded(x + half, y + half, w - line, h - line, (w.min(h) * 0.22).min(14.0 * s)),
        };
        let Some(shape) = shape else { continue };
        let none = Transform::identity();
        pixels.fill_path(&shape, &paint(fill, c.opacity), FillRule::Winding, none, None);
        // the edge and the label stay readable on a control that is nearly clear
        let strong = c.opacity * 0.5 + 0.5;
        pixels.stroke_path(
            &shape,
            &paint(edge, strong * 0.7),
            &Stroke { width: line, ..Stroke::default() },
            none,
            None,
        );
        let middle = (x + w / 2.0, y + h / 2.0);
        if let Some(which) = c.icon {
            let size = w.min(h) * 0.2;
            let pen = Stroke {
                width: (size * 0.28).max(line),
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Stroke::default()
            };
            if let Some(path) = icon(which, middle, size) {
                pixels.stroke_path(&path, &paint(ink, strong), &pen, none, None);
            }
        } else if let Some(font) = font {
            label(pixels, font, &c.label, middle, (w * 0.84, h * 0.36), ink, strong);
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
