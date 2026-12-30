//! What is on the screen, and what a finger or the mouse does with it. The chat itself only shows: clicks on it reach the game. The one thing
//! that takes them is the small handle at its corner: drag it to move the chat, press it for the menu.

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use zohara_extension::{Control, Hold, Icon, Line, Look, TextBox, Touch};

use crate::chat::Chat;
use crate::twitch::Twitch;
use crate::web::{On, Out};
use crate::youtube::{self, YouTube};

pub const FILE: &str = "look.json";
/// Width, height and letters for each step of the size.
const SIZES: [(f64, f64, f64); 4] =
    [(270.0, 300.0, 13.0), (320.0, 360.0, 15.0), (380.0, 430.0, 18.0), (450.0, 520.0, 22.0)];
const FADES: [f64; 4] = [0.2, 0.4, 0.6, 0.85];
/// Between the chat and the edge of the screen.
const EDGE: f64 = 12.0;
/// How near an edge the chat goes to it by itself.
const NEAR: f64 = 70.0;
const HANDLE: f64 = 26.0;
const BUTTON: (f64, f64) = (88.0, 34.0);
const GAP: f64 = 6.0;
/// A finger that moves less than this is pressing, not dragging.
const STILL: f64 = 6.0;
/// Between two pictures: thirty in a second.
const FRAME: Duration = Duration::from_millis(33);

/// What is kept for the next time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    /// Where the chat is, from the left and from the top: 0 is one edge, 1 the other.
    x: f64,
    y: f64,
    size: usize,
    fade: usize,
    hidden: bool,
}

impl Default for Kept {
    fn default() -> Self {
        Self { x: 1.0, y: 0.0, size: 1, fade: 1, hidden: false }
    }
}

struct Drag {
    touch: u32,
    /// Where the chat was, in units.
    from: (f64, f64),
    moved: bool,
}

pub struct App {
    look: Kept,
    pub chat: Chat,
    pub twitch: Twitch,
    pub youtube: YouTube,
    screen: Option<(f64, f64)>,
    menu: bool,
    drag: Option<Drag>,
    pressed: Option<(u32, String)>,
    online: bool,
    changed: bool,
    drawn: Option<Instant>,
}

impl App {
    pub fn new(look: &str, twitch: Twitch) -> Self {
        let mut look: Kept = serde_json::from_str(look).unwrap_or_default();
        let part = |v: f64| if (0.0..=1.0).contains(&v) { v } else { 0.0 };
        (look.x, look.y) = (part(look.x), part(look.y));
        (look.size, look.fade) = (look.size.min(SIZES.len() - 1), look.fade.min(FADES.len() - 1));
        Self {
            look,
            chat: Chat::default(),
            twitch,
            youtube: YouTube::default(),
            screen: None,
            menu: false,
            drag: None,
            pressed: None,
            // Zohara says what is allowed before anything else
            online: false,
            changed: true,
            drawn: None,
        }
    }

    /// What Settings allows changed. What was on the screen may be gone, so it is drawn again.
    pub fn may(&mut self, online: bool, now: Instant, out: &mut Vec<Out>) {
        if self.online != online {
            self.online = online;
            if online {
                self.twitch.start(now);
                self.youtube.start(now);
            } else {
                self.twitch.stop(out);
                self.youtube.stop(out);
            }
        }
        self.changed = true;
    }

    pub fn screen(&mut self, w: f64, h: f64) {
        (self.screen, self.changed) = (Some((w, h)), true);
    }

    pub fn youtube_file(&mut self, text: &str, now: Instant, out: &mut Vec<Out>) {
        self.youtube.set(text, now, out);
        if !self.online {
            self.youtube.stop(out);
        }
        self.changed = true;
    }

    pub fn hear(&mut self, link: &str, on: &On, now: Instant, out: &mut Vec<Out>) {
        let changed = match self.twitch.hear(link, on, &mut self.chat, now, out) {
            None => self.youtube.hear(link, on, &mut self.chat, now, out),
            some => some,
        };
        self.changed |= changed.unwrap_or(false);
    }

    pub fn tick(&mut self, now: Instant, out: &mut Vec<Out>) {
        if self.online {
            self.changed |= self.twitch.tick(now, out);
            self.changed |= self.youtube.tick(now, out);
        }
        self.changed |= self.chat.tick(now);
        if self.changed && !self.drawn.is_some_and(|last| now.duration_since(last) < FRAME) {
            (self.changed, self.drawn) = (false, Some(now));
            out.push(Out::Write(self.boxes()));
            out.push(Out::Show(self.controls()));
        }
    }

