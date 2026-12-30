//! What a touch does. Touches go in; keys and controls to show come out, so that all of it can be tested without a screen or a clock.

use std::collections::BTreeMap;

use zohara_extension::{Color, Control, Icon, Look, Part, Style, Touch, icons};

use crate::kinds::{Kind, READY, Way, pressed};
use crate::layout::{ALL, Item, LARGE, Layout, MOST, SMALL, STRETCH};
use crate::mouse::{self, ACTS, SPEED, Side, Tap};

/// A finger that moves less than this has tapped.
const TAP: f64 = 10.0;
/// How far a swipe is.
const SWIPE: f64 = 36.0;
/// How many ticks a key is down that is only pressed for a moment.
const MOMENT: u32 = 2;
/// How far a finger goes on a trackpad before the pointer follows: a tap is never quite still.
const STILL: f64 = 4.0;
/// How many ticks a tap on a trackpad may take, and how soon a finger has to be back to hold what the tap clicked.
const QUICK: u32 = 6;
/// How far two fingers go for one step of the wheel.
const ROLL: f64 = 24.0;
/// The part of the screen that a person's controls may cover. Zohara allows a little more, and the buttons at the top need some.
const COVER: f64 = 0.29;

#[derive(Debug, Clone, PartialEq)]
pub enum Do {
    Press(String),
    Release(String),
    /// Moves the pointer.
    Move(f64, f64),
    /// Turns the wheel.
    Scroll(i32, i32),
    /// The controls look different now.
    Draw,
    /// The layout changed for good.
    Keep,
}

#[derive(Debug, Clone, PartialEq)]
enum Page {
    /// Only the small button that brings the controls back.
    Hidden,
    Play,
    /// Controls can be moved; the one that was tapped last can be changed.
    Edit(Option<usize>),
    /// The same, with everything about how large it is.
    Size(usize),
    /// Which kind it is to be, or a new one.
    Kinds(Option<usize>),
    /// Which key it presses: for which of its places, and which keys are shown.
    Keys(usize, usize, Set),
    /// How a trackpad is set.
    Pad(usize),
    /// Which picture is on it, from which group.
    Icons(usize, usize),
    /// Its style and colour, and what it does with its keys.
    Looks(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Set {
    Usual,
    Rarer,
    Mouse,
}

/// A finger on a trackpad.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Slide {
    item: usize,
    start: (f64, f64),
    last: (f64, f64),
    /// It has gone far enough to move something, and too far for a tap.
    moves: bool,
    far: bool,
    /// In ticks.
    age: u32,
    /// There are or were two.
    two: bool,
    /// It came right after a tap: moving it now drags what is under the pointer.
    again: bool,
    drags: bool,
}

impl Slide {
    fn is_tap(&self) -> bool {
        !self.far && self.age <= QUICK
    }
}

/// What a finger is doing.
#[derive(Debug, Clone, PartialEq)]
enum Finger {
    /// `on` goes up and down with the ticks for a button that repeats.
    Holds {
        item: usize,
        keys: Vec<String>,
        on: bool,
    },
    /// On a swipe pad, and where the last swipe ended.
    Swipes {
        item: usize,
        from: (f64, f64),
    },
    Drags {
        item: usize,
        from: (f64, f64),
        moved: bool,
    },
    /// Pulls at an edge of a control: which one, how it was before, and where the finger went down.
    Pulls {
        item: usize,
        edge: Edge,
        before: Item,
        from: (f64, f64),
    },
    Slides(Slide),
    /// Something that happens when it lifts.
    Taps(String),
}

/// What a handle beside a control changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Edge {
    Width,
    Height,
    /// Both, and the form stays.
    Both,
}

const HANDLES: [(Edge, &str, &str); 3] = [
    (Edge::Width, "pull width", "arrows-horizontal"),
    (Edge::Height, "pull height", "arrows-vertical"),
    (Edge::Both, "pull both", "arrows-maximize"),
];

pub struct App {
    pub layout: Layout,
    page: Page,
    fingers: BTreeMap<u32, Finger>,
    /// The keys of controls that keep them down without a finger.
    stays: BTreeMap<usize, Vec<String>>,
    /// Keys that are down for a moment, and for how many more ticks.
    moments: Vec<(Vec<String>, u32)>,
    /// Where the moving part of a control is.
    knobs: BTreeMap<usize, (f64, f64)>,
    /// The keys that are down, in the order they went down.
    down: Vec<String>,
    screen: (f64, f64),
    /// The trackpad that was tapped a moment ago, and for how many more ticks that counts.
    tapped: Option<(usize, u32)>,
    /// How far two fingers have gone since the last step of the wheel.
    rolled: (f64, f64),
    may_press: bool,
    may_point: bool,
}

