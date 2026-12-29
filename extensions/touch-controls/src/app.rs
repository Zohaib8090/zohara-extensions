//! What a touch does. Touches go in; keys and controls to show come out, so that all of it can be tested without a screen.

use std::collections::BTreeMap;

use zohara_extension::{Control, Icon, Look, Touch};

use crate::layout::{Does, Item, LARGE, Layout, MOST, SMALL, arrows, wasd};

/// A finger that moves less than this has tapped.
const TAP: f64 = 10.0;
/// How far from the middle of a stick it begins to count, as a part of its size.
const REST: f64 = 0.12;

#[derive(Debug, Clone, PartialEq, Eq)]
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
    /// Only the small button that brings the controls back.
    Hidden,
    Play,
    /// Controls can be moved; the one that was tapped last can be changed.
    Edit(Option<usize>),
    /// Which key a control presses.
    Choose(usize),
}

/// What a finger is doing.
#[derive(Debug, Clone, PartialEq)]
enum Finger {
    Holds {
        item: usize,
        keys: Vec<String>,
    },
    Drags {
        item: usize,
        from: (f64, f64),
        moved: bool,
    },
    /// Something that happens when it lifts.
    Taps(String),
}

pub struct App {
    pub layout: Layout,
    page: Page,
    fingers: BTreeMap<u32, Finger>,
    screen: (f64, f64),
    may_press: bool,
}

