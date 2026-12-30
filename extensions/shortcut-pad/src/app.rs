//! What a touch does. Touches go in; keys and controls to show come out, so that all of it can be tested without a screen or a clock.

use std::collections::{BTreeMap, BTreeSet};

use zohara_extension::{Control, Icon, Look, Shape, Touch, icons};
use zohara_extension_pages::{
    COLORS, Choices, Grid, Held, RARER, STYLES, USUAL, Way, bar, colors, is_the_systems, keyboard, make_room, marked,
    pictures, table, toggle,
};

use crate::pad::{Button, Form, Layout, MOST_ACROSS, MOST_BUTTONS, MOST_PADS, OPACITY, Pad, Place, SIZE};
use crate::ready::{GROUPS, PADS, Ready};

/// A finger that moves less than this has tapped.
const TAP: f64 = 10.0;
/// How many ticks a key is down that is only pressed for a moment.
const MOMENT: u32 = 2;
/// How many ticks a button has to be held before it repeats, and how many there are from one time to the next.
const PATIENCE: u32 = 10;
const AGAIN: u32 = 3;
/// How many ticks the handle has to be held for the pad to be changed.
const LONG: u32 = 15;
/// The part of the screen that the pads may cover. Zohara allows a little more, and the buttons for changing them need some.
const COVER: f64 = 0.29;
const NAME: usize = 12;