    /// How long nothing has to be done, if nothing happens.
    pub fn rest(&self) -> Duration {
        if self.changed {
            FRAME
        } else if self.chat.is_waiting() {
            FRAME * 2
        } else {
            FRAME * 10
        }
    }

    /// Left, top, width and height of the chat when it is full.
    fn place(&self) -> Option<(f64, f64, f64, f64)> {
        let (across, down) = self.screen?;
        let (w, h, _) = SIZES[self.look.size];
        // a box may cover a quarter of the screen
        let w = w.min(across - 2.0 * EDGE).max(120.0);
        let h = h.min(across * down * 0.24 / w).min(down - 2.0 * EDGE).max(40.0);
        let at = |part: f64, all: f64, size: f64| EDGE + part * (all - size - 2.0 * EDGE).max(0.0);
        Some((at(self.look.x, across, w), at(self.look.y, down, h), w, h))
    }

    /// In the lower half of the screen the chat grows upwards.
    fn hold(&self) -> Hold {
        if self.look.y > 0.5 { Hold::Bottom } else { Hold::Top }
    }

    fn boxes(&self) -> Vec<TextBox> {
        let (Some((left, top, w, h)), Some((across, down))) = (self.place(), self.screen) else { return Vec::new() };
        let code = self.twitch.code();
        if self.look.hidden && code.is_none() {
            return Vec::new();
        }
        let lines = match code {
            Some(lines) => lines,
            None if self.menu || self.chat.is_empty() => self.how_things_stand(),
            None => self.chat.lines(),
        };
        vec![TextBox {
            x: ((left + w / 2.0) / across).clamp(0.0, 1.0),
            y: ((top + h / 2.0) / down).clamp(0.0, 1.0),
            w,
            h,
            hold: self.hold(),
            size: SIZES[self.look.size].2,
            // what has to be read once is easier to read on a darker box
            opacity: if self.menu { FADES[self.look.fade].max(0.6) } else { FADES[self.look.fade] },
            lines,
        }]
    }

    fn how_things_stand(&self) -> Vec<Line> {
        if !self.online {
            return vec![Line::new("Settings does not allow the internet for this extension")];
        }
        let line = |lead: &str, text: &str| Line { lead: lead.into(), text: text.into(), ..Line::default() };
        let (twitch, youtube) = (self.twitch.is_signed_in(), self.youtube.is_set());
        let mut lines = Vec::new();
        // one that is not used says nothing, unless none is
        if twitch || !youtube || self.menu {
            lines.push(line("Twitch", &self.twitch.say()));
        }
        if youtube {
            lines.push(line("YouTube", self.youtube.say()));
        } else if !twitch || self.menu {
            let file = format!(
                "write your key and channel into ~/.local/share/zohara/extensions/os.zohara.stream-chat/{}",
                youtube::FILE
            );
            lines.push(line("YouTube", &file));
        }
        if !self.menu && self.chat.is_empty() && (self.twitch.is_reading() || self.youtube.is_reading()) {
            lines.push(Line::new("Nobody has written anything yet"));
        }
        lines
    }

    fn controls(&self) -> Vec<Control> {
        let (Some((left, top, w, h)), Some((across, down))) = (self.place(), self.screen) else { return Vec::new() };
        let square = |id: &str, x: f64, y: f64, w: f64, h: f64| {
            Control::square(id, (x / across).clamp(0.0, 1.0), (y / down).clamp(0.0, 1.0), w, h)
        };
        let from_edge = HANDLE / 2.0 + 3.0;
        let (x, y) =
            (left + w - from_edge, if self.hold() == Hold::Top { top + from_edge } else { top + h - from_edge });
        let held = self.drag.is_some();
        let look = if held { Look::Pressed } else { Look::Plain };
        let opacity = if held || self.menu { 0.8 } else { 0.25 };
        let mut all = vec![square("handle", x, y, HANDLE, HANDLE).icon(Icon::Menu).look(look).opacity(opacity)];
        if !self.menu {
            return all;
        }
        let mut buttons =
            vec![("smaller", "Smaller"), ("bigger", "Bigger"), ("lighter", "Lighter"), ("darker", "Darker")];
        buttons.push(("hide", "Hide"));
        if self.twitch.is_there() {
            buttons.push(if self.twitch.is_signed_in() { ("sign-out", "Sign out") } else { ("sign-in", "Sign in") });
        }
        // beside the chat, on the side where there is more room, in line with the handle
        let (bw, bh) = BUTTON;
        let first = if left + w / 2.0 > across / 2.0 { left - GAP - 2.0 * bw - GAP } else { left + w + GAP };
        let rows = buttons.len().div_ceil(2) as f64;
        let above = if self.hold() == Hold::Top { top } else { top + h - rows * (bh + GAP) + GAP };
        for (i, (id, label)) in buttons.into_iter().enumerate() {
            let (column, row) = ((i % 2) as f64, (i / 2) as f64);
            let is_pressed = self.pressed.as_ref().is_some_and(|(_, which)| which == id);
            let (x, y) = (first + column * (bw + GAP) + bw / 2.0, above + row * (bh + GAP) + bh / 2.0);
            let look = if is_pressed { Look::Pressed } else { Look::Plain };
            all.push(square(id, x, y, bw, bh).label(label).look(look).opacity(0.8));
        }
        all
    }