/// The rows of the page for choosing a key.
const ROWS: [&[&str]; 6] = [
    &["Escape", "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10"],
    &["1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "Backspace"],
    &["Tab", "Q", "W", "E", "R", "T", "Y", "U", "I", "O", "P"],
    &["Shift", "A", "S", "D", "F", "G", "H", "J", "K", "L", "Enter"],
    &["Ctrl", "Z", "X", "C", "V", "B", "N", "M", ",", ".", "Up"],
    &["Alt", "Space", "Left", "Down", "Right"],
];

/// What stands on a control for a key.
fn face(control: Control, key: &str) -> Control {
    match key {
        "Up" => control.icon(Icon::Up),
        "Down" => control.icon(Icon::Down),
        "Left" => control.icon(Icon::Left),
        "Right" => control.icon(Icon::Right),
        "Escape" => control.label("Esc"),
        "Backspace" => control.label("Bksp"),
        other => control.label(other),
    }
}

/// The keys of a stick that is held this far from its middle. Between two directions, both.
fn directions(keys: &[String; 4], size: f64, x: f64, y: f64) -> Vec<String> {
    if x.hypot(y) < size * REST {
        return Vec::new();
    }
    // eight equal parts: a direction counts until 67.5 degrees away from it
    let far = x.hypot(y) * 0.3827;
    let hits = [y < -far, x < -far, y > far, x > far];
    keys.iter().zip(hits).filter(|(_, hit)| *hit).map(|(key, _)| key.clone()).collect()
}

impl App {
    pub fn new(layout: Layout) -> Self {
        Self { layout, page: Page::Play, fingers: BTreeMap::new(), screen: (1280.0, 720.0), may_press: false }
    }

    pub fn screen(&mut self, w: f64, h: f64) -> Vec<Do> {
        self.screen = (w, h);
        vec![Do::Draw]
    }

    /// Whether Settings lets it press keys, and this desktop can.
    pub fn may_press(&mut self, may: bool) -> Vec<Do> {
        self.may_press = may;
        vec![Do::Draw]
    }

    /// Every control on the screen now.
    pub fn controls(&self) -> Vec<Control> {
        let mut all = Vec::new();
        let bar = |id: &str, n: f64, w: f64| Control::square(id, 0.5 + n / self.screen.0, 0.04, w, 40.0).opacity(0.5);
        match self.page {
            Page::Hidden => all.push(bar("menu", 0.0, 48.0).icon(Icon::Menu).opacity(0.3)),
            Page::Play => {
                all.extend(self.items(|_| Look::Plain));
                all.push(bar("menu", -40.0, 48.0).icon(Icon::Menu).opacity(0.3));
                if self.may_press {
                    all.push(bar("edit", 26.0, 72.0).label("Edit").opacity(0.3));
                } else {
                    all.push(bar("edit", 46.0, 112.0).label("Keys are off").look(Look::Warning));
                }
            }
            Page::Edit(chosen) => {
                all.extend(self.items(|n| if chosen == Some(n) { Look::Marked } else { Look::Plain }));
                all.push(bar("done", 0.0, 76.0).label("Done").look(Look::Pressed).opacity(0.9));
                if self.layout.items.len() < MOST {
                    all.push(bar("add", -92.0, 92.0).label("Add key"));
                    all.push(bar("add-stick", -194.0, 100.0).label("Add stick"));
                }
                if chosen.is_some() {
                    all.push(bar("key", 88.0, 84.0).label("Change").look(Look::Marked));
                    all.push(bar("smaller", 158.0, 44.0).label("-").look(Look::Marked));
                    all.push(bar("larger", 208.0, 44.0).label("+").look(Look::Marked));
                    all.push(bar("remove", 280.0, 88.0).label("Remove").look(Look::Warning));
                }
            }
            Page::Choose(n) => all.extend(self.choices(n)),
        }
        all
    }

    fn items(&self, look: impl Fn(usize) -> Look) -> Vec<Control> {
        let held = |n: usize| self.fingers.values().any(|f| matches!(f, Finger::Holds { item, .. } if *item == n));
        let one = |(n, item): (usize, &Item)| {
            let c = Control::circle(&format!("item-{n}"), item.x, item.y, item.size)
                .opacity(self.layout.opacity)
                .look(if held(n) { Look::Pressed } else { look(n) });
            match &item.does {
                Does::Keys(keys) if keys.len() == 1 => face(c, &keys[0]),
                Does::Keys(keys) => {
                    let short: Vec<String> = keys.iter().map(|k| k.chars().take(4).collect()).collect();
                    c.label(&short.join("+").chars().take(12).collect::<String>())
                }
                Does::Stick(_) => c.icon(Icon::Move),
            }
        };
        self.layout.items.iter().enumerate().map(one).collect()
    }

    fn choices(&self, n: usize) -> Vec<Control> {
        let Some(item) = self.layout.items.get(n) else { return Vec::new() };
        let mut all =
            vec![Control::square("back", 0.5, 0.06, 90.0, 40.0).label("Back").look(Look::Pressed).opacity(0.9)];
        if let Does::Stick(keys) = &item.does {
            for (id, label, x, these) in [("wasd", "W A S D", 0.38, wasd()), ("arrows", "Arrow keys", 0.62, arrows())] {
                let look = if *keys == these { Look::Marked } else { Look::Plain };
                all.push(Control::square(id, x, 0.5, 180.0, 72.0).label(label).look(look).opacity(0.9));
            }
            return all;
        }
        let Does::Keys(chosen) = &item.does else { return all };
        // as large as the screen has room for, but the size of a finger
        let (across, down) = ((self.screen.0 / 14.5).clamp(28.0, 76.0), (self.screen.1 * 0.7 / 6.0).clamp(28.0, 60.0));
        for (row, keys) in ROWS.iter().enumerate() {
            for (column, key) in keys.iter().enumerate() {
                let x = 0.5 + (column as f64 - 5.0) * across / self.screen.0;
                let y = 0.55 + (row as f64 - 2.5) * down / self.screen.1;
                let look = if chosen.iter().any(|c| c == key) { Look::Marked } else { Look::Plain };
                let (w, h) = ((across - 6.0).max(24.0), (down - 6.0).max(24.0));
                let c = Control::square(&format!("key {key}"), x.clamp(0.0, 1.0), y.clamp(0.0, 1.0), w, h);
                all.push(face(c, key).look(look).opacity(0.9));
            }
        }
        // a layout with every key in it is more than Zohara lets a scene have
        all.truncate(64);
        all
    }

    pub fn down(&mut self, t: &Touch) -> Vec<Do> {
        let item =
            t.control.strip_prefix("item-").and_then(|n| n.parse().ok()).filter(|n| *n < self.layout.items.len());
        let Some(item) = item else {
            self.fingers.insert(t.touch, Finger::Taps(t.control.clone()));
            return Vec::new();
        };
        match self.page {
            Page::Play => {
                self.fingers.insert(t.touch, Finger::Holds { item, keys: Vec::new() });
                let mut what = self.hold(t);
                what.push(Do::Draw);
                what
            }
            Page::Edit(_) => {
                let at = &self.layout.items[item];
                self.fingers.insert(t.touch, Finger::Drags { item, from: (at.x, at.y), moved: false });
                self.page = Page::Edit(Some(item));
                vec![Do::Draw]
            }
            _ => Vec::new(),
        }
    }

    /// Makes the keys that a finger holds those that it should hold where it is now.
    fn hold(&mut self, t: &Touch) -> Vec<Do> {
        let Some(Finger::Holds { item, keys }) = self.fingers.get(&t.touch) else { return Vec::new() };
        let (item, before) = (*item, keys.clone());
        let now = match &self.layout.items[item].does {
            Does::Keys(keys) => keys.clone(),
            Does::Stick(keys) => directions(keys, self.layout.items[item].size, t.x, t.y),
        };
        if now == before {
            return Vec::new();
        }
        self.fingers.insert(t.touch, Finger::Holds { item, keys: now.clone() });
        let mut what = self.let_go(before.iter().filter(|k| !now.contains(k)));
        what.extend(now.iter().filter(|k| !before.contains(k)).cloned().map(Do::Press));
        what
    }

    /// Releases these, but for what another finger still holds. Letting go goes backwards: Ctrl after C.
    fn let_go<'a>(&self, keys: impl DoubleEndedIterator<Item = &'a String>) -> Vec<Do> {
        let held =
            |key: &String| self.fingers.values().any(|f| matches!(f, Finger::Holds { keys, .. } if keys.contains(key)));
        keys.rev().filter(|key| !held(key)).cloned().map(Do::Release).collect()
    }

    pub fn moved(&mut self, t: &Touch) -> Vec<Do> {
        let screen = self.screen;
        match self.fingers.get_mut(&t.touch) {
            Some(Finger::Drags { item, from, moved }) => {
                *moved |= t.x.hypot(t.y) > TAP;
                if !*moved {
                    return Vec::new();
                }
                let (item, from) = (*item, *from);
                if let Some(i) = self.layout.items.get_mut(item) {
                    // the whole of it stays on the screen
                    let edge = (i.size / 2.0 / screen.0, i.size / 2.0 / screen.1);
                    i.x = (from.0 + t.x / screen.0).clamp(edge.0.min(0.5), 1.0 - edge.0.min(0.5));
                    i.y = (from.1 + t.y / screen.1).clamp(edge.1.min(0.5), 1.0 - edge.1.min(0.5));
                }
                vec![Do::Draw]
            }
            Some(Finger::Holds { .. }) => self.hold(t),
            _ => Vec::new(),
        }
    }

    pub fn up(&mut self, touch: u32) -> Vec<Do> {
        match self.fingers.remove(&touch) {
            Some(Finger::Holds { keys, .. }) => {
                let mut what = self.let_go(keys.iter());
                what.push(Do::Draw);
                what
            }
            Some(Finger::Drags { moved: true, .. }) => vec![Do::Keep],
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
            _ => self.up(touch),
        }
    }

    fn go(&mut self, page: Page) -> Vec<Do> {
        let held: Vec<Finger> = std::mem::take(&mut self.fingers).into_values().collect();
        let mut what = Vec::new();
        for finger in held {
            if let Finger::Holds { keys, .. } = finger {
                what.extend(keys.into_iter().rev().map(Do::Release));
            }
        }
        self.page = page;
        what.push(Do::Draw);
        what
    }

    fn tapped(&mut self, control: &str) -> Vec<Do> {
        match (control, self.page.clone()) {
            ("menu", Page::Hidden) => self.go(Page::Play),
            ("menu", Page::Play) => self.go(Page::Hidden),
            ("edit", Page::Play) => self.go(Page::Edit(None)),
            ("done", Page::Edit(_)) => self.go(Page::Play),
            ("add", Page::Edit(_)) => self.add(72.0, Does::Keys(vec!["F".into()])),
            ("add-stick", Page::Edit(_)) => self.add(LARGE, Does::Stick(arrows())),
            ("key", Page::Edit(Some(n))) => self.go(Page::Choose(n)),
            ("back", Page::Choose(n)) => self.go(Page::Edit(Some(n))),
            ("smaller", Page::Edit(Some(n))) => self.change(n, |i| i.size = (i.size - 12.0).max(SMALL)),
            ("larger", Page::Edit(Some(n))) => self.change(n, |i| i.size = (i.size + 12.0).min(LARGE)),
            ("remove", Page::Edit(Some(n))) if n < self.layout.items.len() => {
                self.layout.items.remove(n);
                let mut what = self.go(Page::Edit(None));
                what.push(Do::Keep);
                what
            }
            ("wasd", Page::Choose(n)) => self.change(n, |i| i.does = Does::Stick(wasd())),
            ("arrows", Page::Choose(n)) => self.change(n, |i| i.does = Does::Stick(arrows())),
            (_, Page::Choose(n)) => match control.strip_prefix("key ") {
                Some(key) => self.change(n, |i| toggle(&mut i.does, key)),
                None => Vec::new(),
            },
            _ => Vec::new(),
        }
    }

    fn change(&mut self, n: usize, how: impl FnOnce(&mut Item)) -> Vec<Do> {
        match self.layout.items.get_mut(n) {
            Some(item) => how(item),
            None => return Vec::new(),
        }
        vec![Do::Draw, Do::Keep]
    }

    fn add(&mut self, size: f64, does: Does) -> Vec<Do> {
        if self.layout.items.len() >= MOST {
            return Vec::new();
        }
        self.layout.items.push(Item { x: 0.5, y: 0.5, size, does });
        self.page = Page::Edit(Some(self.layout.items.len() - 1));
        vec![Do::Draw, Do::Keep]
    }
}