/// The rows of the two pages for choosing a key.
const USUAL: [&[&str]; 5] = [
    &["1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "Backspace"],
    &["Tab", "Q", "W", "E", "R", "T", "Y", "U", "I", "O", "P"],
    &["Shift", "A", "S", "D", "F", "G", "H", "J", "K", "L", "Enter"],
    &["Ctrl", "Z", "X", "C", "V", "B", "N", "M", ",", ".", "Up"],
    &["Alt", "Escape", "Space", "Left", "Down", "Right"],
];
const RARER: [&[&str]; 4] = [
    &["F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11"],
    &["F12", "-", "=", "[", "]", ";", "'", "`", "\\", "/", "CapsLock"],
    &["Insert", "Delete", "Home", "End", "PageUp", "PageDown"],
    &["Shift", "Ctrl", "Alt"],
];

const STYLES: [(Style, &str); 4] =
    [(Style::Dark, "Dark"), (Style::Solid, "Solid"), (Style::Outline, "Outline"), (Style::Raised, "Raised")];

const COLORS: [(Option<Color>, &str); 11] = [
    (None, "none"),
    (Some(Color::White), "white"),
    (Some(Color::Red), "red"),
    (Some(Color::Orange), "orange"),
    (Some(Color::Yellow), "yellow"),
    (Some(Color::Green), "green"),
    (Some(Color::Teal), "teal"),
    (Some(Color::Blue), "blue"),
    (Some(Color::Purple), "purple"),
    (Some(Color::Pink), "pink"),
    (Some(Color::Brown), "brown"),
];

/// A key in few letters.
fn short(key: &str) -> &str {
    match key {
        "Escape" => "Esc",
        "Backspace" => "Bksp",
        "CapsLock" => "Caps",
        "Insert" => "Ins",
        "Delete" => "Del",
        "PageUp" => "PgUp",
        "PageDown" => "PgDn",
        // as players call them
        mouse::LEFT => "LMB",
        mouse::RIGHT => "RMB",
        "Middle click" => "MMB",
        "Wheel up" => "WhUp",
        "Wheel down" => "WhDn",
        "Wheel left" => "WhLt",
        "Wheel right" => "WhRt",
        "Back click" => "Back",
        "Next click" => "Next",
        other => other,
    }
}

/// The picture that says it better than the name does.
fn arrow(key: &str) -> Option<Icon> {
    match key {
        "Up" => Some(Icon::UP),
        "Down" => Some(Icon::DOWN),
        "Left" => Some(Icon::LEFT),
        "Right" => Some(Icon::RIGHT),
        other => mouse::icon(other),
    }
}

/// What stands on a control for a key.
fn face(control: Control, key: &str) -> Control {
    match arrow(key) {
        Some(icon) => control.icon(icon),
        None => control.label(short(key)),
    }
}

/// How a control looks when nobody touches it.
fn picture(id: &str, item: &Item, (w, h): (f64, f64)) -> Control {
    let mut c = Control::square(id, item.x, item.y, w, h).shape(item.kind.shape()).style(item.style, item.color);
    let keys = item.keys.iter();
    let known = ["W,A,S,D", "Up,Left,Down,Right"].contains(&item.keys.join(",").as_str());
    match item.kind {
        // these show their directions themselves
        Kind::Stick | Kind::FourWays | Kind::Wheel => {}
        Kind::Cross if known => {}
        Kind::Swipe => c = c.icon(Icon::MOVE),
        Kind::Trackpad => c.icon = Icon::named("pointer"),
        k if !k.places().is_empty() => {
            c.parts = keys.map(|k| arrow(k).map_or_else(|| Part::Label(short(k).into()), Part::Icon)).collect();
        }
        _ if item.keys.len() == 1 => c = face(c, &item.keys[0]),
        _ => {
            let all: Vec<String> = keys.map(|k| short(k).chars().take(4).collect()).collect();
            c = c.label(&all.join("+").chars().take(12).collect::<String>());
        }
    }
    if let Some(icon) = item.icon.as_deref().and_then(Icon::named).filter(|_| item.kind.has_icon()) {
        c = c.icon(icon);
    }
    if item.kind == Kind::Switch { c.at(-1.0, 0.0) } else { c }
}

/// Places things in rows between the top buttons and the bottom of the screen.
struct Grid {
    screen: (f64, f64),
    across: usize,
    cell: (f64, f64),
    top: f64,
}

impl Grid {
    /// Where the middle of the cell is, as a part of the screen.
    fn at(&self, n: usize) -> (f64, f64) {
        let (column, row) = ((n % self.across) as f64, (n / self.across) as f64);
        let x = 0.5 + (column - (self.across as f64 - 1.0) / 2.0) * self.cell.0 / self.screen.0;
        (x.clamp(0.0, 1.0), ((self.top + (row + 0.5) * self.cell.1) / self.screen.1).clamp(0.0, 1.0))
    }
}

/// Buttons next to each other around the middle: id, label, width and look.
fn bar(screen: (f64, f64), y: f64, buttons: &[(&str, &str, f64, Look)]) -> Vec<Control> {
    const GAP: f64 = 8.0;
    let all: f64 = buttons.iter().map(|b| b.2 + GAP).sum::<f64>() - GAP;
    let shrink = ((screen.0 - 16.0) / all).min(1.0);
    let mut x = (screen.0 - all * shrink) / 2.0;
    let mut one = |(id, label, w, look): &(&str, &str, f64, Look)| {
        let w = w * shrink;
        let c = Control::square(id, (x + w / 2.0) / screen.0, y / screen.1, w, 38.0);
        x += w + GAP * shrink;
        c.label(label).look(*look).opacity(0.9)
    };
    buttons.iter().map(&mut one).collect()
}

impl App {
    pub fn new(layout: Layout) -> Self {
        Self {
            layout,
            page: Page::Play,
            fingers: BTreeMap::new(),
            stays: BTreeMap::new(),
            moments: Vec::new(),
            knobs: BTreeMap::new(),
            down: Vec::new(),
            screen: (1280.0, 720.0),
            tapped: None,
            rolled: (0.0, 0.0),
            may_press: false,
            may_point: false,
        }
    }

    pub fn screen(&mut self, w: f64, h: f64) -> Vec<Do> {
        self.screen = (w, h);
        vec![Do::Draw]
    }

    /// Whether Settings lets it press keys and use the mouse, and this desktop can.
    pub fn may_use(&mut self, keys: bool, pointer: bool) -> Vec<Do> {
        let mut what = Vec::new();
        if (self.may_press && !keys) || (self.may_point && !pointer) {
            self.stays.clear();
            self.moments.clear();
            self.fingers.retain(|_, f| !matches!(f, Finger::Holds { .. } | Finger::Swipes { .. } | Finger::Slides(_)));
            self.knobs.clear();
            what = self.settle();
            // Zohara has let go of these already
            what.retain(|d| !matches!(d, Do::Release(k) if if mouse::act(k).is_some() { !pointer } else { !keys }));
        }
        (self.may_press, self.may_point) = (keys, pointer);
        what.push(Do::Draw);
        what
    }

    /// What Settings does not allow, although a control needs it.
    fn is_off(&self) -> Option<&'static str> {
        let mouse = |i: &Item| i.kind == Kind::Trackpad || i.keys.iter().any(|k| mouse::act(k).is_some());
        if !self.may_press {
            return Some("Keys are off");
        }
        (!self.may_point && self.layout.items.iter().any(mouse)).then_some("Mouse is off")
    }

    /// How large the controls are, as a part of their size: all of it, but on a screen that has no room for them.
    fn scale(&self) -> f64 {
        let all = self.layout.all;
        let covered: f64 = self.layout.items.iter().map(Item::form).map(|(w, h)| w * h * all * all).sum();
        (self.screen.0 * self.screen.1 * COVER / covered.max(1.0)).sqrt().min(1.0)
    }

    fn form(&self, item: &Item) -> (f64, f64) {
        // not smaller than half a finger, and not larger than Zohara lets a control be
        const SIZE: (f64, f64) = (28.0, 400.0);
        let ((w, h), scale) = (item.form(), self.scale() * self.layout.all);
        ((w * scale).clamp(SIZE.0, SIZE.1), (h * scale).clamp(SIZE.0, SIZE.1))
    }

    /// To which side of a control its handles are: the one with more room.
    fn sides(item: &Item) -> (f64, f64) {
        (if item.x > 0.5 { -1.0 } else { 1.0 }, if item.y > 0.5 { -1.0 } else { 1.0 })
    }

    /// What can be pulled to make this control larger or smaller.
    fn handles(&self, item: &Item) -> Vec<Control> {
        const SIZE: f64 = 34.0;
        let ((w, h), (sx, sy)) = (self.form(item), Self::sides(item));
        // where the control really is: Zohara keeps all of it on the screen
        let middle =
            |at: f64, long: f64, screen: f64| (at * screen).clamp(long / 2.0, (screen - long / 2.0).max(long / 2.0));
        let (x, y) = (middle(item.x, w, self.screen.0), middle(item.y, h, self.screen.1));
        let (beside, under) = (x + sx * (w / 2.0 + SIZE / 2.0 + 4.0), y + sy * (h / 2.0 + SIZE / 2.0 + 4.0));
        let one = |(edge, id, icon): &(Edge, &str, &str)| {
            let (x, y) = match edge {
                Edge::Width => (beside, y),
                Edge::Height => (x, under),
                Edge::Both => (beside, under),
            };
            let (x, y) = ((x / self.screen.0).clamp(0.0, 1.0), (y / self.screen.1).clamp(0.0, 1.0));
            let c = Control::circle(id, x, y, SIZE).look(Look::Marked).opacity(0.9);
            Icon::named(icon).map_or(c.clone(), |i| c.icon(i))
        };
        HANDLES.iter().map(one).collect()
    }

    /// Every control on the screen now.
    pub fn controls(&self) -> Vec<Control> {
        let small = |id: &str, n: f64, w: f64| Control::square(id, 0.5 + n / self.screen.0, 0.04, w, 40.0).opacity(0.3);
        match self.page {
            Page::Hidden => vec![small("menu", 0.0, 48.0).icon(Icon::MENU)],
            Page::Play => {
                let mut all = self.items(None);
                all.push(small("menu", -40.0, 48.0).icon(Icon::MENU));
                all.push(match self.is_off() {
                    None => small("edit", 26.0, 72.0).label("Edit"),
                    Some(why) => small("edit", 46.0, 112.0).label(why).look(Look::Warning).opacity(0.5),
                });
                all
            }
            Page::Edit(chosen) => self.edit(chosen),
            Page::Size(n) => self.sizes(n),
            Page::Kinds(which) => self.kinds(which),
            Page::Keys(n, place, set) => self.keys(n, place, set),
            Page::Pad(n) => self.pad(n),
            Page::Icons(n, group) => self.icons(n, group),
            Page::Looks(n) => self.looks(n),
        }
    }

    fn items(&self, marked: Option<usize>) -> Vec<Control> {
        let touched = |n: usize| {
            self.fingers.values().any(|f| match f {
                Finger::Holds { item, .. } | Finger::Swipes { item, .. } => *item == n,
                _ => false,
            })
        };
        let one = |(n, item): (usize, &Item)| {
            let mut c = picture(&format!("item-{n}"), item, self.form(item)).opacity(self.layout.opacity);
            let stays = self.stays.contains_key(&n);
            if item.kind == Kind::Switch {
                c.at.0 = if stays { 1.0 } else { -1.0 };
            }
            if let Some(at) = self.knobs.get(&n) {
                c.at = *at;
            }
            // what has a part that moves shows a touch with that
            let whole = item.kind.places().is_empty() && item.kind != Kind::Switch;
            c.look = if marked == Some(n) {
                Look::Marked
            } else if (whole && (stays || touched(n))) || (item.kind == Kind::KeyRow && touched(n)) {
                Look::Pressed
            } else {
                Look::Plain
            };
            c
        };
        let all = self.layout.items.iter().enumerate();
        all.flat_map(|(n, item)| {
            if item.kind == Kind::Trackpad { self.trackpad(n, item, marked == Some(n)) } else { vec![one((n, item))] }
        })
        .collect()
    }

    /// A trackpad and its click buttons, each a control of its own.
    fn trackpad(&self, n: usize, item: &Item, marked: bool) -> Vec<Control> {
        let (w, h) = self.form(item);
        // where it really is: Zohara keeps each piece on the screen, and that must not push them together
        let middle =
            |at: f64, long: f64, screen: f64| (at * screen).clamp(long / 2.0, (screen - long / 2.0).max(long / 2.0));
        let (x, y) = (middle(item.x, w, self.screen.0), middle(item.y, h, self.screen.1));
        let names = item.pad.buttons();
        let one = |(i, ((dx, dy), size)): (usize, mouse::Piece)| {
            let at = (((x + dx) / self.screen.0).clamp(0.0, 1.0), ((y + dy) / self.screen.1).clamp(0.0, 1.0));
            let piece = Item { x: at.0, y: at.1, ..item.clone() };
            let id = if i == 0 { format!("item-{n}") } else { format!("item-{n} {i}") };
            let mut c = picture(&id, &piece, (size.0.max(24.0), size.1.max(24.0))).opacity(self.layout.opacity);
            let name = i.checked_sub(1).and_then(|i| names.get(i));
            if let Some(name) = name {
                c.icon = None;
                c = c.label(if *name == mouse::LEFT { "Left" } else { "Right" });
            }
            let is_down = |f: &Finger| matches!((f, name), (Finger::Holds { item, keys, .. }, Some(name)) if *item == n && keys.iter().any(|k| k == name));
            c.look(if marked {
                Look::Marked
            } else if self.fingers.values().any(is_down) {
                Look::Pressed
            } else {
                Look::Plain
            })
        };
        item.pad.pieces((w, h)).into_iter().enumerate().map(one).collect()
    }

    fn edit(&self, chosen: Option<usize>) -> Vec<Control> {
        let mut all = self.items(chosen);
        let room = self.has_room();
        let first = [("add", "Add", 72.0, Look::Plain), ("done", "Done", 76.0, Look::Pressed)];
        all.extend(bar(self.screen, 27.0, if room { &first } else { &first[1..] }));
        let Some(item) = chosen.and_then(|n| self.layout.items.get(n)) else { return all };
        let what = if item.kind == Kind::Trackpad { ("pad", "Trackpad") } else { ("key", "Keys") };
        let wide = if item.kind == Kind::Trackpad { 92.0 } else { 70.0 };
        let mut more = vec![("kind", "Kind", 70.0, Look::Marked), (what.0, what.1, wide, Look::Marked)];
        if item.kind.has_icon() {
            more.push(("icon", "Icon", 70.0, Look::Marked));
        }
        more.extend([("look", "Look", 70.0, Look::Marked), ("size", "Size", 70.0, Look::Marked)]);
        if room {
            more.push(("copy", "Copy", 70.0, Look::Marked));
        }
        more.extend([("remove", "Remove", 88.0, Look::Warning)]);
        all.extend(bar(self.screen, 73.0, &more));
        all.extend(self.handles(item));
        all
    }

    /// Whether one more control can be added, of any kind.
    fn has_room(&self) -> bool {
        self.layout.items.len() < MOST && self.layout.has_room(3)
    }

    fn sizes(&self, n: usize) -> Vec<Control> {
        let Some(item) = self.layout.items.get(n) else { return Vec::new() };
        let mut all = self.items(Some(n));
        let plain = Look::Plain;
        all.extend(bar(
            self.screen,
            27.0,
            &[
                ("back", "Back", 90.0, Look::Pressed),
                ("all-smaller", "All smaller", 108.0, plain),
                ("all-larger", "All larger", 104.0, plain),
                ("same", "Same kind", 100.0, plain),
            ],
        ));
        let (w, h) = self.form(item);
        let now = format!("{w:.0} x {h:.0}");
        all.extend(bar(
            self.screen,
            73.0,
            &[
                ("narrower", "Width -", 84.0, Look::Marked),
                ("wider", "Width +", 84.0, Look::Marked),
                ("lower", "Height -", 84.0, Look::Marked),
                ("higher", "Height +", 84.0, Look::Marked),
                ("smaller", "-", 44.0, Look::Marked),
                ("larger", "+", 44.0, Look::Marked),
                ("reset", "Reset", 72.0, Look::Marked),
                ("now", &now, 100.0, plain),
            ],
        ));
        all.extend(self.handles(item));
        all
    }

    fn kinds(&self, which: Option<usize>) -> Vec<Control> {
        let now = which.and_then(|n| self.layout.items.get(n)).map(|i| i.kind);
        let mut all = bar(self.screen, 27.0, &[("back", "Back", 90.0, Look::Pressed)]);
        let top = 54.0;
        let cell = (((self.screen.0 - 16.0) / 7.0).min(150.0), ((self.screen.1 - top - 8.0) / 4.0).min(140.0));
        let grid = Grid { screen: self.screen, across: 7, cell, top };
        // the name under the picture
        const NAME: f64 = 24.0;
        let room = ((cell.0 - 16.0).min(96.0), (cell.1 - NAME - 14.0).min(72.0));
        let ready = READY.iter().map(|(name, key)| (Kind::Round, *name, Some(*key)));
        for (n, (kind, name, key)) in Kind::ALL.iter().map(|(k, name)| (*k, *name, None)).chain(ready).enumerate() {
            let (x, y) = grid.at(n);
            let (w, h) = kind.form();
            let size = (room.0 / w).min(room.1 / h);
            let up = (NAME / 2.0 + 2.0) / self.screen.1;
            let mut item = Item { x, y: y - up, ..Item::new(kind) };
            if let Some(key) = key {
                item.keys = vec![key.into()];
            } else if kind == Kind::Trackpad {
                item.icon = Some("trackpad".into());
            } else if kind.places().is_empty() {
                item.icon = Some("hand-finger".into());
            }
            let form = ((w * size).max(24.0), (h * size).max(24.0));
            let look = if now == Some(kind) && key.is_none() { Look::Marked } else { Look::Plain };
            all.push(picture(&format!("kind {name}"), &item, form).look(look).opacity(0.9));
            let under = y + (room.1 / 2.0 + 2.0) / self.screen.1;
            let label = Control::square(&format!("name {name}"), x, under, (cell.0 - 12.0).min(104.0), NAME);
            all.push(label.label(name).look(look).opacity(0.9));
        }
        // on a small screen all of them together would cover too much
        let area = |c: &Control| c.w * c.h;
        let (pictures, rest): (Vec<_>, Vec<_>) = all.iter().partition(|c| c.id.starts_with("kind "));
        let free = self.screen.0 * self.screen.1 * 0.39 - rest.into_iter().map(area).sum::<f64>();
        let shrink = (free / pictures.into_iter().map(area).sum::<f64>()).clamp(0.01, 1.0).sqrt();
        for c in all.iter_mut().filter(|c| c.id.starts_with("kind ")) {
            (c.w, c.h) = ((c.w * shrink).max(24.0), (c.h * shrink).max(24.0));
        }
        all
    }

    fn keys(&self, n: usize, place: usize, set: Set) -> Vec<Control> {
        let Some(item) = self.layout.items.get(n) else { return Vec::new() };
        let places = item.kind.places();
        let other = if set == Set::Usual { "More keys" } else { "Usual keys" };
        let mut top = vec![("back", "Back", 90.0, Look::Pressed), ("other", other, 104.0, Look::Plain)];
        if set != Set::Mouse {
            top.push(("mouse", "Mouse", 84.0, Look::Plain));
        }
        if places.len() == 4 && item.kind != Kind::KeyRow {
            top.extend([("wasd", "W A S D", 92.0, Look::Plain), ("arrows", "Arrow keys", 104.0, Look::Plain)]);
        }
        let mut all = bar(self.screen, 27.0, &top);
        // which place the next key is for, with the one it has
        let names: Vec<(String, String)> = places
            .iter()
            .zip(&item.keys)
            .enumerate()
            .map(|(n, (place, key))| (format!("place {n}"), format!("{place}: {}", short(key))))
            .collect();
        let look = |n| if n == place { Look::Marked } else { Look::Plain };
        let row: Vec<_> =
            names.iter().enumerate().map(|(n, (id, l))| (id.as_str(), l.as_str(), 118.0, look(n))).collect();
        if !row.is_empty() {
            all.extend(bar(self.screen, 73.0, &row));
        }
        let is_chosen = |key: &str| {
            if places.is_empty() {
                item.keys.iter().any(|c| c == key)
            } else {
                item.keys.get(place).is_some_and(|c| c == key)
            }
        };
        if set == Set::Mouse {
            for (row, acts) in ACTS.chunks(5).enumerate() {
                let ids: Vec<String> = acts.iter().map(|(name, ..)| format!("key {name}")).collect();
                let look = |name| if is_chosen(name) { Look::Marked } else { Look::Plain };
                let row_of: Vec<_> =
                    ids.iter().zip(acts).map(|(id, (name, ..))| (id.as_str(), *name, 116.0, look(name))).collect();
                all.extend(bar(self.screen, 130.0 + row as f64 * 50.0, &row_of));
            }
            return all;
        }
        let rows: &[&[&str]] = if set == Set::Rarer { &RARER } else { &USUAL };
        // as large as the screen has room for, but the size of a finger
        let across = (self.screen.0 / 14.5).clamp(28.0, 76.0);
        let down = (self.screen.1 * 0.55 / 5.0).clamp(28.0, 60.0);
        let first = (self.screen.1 * 0.58).max(100.0 + down * 2.5);
        for (row, keys) in rows.iter().enumerate() {
            for (column, key) in keys.iter().enumerate() {
                let x = 0.5 + (column as f64 - 5.0) * across / self.screen.0;
                let y = (first + (row as f64 - 2.0) * down) / self.screen.1;
                let chosen = is_chosen(key);
                let (w, h) = ((across - 6.0).max(24.0), (down - 6.0).max(24.0));
                let c = Control::square(&format!("key {key}"), x.clamp(0.0, 1.0), y.clamp(0.0, 1.0), w, h);
                all.push(face(c, key).look(if chosen { Look::Marked } else { Look::Plain }).opacity(0.9));
            }
        }
        all
    }

    /// Everything about one trackpad, a row for each thing.
    fn pad(&self, n: usize) -> Vec<Control> {
        let Some(pad) = self.layout.items.get(n).map(|i| &i.pad) else { return Vec::new() };
        let on = |yes: bool| if yes { Look::Marked } else { Look::Plain };
        let speed = format!("Speed {:.1}", pad.speed);
        let mut all = bar(
            self.screen,
            27.0,
            &[
                ("back", "Back", 90.0, Look::Pressed),
                ("slower", "Slower", 84.0, Look::Plain),
                ("now", &speed, 100.0, Look::Plain),
                ("faster", "Faster", 84.0, Look::Plain),
            ],
        );
        let taps = |word: &str, now: Tap| {
            Tap::ALL.map(|(tap, name)| (format!("{word} {name}"), name, on(tap == now))).to_vec()
        };
        let sides = Side::ALL.map(|(side, name)| (format!("side {name}"), name, on(side == pad.side)));
        type Choices = Vec<(String, &'static str, Look)>;
        let rows: [(&str, Choices); 5] = [
            (
                "Buttons",
                vec![
                    ("click left".into(), mouse::LEFT, on(pad.left)),
                    ("click right".into(), mouse::RIGHT, on(pad.right)),
                ],
            ),
            ("Where", sides.to_vec()),
            ("One finger", taps("tap", pad.tap)),
            ("Two fingers", taps("two", pad.two)),
            (
                "Scrolling",
                vec![
                    ("scroll".into(), "Two fingers", on(pad.scroll)),
                    ("follows".into(), "Page follows", on(pad.follows)),
                ],
            ),
        ];
        let step = ((self.screen.1 - 70.0) / 5.0).min(62.0);
        for (i, (title, choices)) in rows.iter().enumerate() {
            let y = 62.0 + step * (i as f64 + 0.5);
            let id = format!("title {title}");
            let mut row = vec![(id.as_str(), *title, 112.0, Look::Pressed)];
            row.extend(choices.iter().map(|(id, name, look)| (id.as_str(), *name, 112.0, *look)));
            all.extend(bar(self.screen, y, &row));
        }
        all
    }

    fn icons(&self, n: usize, group: usize) -> Vec<Control> {
        let Some(item) = self.layout.items.get(n) else { return Vec::new() };
        let no = if item.icon.is_none() { Look::Marked } else { Look::Plain };
        let mut all = bar(self.screen, 27.0, &[("back", "Back", 90.0, Look::Pressed), ("icon ", "No icon", 92.0, no)]);
        let ids: Vec<String> = (0..icons::groups().len()).map(|n| format!("group {n}")).collect();
        let tab = |(n, g): (usize, &'static icons::Group)| {
            (ids[n].as_str(), g.name, 92.0, if n == group { Look::Marked } else { Look::Plain })
        };
        all.extend(bar(self.screen, 73.0, &icons::groups().iter().enumerate().map(tab).collect::<Vec<_>>()));
        let top = 100.0;
        let cell = ((self.screen.0 - 16.0) / 10.0).min((self.screen.1 - top - 8.0) / 4.0).min(92.0);
        // all of them together may not cover too much
        let size = (cell - 8.0).min((self.screen.0 * self.screen.1 * 0.27 / 40.0).sqrt()).max(24.0);
        let top = top + ((self.screen.1 - top - 8.0 - cell * 4.0) / 2.0).max(0.0);
        let grid = Grid { screen: self.screen, across: 10, cell: (cell, cell), top };
        for (i, icon) in icons::groups()[group].icons.iter().enumerate() {
            let (x, y) = grid.at(i);
            let look = if item.icon.as_deref() == Some(icon.name()) { Look::Marked } else { Look::Plain };
            let c = Control::square(&format!("icon {}", icon.name()), x, y, size, size);
            all.push(c.icon(*icon).look(look).opacity(0.9));
        }
        all
    }

    fn looks(&self, n: usize) -> Vec<Control> {
        let Some(item) = self.layout.items.get(n) else { return Vec::new() };
        let (w, h) = self.screen;
        let mut all = bar(
            self.screen,
            27.0,
            &[
                ("back", "Back", 90.0, Look::Pressed),
                ("clearer", "Clearer", 90.0, Look::Plain),
                ("stronger", "Stronger", 90.0, Look::Plain),
            ],
        );
        let form = item.kind.form();
        let size = (120.0_f64 / form.0).min(84.0 / form.1).min(96.0);
        let across = ((w - 16.0) / 4.0).min(170.0);
        for (i, (style, name)) in STYLES.iter().enumerate() {
            let x = 0.5 + (i as f64 - 1.5) * across / w;
            let one = Item { x, y: 0.30, style: *style, ..item.clone() };
            all.push(
                picture(&format!("style {name}"), &one, (form.0 * size, form.1 * size)).opacity(self.layout.opacity),
            );
            let look = if item.style == *style { Look::Marked } else { Look::Plain };
            let under = 0.30 + (84.0 / 2.0 + 20.0) / h;
            all.push(
                Control::square(&format!("name {name}"), x, under, 100.0, 26.0).label(name).look(look).opacity(0.9),
            );
        }
        let cell = ((w - 16.0) / COLORS.len() as f64).min(64.0);
        for (i, (color, name)) in COLORS.iter().enumerate() {
            let x = 0.5 + (i as f64 - (COLORS.len() as f64 - 1.0) / 2.0) * cell / w;
            let c = Control::circle(&format!("color {name}"), x, 0.64, cell - 12.0);
            let c = if color.is_some() { c.style(Style::Solid, *color) } else { c.icon(Icon::CLOSE) };
            all.push(c.look(if item.color == *color { Look::Marked } else { Look::Plain }).opacity(0.9));
        }
        if item.kind.places().is_empty() && !matches!(item.kind, Kind::Switch | Kind::Trackpad) {
            let look = |way| if item.way == way { Look::Marked } else { Look::Plain };
            let ways = Way::ALL.map(|(way, name)| (format!("way {name}"), name, look(way)));
            let row: Vec<_> = ways.iter().map(|(id, name, look)| (id.as_str(), *name, 112.0, *look)).collect();
            all.extend(bar(self.screen, h * 0.82, &row));
        }
        all
    }

    pub fn down(&mut self, t: &Touch) -> Vec<Do> {
        // a click button of a trackpad has its number after that of the trackpad
        let number = t.control.strip_prefix("item-").map(|n| n.split_once(' ').map_or(n, |(n, _)| n));
        let item = number.and_then(|n| n.parse().ok()).filter(|n| *n < self.layout.items.len());
        let pulled = HANDLES.iter().find(|(_, id, _)| *id == t.control);
        if let (Some((edge, ..)), Page::Edit(Some(n)) | Page::Size(n)) = (pulled, &self.page)
            && let Some(before) = self.layout.items.get(*n)
        {
            let pulls = Finger::Pulls { item: *n, edge: *edge, before: before.clone(), from: (t.x, t.y) };
            self.fingers.insert(t.touch, pulls);
            return Vec::new();
        }
        let Some(item) = item else {
            self.fingers.insert(t.touch, Finger::Taps(t.control.clone()));
            return Vec::new();
        };
        match self.page {
            Page::Play => {
                let mut what = self.touched(item, t);
                what.push(Do::Draw);
                what
            }
            Page::Edit(_) => {
                let at = &self.layout.items[item];
                self.fingers.insert(t.touch, Finger::Drags { item, from: (at.x, at.y), moved: false });
                self.page = Page::Edit(Some(item));
                vec![Do::Draw]
            }
            Page::Size(_) => {
                let at = &self.layout.items[item];
                self.fingers.insert(t.touch, Finger::Drags { item, from: (at.x, at.y), moved: false });
                self.page = Page::Size(item);
                vec![Do::Draw]
            }
            _ => Vec::new(),
        }
    }

    /// A finger goes down on a control, to play.
    fn touched(&mut self, n: usize, t: &Touch) -> Vec<Do> {
        let item = &self.layout.items[n];
        if item.kind == Kind::Trackpad {
            let button = t.control.split_once(' ').and_then(|(_, i)| i.parse::<usize>().ok()?.checked_sub(1));
            return match button.and_then(|i| item.pad.buttons().get(i).copied()) {
                Some(name) => {
                    self.fingers.insert(t.touch, Finger::Holds { item: n, keys: vec![name.into()], on: true });
                    self.settle()
                }
                None => self.slides(n, t),
            };
        }
        if item.kind == Kind::Swipe {
            self.fingers.insert(t.touch, Finger::Swipes { item: n, from: (t.x, t.y) });
            return Vec::new();
        }
        let all = if item.kind.places().is_empty() { item.keys.clone() } else { Vec::new() };
        let (keys, way) = match item.way() {
            _ if all.is_empty() => (Vec::new(), Way::Hold),
            Way::Stays => {
                if self.stays.remove(&n).is_none() {
                    self.stays.insert(n, all);
                }
                (Vec::new(), Way::Stays)
            }
            Way::Once => {
                self.moments.push((all, MOMENT));
                (Vec::new(), Way::Once)
            }
            way => (all, way),
        };
        self.fingers.insert(t.touch, Finger::Holds { item: n, keys, on: true });
        if way == Way::Hold {
            self.hold(t);
        }
        self.settle()
    }

    /// The other fingers on this trackpad.
    fn others(&mut self, item: usize) -> impl Iterator<Item = &mut Slide> {
        self.fingers.values_mut().filter_map(move |f| match f {
            Finger::Slides(s) if s.item == item => Some(s),
            _ => None,
        })
    }

    /// A finger comes down on a trackpad.
    fn slides(&mut self, item: usize, t: &Touch) -> Vec<Do> {
        let mut two = false;
        for other in self.others(item) {
            (other.two, other.again, two) = (true, false, true);
        }
        let again = !two && self.tapped.take().is_some_and(|(n, _)| n == item);
        let at = (t.x, t.y);
        let new = Slide { item, start: at, last: at, moves: false, far: false, age: 0, two, again, drags: false };
        self.fingers.insert(t.touch, Finger::Slides(new));
        self.rolled = (0.0, 0.0);
        Vec::new()
    }

    fn slid(&mut self, mut s: Slide, t: &Touch) -> Vec<Do> {
        let (item, gone) = (s.item, (t.x - s.start.0).hypot(t.y - s.start.1));
        let by = (t.x - s.last.0, t.y - s.last.1);
        s.far |= gone > TAP;
        let moved = s.moves;
        s.moves |= gone > STILL;
        if s.moves {
            s.last = (t.x, t.y);
        }
        s.drags |= s.again && s.far;
        self.fingers.insert(t.touch, Finger::Slides(s));
        let pad = self.layout.items[item].pad.clone();
        let mut what = self.settle();
        // the way it took to begin is not made up for: the pointer would jump
        if !moved {
            return what;
        }
        if !s.two {
            // hundredths are finer than any screen
            let far = |v: f64| (v * pad.speed * 100.0).round() / 100.0;
            what.push(Do::Move(far(by.0), far(by.1)));
        } else if pad.scroll && self.others(item).count() > 1 {
            // each of the two brings half of the way
            let turn = if pad.follows { -1.0 } else { 1.0 };
            let steps = |rolled: &mut f64, by: f64| {
                *rolled += by / 2.0;
                let steps = (*rolled / ROLL).trunc();
                *rolled -= steps * ROLL;
                (steps * turn) as i32
            };
            let steps = (steps(&mut self.rolled.0, by.0), steps(&mut self.rolled.1, by.1));
            if steps != (0, 0) {
                what.push(Do::Scroll(steps.0.clamp(-10, 10), steps.1.clamp(-10, 10)));
            }
        }
        what
    }

    /// A finger has left a trackpad. A short one that hardly moved was a tap.
    fn slid_off(&mut self, s: Slide) -> Vec<Do> {
        let pad = self.layout.items[s.item].pad.clone();
        let mut waits = false;
        for other in self.others(s.item) {
            // the last of the two says what it was, and one that was no tap spoils it
            other.far |= !s.is_tap();
            waits = true;
        }
        let click = if s.two { pad.two.click() } else { pad.tap.click() };
        if let Some(click) = click.filter(|_| s.is_tap() && !waits) {
            self.moments.push((vec![click.into()], MOMENT));
            self.tapped = (!s.two).then_some((s.item, QUICK));
        }
        self.settle()
    }

    /// Notes which keys the finger holds where it is now, and where it has the moving part of the control.
    fn hold(&mut self, t: &Touch) {
        let Some(Finger::Holds { item: n, .. }) = self.fingers.get(&t.touch) else { return };
        let (n, item) = (*n, &self.layout.items[*n]);
        if item.kind.places().is_empty() {
            return;
        }
        let (w, h) = self.form(item);
        let half = (w / 2.0, h / 2.0);
        let hit: Vec<String> = pressed(item.kind, (t.x, t.y), half).into_iter().map(|i| item.keys[i].clone()).collect();
        // in steps that can be seen: not every tremble of a finger is a new picture
        let step = |v: f64| (v.clamp(-1.0, 1.0) * 16.0).round() / 16.0;
        self.knobs.insert(n, (step(t.x / half.0), step(t.y / half.1)));
        if item.kind == Kind::Throttle {
            self.stays.insert(n, hit);
        } else if let Some(Finger::Holds { keys, .. }) = self.fingers.get_mut(&t.touch) {
            *keys = hit;
        }
    }

    /// Presses and releases what is needed for the right keys to be down. Letting go goes backwards: Ctrl after C.
    fn settle(&mut self) -> Vec<Do> {
        let dragged = |f: &Finger| match f {
            Finger::Slides(s) if s.drags => self.layout.items.get(s.item)?.pad.tap.click().map(String::from),
            _ => None,
        };
        let dragged: Vec<String> = self.fingers.values().filter_map(dragged).collect();
        let mut wanted: Vec<&String> = dragged.iter().collect();
        for finger in self.fingers.values() {
            if let Finger::Holds { keys, on: true, .. } = finger {
                wanted.extend(keys);
            }
        }
        wanted.extend(self.stays.values().flatten());
        wanted.extend(self.moments.iter().flat_map(|(keys, _)| keys));
        let mut what: Vec<Do> =
            self.down.iter().rev().filter(|k| !wanted.contains(k)).cloned().map(Do::Release).collect();
        let mut now: Vec<String> = self.down.iter().filter(|k| wanted.contains(k)).cloned().collect();
        for key in wanted {
            if !now.contains(key) {
                now.push(key.clone());
                what.push(Do::Press(key.clone()));
            }
        }
        self.down = now;
        what
    }

    /// Whether something here goes by the clock now, and wants `tick`.
    pub fn ticks(&self) -> bool {
        let counts = |f: &Finger| matches!(f, Finger::Slides(s) if s.age <= QUICK);
        !self.moments.is_empty() || self.tapped.is_some() || self.fingers.values().any(|f| self.repeats(f) || counts(f))
    }

    fn repeats(&self, finger: &Finger) -> bool {
        matches!(finger, Finger::Holds { item, keys, .. } if !keys.is_empty() && self.layout.items[*item].kind.places().is_empty()
            && self.layout.items[*item].way() == Way::Repeats)
    }

    pub fn tick(&mut self) -> Vec<Do> {
        for (_, left) in &mut self.moments {
            *left -= 1;
        }
        self.moments.retain(|(_, left)| *left > 0);
        self.tapped = self.tapped.and_then(|(n, left)| Some((n, left.checked_sub(1)?)));
        for f in self.fingers.values_mut() {
            if let Finger::Slides(s) = f {
                s.age = s.age.saturating_add(1);
            }
        }
        let these: Vec<u32> = self.fingers.iter().filter(|(_, f)| self.repeats(f)).map(|(n, _)| *n).collect();
        for n in these {
            if let Some(Finger::Holds { on, .. }) = self.fingers.get_mut(&n) {
                *on = !*on;
            }
        }
        self.settle()
    }

    pub fn moved(&mut self, t: &Touch) -> Vec<Do> {
        let screen = self.screen;
        match self.fingers.get(&t.touch).cloned() {
            Some(Finger::Drags { item, from, moved }) => {
                if !moved && t.x.hypot(t.y) <= TAP {
                    return Vec::new();
                }
                self.fingers.insert(t.touch, Finger::Drags { item, from, moved: true });
                if let Some(i) = self.layout.items.get_mut(item) {
                    (i.x, i.y) = (from.0 + t.x / screen.0, from.1 + t.y / screen.1);
                }
                self.keep_on_screen(item);
                vec![Do::Draw]
            }
            Some(Finger::Pulls { item, edge, before, from }) => {
                self.pull(item, edge, before, (t.x - from.0, t.y - from.1))
            }
            Some(Finger::Slides(s)) => self.slid(s, t),
            Some(Finger::Holds { item, .. }) => {
                let before = self.knobs.get(&item).copied();
                self.hold(t);
                let mut what = self.settle();
                if self.knobs.get(&item).copied() != before {
                    what.push(Do::Draw);
                }
                what
            }
            Some(Finger::Swipes { item, from }) => {
                let (x, y) = (t.x - from.0, t.y - from.1);
                if x.hypot(y) < SWIPE {
                    return Vec::new();
                }
                let way = if x.abs() > y.abs() {
                    if x < 0.0 { 1 } else { 3 }
                } else if y < 0.0 {
                    0
                } else {
                    2
                };
                // the finger may go on: the next swipe begins where this one ended
                self.fingers.insert(t.touch, Finger::Swipes { item, from: (t.x, t.y) });
                self.moments.push((vec![self.layout.items[item].keys[way].clone()], MOMENT));
                self.settle()
            }
            _ => Vec::new(),
        }
    }

    /// The whole of a control stays on the screen.
    fn keep_on_screen(&mut self, n: usize) {
        let Some((w, h)) = self.layout.items.get(n).map(|i| self.form(i)) else { return };
        let edge = ((w / 2.0 / self.screen.0).min(0.5), (h / 2.0 / self.screen.1).min(0.5));
        let i = &mut self.layout.items[n];
        (i.x, i.y) = (i.x.clamp(edge.0, 1.0 - edge.0), i.y.clamp(edge.1, 1.0 - edge.1));
    }

    /// Makes a control as large as the finger at its handle wants it. It grows to both sides, so its edge is where the finger is.
    fn pull(&mut self, n: usize, edge: Edge, before: Item, (x, y): (f64, f64)) -> Vec<Do> {
        let ((w, h), (sx, sy)) = (self.form(&before), Self::sides(&before));
        let (wide, high) = ((w + 2.0 * sx * x).max(1.0) / w, (h + 2.0 * sy * y).max(1.0) / h);
        let mut new = before.clone();
        match edge {
            Edge::Width => new.wide = (before.wide * wide).clamp(*STRETCH.start(), *STRETCH.end()),
            Edge::Height => new.tall = (before.tall * high).clamp(*STRETCH.start(), *STRETCH.end()),
            Edge::Both => new.size = (before.size * (wide * w + high * h) / (w + h)).clamp(SMALL, LARGE),
        }
        self.resize(|layout| {
            if let Some(i) = layout.items.get_mut(n) {
                *i = new;
            }
        })
    }

    /// Changes sizes, unless the controls would then take more of the screen than they may.
    fn resize(&mut self, how: impl FnOnce(&mut Layout)) -> Vec<Do> {
        let (before, room) = (self.layout.clone(), self.scale());
        how(&mut self.layout);
        if self.scale() < room.min(0.999) {
            self.layout = before;
        }
        for n in 0..self.layout.items.len() {
            self.keep_on_screen(n);
        }
        vec![Do::Draw]
    }

    /// The same for one control, for good.
    fn resize_one(&mut self, n: usize, how: impl FnOnce(&mut Item)) -> Vec<Do> {
        let mut what = self.resize(|layout| {
            if let Some(i) = layout.items.get_mut(n) {
                how(i);
            }
        });
        what.push(Do::Keep);
        what
    }

    pub fn up(&mut self, touch: u32) -> Vec<Do> {
        match self.fingers.remove(&touch) {
            Some(Finger::Holds { item, .. }) => {
                // a throttle stays where it was put
                if self.layout.items.get(item).is_some_and(|i| i.kind != Kind::Throttle) {
                    self.knobs.remove(&item);
                }
                let mut what = self.settle();
                what.push(Do::Draw);
                what
            }
            Some(Finger::Slides(s)) => self.slid_off(s),
            Some(Finger::Swipes { .. }) => vec![Do::Draw],
            Some(Finger::Drags { moved: true, .. } | Finger::Pulls { .. }) => vec![Do::Keep],
            Some(Finger::Taps(what)) => self.tapped(&what),
            _ => Vec::new(),
        }
    }

    /// The finger was taken away: keys go up, and nothing else happens.
    pub fn cancel(&mut self, touch: u32) -> Vec<Do> {
        match self.fingers.get(&touch) {
            Some(Finger::Taps(_)) => {
                self.fingers.remove(&touch);
                Vec::new()
            }
            Some(Finger::Slides(s)) => {
                let item = s.item;
                self.fingers.remove(&touch);
                self.others(item).for_each(|other| other.far = true);
                self.settle()
            }
            _ => self.up(touch),
        }
    }

    /// To another page. Nothing stays down.
    fn go(&mut self, page: Page) -> Vec<Do> {
        self.fingers.clear();
        self.stays.clear();
        self.moments.clear();
        self.knobs.clear();
        self.tapped = None;
        let mut what = self.settle();
        self.page = page;
        what.push(Do::Draw);
        what
    }

    fn tapped(&mut self, control: &str) -> Vec<Do> {
        // the page about a control, for which there may be none any more
        let (word, rest) = control.split_once(' ').unwrap_or((control, ""));
        match (word, self.page.clone()) {
            ("menu", Page::Hidden) => self.go(Page::Play),
            ("menu", Page::Play) => self.go(Page::Hidden),
            ("edit", Page::Play) => self.go(Page::Edit(None)),
            ("done", Page::Edit(_)) => self.go(Page::Play),
            ("add", Page::Edit(_)) => self.go(Page::Kinds(None)),
            ("kind", Page::Edit(Some(n))) => self.go(Page::Kinds(Some(n))),
            ("key", Page::Edit(Some(n))) => self.go(Page::Keys(n, 0, Set::Usual)),
            ("pad", Page::Edit(Some(n))) => self.go(Page::Pad(n)),
            ("icon", Page::Edit(Some(n))) => self.go(Page::Icons(n, 0)),
            ("look", Page::Edit(Some(n))) => self.go(Page::Looks(n)),
            ("size", Page::Edit(Some(n))) => self.go(Page::Size(n)),
            ("back", Page::Size(n)) => self.go(Page::Edit(Some(n))),
            ("smaller", Page::Size(n)) => self.resize_one(n, |i| i.size = (i.size - 8.0).max(SMALL)),
            ("larger", Page::Size(n)) => self.resize_one(n, |i| i.size = (i.size + 8.0).min(LARGE)),
            ("narrower", Page::Size(n)) => self.resize_one(n, |i| i.wide = (i.wide - 0.1).max(*STRETCH.start())),
            ("wider", Page::Size(n)) => self.resize_one(n, |i| i.wide = (i.wide + 0.1).min(*STRETCH.end())),
            ("lower", Page::Size(n)) => self.resize_one(n, |i| i.tall = (i.tall - 0.1).max(*STRETCH.start())),
            ("higher", Page::Size(n)) => self.resize_one(n, |i| i.tall = (i.tall + 0.1).min(*STRETCH.end())),
            ("reset", Page::Size(n)) => self.resize_one(n, |i| (i.size, i.wide, i.tall) = (i.kind.size(), 1.0, 1.0)),
            ("all-smaller" | "all-larger", Page::Size(_)) => {
                let by = if word == "all-larger" { 0.1 } else { -0.1 };
                let mut what =
                    self.resize(|l| l.all = (((l.all + by) * 10.0).round() / 10.0).clamp(*ALL.start(), *ALL.end()));
                what.push(Do::Keep);
                what
            }
            ("same", Page::Size(n)) => {
                let Some(one) = self.layout.items.get(n).cloned() else { return Vec::new() };
                let mut what = self.resize(|l| {
                    for i in l.items.iter_mut().filter(|i| i.kind == one.kind) {
                        (i.size, i.wide, i.tall) = (one.size, one.wide, one.tall);
                    }
                });
                what.push(Do::Keep);
                what
            }
            ("copy", Page::Edit(Some(n))) if self.has_room() => {
                let Some(mut new) = self.layout.items.get(n).cloned() else { return Vec::new() };
                // beside the first, towards the middle
                let (sx, _) = Self::sides(&new);
                new.x += sx * (self.form(&new).0 + 12.0) / self.screen.0;
                self.layout.items.push(new);
                let last = self.layout.items.len() - 1;
                self.keep_on_screen(last);
                let mut what = self.go(Page::Edit(Some(last)));
                what.push(Do::Keep);
                what
            }
            ("remove", Page::Edit(Some(n))) if n < self.layout.items.len() => {
                self.layout.items.remove(n);
                let mut what = self.go(Page::Edit(None));
                what.push(Do::Keep);
                what
            }
            ("back", Page::Kinds(which)) => self.go(Page::Edit(which)),
            ("back", Page::Keys(n, ..) | Page::Icons(n, _) | Page::Looks(n) | Page::Pad(n)) => {
                self.go(Page::Edit(Some(n)))
            }

            ("kind" | "name", Page::Kinds(which)) => {
                let ready = READY.iter().find(|(name, _)| *name == rest);
                let known = Kind::ALL.iter().find(|(_, name)| *name == rest).map(|(kind, _)| *kind);
                let Some(kind) = known.or(ready.map(|_| Kind::Round)) else { return Vec::new() };
                let n = match which {
                    Some(n) if n < self.layout.items.len() => {
                        self.layout.items[n].become_a(kind);
                        n
                    }
                    _ if self.has_room() => {
                        self.layout.items.push(Item::new(kind));
                        self.layout.items.len() - 1
                    }
                    _ => return Vec::new(),
                };
                if let Some((_, key)) = ready {
                    (self.layout.items[n].keys, self.layout.items[n].icon) = (vec![(*key).into()], None);
                }
                self.keep_on_screen(n);
                let mut what = self.go(Page::Edit(Some(n)));
                what.push(Do::Keep);
                what
            }

            ("other", Page::Keys(n, place, set)) => {
                let set = if set == Set::Usual { Set::Rarer } else { Set::Usual };
                self.go(Page::Keys(n, place, set))
            }
            ("mouse", Page::Keys(n, place, _)) => self.go(Page::Keys(n, place, Set::Mouse)),
            ("place", Page::Keys(n, _, set)) => match rest.parse() {
                Ok(place) => self.go(Page::Keys(n, place, set)),
                Err(_) => Vec::new(),
            },
            ("wasd", Page::Keys(n, ..)) => self.change(n, |i| i.keys = Kind::Stick.keys()),
            ("arrows", Page::Keys(n, ..)) => self.change(n, |i| i.keys = Kind::Cross.keys()),
            ("key", Page::Keys(n, place, _)) => self.change(n, |i| {
                if i.kind.places().is_empty() {
                    toggle(&mut i.keys, rest);
                } else if let Some(key) = i.keys.get_mut(place) {
                    *key = rest.into();
                }
            }),

            ("click", Page::Pad(n)) => {
                let Some(mut pad) = self.layout.items.get(n).map(|i| i.pad.clone()) else { return Vec::new() };
                let one = if rest == "left" { &mut pad.left } else { &mut pad.right };
                *one = !*one;
                // a pad with fewer buttons always has room
                if *one && !self.layout.has_room(1) {
                    return Vec::new();
                }
                self.change(n, |i| i.pad = pad)
            }
            ("side", Page::Pad(n)) => match Side::ALL.iter().find(|(_, name)| *name == rest) {
                Some((side, _)) => self.change(n, |i| i.pad.side = *side),
                None => Vec::new(),
            },
            ("tap" | "two", Page::Pad(n)) => match Tap::ALL.iter().find(|(_, name)| *name == rest) {
                Some((tap, _)) => self.change(n, |i| if word == "tap" { i.pad.tap = *tap } else { i.pad.two = *tap }),
                None => Vec::new(),
            },
            ("scroll", Page::Pad(n)) => self.change(n, |i| i.pad.scroll = !i.pad.scroll),
            ("follows", Page::Pad(n)) => self.change(n, |i| i.pad.follows = !i.pad.follows),
            ("slower" | "faster", Page::Pad(n)) => {
                let by = if word == "faster" { 0.2 } else { -0.2 };
                self.change(n, |i| {
                    i.pad.speed = (((i.pad.speed + by) * 10.0).round() / 10.0).clamp(*SPEED.start(), *SPEED.end());
                })
            }

            ("group", Page::Icons(n, _)) => match rest.parse() {
                Ok(group) if group < icons::groups().len() => self.go(Page::Icons(n, group)),
                _ => Vec::new(),
            },
            ("icon", Page::Icons(n, _)) => self.change(n, |i| i.icon = Icon::named(rest).map(|i| i.name().into())),

            ("style" | "name", Page::Looks(n)) => match STYLES.iter().find(|(_, name)| *name == rest) {
                Some((style, _)) => self.change(n, |i| i.style = *style),
                None => Vec::new(),
            },
            ("color", Page::Looks(n)) => match COLORS.iter().find(|(_, name)| *name == rest) {
                Some((color, _)) => self.change(n, |i| i.color = *color),
                None => Vec::new(),
            },
            ("way", Page::Looks(n)) => match Way::ALL.iter().find(|(_, name)| *name == rest) {
                Some((way, _)) => self.change(n, |i| i.way = *way),
                None => Vec::new(),
            },
            ("clearer", Page::Looks(_)) => self.stronger(-0.1),
            ("stronger", Page::Looks(_)) => self.stronger(0.1),
            _ => Vec::new(),
        }
    }

    /// All of the controls cover what is behind them more, or less.
    fn stronger(&mut self, by: f64) -> Vec<Do> {
        self.layout.opacity = (self.layout.opacity + by).clamp(0.2, 1.0);
        vec![Do::Draw, Do::Keep]
    }

    fn change(&mut self, n: usize, how: impl FnOnce(&mut Item)) -> Vec<Do> {
        match self.layout.items.get_mut(n) {
            Some(item) => how(item),
            None => return Vec::new(),
        }
        vec![Do::Draw, Do::Keep]
    }
}

/// Shift, Ctrl and Alt are added to the key or taken away; any other key takes the place of the one before.
fn toggle(keys: &mut Vec<String>, key: &str) {
    let modifier = |k: &str| matches!(k, "Shift" | "Ctrl" | "Alt");
    if modifier(key) {
        if keys.iter().any(|k| k == key) {
            // a control with no key at all would do nothing
            if keys.len() > 1 {
                keys.retain(|k| k != key);
            }
        } else {
            keys.insert(0, key.into());
        }
    } else {
        // only a modifier until now: it may have been meant alone, and stays with the new key
        keys.retain(|k| modifier(k));
        keys.push(key.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zohara_extension::Shape;

    fn at(control: &str, touch: u32, x: f64, y: f64) -> Touch {
        Touch { control: control.into(), touch, x, y }
    }

    fn press(key: &str) -> Do {
        Do::Press(key.into())
    }

    fn release(key: &str) -> Do {
        Do::Release(key.into())
    }

    /// Only what happens to keys.
    fn keys(what: Vec<Do>) -> Vec<Do> {
        what.into_iter().filter(|d| matches!(d, Do::Press(_) | Do::Release(_))).collect()
    }

    fn app() -> App {
        let mut app = App::new(Layout::default());
        app.may_use(true, true);
        app
    }

    /// One whose second control is this.
    fn with(kind: Kind, way: Way) -> App {
        let mut app = app();
        let at = &app.layout.items[1];
        app.layout.items[1] = Item { x: at.x, y: at.y, way, ..Item::new(kind) };
        app
    }

    #[track_caller]
    fn tap(app: &mut App, control: &str) -> Vec<Do> {
        assert!(app.controls().iter().any(|c| c.id == control), "{control} is not on the screen");
        app.down(&at(control, 0, 0.0, 0.0));
        app.up(0)
    }

    fn control(app: &App, id: &str) -> Control {
        app.controls().into_iter().find(|c| c.id == id).unwrap()
    }

    #[test]
    fn a_button_holds_its_key_as_long_as_the_finger_is_there() {
        let mut app = app();
        assert_eq!(app.down(&at("item-1", 3, 0.0, 0.0)), [press("Space"), Do::Draw]);
        assert_eq!(app.controls()[1].look, Look::Pressed);
        assert_eq!(app.moved(&at("item-1", 3, 300.0, 0.0)), [], "sliding off does not matter");
        assert!(!app.ticks());
        assert_eq!(app.up(3), [release("Space"), Do::Draw]);
        assert_eq!(app.controls()[1].look, Look::Plain);
    }

    #[test]
    fn a_stick_goes_eight_ways_and_its_knob_follows() {
        let mut app = app();
        assert_eq!(app.down(&at("item-0", 0, 2.0, 2.0)), [Do::Draw], "the middle is rest");
        assert_eq!(keys(app.moved(&at("item-0", 0, 5.0, -60.0))), [press("W")]);
        assert!(control(&app, "item-0").at.1 < -0.7);
        assert_eq!(keys(app.moved(&at("item-0", 0, 45.0, -45.0))), [press("D")], "W is still held");
        assert_eq!(app.moved(&at("item-0", 0, 45.1, -45.1)), [], "a tremble is no new picture");
        assert_eq!(keys(app.moved(&at("item-0", 0, 60.0, 0.0))), [release("W")]);
        assert_eq!(keys(app.moved(&at("item-0", 0, -60.0, 0.0))), [release("D"), press("A")]);
        assert_eq!(keys(app.moved(&at("item-0", 0, 0.0, 0.0))), [release("A")]);
        app.moved(&at("item-0", 0, -45.0, 45.0));
        assert_eq!(app.cancel(0), [release("S"), release("A"), Do::Draw]);
        assert_eq!(control(&app, "item-0").at, (0.0, 0.0));
    }

    #[test]
    fn two_fingers_and_the_same_key() {
        let mut app = app();
        app.layout.items[2].keys = vec!["Space".into()];
        app.down(&at("item-1", 0, 0.0, 0.0));
        app.down(&at("item-2", 1, 0.0, 0.0));
        assert_eq!(app.up(0), [Do::Draw], "the other finger holds it");
        assert_eq!(app.up(1), [release("Space"), Do::Draw]);
    }

    #[test]
    fn keys_together_go_up_backwards() {
        let mut app = app();
        app.layout.items[1].keys = vec!["Ctrl".into(), "C".into()];
        assert_eq!(app.down(&at("item-1", 0, 0.0, 0.0))[..2], [press("Ctrl"), press("C")]);
        assert_eq!(app.up(0)[..2], [release("C"), release("Ctrl")]);
        assert_eq!(app.controls()[1].label, "Ctrl+C");
    }

    #[test]
    fn a_switch_stays_until_the_next_touch() {
        let mut app = with(Kind::Switch, Way::Hold);
        assert_eq!(control(&app, "item-1").at.0, -1.0);
        assert_eq!(keys(tap(&mut app, "item-1")), []);
        assert_eq!(control(&app, "item-1").at.0, 1.0);
        assert_eq!(app.down, ["F"], "it is down without a finger");
        assert_eq!(keys(app.down(&at("item-1", 0, 0.0, 0.0))), [release("F")]);
        app.up(0);
        // hiding the controls lets go of what stays, too
        app.down(&at("item-1", 0, 0.0, 0.0));
        app.up(0);
        assert_eq!(keys(tap(&mut app, "menu")), [release("F")]);
    }

    #[test]
    fn a_button_that_repeats_and_one_that_presses_once() {
        let mut app = with(Kind::Hexagon, Way::Repeats);
        assert_eq!(keys(app.down(&at("item-1", 0, 0.0, 0.0))), [press("F")]);
        assert!(app.ticks());
        assert_eq!(app.tick(), [release("F")]);
        assert_eq!(app.tick(), [press("F")]);
        assert_eq!(keys(app.up(0)), [release("F")]);
        assert!(!app.ticks());

        let mut app = with(Kind::Round, Way::Once);
        assert_eq!(keys(app.down(&at("item-1", 0, 0.0, 0.0))), [press("F")]);
        assert_eq!(app.tick(), []);
        assert_eq!(app.tick(), [release("F")]);
        assert!(!app.ticks(), "however long the finger is there");
        assert_eq!(keys(app.up(0)), []);
    }

    #[test]
    fn swipes() {
        let mut app = with(Kind::Swipe, Way::Hold);
        app.down(&at("item-1", 0, 10.0, 0.0));
        assert_eq!(app.moved(&at("item-1", 0, 30.0, 0.0)), []);
        assert_eq!(app.moved(&at("item-1", 0, 50.0, 5.0)), [press("Right")]);
        assert_eq!((app.tick(), app.tick()), (vec![], vec![release("Right")]));
        assert_eq!(app.moved(&at("item-1", 0, 50.0, -40.0)), [press("Up")], "without lifting");
        app.up(0);
        app.tick();
        assert_eq!(app.tick(), [release("Up")], "also when the finger has gone");
    }

    #[test]
    fn a_throttle_stays_where_it_is_put() {
        let mut app = with(Kind::Throttle, Way::Hold);
        assert_eq!(keys(app.down(&at("item-1", 0, 0.0, -80.0))), [press("W")]);
        assert_eq!(keys(app.up(0)), []);
        assert!(control(&app, "item-1").at.1 < -0.5);
        assert_eq!(keys(app.down(&at("item-1", 0, 0.0, 0.0))), [release("W")]);
        assert_eq!(keys(app.moved(&at("item-1", 0, 0.0, 90.0))), [press("S")]);
    }

    #[test]
    fn the_other_kinds() {
        let mut app = with(Kind::KeyRow, Way::Hold);
        assert_eq!(keys(app.down(&at("item-1", 0, -100.0, 0.0))), [press("1")]);
        assert_eq!(keys(app.moved(&at("item-1", 0, 100.0, 0.0))), [release("1"), press("4")]);
        let mut app = with(Kind::Wheel, Way::Hold);
        assert_eq!(keys(app.down(&at("item-1", 0, 60.0, 0.0))), [press("D")]);
        assert!(control(&app, "item-1").at.0 > 0.7);
        let mut app = with(Kind::FourButtons, Way::Hold);
        assert_eq!(keys(app.down(&at("item-1", 0, 0.0, 50.0))), [press("Space")]);
        assert_eq!(control(&app, "item-1").parts.len(), 4);
    }

    #[test]
    fn the_whole_way_of_mapping_a_key() {
        let mut app = app();
        tap(&mut app, "edit");
        // nothing is pressed while editing
        assert_eq!(app.down(&at("item-3", 0, 0.0, 0.0)), [Do::Draw]);
        assert_eq!(app.up(0), []);
        assert_eq!(app.controls()[3].look, Look::Marked);
        tap(&mut app, "key");
        let mut choose = |key: &str, now: &[&str]| {
            assert_eq!(tap(&mut app, key), [Do::Draw, Do::Keep]);
            assert_eq!(app.layout.items[3].keys, now);
        };
        choose("key Q", &["Q"]);
        choose("key Shift", &["Shift", "Q"]);
        choose("key 1", &["Shift", "1"]);
        choose("key Shift", &["1"]);
        tap(&mut app, "other");
        tap(&mut app, "key F11");
        tap(&mut app, "back");
        tap(&mut app, "done");
        assert_eq!(app.down(&at("item-3", 0, 0.0, 0.0))[0], press("F11"));
    }

    #[test]
    fn each_way_of_a_stick_has_its_own_key() {
        let mut app = app();
        tap(&mut app, "edit");
        tap(&mut app, "item-0");
        tap(&mut app, "key");
        assert_eq!(control(&app, "place 1").label, "Left: A");
        tap(&mut app, "place 1");
        tap(&mut app, "key Q");
        assert_eq!(app.layout.items[0].keys, ["W", "Q", "S", "D"]);
        tap(&mut app, "arrows");
        assert_eq!(app.layout.items[0].keys, ["Up", "Left", "Down", "Right"]);
    }

    #[test]
    fn a_control_never_ends_up_without_a_key() {
        let mut keys = vec!["Shift".to_string()];
        toggle(&mut keys, "Shift");
        assert_eq!(keys, ["Shift"]);
    }

    #[test]
    fn choosing_a_kind_an_icon_and_a_look() {
        let mut app = app();
        tap(&mut app, "edit");
        tap(&mut app, "add");
        assert!(tap(&mut app, "kind Hexagon").contains(&Do::Keep));
        let n = app.layout.items.len() - 1;
        let id = format!("item-{n}");
        tap(&mut app, "icon");
        tap(&mut app, "group 2");
        tap(&mut app, "icon sword");
        tap(&mut app, "back");
        tap(&mut app, "look");
        tap(&mut app, "style Raised");
        tap(&mut app, "color red");
        tap(&mut app, "way Repeats");
        tap(&mut app, "back");
        let c = control(&app, &id);
        assert_eq!((c.shape, c.icon.unwrap().name()), (Shape::Hexagon, "sword"));
        assert_eq!((c.style, c.color, app.layout.items[n].way), (Style::Raised, Some(Color::Red), Way::Repeats));
        // another kind with the same key, and then one that needs others
        app.layout.items[n].keys = vec!["Q".into()];
        tap(&mut app, "kind");
        tap(&mut app, "name Shield");
        assert_eq!(app.layout.items[n].keys, ["Q"]);
        tap(&mut app, "kind");
        tap(&mut app, "kind Wheel");
        assert_eq!(app.layout.items[n].keys, ["A", "D"]);
        assert!(!app.controls().iter().any(|c| c.id == "icon"), "a wheel has no room for a picture");
        assert_eq!(app.layout.items.len(), n + 1);
    }

    #[test]
    fn moving_adding_and_removing() {
        let mut app = app();
        app.screen(1000.0, 500.0);
        tap(&mut app, "edit");
        app.down(&at("item-3", 0, 3.0, 0.0));
        assert_eq!(app.moved(&at("item-3", 0, 6.0, 0.0)), [], "a finger is never quite still");
        app.moved(&at("item-3", 0, -300.0, 5000.0));
        assert_eq!(app.up(0), [Do::Keep]);
        let moved = &app.layout.items[3];
        assert!((moved.x - 0.56).abs() < 1e-9 && (moved.y - (1.0 - 34.0 / 500.0)).abs() < 1e-9, "{moved:?}");
        let before = app.layout.items.len();
        tap(&mut app, "add");
        tap(&mut app, "kind Round");
        assert_eq!(app.layout.items.len(), before + 1);
        tap(&mut app, "remove");
        assert_eq!(app.layout.items.len(), before);
        assert!(!app.controls().iter().any(|c| c.id == "remove"), "nothing is chosen any more");
    }

    #[test]
    fn pulling_at_the_handles() {
        let mut app = app();
        app.screen(1000.0, 500.0);
        // a round one on the left half, high up: its handles are to the right and below
        app.layout.items = vec![Item { x: 0.3, y: 0.4, size: 100.0, ..Item::new(Kind::Round) }];
        app.go(Page::Edit(Some(0)));
        let right = control(&app, "pull width").place((1000.0, 500.0));
        assert!(right.0 >= 350.0 && right.0 < 360.0, "{right:?}");
        app.down(&at("pull width", 0, 5.0, 0.0));
        app.moved(&at("pull width", 0, 25.0, 40.0));
        assert_eq!(
            (control(&app, "item-0").w, control(&app, "item-0").h),
            (140.0, 100.0),
            "the edge follows the finger"
        );
        assert_eq!(app.up(0), [Do::Keep]);
        app.down(&at("pull height", 0, 0.0, 0.0));
        app.moved(&at("pull height", 0, 0.0, -10.0));
        app.up(0);
        assert_eq!((control(&app, "item-0").w.round(), control(&app, "item-0").h.round()), (140.0, 80.0));
        app.down(&at("pull both", 0, 0.0, 0.0));
        app.moved(&at("pull both", 0, 70.0, 40.0));
        app.up(0);
        assert_eq!((control(&app, "item-0").w.round(), control(&app, "item-0").h.round()), (280.0, 160.0));
        app.down(&at("pull both", 0, 0.0, 0.0));
        app.moved(&at("pull both", 0, -900.0, -900.0));
        app.up(0);
        assert_eq!(app.layout.items[0].size, SMALL, "never so small that it is lost");
        // on the other half the handles are on the other sides
        app.layout.items[0] = Item { x: 0.9, y: 0.9, size: 80.0, ..Item::new(Kind::Round) };
        app.down(&at("pull width", 0, 0.0, 0.0));
        app.moved(&at("pull width", 0, -20.0, 0.0));
        assert_eq!(control(&app, "item-0").w.round(), 120.0);
    }

    #[test]
    fn the_page_about_sizes() {
        let mut app = app();
        tap(&mut app, "edit");
        tap(&mut app, "item-3");
        tap(&mut app, "size");
        let form = |app: &App, n: usize| {
            let c = control(app, &format!("item-{n}"));
            (c.w.round(), c.h.round())
        };
        assert_eq!((form(&app, 3), control(&app, "now").label.as_str()), ((68.0, 68.0), "68 x 68"));
        tap(&mut app, "wider");
        tap(&mut app, "lower");
        assert_eq!(form(&app, 3), (75.0, 61.0));
        assert!(tap(&mut app, "same").contains(&Do::Keep));
        assert_eq!((form(&app, 1), form(&app, 0)), ((75.0, 61.0), (150.0, 150.0)), "a stick is another kind");
        tap(&mut app, "reset");
        tap(&mut app, "larger");
        assert_eq!(form(&app, 3), (80.0, 80.0));
        tap(&mut app, "all-larger");
        tap(&mut app, "all-larger");
        assert_eq!((form(&app, 3), form(&app, 0)), ((96.0, 96.0), (180.0, 180.0)));
        // as large as there is room for, and no further
        for _ in 0..20 {
            tap(&mut app, "all-larger");
            check(&app);
        }
        assert_eq!(app.scale(), 1.0);
        for _ in 0..30 {
            tap(&mut app, "all-smaller");
        }
        assert_eq!(app.layout.all, 0.5);
        tap(&mut app, "back");
        tap(&mut app, "copy");
        assert_eq!(app.layout.items.len(), 8);
        assert_eq!(app.layout.items[7].keys, app.layout.items[3].keys);
        assert!(app.layout.items[7].x < app.layout.items[3].x);
    }

    #[test]
    fn hiding_lets_go_of_everything() {
        let mut app = app();
        app.down(&at("item-1", 5, 0.0, 0.0));
        app.down(&at("menu", 6, 0.0, 0.0));
        assert_eq!(app.up(6), [release("Space"), Do::Draw]);
        assert_eq!(app.controls().len(), 1);
        assert_eq!(app.up(5), [], "that finger is forgotten");
        tap(&mut app, "menu");
        assert!(app.controls().len() > 5);
    }

    fn trackpad() -> App {
        with(Kind::Trackpad, Way::Hold)
    }

    fn clicks(app: &mut App) -> Vec<Do> {
        (0..=MOMENT).flat_map(|_| app.tick()).collect()
    }

    #[test]
    fn a_trackpad_moves_the_pointer_and_taps_click() {
        let mut app = trackpad();
        assert_eq!(app.down(&at("item-1", 0, 10.0, 10.0)), [Do::Draw]);
        assert_eq!(app.moved(&at("item-1", 0, 12.0, 10.0)), [], "a tremble");
        assert_eq!(app.moved(&at("item-1", 0, 20.0, 10.0)), [], "no jump at the beginning");
        assert_eq!(app.moved(&at("item-1", 0, 30.0, 5.0)), [Do::Move(16.0, -8.0)]);
        assert_eq!(app.up(0), [], "that was no tap");
        assert!(!app.ticks() || app.tick().is_empty());

        app.down(&at("item-1", 0, 10.0, 10.0));
        assert!(app.ticks());
        assert_eq!(app.up(0), [press("Left click")]);
        assert_eq!(clicks(&mut app), [release("Left click")]);
        // one that stays too long
        for _ in 0..9 {
            app.tick();
        }
        app.down(&at("item-1", 0, 10.0, 10.0));
        for _ in 0..9 {
            app.tick();
        }
        assert_eq!(app.up(0), []);
        assert!(!app.ticks(), "and then the clock is not needed");
        app.down(&at("item-1", 0, 10.0, 10.0));
        assert_eq!(app.cancel(0), [], "taken away is not tapped");
    }

    #[test]
    fn a_tap_and_a_slide_drag() {
        let mut app = trackpad();
        app.down(&at("item-1", 0, 0.0, 0.0));
        app.up(0);
        assert_eq!(clicks(&mut app), [release("Left click")]);
        app.down(&at("item-1", 0, 0.0, 0.0));
        assert_eq!(app.moved(&at("item-1", 0, 20.0, 0.0)), [press("Left click")]);
        assert_eq!(app.moved(&at("item-1", 0, 30.0, 0.0)), [Do::Move(16.0, 0.0)]);
        assert_eq!(app.up(0), [release("Left click")]);
    }

    #[test]
    fn two_fingers_on_a_trackpad() {
        let mut app = trackpad();
        app.down(&at("item-1", 0, -30.0, 0.0));
        app.down(&at("item-1", 1, 30.0, 0.0));
        assert_eq!(app.up(0), []);
        assert_eq!(app.up(1), [press("Right click")]);
        assert_eq!(clicks(&mut app), [release("Right click")]);
        app.down(&at("item-1", 0, -30.0, 0.0));
        app.down(&at("item-1", 1, 30.0, 0.0));
        let slide = |app: &mut App| -> Vec<Do> {
            (1..=6)
                .flat_map(|n| {
                    let y = f64::from(n) * 10.0;
                    let mut what = app.moved(&at("item-1", 0, -30.0, y));
                    what.extend(app.moved(&at("item-1", 1, 30.0, y)));
                    what
                })
                .collect()
        };
        assert_eq!(slide(&mut app), [Do::Scroll(0, -1), Do::Scroll(0, -1)], "the page follows, and the pointer stays");
        app.up(0);
        assert_eq!(app.moved(&at("item-1", 1, 30.0, 200.0)), [], "the one that is left does nothing");
        assert_eq!(app.up(1), []);
        app.layout.items[1].pad.follows = false;
        // right after a tap, too: that is no dragging
        app.down(&at("item-1", 0, -30.0, 0.0));
        app.up(0);
        clicks(&mut app);
        app.down(&at("item-1", 0, -30.0, 0.0));
        app.down(&at("item-1", 1, 30.0, 0.0));
        assert_eq!(slide(&mut app)[0], Do::Scroll(0, 1));
    }

    #[test]
    fn each_trackpad_is_set_by_itself() {
        let mut app = app();
        tap(&mut app, "edit");
        for _ in 0..2 {
            tap(&mut app, "add");
            tap(&mut app, "kind Trackpad");
        }
        let (a, b) = (app.layout.items.len() - 2, app.layout.items.len() - 1);
        assert_eq!(app.page, Page::Edit(Some(b)));
        tap(&mut app, "pad");
        for one in ["click left", "side Above", "tap Right click", "two Nothing", "scroll", "faster", "faster"] {
            assert_eq!(tap(&mut app, one), [Do::Draw, Do::Keep], "{one}");
        }
        assert_eq!(control(&app, "now").label, "Speed 2.0");
        tap(&mut app, "back");
        tap(&mut app, "done");
        let count = |app: &App, n: usize| {
            app.controls()
                .iter()
                .filter(|c| c.id == format!("item-{n}") || c.id.starts_with(&format!("item-{n} ")))
                .count()
        };
        assert_eq!((count(&app, a), count(&app, b)), (3, 2), "one has both clicks, the other only the right one");
        assert_eq!(app.down(&at(&format!("item-{b} 1"), 0, 0.0, 0.0))[0], press("Right click"));
        assert_eq!(control(&app, &format!("item-{b} 1")).look, Look::Pressed);
        // held with one finger while another moves: that drags
        app.down(&at(&format!("item-{b}"), 1, 0.0, 0.0));
        app.moved(&at(&format!("item-{b}"), 1, 10.0, 0.0));
        assert_eq!(app.moved(&at(&format!("item-{b}"), 1, 20.0, 0.0)), [Do::Move(20.0, 0.0)]);
        assert_eq!(app.up(0)[0], release("Right click"));
        assert_eq!(app.down(&at(&format!("item-{a} 1"), 0, 0.0, 0.0))[0], press("Left click"));
    }

    #[test]
    fn clicks_as_buttons_of_their_own() {
        let mut app = app();
        tap(&mut app, "edit");
        tap(&mut app, "add");
        tap(&mut app, "kind Right button");
        let n = app.layout.items.len() - 1;
        assert_eq!(control(&app, &format!("item-{n}")).icon.unwrap().name(), "mouse-right");
        // and any other button can have one, with a key if you like
        tap(&mut app, "item-3");
        tap(&mut app, "key");
        tap(&mut app, "key Ctrl");
        tap(&mut app, "mouse");
        tap(&mut app, "key Left click");
        assert_eq!(app.layout.items[3].keys, ["Ctrl", "Left click"]);
        tap(&mut app, "back");
        tap(&mut app, "done");
        assert_eq!(app.down(&at(&format!("item-{n}"), 0, 0.0, 0.0))[0], press("Right click"));
        // the permission for the mouse goes, and that for keys stays
        app.down(&at("item-1", 1, 0.0, 0.0));
        assert_eq!(app.may_use(true, false), [release("Space"), Do::Draw]);
        assert!(app.controls().iter().any(|c| c.label == "Mouse is off"));
    }

    #[test]
    fn it_says_when_keys_are_off() {
        let mut app = with(Kind::Switch, Way::Hold);
        tap(&mut app, "item-1");
        app.may_use(false, true);
        assert!(app.controls().iter().any(|c| c.label == "Keys are off"));
        assert_eq!(control(&app, "item-1").at.0, -1.0, "it does not look as if it held something");
        assert_eq!(keys(app.up(7)), []);
    }

    /// Every page is one that Zohara takes, and nothing on a page to choose from lies on something else there.
    #[track_caller]
    fn check(app: &App) {
        let (w, h) = app.screen;
        let json = serde_json::json!({ "controls": app.controls() });
        let scene: zohara_extension::Scene = serde_json::from_value(json).unwrap();
        assert_eq!(scene.check(Some((w, h))), Ok(()), "{w}x{h} {:?}", app.page);
        if matches!(app.page, Page::Play | Page::Edit(_) | Page::Size(_)) {
            return;
        }
        let places: Vec<_> = scene.controls.iter().map(|c| (c.id.clone(), c.place((w, h)))).collect();
        for (n, (one, a)) in places.iter().enumerate() {
            for (other, b) in &places[..n] {
                let apart = a.0 + a.2 <= b.0 + 0.5
                    || b.0 + b.2 <= a.0 + 0.5
                    || a.1 + a.3 <= b.1 + 0.5
                    || b.1 + b.3 <= a.1 + 0.5;
                assert!(apart, "{w}x{h} {:?}: {one} {a:?} and {other} {b:?}", app.page);
            }
        }
    }

    #[test]
    fn every_page_is_one_that_zohara_takes() {
        // from a small phone-like screen to a large one, and one that stands
        for (w, h) in [(800.0, 480.0), (1280.0, 720.0), (1366.0, 768.0), (3840.0, 2160.0), (800.0, 1280.0)] {
            let mut app = app();
            app.screen(w, h);
            check(&app);
            tap(&mut app, "edit");
            tap(&mut app, "add");
            check(&app);
            tap(&mut app, "back");
            for (n, (kind, _)) in Kind::ALL.iter().enumerate() {
                app.layout.items[1].become_a(*kind);
                app.keep_on_screen(1);
                tap(&mut app, "item-1");
                check(&app);
                if *kind == Kind::Trackpad {
                    tap(&mut app, "pad");
                    check(&app);
                    tap(&mut app, "back");
                    continue;
                }
                tap(&mut app, "key");
                check(&app);
                assert!(app.controls().iter().any(|c| c.id == "key Right"), "the last key is there");
                tap(&mut app, "other");
                check(&app);
                tap(&mut app, "mouse");
                check(&app);
                for (key, ..) in ACTS {
                    tap(&mut app, &format!("key {key}"));
                    check(&app);
                }
                tap(&mut app, "back");
                check(&app);
                tap(&mut app, "look");
                check(&app);
                tap(&mut app, "back");
                if n < icons::groups().len() {
                    app.go(Page::Icons(1, n));
                    check(&app);
                    app.go(Page::Edit(Some(1)));
                }
            }
            // as many trackpads as there may be
            app.layout.items.clear();
            while app.has_room() {
                app.layout.items.push(Item::new(Kind::Trackpad));
            }
            app.go(Page::Edit(Some(0)));
            check(&app);
            // as many of the largest as there may be
            app.layout.items = vec![Item { size: LARGE, ..Item::new(Kind::KeyRow) }; MOST];
            check(&app);
            app.go(Page::Edit(Some(0)));
            check(&app);
            app.go(Page::Size(0));
            check(&app);
        }
    }

    #[test]
    fn every_key_offered_can_be_pressed() {
        for key in USUAL.iter().chain(&RARER).flat_map(|r| r.iter()) {
            assert!(zohara_extension::keys::code(key).is_some(), "{key}");
            assert!(short(key).chars().count() <= 5, "{key}");
        }
        assert!(ACTS.iter().all(|(name, ..)| short(name).chars().count() <= 5));
    }
}