    pub fn down(&mut self, t: &Touch) {
        self.changed = true;
        if t.control != "handle" {
            self.pressed = Some((t.touch, t.control.clone()));
        } else if let (None, Some((left, top, ..))) = (&self.drag, self.place()) {
            self.drag = Some(Drag { touch: t.touch, from: (left, top), moved: false });
        }
    }

    pub fn moved(&mut self, t: &Touch) {
        let (Some((_, _, w, h)), Some((across, down))) = (self.place(), self.screen) else { return };
        let Some(drag) = self.drag.as_mut().filter(|d| d.touch == t.touch) else { return };
        // where on the handle the finger is does not matter: what counts is how far it went
        drag.moved |= t.x.hypot(t.y) > HANDLE / 2.0 + STILL;
        if drag.moved {
            let part = |from: f64, by: f64, all: f64, size: f64| {
                let room = all - size - 2.0 * EDGE;
                if room > 0.0 { ((from + by - EDGE) / room).clamp(0.0, 1.0) } else { 0.0 }
            };
            (self.look.x, self.look.y) = (part(drag.from.0, t.x, across, w), part(drag.from.1, t.y, down, h));
            self.changed = true;
        }
    }

    pub fn up(&mut self, touch: u32, now: Instant, out: &mut Vec<Out>) {
        self.changed = true;
        if let Some(drag) = self.drag.take_if(|d| d.touch == touch) {
            if drag.moved {
                self.settle();
            } else if self.look.hidden {
                self.look.hidden = false;
            } else {
                self.menu = !self.menu;
            }
            self.keep(out);
        }
        if let Some((_, which)) = self.pressed.take_if(|(t, _)| *t == touch) {
            self.press(&which, now, out);
            self.keep(out);
        }
    }

    pub fn cancel(&mut self, touch: u32) {
        self.changed = true;
        self.drag.take_if(|d| d.touch == touch);
        self.pressed.take_if(|(t, _)| *t == touch);
    }

    /// Near an edge the chat goes all the way to it, so that a corner is easy to hit.
    fn settle(&mut self) {
        let (Some((_, _, w, h)), Some((across, down))) = (self.place(), self.screen) else { return };
        let to = |part: f64, room: f64| match part * room {
            _ if room <= 0.0 => 0.0,
            near if near < NEAR => 0.0,
            far if far > room - NEAR => 1.0,
            _ => part,
        };
        self.look.x = to(self.look.x, across - w - 2.0 * EDGE);
        self.look.y = to(self.look.y, down - h - 2.0 * EDGE);
    }

    fn press(&mut self, which: &str, now: Instant, out: &mut Vec<Out>) {
        let look = &mut self.look;
        match which {
            "smaller" => look.size = look.size.saturating_sub(1),
            "bigger" => look.size = (look.size + 1).min(SIZES.len() - 1),
            "lighter" => look.fade = look.fade.saturating_sub(1),
            "darker" => look.fade = (look.fade + 1).min(FADES.len() - 1),
            "hide" => (look.hidden, self.menu) = (true, false),
            "sign-in" if self.online => {
                self.twitch.sign_in(now, out);
                self.menu = false;
            }
            "sign-out" => self.twitch.sign_out(now, out),
            _ => {}
        }
    }