/// Shift, Ctrl and Alt are added to the key or taken away; any other key takes the place of the one before.
fn toggle(does: &mut Does, key: &str) {
    let Does::Keys(keys) = does else { return };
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

    fn at(control: &str, touch: u32, x: f64, y: f64) -> Touch {
        Touch { control: control.into(), touch, x, y }
    }

    fn press(key: &str) -> Do {
        Do::Press(key.into())
    }

    fn release(key: &str) -> Do {
        Do::Release(key.into())
    }

    fn app() -> App {
        let mut app = App::new(Layout::default());
        app.may_press(true);
        app
    }

    fn tap(app: &mut App, control: &str) -> Vec<Do> {
        assert!(app.controls().iter().any(|c| c.id == control), "{control} is not on the screen");
        app.down(&at(control, 0, 0.0, 0.0));
        app.up(0)
    }

    fn keys_of(app: &App, n: usize) -> Vec<String> {
        match &app.layout.items[n].does {
            Does::Keys(keys) => keys.clone(),
            Does::Stick(keys) => keys.to_vec(),
        }
    }

    #[test]
    fn a_button_holds_its_key_as_long_as_the_finger_is_there() {
        let mut app = app();
        assert_eq!(app.down(&at("item-1", 3, 0.0, 0.0)), [press("Space"), Do::Draw]);
        assert_eq!(app.controls()[1].look, Look::Pressed);
        assert_eq!(app.moved(&at("item-1", 3, 300.0, 0.0)), [], "sliding off does not matter");
        assert_eq!(app.up(3), [release("Space"), Do::Draw]);
        assert_eq!(app.controls()[1].look, Look::Plain);
    }

    #[test]
    fn a_stick_goes_eight_ways() {
        let mut app = app();
        assert_eq!(app.down(&at("item-0", 0, 2.0, 2.0)), [Do::Draw], "the middle is rest");
        assert_eq!(app.moved(&at("item-0", 0, 5.0, -60.0)), [press("W")]);
        assert_eq!(app.moved(&at("item-0", 0, 45.0, -45.0)), [press("D")], "W is still held");
        assert_eq!(app.moved(&at("item-0", 0, 60.0, 0.0)), [release("W")]);
        assert_eq!(app.moved(&at("item-0", 0, -60.0, 0.0)), [release("D"), press("A")]);
        assert_eq!(app.moved(&at("item-0", 0, 0.0, 0.0)), [release("A")]);
        app.moved(&at("item-0", 0, -45.0, 45.0));
        assert_eq!(app.cancel(0), [release("S"), release("A"), Do::Draw]);
    }

    #[test]
    fn two_fingers_and_the_same_key() {
        let mut app = app();
        app.layout.items[2].does = Does::Keys(vec!["Space".into()]);
        app.down(&at("item-1", 0, 0.0, 0.0));
        app.down(&at("item-2", 1, 0.0, 0.0));
        assert_eq!(app.up(0), [Do::Draw], "the other finger holds it");
        assert_eq!(app.up(1), [release("Space"), Do::Draw]);
    }

    #[test]
    fn keys_together_go_up_backwards() {
        let mut app = app();
        app.layout.items[1].does = Does::Keys(vec!["Ctrl".into(), "C".into()]);
        assert_eq!(app.down(&at("item-1", 0, 0.0, 0.0))[..2], [press("Ctrl"), press("C")]);
        assert_eq!(app.up(0)[..2], [release("C"), release("Ctrl")]);
        assert_eq!(app.controls()[1].label, "Ctrl+C");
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
        assert_eq!(tap(&mut app, "key Q"), [Do::Draw, Do::Keep]);
        assert_eq!(keys_of(&app, 3), ["Q"]);
        tap(&mut app, "key Shift");
        assert_eq!(keys_of(&app, 3), ["Shift", "Q"]);
        tap(&mut app, "key 1");
        assert_eq!(keys_of(&app, 3), ["Shift", "1"]);
        tap(&mut app, "key Shift");
        assert_eq!(keys_of(&app, 3), ["1"]);
        tap(&mut app, "back");
        tap(&mut app, "done");
        assert_eq!(app.down(&at("item-3", 0, 0.0, 0.0))[0], press("1"));
    }

    #[test]
    fn a_control_never_ends_up_without_a_key() {
        let mut keys = Does::Keys(vec!["Shift".into()]);
        toggle(&mut keys, "Shift");
        assert_eq!(keys, Does::Keys(vec!["Shift".into()]));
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
        assert_eq!(app.layout.items.len(), before + 1);
        tap(&mut app, "larger");
        assert_eq!(app.layout.items[before].size, 84.0);
        tap(&mut app, "remove");
        assert_eq!(app.layout.items.len(), before);
        assert!(!app.controls().iter().any(|c| c.id == "remove"), "nothing is chosen any more");
        tap(&mut app, "add-stick");
        tap(&mut app, "key");
        assert_eq!(keys_of(&app, before), arrows());
        tap(&mut app, "wasd");
        assert_eq!(keys_of(&app, before), wasd());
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

    #[test]
    fn it_says_when_keys_are_off() {
        let mut app = app();
        app.may_press(false);
        assert!(app.controls().iter().any(|c| c.label == "Keys are off"));
    }

    #[test]
    fn every_page_is_one_that_zohara_takes() {
        // from a small phone-like screen to a large one
        for (w, h) in [(800.0, 480.0), (1280.0, 720.0), (1366.0, 768.0), (3840.0, 2160.0)] {
            let mut app = app();
            app.screen(w, h);
            let check = |app: &App| {
                let json = serde_json::json!({ "controls": app.controls() });
                let scene: zohara_extension::Scene = serde_json::from_value(json).unwrap();
                assert_eq!(scene.check(Some((w, h))), Ok(()), "{w}x{h} {:?}", app.page);
            };
            check(&app);
            tap(&mut app, "edit");
            app.down(&at("item-1", 0, 0.0, 0.0));
            app.up(0);
            check(&app);
            tap(&mut app, "key");
            check(&app);
            assert!(app.controls().iter().any(|c| c.id == "key Right"), "the last key is there");
        }
    }

    #[test]
    fn every_key_offered_can_be_pressed() {
        for key in ROWS.iter().flat_map(|r| r.iter()).copied().map(String::from).chain(wasd()).chain(arrows()) {
            assert!(zohara_extension::keys::code(&key).is_some(), "{key}");
        }
    }
}