const LETTERS: [&[&str]; 5] = [
    &["1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "Backspace"],
    &["Q", "W", "E", "R", "T", "Y", "U", "I", "O", "P"],
    &["A", "S", "D", "F", "G", "H", "J", "K", "L"],
    &["Z", "X", "C", "V", "B", "N", "M", "-", ".", "/"],
    &["Space"],
];

#[derive(Debug, Clone, PartialEq)]
pub enum Do {
    Press(String),
    Release(String),
    /// The controls look different now.
    Draw,
    /// The layout changed for good.
    Keep,
}

#[derive(Debug, Clone, PartialEq)]
enum Page {
    Use,
    /// Buttons and pads can be moved; the button that was tapped last can be changed.
    Edit(usize, Option<usize>),
    /// Which shortcuts are on the pad, from which group.
    Add(usize, usize),
    /// The keys of a button: whether the rarer ones are shown, and whether Zohara keeps those that were chosen last.
    Keys(usize, usize, bool, bool),
    Name(usize, usize),
    /// Which picture is on it, from which group.
    Pictures(usize, usize, usize),
    /// Its colour, and what a touch does.
    Look(usize, usize),
    /// Everything about the pad itself.
    Pad(usize),
    /// What a new pad begins with, and the one to go back to.
    New(usize),
}

/// What a finger is doing.
#[derive(Debug, Clone, PartialEq)]
enum Finger {
    /// On a button, and for how many ticks.
    Uses { pad: usize, button: usize, age: u32 },
    /// On a handle: where that was, where the finger went down on it, and for how many ticks.
    Holds { pad: usize, start: (f64, f64), from: (f64, f64), moved: bool, age: u32 },
    /// Has a button to put it somewhere else. `at` is where that is now.
    Moves { pad: usize, button: usize, start: (f64, f64), from: (f64, f64), at: Option<(f64, f64)> },
    /// Something that happens when it lifts.
    Taps(String),
}

pub struct App {
    pub layout: Layout,
    page: Page,
    fingers: BTreeMap<u32, Finger>,
    /// The buttons that keep their keys down without a finger.
    stays: BTreeSet<(usize, usize)>,
    /// Keys that are down for a moment, and for how many more ticks.
    moments: Vec<(Vec<String>, u32)>,
    down: Held,
    screen: (f64, f64),
    may_press: bool,
}

/// Two numbers after a word, as in `button 0 3`.
fn numbers(text: &str) -> Option<(usize, usize)> {
    let (a, b) = text.split_once(' ')?;
    Some((a.parse().ok()?, b.parse().ok()?))
}

/// Whether this is still the shortcut that was ready to be added.
fn is(button: &Button, ready: &Ready) -> bool {
    button.name == ready.0 && button.keys == ready.1
}

impl App {
    pub fn new(layout: Layout) -> Self {
        Self {
            layout,
            page: Page::Use,
            fingers: BTreeMap::new(),
            stays: BTreeSet::new(),
            moments: Vec::new(),
            down: Held::default(),
            screen: (1280.0, 720.0),
            may_press: false,
        }
    }

    pub fn screen(&mut self, w: f64, h: f64) -> Vec<Do> {
        self.screen = (w, h);
        vec![Do::Draw]
    }

    /// Whether Settings lets it press keys, and this desktop can.
    pub fn may_press(&mut self, may: bool) -> Vec<Do> {
        if self.may_press && !may {
            self.stays.clear();
            self.moments.clear();
            self.fingers.retain(|_, f| !matches!(f, Finger::Uses { .. }));
            // Zohara has let go of them already
            self.settle();
        }
        self.may_press = may;
        vec![Do::Draw]
    }

    /// How large the pads are, as a part of their size: all of it, but on a screen that has no room for them.
    fn scale(&self) -> f64 {
        let covered: f64 = self.layout.pads.iter().map(Pad::covers).sum();
        (self.screen.0 * self.screen.1 * COVER / covered.max(1.0)).sqrt().min(1.0)
    }

    fn put(&self, id: &str, at: Place) -> Control {
        let part = |at: f64, all: f64| (at / all).clamp(0.0, 1.0);
        Control::square(id, part(at.x, self.screen.0), part(at.y, self.screen.1), at.w.min(400.0), at.h.min(400.0))
    }

    /// Every control on the screen now.
    pub fn controls(&self) -> Vec<Control> {
        match self.page {
            Page::Use => (0..self.layout.pads.len()).flat_map(|n| self.pad(n)).collect(),
            Page::Edit(pad, chosen) => self.edit(pad, chosen),
            Page::Add(pad, group) => self.add(pad, group),
            Page::Keys(pad, n, rarer, refused) => self.keys(pad, n, rarer, refused),
            Page::Name(pad, n) => self.name(pad, n),
            Page::Pictures(pad, n, group) => {
                let chosen = self.button(pad, n).and_then(|b| b.icon.as_deref());
                pictures(self.screen, chosen, group)
            }
            Page::Look(pad, n) => self.look(pad, n),
            Page::Pad(pad) => self.about(pad),
            Page::New(_) => self.new_pad(),
        }
    }

    fn button(&self, pad: usize, n: usize) -> Option<&Button> {
        self.layout.pads.get(pad)?.buttons.get(n)
    }

    /// One pad as it is used, or while it is changed.
    fn pad(&self, n: usize) -> Vec<Control> {
        let (pad, uses) = (&self.layout.pads[n], self.page == Page::Use);
        let picture = |c: Control, icon: &str| Icon::named(icon).map_or(c.clone(), |i| c.icon(i));
        let held = self.fingers.values().any(|f| matches!(f, Finger::Holds { pad, .. } if *pad == n));
        let handle = |at: Place, shape: Shape| {
            let c = self.put(&format!("handle {n}"), at).shape(shape).style(pad.style, None).opacity(pad.opacity);
            picture(c, "grid-dots").look(if held { Look::Pressed } else { Look::Plain })
        };
        if uses && (pad.folded || !self.may_press) {
            let at = pad.folded(self.screen, self.scale());
            let handle = handle(at, Shape::Circle);
            if self.may_press {
                return vec![handle];
            }
            let side = if at.x > self.screen.0 / 2.0 { -1.0 } else { 1.0 };
            let why = Place { x: at.x + side * (at.w / 2.0 + 62.0), w: 112.0, h: 34.0, ..at };
            return vec![
                handle.look(Look::Warning),
                self.put(&format!("why {n}"), why).label("Keys are off").look(Look::Warning).opacity(0.8),
            ];
        }
        let places = pad.places(self.screen, self.scale());
        let mut all = vec![handle(places.handle, Shape::Pill)];
        if pad.changes || !uses {
            let c = self.put(&format!("change {n}"), places.end).shape(Shape::Pill).style(pad.style, None);
            all.push(picture(c, if uses { "pencil" } else { "check" }).opacity(pad.opacity));
        }
        let dragged = self.fingers.values().find_map(|f| match f {
            Finger::Moves { pad, button, at: Some(at), .. } if *pad == n => Some((*button, *at)),
            _ => None,
        });
        let mut last = None;
        for (i, (button, place)) in pad.buttons.iter().zip(places.buttons).enumerate() {
            let used = |f: &Finger| matches!(f, Finger::Uses { pad, button, .. } if (*pad, *button) == (n, i));
            let mut c = self.put(&format!("button {n} {i}"), place).shape(pad.shape()).style(pad.style, button.color);
            c = match button.icon.as_deref().and_then(Icon::named).filter(|_| !pad.names) {
                Some(icon) => c.icon(icon),
                None => c.label(&button.label()),
            };
            c = c.opacity(pad.opacity).look(if self.page == Page::Edit(n, Some(i)) {
                Look::Marked
            } else if self.stays.contains(&(n, i)) || self.fingers.values().any(used) {
                Look::Pressed
            } else {
                Look::Plain
            });
            match dragged.filter(|(which, _)| *which == i) {
                Some((_, (x, y))) => {
                    let at = self.put("", Place { x, y, ..place });
                    (c.x, c.y) = (at.x, at.y);
                    last = Some(c);
                }
                None => all.push(c),
            }
        }
        // above the others
        all.extend(last);
        all
    }

    fn edit(&self, n: usize, chosen: Option<usize>) -> Vec<Control> {
        let mut all: Vec<Control> = (0..self.layout.pads.len()).flat_map(|n| self.pad(n)).collect();
        let moves = |f: &Finger| matches!(f, Finger::Holds { moved: true, .. } | Finger::Moves { at: Some(_), .. });
        // nothing is in the way of what is being moved
        if self.fingers.values().any(moves) {
            return all;
        }
        let mut first = vec![("pad", "Pad", 80.0, Look::Plain), ("done", "Done", 80.0, Look::Pressed)];
        if self.layout.has_room() || self.layout.pads.get(n).is_some_and(|p| !p.buttons.is_empty()) {
            first.insert(0, ("add", "Shortcuts", 104.0, Look::Plain));
        }
        let second = [
            ("keys", "Keys", 70.0, Look::Marked),
            ("name", "Name", 70.0, Look::Marked),
            ("picture", "Picture", 80.0, Look::Marked),
            ("look", "Look", 70.0, Look::Marked),
            ("remove", "Remove", 88.0, Look::Warning),
        ];
        // at the top, or at the bottom if a pad is there
        let (w, h) = self.screen;
        let above = |c: &Control| {
            let (left, top, width, _) = c.place(self.screen);
            top < 98.0 && left < w / 2.0 + 215.0 && left + width > w / 2.0 - 215.0
        };
        let rows = if all.iter().any(above) { (h - 73.0, h - 27.0) } else { (27.0, 73.0) };
        all.extend(bar(self.screen, rows.0, &first));
        if chosen.is_some_and(|b| self.button(n, b).is_some()) {
            all.extend(bar(self.screen, rows.1, &second));
        }
        all
    }

    /// Pictures with their names below, six next to each other.
    fn add(&self, n: usize, group: usize) -> Vec<Control> {
        let Some(pad) = self.layout.pads.get(n) else { return Vec::new() };
        let mut top = vec![("back", "Back", 90.0, Look::Pressed)];
        if self.layout.has_room() {
            top.push(("own", "Own keys", 104.0, Look::Plain));
        }
        let mut all = bar(self.screen, 27.0, &top);
        let ids: Vec<String> = (0..GROUPS.len()).map(|i| format!("group {i}")).collect();
        let tabs: Vec<_> = ids
            .iter()
            .zip(&GROUPS)
            .enumerate()
            .map(|(i, (id, g))| (id.as_str(), g.0, 92.0, marked(i == group)))
            .collect();
        all.extend(bar(self.screen, 73.0, &tabs));
        const UNDER: f64 = 24.0;
        let top = 100.0;
        let cell = (((self.screen.0 - 16.0) / 6.0).min(150.0), ((self.screen.1 - top - 8.0) / 3.0).min(140.0));
        let grid = Grid { screen: self.screen, across: 6, cell, top };
        let size = (cell.0 - 16.0).min(cell.1 - UNDER - 14.0).min(72.0);
        for (i, ready) in GROUPS[group].1.iter().enumerate() {
            let (x, y) = grid.at(i);
            let look = marked(pad.buttons.iter().any(|b| is(b, ready)));
            let up = (UNDER / 2.0 + 2.0) / self.screen.1;
            let c = Control::square(&format!("ready {i}"), x, y - up, size, size).look(look).opacity(0.9);
            all.push(match Icon::named(ready.2) {
                Some(icon) => c.icon(icon),
                None => c.label(ready.0),
            });
            let under = y + (size / 2.0 + 2.0) / self.screen.1;
            let c = Control::square(&format!("called {i}"), x, under, (cell.0 - 12.0).min(108.0), UNDER);
            all.push(c.label(ready.0).look(look).opacity(0.9));
        }
        make_room(&mut all, self.screen, "ready ");
        all
    }

    fn keys(&self, pad: usize, n: usize, rarer: bool, refused: bool) -> Vec<Control> {
        let Some(button) = self.button(pad, n) else { return Vec::new() };
        let now = Button { name: String::new(), ..button.clone() }.label();
        let other = if rarer { "Usual keys" } else { "More keys" };
        let mut top = vec![
            ("back", "Back", 90.0, Look::Pressed),
            ("other", other, 104.0, Look::Plain),
            ("now", now.as_str(), 130.0, Look::Plain),
        ];
        if refused {
            top.push(("refused", "Zohara's own", 120.0, Look::Warning));
        }
        let mut all = bar(self.screen, 27.0, &top);
        let is_chosen = |key: &str| button.keys.iter().any(|k| k == key);
        all.extend(keyboard(self.screen, if rarer { &RARER } else { &USUAL }, is_chosen));
        all
    }

    fn name(&self, pad: usize, n: usize) -> Vec<Control> {
        let Some(button) = self.button(pad, n) else { return Vec::new() };
        let top = [
            ("back", "Back", 90.0, Look::Pressed),
            ("now", button.name.as_str(), 200.0, Look::Marked),
            ("clear", "Clear", 80.0, Look::Plain),
        ];
        let mut all = bar(self.screen, 27.0, &top);
        all.extend(keyboard(self.screen, &LETTERS, |_| false));
        // the only key in its row
        if let Some(space) = all.last_mut() {
            (space.x, space.w) = (0.5, (space.w * 5.0).min(400.0));
        }
        all
    }

    fn look(&self, pad: usize, n: usize) -> Vec<Control> {
        let Some(button) = self.button(pad, n) else { return Vec::new() };
        let mut all = bar(self.screen, 27.0, &[("back", "Back", 90.0, Look::Pressed)]);
        all.extend(colors(self.screen, 0.36, button.color));
        let ways = Way::ALL.map(|(way, name)| (format!("way {name}"), name, marked(button.way == way)));
        let row: Vec<_> = ways.iter().map(|(id, name, look)| (id.as_str(), *name, 112.0, *look)).collect();
        all.extend(bar(self.screen, self.screen.1 * 0.58, &row));
        all
    }

    fn about(&self, n: usize) -> Vec<Control> {
        let Some(pad) = self.layout.pads.get(n) else { return Vec::new() };
        let mut top = vec![("back", "Back", 90.0, Look::Pressed)];
        if self.layout.pads.len() < MOST_PADS {
            top.push(("new", "New pad", 100.0, Look::Plain));
        }
        if self.layout.pads.len() > 1 {
            top.push(("remove", "Remove pad", 112.0, Look::Warning));
        }
        let mut all = bar(self.screen, 27.0, &top);
        let steps = |less: (&str, &str), now: String, more: (&str, &str)| -> Choices {
            let one = |(id, name): (&str, &str)| (id.to_string(), name.to_string(), Look::Plain);
            vec![one(less), (format!("now {}", less.0), now, Look::Plain), one(more)]
        };
        let two = |word: &str, no: &str, yes: &str, now: bool| -> Choices {
            vec![(format!("{word} no"), no.into(), marked(!now)), (format!("{word} yes"), yes.into(), marked(now))]
        };
        let forms = Form::ALL.map(|(f, name)| (format!("form {name}"), name.to_string(), marked(f == pad.form)));
        let styles = STYLES.map(|(s, name)| (format!("style {name}"), name.to_string(), marked(s == pad.style)));
        let strength = format!("{:.0}%", pad.opacity * 100.0);
        let rows = [
            ("Size", steps(("smaller", "Smaller"), format!("{:.0}", pad.size), ("larger", "Larger"))),
            ("Side by side", steps(("fewer", "Fewer"), pad.across.to_string(), ("more", "More"))),
            ("Shown as", two("names", "Pictures", "Names", pad.names)),
            ("Form", forms.to_vec()),
            ("Style", styles.to_vec()),
            ("Strength", steps(("clearer", "Clearer"), strength, ("stronger", "Stronger"))),
            ("After a tap", two("folds", "Stay open", "Fold up", pad.folds)),
            ("Pencil", two("changes", "Hidden", "Shown", pad.changes)),
        ];
        all.extend(table(self.screen, &rows));
        all
    }

    fn new_pad(&self) -> Vec<Control> {
        const ICON: f64 = 38.0;
        let mut all = bar(self.screen, 27.0, &[("back", "Back", 90.0, Look::Pressed)]);
        let step = ((self.screen.1 - 70.0) / PADS.len() as f64).min(76.0);
        for (i, (name, buttons)) in PADS.iter().enumerate() {
            let y = 62.0 + step * (i as f64 + 0.5);
            // all of them begin at the same place, with room for the longest
            let left = self.screen.0 / 2.0 - 245.0;
            let at = |x: f64, w: f64| Place { x: left + x, y, w, h: ICON };
            all.push(self.put(&format!("begin {i}"), at(65.0, 130.0)).label(name).opacity(0.9));
            for (b, ready) in buttons.iter().enumerate() {
                let x = 142.0 + b as f64 * (ICON + 6.0) + ICON / 2.0;
                let c = self.put(&format!("begin {i} {b}"), at(x, ICON));
                let c = match Icon::named(ready.2) {
                    Some(icon) => c.icon(icon),
                    None => c.label(ready.0),
                };
                all.push(c.opacity(0.7));
            }
        }
        all
    }

    pub fn down(&mut self, t: &Touch) -> Vec<Do> {
        let (word, rest) = t.control.split_once(' ').unwrap_or((&t.control, ""));
        let (from, edits) = ((t.x, t.y), matches!(self.page, Page::Edit(..)));
        if self.page == Page::Use || edits {
            let handle = rest.parse().ok().filter(|n| word == "handle" && *n < self.layout.pads.len());
            if let Some(n) = handle {
                let start = self.handle(n);
                self.fingers.insert(t.touch, Finger::Holds { pad: n, start, from, moved: false, age: 0 });
                if edits {
                    self.page = Page::Edit(n, None);
                }
                return vec![Do::Draw];
            }
            let button = numbers(rest).filter(|(pad, n)| word == "button" && self.button(*pad, *n).is_some());
            if let Some((pad, n)) = button {
                if !edits {
                    return self.used(t.touch, pad, n);
                }
                let at = self.layout.pads[pad].places(self.screen, self.scale()).buttons[n];
                self.fingers.insert(t.touch, Finger::Moves { pad, button: n, start: (at.x, at.y), from, at: None });
                self.page = Page::Edit(pad, Some(n));
                return vec![Do::Draw];
            }
        }
        self.fingers.insert(t.touch, Finger::Taps(t.control.clone()));
        Vec::new()
    }

    /// Where the middle of a handle is now.
    fn handle(&self, n: usize) -> (f64, f64) {
        let pad = &self.layout.pads[n];
        let at = if self.page == Page::Use && (pad.folded || !self.may_press) {
            pad.folded(self.screen, self.scale())
        } else {
            pad.places(self.screen, self.scale()).handle
        };
        (at.x, at.y)
    }

    fn used(&mut self, touch: u32, pad: usize, n: usize) -> Vec<Do> {
        let button = &self.layout.pads[pad].buttons[n];
        let (keys, way) = (button.keys.clone(), button.way);
        self.fingers.insert(touch, Finger::Uses { pad, button: n, age: 0 });
        let mut what = Vec::new();
        match way {
            Way::Hold => {}
            Way::Stays => {
                if !self.stays.remove(&(pad, n)) {
                    self.stays.insert((pad, n));
                }
            }
            Way::Once | Way::Repeats => {
                // a quick second touch counts too, and the Shift of the shortcut before does not get into this one
                self.moments.clear();
                what = self.settle();
                self.moments.push((keys, MOMENT));
            }
        }
        what.extend(self.settle());
        what.push(Do::Draw);
        what
    }

    /// Presses and releases what is needed for the right keys to be down.
    fn settle(&mut self) -> Vec<Do> {
        let mut wanted: Vec<String> = Vec::new();
        for (pad, n) in &self.stays {
            wanted.extend(self.button(*pad, *n).into_iter().flat_map(|b| b.keys.iter().cloned()));
        }
        for finger in self.fingers.values() {
            if let Finger::Uses { pad, button, .. } = finger
                && let Some(b) = self.button(*pad, *button).filter(|b| b.way == Way::Hold)
            {
                wanted.extend(b.keys.iter().cloned());
            }
        }
        wanted.extend(self.moments.iter().flat_map(|(keys, _)| keys.iter().cloned()));
        let change = |(key, down)| if down { Do::Press(key) } else { Do::Release(key) };
        self.down.become_these(&wanted).into_iter().map(change).collect()
    }

    /// Whether something here goes by the clock now, and wants `tick`.
    pub fn ticks(&self) -> bool {
        let counts = |f: &Finger| match f {
            Finger::Uses { pad, button, .. } => self.button(*pad, *button).is_some_and(|b| b.way == Way::Repeats),
            Finger::Holds { moved, .. } => !moved && self.page == Page::Use,
            _ => false,
        };
        !self.moments.is_empty() || self.fingers.values().any(counts)
    }

    pub fn tick(&mut self) -> Vec<Do> {
        for (_, left) in &mut self.moments {
            *left -= 1;
        }
        self.moments.retain(|(_, left)| *left > 0);
        let (mut again, mut change) = (Vec::new(), None);
        for f in self.fingers.values_mut() {
            match f {
                Finger::Uses { pad, button, age } => {
                    *age = age.saturating_add(1);
                    if *age >= PATIENCE && (*age - PATIENCE).is_multiple_of(AGAIN) {
                        again.push((*pad, *button));
                    }
                }
                Finger::Holds { pad, moved: false, age, .. } => {
                    *age += 1;
                    if *age >= LONG {
                        change = Some(*pad);
                    }
                }
                _ => {}
            }
        }
        if let Some(pad) = change.filter(|_| self.page == Page::Use) {
            return self.go(Page::Edit(pad, None));
        }
        for (pad, n) in again {
            if let Some(b) = self.button(pad, n).filter(|b| b.way == Way::Repeats) {
                let keys = b.keys.clone();
                self.moments.push((keys, 1));
            }
        }
        self.settle()
    }

    pub fn moved(&mut self, t: &Touch) -> Vec<Do> {
        let screen = self.screen;
        let far = |from: (f64, f64)| (t.x - from.0).hypot(t.y - from.1) > TAP;
        match self.fingers.get(&t.touch).cloned() {
            Some(Finger::Holds { pad, start, from, moved, age }) if moved || far(from) => {
                self.fingers.insert(t.touch, Finger::Holds { pad, start, from, moved: true, age });
                if let Some(p) = self.layout.pads.get_mut(pad) {
                    p.x = ((start.0 + t.x - from.0) / screen.0).clamp(0.0, 1.0);
                    p.y = ((start.1 + t.y - from.1) / screen.1).clamp(0.0, 1.0);
                }
                vec![Do::Draw]
            }
            Some(Finger::Moves { pad, button, start, from, at }) if at.is_some() || far(from) => {
                let at = (start.0 + t.x - from.0, start.1 + t.y - from.1);
                let scale = self.scale();
                let Some(p) = self.layout.pads.get_mut(pad).filter(|p| button < p.buttons.len()) else {
                    return Vec::new();
                };
                // it goes to the nearest place, and the others make room
                let away = |p: &Place| (p.x - at.0).hypot(p.y - at.1);
                let places = p.places(screen, scale).buttons;
                let nearest = places.iter().enumerate().min_by(|a, b| away(a.1).total_cmp(&away(b.1)));
                let to = nearest.map_or(button, |(n, _)| n);
                let one = p.buttons.remove(button);
                p.buttons.insert(to, one);
                self.fingers.insert(t.touch, Finger::Moves { pad, button: to, start, from, at: Some(at) });
                self.page = Page::Edit(pad, Some(to));
                vec![Do::Draw]
            }
            _ => Vec::new(),
        }
    }

    pub fn up(&mut self, touch: u32) -> Vec<Do> {
        match self.fingers.remove(&touch) {
            Some(Finger::Uses { pad, .. }) => {
                let mut what = self.settle();
                let stays = self.stays.iter().any(|(p, _)| *p == pad);
                let others = self.fingers.values().any(|f| matches!(f, Finger::Uses { .. }));
                if let Some(p) = self.layout.pads.get_mut(pad).filter(|p| p.folds && !stays && !others) {
                    p.folded = true;
                    what.push(Do::Keep);
                }
                what.push(Do::Draw);
                what
            }
            Some(Finger::Holds { pad, moved: false, .. }) if self.page == Page::Use => {
                if let Some(p) = self.layout.pads.get_mut(pad) {
                    p.folded = !p.folded;
                }
                // nothing stays down that cannot be seen
                self.stays.retain(|(p, _)| *p != pad);
                self.fingers.retain(|_, f| !matches!(f, Finger::Uses { pad: p, .. } if *p == pad));
                let mut what = self.settle();
                what.extend([Do::Draw, Do::Keep]);
                what
            }
            Some(Finger::Holds { moved: true, .. } | Finger::Moves { at: Some(_), .. }) => vec![Do::Draw, Do::Keep],
            Some(Finger::Holds { .. }) => vec![Do::Draw],
            Some(Finger::Taps(what)) => self.tapped(&what),
            _ => Vec::new(),
        }
    }

    /// The finger was taken away: keys go up, and nothing else happens.
    pub fn cancel(&mut self, touch: u32) -> Vec<Do> {
        let kept = match self.fingers.remove(&touch) {
            Some(Finger::Holds { moved: true, .. } | Finger::Moves { at: Some(_), .. }) => Some(Do::Keep),
            _ => None,
        };
        let mut what = self.settle();
        what.push(Do::Draw);
        what.extend(kept);
        what
    }

    /// To another page. Nothing stays down.
    fn go(&mut self, page: Page) -> Vec<Do> {
        self.fingers.clear();
        self.stays.clear();
        self.moments.clear();
        let mut what = self.settle();
        self.page = page;
        what.push(Do::Draw);
        what
    }

    fn go_and_keep(&mut self, page: Page) -> Vec<Do> {
        let mut what = self.go(page);
        what.push(Do::Keep);
        what
    }

    fn tapped(&mut self, control: &str) -> Vec<Do> {
        let (word, rest) = control.split_once(' ').unwrap_or((control, ""));
        match (word, self.page.clone()) {
            ("change", Page::Use) => match rest.parse() {
                Ok(pad) if pad < self.layout.pads.len() => self.go(Page::Edit(pad, None)),
                _ => Vec::new(),
            },
            ("done" | "change", Page::Edit(pad, _)) => {
                // what was just changed is to be seen
                if let Some(p) = self.layout.pads.get_mut(pad) {
                    p.folded = false;
                }
                self.go_and_keep(Page::Use)
            }
            ("add", Page::Edit(pad, _)) => self.go(Page::Add(pad, 0)),
            ("pad", Page::Edit(pad, _)) => self.go(Page::Pad(pad)),
            ("keys", Page::Edit(pad, Some(n))) => self.go(Page::Keys(pad, n, false, false)),
            ("name", Page::Edit(pad, Some(n))) => self.go(Page::Name(pad, n)),
            ("picture", Page::Edit(pad, Some(n))) => self.go(Page::Pictures(pad, n, 0)),
            ("look", Page::Edit(pad, Some(n))) => self.go(Page::Look(pad, n)),
            ("remove", Page::Edit(pad, Some(n))) if self.button(pad, n).is_some() => {
                self.layout.pads[pad].buttons.remove(n);
                self.go_and_keep(Page::Edit(pad, None))
            }

            ("back", Page::Add(pad, _) | Page::Pad(pad)) => self.go(Page::Edit(pad, None)),
            ("back", Page::New(pad)) => self.go(Page::Pad(pad)),
            ("back", Page::Name(pad, n)) => {
                self.change(pad, n, |b| b.name = b.name.trim().into());
                self.go_and_keep(Page::Edit(pad, Some(n)))
            }
            ("back", Page::Keys(pad, n, ..) | Page::Pictures(pad, n, _) | Page::Look(pad, n)) => {
                self.go(Page::Edit(pad, Some(n)))
            }

            ("group", Page::Add(pad, _)) => match rest.parse() {
                Ok(group) if group < GROUPS.len() => self.go(Page::Add(pad, group)),
                _ => Vec::new(),
            },
            ("ready" | "called", Page::Add(pad, group)) => {
                let Some(ready) = rest.parse::<usize>().ok().and_then(|n| GROUPS[group].1.get(n)) else {
                    return Vec::new();
                };
                let room = self.layout.has_room();
                let Some(p) = self.layout.pads.get_mut(pad) else { return Vec::new() };
                match p.buttons.iter().position(|b| is(b, ready)) {
                    Some(n) => drop(p.buttons.remove(n)),
                    None if room => p.buttons.push(Button::ready(ready)),
                    None => return Vec::new(),
                }
                vec![Do::Draw, Do::Keep]
            }
            ("own", Page::Add(pad, _)) if self.layout.has_room() && pad < self.layout.pads.len() => {
                // most shortcuts have Ctrl, and it is one touch to take it away
                let keys = vec!["Ctrl".into()];
                let all = &mut self.layout.pads[pad].buttons;
                all.push(Button { name: String::new(), keys, icon: None, color: None, way: Way::Once });
                let last = all.len() - 1;
                self.go_and_keep(Page::Keys(pad, last, false, false))
            }

            ("other", Page::Keys(pad, n, rarer, _)) => self.go(Page::Keys(pad, n, !rarer, false)),
            ("key", Page::Keys(pad, n, rarer, _)) => {
                let Some(mut keys) = self.button(pad, n).map(|b| b.keys.clone()) else { return Vec::new() };
                toggle(&mut keys, rest);
                let refused = is_the_systems(&keys);
                self.page = Page::Keys(pad, n, rarer, refused);
                if refused {
                    return vec![Do::Draw];
                }
                self.change(pad, n, |b| {
                    // the name and the picture of a shortcut that this no longer is
                    if b.keys != keys && GROUPS.iter().flat_map(|(_, all)| *all).any(|ready| is(b, ready)) {
                        (b.name, b.icon) = (String::new(), None);
                    }
                    b.keys = keys;
                })
            }

            ("clear", Page::Name(pad, n)) => self.change(pad, n, |b| b.name.clear()),
            ("key", Page::Name(pad, n)) => self.change(pad, n, |b| match rest {
                "Backspace" => drop(b.name.pop()),
                _ if b.name.chars().count() >= NAME => {}
                // a space at the beginning would not be seen
                "Space" if b.name.is_empty() => {}
                "Space" => b.name.push(' '),
                _ if b.name.is_empty() || b.name.ends_with(' ') => b.name.push_str(rest),
                _ => b.name.push_str(&rest.to_lowercase()),
            }),

            ("group", Page::Pictures(pad, n, _)) => match rest.parse() {
                Ok(group) if group < icons::groups().len() => self.go(Page::Pictures(pad, n, group)),
                _ => Vec::new(),
            },
            ("icon", Page::Pictures(pad, n, _)) => {
                self.change(pad, n, |b| b.icon = Icon::named(rest).map(|i| i.name().into()))
            }

            ("color", Page::Look(pad, n)) => match COLORS.iter().find(|(_, name)| *name == rest) {
                Some((color, _)) => self.change(pad, n, |b| b.color = *color),
                None => Vec::new(),
            },
            ("way", Page::Look(pad, n)) => match Way::ALL.iter().find(|(_, name)| *name == rest) {
                Some((way, _)) => self.change(pad, n, |b| b.way = *way),
                None => Vec::new(),
            },

            ("new", Page::Pad(pad)) if self.layout.pads.len() < MOST_PADS => self.go(Page::New(pad)),
            ("begin", Page::New(_)) if self.layout.pads.len() < MOST_PADS => {
                let which = rest.split(' ').next().and_then(|n| n.parse::<usize>().ok());
                let Some((_, buttons)) = which.and_then(|n| PADS.get(n)) else { return Vec::new() };
                // where no other is
                const SPOTS: [(f64, f64, usize); 4] =
                    [(0.955, 0.2, 1), (0.045, 0.2, 1), (0.3, 0.88, MOST_ACROSS), (0.3, 0.2, MOST_ACROSS)];
                let pads = &mut self.layout.pads;
                let is_free = |(x, y, _): &&(f64, f64, usize)| pads.iter().all(|p| (p.x - x).hypot(p.y - y) > 0.15);
                let (x, y, across) = *SPOTS.iter().find(is_free).unwrap_or(&SPOTS[3]);
                let mut new = Pad { x, y, across, ..Pad::ready(buttons) };
                new.buttons.truncate(MOST_BUTTONS - pads.iter().map(|p| p.buttons.len()).sum::<usize>());
                pads.push(new);
                let last = pads.len() - 1;
                self.go_and_keep(Page::Edit(last, None))
            }
            ("remove", Page::Pad(pad)) if self.layout.pads.len() > 1 && pad < self.layout.pads.len() => {
                self.layout.pads.remove(pad);
                self.go_and_keep(Page::Edit(0, None))
            }
            (_, Page::Pad(pad)) => self.set(pad, word, rest),
            _ => Vec::new(),
        }
    }

    /// One thing on the page about a pad.
    fn set(&mut self, pad: usize, word: &str, rest: &str) -> Vec<Do> {
        let Some(p) = self.layout.pads.get_mut(pad) else { return Vec::new() };
        let yes = rest == "yes";
        let opacity = |v: f64| ((v * 10.0).round() / 10.0).clamp(*OPACITY.start(), *OPACITY.end());
        match word {
            "smaller" => p.size = (p.size - 6.0).max(*SIZE.start()),
            "larger" => p.size = (p.size + 6.0).min(*SIZE.end()),
            "fewer" => p.across = (p.across - 1).max(1),
            "more" => p.across = (p.across + 1).min(MOST_ACROSS),
            "clearer" => p.opacity = opacity(p.opacity - 0.1),
            "stronger" => p.opacity = opacity(p.opacity + 0.1),
            "names" => p.names = yes,
            "folds" => p.folds = yes,
            "changes" => p.changes = yes,
            "form" => p.form = Form::ALL.iter().find(|(_, name)| *name == rest).map_or(p.form, |(form, _)| *form),
            "style" => p.style = STYLES.iter().find(|(_, name)| *name == rest).map_or(p.style, |(style, _)| *style),
            _ => return Vec::new(),
        }
        vec![Do::Draw, Do::Keep]
    }

    fn change(&mut self, pad: usize, n: usize, how: impl FnOnce(&mut Button)) -> Vec<Do> {
        match self.layout.pads.get_mut(pad).and_then(|p| p.buttons.get_mut(n)) {
            Some(button) => how(button),
            None => return Vec::new(),
        }
        vec![Do::Draw, Do::Keep]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zohara_extension::{Color, Style};

    fn at(control: &str, touch: u32, x: f64, y: f64) -> Touch {
        Touch { control: control.into(), touch, x, y }
    }

    /// What happens to keys, in short.
    fn keys(what: Vec<Do>) -> String {
        let one = |d: Do| match d {
            Do::Press(k) => Some(format!("+{k}")),
            Do::Release(k) => Some(format!("-{k}")),
            _ => None,
        };
        what.into_iter().filter_map(one).collect::<Vec<_>>().join(" ")
    }

    fn app() -> App {
        let mut app = App::new(Layout::default());
        app.may_press(true);
        app
    }

    fn ticks(app: &mut App, many: u32) -> Vec<Do> {
        (0..many).flat_map(|_| app.tick()).collect()
    }

    #[track_caller]
    fn tap(app: &mut App, control: &str) -> Vec<Do> {
        assert!(app.controls().iter().any(|c| c.id == control), "{control} is not on the screen");
        let mut what = app.down(&at(control, 0, 0.0, 0.0));
        what.extend(app.up(0));
        what
    }

    fn control(app: &App, id: &str) -> Control {
        app.controls().into_iter().find(|c| c.id == id).unwrap()
    }

    fn names(app: &App, pad: usize) -> Vec<String> {
        app.layout.pads[pad].buttons.iter().map(Button::label).collect()
    }

    fn with_way(way: Way) -> App {
        let mut app = app();
        app.layout.pads[0].buttons[0].way = way;
        app
    }

    #[test]
    fn copy_is_pressed_once_however_long_the_finger_is_there() {
        let mut app = app();
        assert_eq!(control(&app, "button 0 0").icon.unwrap().name(), "copy");
        assert_eq!(keys(app.down(&at("button 0 0", 0, 0.0, 0.0))), "+Ctrl +C");
        assert_eq!(control(&app, "button 0 0").look, Look::Pressed);
        assert_eq!(keys(ticks(&mut app, 40)), "-C -Ctrl", "a program would repeat a key that stays down");
        assert_eq!(keys(app.up(0)), "");
        assert!(!app.ticks());
    }

    #[test]
    fn undo_repeats_after_a_while() {
        let mut app = app();
        assert_eq!(names(&app, 0)[4], "Undo");
        app.down(&at("button 0 4", 0, 0.0, 0.0));
        assert_eq!(keys(ticks(&mut app, PATIENCE - 1)), "-Z -Ctrl");
        assert!(app.ticks());
        assert_eq!(keys(ticks(&mut app, 6)), "+Ctrl +Z -Z -Ctrl +Ctrl +Z -Z -Ctrl");
        app.up(0);
        assert_eq!(keys(ticks(&mut app, 9)), "");
    }

    #[test]
    fn quick_touches_all_count() {
        let mut app = app();
        assert_eq!(keys(tap(&mut app, "button 0 1")), "+Ctrl +V");
        assert_eq!(keys(tap(&mut app, "button 0 1")), "-V -Ctrl +Ctrl +V");
        // redo has a Shift that must not turn the next one into something else
        tap(&mut app, "button 0 5");
        assert_eq!(keys(tap(&mut app, "button 0 0")), "-Z -Shift -Ctrl +Ctrl +C");
    }

    #[test]
    fn a_key_that_stays_and_one_that_is_held() {
        let mut app = with_way(Way::Stays);
        app.layout.pads[0].buttons[0].keys = vec!["Shift".into()];
        assert_eq!(keys(tap(&mut app, "button 0 0")), "+Shift");
        assert_eq!(control(&app, "button 0 0").look, Look::Pressed);
        assert_eq!(keys(tap(&mut app, "button 0 1")), "+Ctrl +V", "with Shift");
        assert_eq!(keys(ticks(&mut app, 2)), "-V -Ctrl");
        assert_eq!(keys(tap(&mut app, "handle 0")), "-Shift", "nothing stays down that cannot be seen");
        let mut app = with_way(Way::Hold);
        assert_eq!(keys(app.down(&at("button 0 0", 0, 0.0, 0.0))), "+Ctrl +C");
        assert!(!app.ticks());
        assert_eq!(keys(app.up(0)), "-C -Ctrl");
    }

    #[test]
    fn the_handle_folds_moves_and_changes() {
        let mut app = app();
        assert_eq!(app.controls().len(), 8);
        let before = control(&app, "handle 0");
        assert!(tap(&mut app, "handle 0").contains(&Do::Keep));
        assert_eq!(app.controls().len(), 1);
        let folded = control(&app, "handle 0");
        assert!((folded.x - before.x).abs() < 0.01 && (folded.y - before.y).abs() < 0.01, "it stays under the finger");
        // moved while folded, and that is no tap
        app.down(&at("handle 0", 0, 5.0, 5.0));
        assert_eq!(app.moved(&at("handle 0", 0, 9.0, 5.0)), [], "a finger is never quite still");
        app.moved(&at("handle 0", 0, 5.0 - 640.0, 5.0 + 72.0));
        assert_eq!(app.up(0), [Do::Draw, Do::Keep]);
        let p = &app.layout.pads[0];
        assert!(p.folded && (p.x - (0.955 - 0.5)).abs() < 0.001 && (p.y - 0.3).abs() < 0.001, "{} {}", p.x, p.y);
        // held
        app.down(&at("handle 0", 0, 0.0, 0.0));
        assert_eq!(ticks(&mut app, LONG - 1), []);
        assert_eq!(app.tick(), [Do::Draw]);
        assert_eq!(app.page, Page::Edit(0, None));
        assert_eq!(app.up(0), []);
        tap(&mut app, "done");
        assert_eq!(app.controls().len(), 8);
    }

    #[test]
    fn folding_up_after_a_tap() {
        let mut app = app();
        app.layout.pads[0].folds = true;
        assert!(tap(&mut app, "button 0 0").contains(&Do::Keep));
        assert_eq!(app.controls().len(), 1);
        assert_eq!(keys(ticks(&mut app, 3)), "-C -Ctrl");
        app.layout.pads[0].buttons[0].way = Way::Stays;
        tap(&mut app, "handle 0");
        tap(&mut app, "button 0 0");
        assert_eq!(app.controls().len(), 8, "not while something of it is held");
    }

    #[test]
    fn adding_and_taking_away_shortcuts() {
        let mut app = app();
        tap(&mut app, "change 0");
        assert_eq!(keys(tap(&mut app, "button 0 0")), "", "nothing is pressed while it is changed");
        tap(&mut app, "add");
        assert_eq!((control(&app, "ready 0").look, control(&app, "ready 6").look), (Look::Marked, Look::Plain));
        assert_eq!(tap(&mut app, "ready 6"), [Do::Draw, Do::Keep]);
        assert_eq!(control(&app, "called 6").look, Look::Marked);
        tap(&mut app, "called 2");
        tap(&mut app, "group 1");
        tap(&mut app, "ready 3");
        tap(&mut app, "back");
        assert_eq!(names(&app, 0), ["Copy", "Paste", "Select all", "Undo", "Redo", "Find", "New tab"]);
        tap(&mut app, "button 0 5");
        tap(&mut app, "remove");
        tap(&mut app, "done");
        assert_eq!(names(&app, 0).len(), 6);
        assert_eq!(keys(tap(&mut app, "button 0 5")), "+Ctrl +T");
    }

    #[test]
    fn a_shortcut_of_ones_own() {
        let mut app = app();
        tap(&mut app, "change 0");
        tap(&mut app, "add");
        tap(&mut app, "own");
        tap(&mut app, "key Alt");
        tap(&mut app, "key K");
        assert_eq!(control(&app, "now").label, "Alt+Ctrl+K");
        tap(&mut app, "other");
        tap(&mut app, "key F2");
        assert_eq!(control(&app, "refused").look, Look::Warning, "Ctrl+Alt+F2 leaves the desktop");
        assert_eq!(app.layout.pads[0].buttons[6].keys, ["Alt", "Ctrl", "K"]);
        tap(&mut app, "key Alt");
        tap(&mut app, "key F2");
        assert!(!app.controls().iter().any(|c| c.id == "refused"));
        tap(&mut app, "back");
        tap(&mut app, "name");
        for key in ["Space", "M", "Y", "Space", "K", "E", "E", "Backspace", "Y", "Space"] {
            tap(&mut app, &format!("key {key}"));
        }
        assert_eq!(control(&app, "now").label, "My Key ");
        assert!(tap(&mut app, "back").contains(&Do::Keep));
        tap(&mut app, "look");
        tap(&mut app, "color teal");
        tap(&mut app, "way Repeats");
        tap(&mut app, "back");
        let b = &app.layout.pads[0].buttons[6];
        assert_eq!((b.name.as_str(), b.color, b.way), ("My Key", Some(Color::Teal), Way::Repeats));
        tap(&mut app, "picture");
        tap(&mut app, "group 2");
        tap(&mut app, "icon sword");
        tap(&mut app, "back");
        tap(&mut app, "done");
        assert_eq!(control(&app, "button 0 6").icon.unwrap().name(), "sword");
        assert_eq!(keys(tap(&mut app, "button 0 6")), "+Ctrl +F2");
    }

    #[test]
    fn a_copy_button_with_other_keys_is_no_longer_called_copy() {
        let mut app = app();
        tap(&mut app, "change 0");
        tap(&mut app, "button 0 0");
        tap(&mut app, "keys");
        tap(&mut app, "key D");
        assert_eq!((names(&app, 0)[0].as_str(), &app.layout.pads[0].buttons[0].icon), ("Ctrl+D", &None));
        // but a name that somebody gave stays
        app.layout.pads[0].buttons[1].name = "Mine".into();
        app.go(Page::Keys(0, 1, false, false));
        tap(&mut app, "key E");
        assert_eq!(names(&app, 0)[1], "Mine");
    }

    #[test]
    fn dragging_a_button_to_another_place() {
        let mut app = app();
        tap(&mut app, "change 0");
        app.down(&at("button 0 0", 0, 0.0, 0.0));
        assert_eq!(app.moved(&at("button 0 0", 0, 0.0, 8.0)), []);
        app.moved(&at("button 0 0", 0, -20.0, 125.0));
        assert_eq!(names(&app, 0)[..3], ["Paste", "Cut", "Copy"]);
        assert!(!app.controls().iter().any(|c| c.id == "done"), "nothing is in the way");
        let last = app.controls().pop().unwrap();
        assert_eq!((last.id.as_str(), last.look), ("button 0 2", Look::Marked), "it is above the others");
        app.moved(&at("button 0 0", 0, 0.0, 55.0));
        assert_eq!(app.up(0), [Do::Draw, Do::Keep]);
        assert_eq!(names(&app, 0)[..3], ["Paste", "Copy", "Cut"]);
        assert_eq!(app.page, Page::Edit(0, Some(1)));
    }

    #[test]
    fn everything_about_a_pad() {
        let mut app = app();
        tap(&mut app, "change 0");
        tap(&mut app, "pad");
        for one in ["larger", "more", "more", "names yes", "form Round", "style Raised", "clearer", "folds yes"] {
            assert_eq!(tap(&mut app, one), [Do::Draw, Do::Keep], "{one}");
        }
        assert_eq!(tap(&mut app, "changes no"), [Do::Draw, Do::Keep]);
        assert_eq!((control(&app, "now smaller").label, control(&app, "now fewer").label), ("60".into(), "3".into()));
        assert_eq!(control(&app, "now clearer").label, "60%");
        tap(&mut app, "back");
        tap(&mut app, "done");
        let c = control(&app, "button 0 3");
        assert_eq!((c.shape, c.style, c.label.as_str(), c.w), (Shape::Pill, Style::Raised, "Select all", 108.0));
        assert!(!app.controls().iter().any(|c| c.id == "change 0"));
    }

    #[test]
    fn several_pads() {
        let mut app = app();
        tap(&mut app, "change 0");
        tap(&mut app, "pad");
        assert!(!app.controls().iter().any(|c| c.id == "remove"), "there is always one");
        tap(&mut app, "new");
        tap(&mut app, "begin 2 1");
        assert_eq!((app.layout.pads.len(), app.page.clone()), (2, Page::Edit(1, None)));
        tap(&mut app, "done");
        assert_eq!(keys(tap(&mut app, "button 1 0")), "+Alt +Left");
        assert!(control(&app, "handle 1").x < 0.1, "at the other side");
        // each folds by itself
        tap(&mut app, "handle 1");
        assert_eq!(app.controls().len(), 9);
        tap(&mut app, "handle 1");
        tap(&mut app, "change 1");
        tap(&mut app, "pad");
        tap(&mut app, "remove");
        assert_eq!(names(&app, 0)[0], "Copy");
        assert_eq!(app.layout.pads.len(), 1);
    }

    #[test]
    fn it_says_when_keys_are_off() {
        let mut app = with_way(Way::Stays);
        tap(&mut app, "button 0 0");
        assert_eq!(keys(app.may_press(false)), "", "Zohara has let go of them already");
        assert!(app.controls().iter().any(|c| c.label == "Keys are off"));
        app.may_press(true);
        assert_eq!(control(&app, "button 0 0").look, Look::Plain);
        assert_eq!(keys(tap(&mut app, "button 0 1")), "+Ctrl +V");
    }

    #[test]
    fn a_finger_that_is_taken_away_does_nothing() {
        let mut app = app();
        app.down(&at("handle 0", 0, 0.0, 0.0));
        app.cancel(0);
        assert!(!app.layout.pads[0].folded);
        app.down(&at("change 0", 0, 0.0, 0.0));
        app.cancel(0);
        assert_eq!(app.page, Page::Use);
    }

    /// Every page is one that Zohara takes, and nothing on a page to choose from lies on something else there.
    #[track_caller]
    fn check(app: &App) {
        let (w, h) = app.screen;
        let scene = zohara_extension::Scene { controls: app.controls() };
        assert_eq!(scene.check(Some((w, h))), Ok(()), "{w}x{h} {:?}", app.page);
        if matches!(app.page, Page::Use | Page::Edit(..)) {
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
            // a full house: four of the largest pads with all the buttons there may be
            while app.layout.pads.len() < MOST_PADS {
                app.go(Page::New(0));
                check(&app);
                tap(&mut app, "begin 1");
            }
            for (group, (_, all)) in GROUPS.iter().enumerate() {
                app.go(Page::Add(0, group));
                check(&app);
                for n in 0..all.len() {
                    if app.layout.has_room() {
                        tap(&mut app, &format!("ready {n}"));
                    }
                }
                check(&app);
            }
            for names in [false, true] {
                for p in &mut app.layout.pads {
                    (p.size, p.names) = (*SIZE.end(), names);
                }
                for page in [
                    Page::Use,
                    Page::Edit(0, Some(0)),
                    Page::Keys(0, 0, false, true),
                    Page::Keys(0, 0, true, true),
                    Page::Name(0, 0),
                    Page::Look(0, 0),
                    Page::Pad(1),
                ] {
                    app.go(page);
                    check(&app);
                }
            }
            for group in 0..icons::groups().len() {
                app.go(Page::Pictures(0, 0, group));
                check(&app);
            }
            app.go(Page::Use);
            app.may_press(false);
            check(&app);
        }
    }
}