    fn keep(&self, out: &mut Vec<Out>) {
        out.push(Out::Keep(FILE, serde_json::to_string(&self.look).unwrap_or_default()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::message;

    const FULL_HD: (f64, f64) = (1920.0, 1080.0);

    fn app(look: &str) -> App {
        let mut a = App::new(look, Twitch::new("client1", "", Instant::now()));
        a.screen(FULL_HD.0, FULL_HD.1);
        a.may(true, Instant::now(), &mut Vec::new());
        a
    }

    fn touch(control: &str, x: f64, y: f64) -> Touch {
        Touch { control: control.into(), touch: 0, x, y }
    }

    fn tap(a: &mut App, control: &str) -> Vec<Out> {
        let mut out = Vec::new();
        assert!(a.controls().iter().any(|c| c.id == control), "there is no {control}");
        a.down(&touch(control, 0.0, 0.0));
        a.up(0, Instant::now(), &mut out);
        out
    }

    fn drag(a: &mut App, x: f64, y: f64) {
        a.down(&touch("handle", 2.0, 1.0));
        a.moved(&touch("handle", x / 2.0, y));
        a.moved(&touch("handle", x, y));
        a.up(0, Instant::now(), &mut Vec::new());
    }

    #[test]
    fn only_the_handle_can_be_touched_while_the_chat_runs() {
        let mut a = app("");
        a.chat.add(message("1", "aisha", "go left"));
        a.chat.tick(Instant::now());
        let (boxes, controls) = (a.boxes(), a.controls());
        assert_eq!(boxes[0].lines[0].text, "go left");
        assert_eq!(boxes[0].place(FULL_HD), (1588.0, 12.0, 320.0, 360.0), "at the top right");
        assert_eq!(controls.len(), 1);
        let (x, y, w, h) = controls[0].place(FULL_HD);
        assert!(x + w <= 1908.0 && y >= 12.0 && w * h < 700.0, "on the corner of the chat");
    }

    #[test]
    fn it_goes_to_the_corner_it_is_dragged_near() {
        for (x, y, corner, hold) in [
            (-1520.0, 30.0, (0.0, 0.0), Hold::Top),
            (-1550.0, 660.0, (0.0, 1.0), Hold::Bottom),
            (-20.0, 690.0, (1.0, 1.0), Hold::Bottom),
            (3000.0, -3000.0, (1.0, 0.0), Hold::Top),
        ] {
            let mut a = app("");
            drag(&mut a, x, y);
            assert_eq!((a.look.x, a.look.y), corner);
            assert_eq!(a.boxes()[0].hold, hold);
            assert!(!a.menu);
        }
        let mut a = app("");
        drag(&mut a, -700.0, 300.0);
        assert_eq!(a.place().unwrap().0.round(), 888.0, "or stays where it was put");
    }

    #[test]
    fn the_menu() {
        let mut a = app("");
        tap(&mut a, "handle");
        assert_eq!(a.controls().len(), 7);
        let out = tap(&mut a, "bigger");
        assert!(matches!(&out[..], [Out::Keep(FILE, text)] if text.contains("\"size\":2")), "{out:?}");
        assert_eq!(a.boxes()[0].size, 18.0);
        (0..9).for_each(|_| drop(tap(&mut a, "lighter")));
        tap(&mut a, "hide");
        assert!(a.boxes().is_empty() && a.controls().len() == 1, "only the handle stays");
        tap(&mut a, "handle");
        assert_eq!((a.boxes().len(), a.boxes()[0].opacity, a.controls().len()), (1, 0.2, 1));
        tap(&mut a, "handle");
        let out = tap(&mut a, "sign-in");
        assert!(matches!(&out[0], Out::Open(_, host) if host == "id.twitch.tv"));
    }

    #[test]
    fn everything_fits_on_every_screen() {
        for screen in [(640.0, 480.0), (800.0, 600.0), (1280.0, 720.0), (720.0, 1280.0), (3840.0, 2160.0)] {
            for (x, y) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                for size in 0..SIZES.len() {
                    let mut a = app(&format!(r#"{{"x":{x},"y":{y},"size":{size}}}"#));
                    a.screen(screen.0, screen.1);
                    a.menu = true;
                    let page = zohara_extension::Page { boxes: a.boxes() };
                    let scene = zohara_extension::Scene { controls: a.controls() };
                    assert_eq!(
                        (page.check(Some(screen)), scene.check(Some(screen))),
                        (Ok(()), Ok(())),
                        "{screen:?} {size}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_damaged_file_is_as_none() {
        for file in ["", "{", r#"{"x":7,"y":-1,"size":99,"fade":99}"#, r#"{"x":null}"#] {
            let mut a = app(file);
            a.menu = true;
            assert_eq!(a.boxes().len(), 1, "{file}");
        }
    }

    #[test]
    fn without_the_internet_nothing_is_asked() {
        let (now, mut out) = (Instant::now(), Vec::new());
        let mut a = app("");
        a.youtube_file(r#"{"key":"k","channel":"@zohaib"}"#, now, &mut out);
        a.may(false, now, &mut out);
        out.clear();
        a.tick(now, &mut out);
        assert!(!out.iter().any(|o| matches!(o, Out::Open(..))), "{out:?}");
        assert!(a.boxes()[0].lines[0].text.contains("does not allow"));
        a.may(true, now, &mut out);
        a.tick(now + FRAME, &mut out);
        assert!(out.iter().any(|o| matches!(o, Out::Open(..))));
    }
}
