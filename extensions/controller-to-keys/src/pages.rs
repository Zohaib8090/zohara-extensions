//! What is on the screen: a small button while playing, and otherwise a picture of the controller and the pages about its parts.

use zohara_extension::controller::{Kind, Side};
use zohara_extension::{Control, Icon, Look, Part, Shape, Style};

use crate::app::{App, Page, Tab};
use crate::names::{self, ACTS};
use crate::sets::{Action, Job, MOST_SETS, PLACES, PULLS, READY, TRIGGERS, Way};

/// The rows of the two pages of keys.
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
/// For the name of a set.
const LETTERS: [&[&str]; 5] = [
    &["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"],
    &["Q", "W", "E", "R", "T", "Y", "U", "I", "O", "P"],
    &["A", "S", "D", "F", "G", "H", "J", "K", "L", "-"],
    &["Z", "X", "C", "V", "B", "N", "M"],
    &["Space", "Backspace"],
];

/// One button of a row.
struct Choice {
    id: String,
    label: String,
    wide: f64,
    look: Look,
}

fn choice(id: impl Into<String>, label: impl Into<String>, wide: f64, look: Look) -> Choice {
    Choice { id: id.into(), label: label.into(), wide, look }
}

fn chosen(yes: bool) -> Look {
    if yes { Look::Marked } else { Look::Plain }
}

pub fn side_name(side: Side) -> &'static str {
    if side == Side::Left { "left" } else { "right" }
}

/// Everything that is drawn goes through this, so that it is always a control that Zohara takes.
struct Sheet {
    screen: (f64, f64),
    all: Vec<Control>,
}

impl Sheet {
    /// A control with its middle here, in units of the screen.
    fn put(&mut self, id: &str, (x, y): (f64, f64), (w, h): (f64, f64)) -> &mut Control {
        let (across, down) = self.screen;
        let at = ((x / across).clamp(0.0, 1.0), (y / down).clamp(0.0, 1.0));
        self.all.push(Control::square(id, at.0, at.1, w.clamp(24.0, 400.0), h.clamp(24.0, 400.0)).opacity(0.9));
        self.all.last_mut().expect("it was just put there")
    }

    /// Zohara lets controls cover 40% of the screen. On a small one all of them get a little smaller, each where it is.
    fn fit(&mut self) {
        let most = self.screen.0 * self.screen.1 * 0.395;
        // what is as small as a control may be does not get smaller, so the others have to do more
        for _ in 0..8 {
            let covered: f64 = self.all.iter().map(|c| c.w * c.h).sum();
            if covered <= most {
                return;
            }
            let part = (most / covered).sqrt();
            for c in &mut self.all {
                (c.w, c.h) = ((c.w * part).max(24.0), (c.h * part).max(24.0));
            }
        }
    }

    /// Next to each other around the middle of the screen.
    fn row(&mut self, y: f64, choices: &[Choice]) {
        const GAP: f64 = 8.0;
        let all: f64 = choices.iter().map(|c| c.wide + GAP).sum::<f64>() - GAP;
        let shrink = ((self.screen.0 - 16.0) / all).min(1.0);
        let mut x = (self.screen.0 - all * shrink) / 2.0;
        for c in choices {
            let w = c.wide * shrink;
            let control = self.put(&c.id, (x + w / 2.0, y), (w, 38.0));
            (control.label, control.look) = (c.label.clone(), c.look);
            x += w + GAP * shrink;
        }
    }

    /// Keys as they lie on a keyboard, in the lower part of the screen.
    fn keys(&mut self, rows: &[&[&str]], is_chosen: impl Fn(&str) -> bool) {
        let (w, h) = self.screen;
        // as large as the screen has room for, but the size of a finger
        let across = (w / 14.5).clamp(28.0, 76.0);
        let down = (h * 0.52 / 5.0).clamp(28.0, 60.0);
        let first = (h * 0.62).max(146.0 + down * 2.5);
        for (row, keys) in rows.iter().enumerate() {
            for (column, key) in keys.iter().enumerate() {
                let at = (w / 2.0 + (column as f64 - 5.0) * across, first + (row as f64 - 2.0) * down);
                let c = self.put(&format!("key {key}"), at, (across - 6.0, down - 6.0));
                c.look = chosen(is_chosen(key));
                match names::icon(key) {
                    Some(icon) => c.icon = Some(icon),
                    None => c.label = names::short(key).into(),
                }
            }
        }
    }

    fn acts(&mut self, is_chosen: impl Fn(&str) -> bool, only_keys: bool) {
        for (row, acts) in ACTS[..if only_keys { 9 } else { 11 }].chunks(4).enumerate() {
            let one = |(name, ..): &(&str, _, _)| choice(format!("key {name}"), *name, 116.0, chosen(is_chosen(name)));
            self.row(self.screen.1 * 0.40 + row as f64 * 50.0, &acts.iter().map(one).collect::<Vec<_>>());
        }
    }
}

/// Where the parts of the picture are, from its middle and with a screen of 1280 by 720 in mind.
struct Places {
    left: (f64, f64),
    cross: (f64, f64),
    right: (f64, f64),
    press_left: (f64, f64),
}

fn places(kind: Kind) -> Places {
    let (upper, lower) = ((-330.0, -30.0), (-184.0, 115.0));
    let right = (184.0, 115.0);
    if kind == Kind::Playstation {
        return Places { left: lower, cross: upper, right, press_left: (-184.0, 214.0) };
    }
    Places { left: upper, cross: lower, right, press_left: (-330.0, 68.0) }
}

impl App {
    pub fn controls(&self) -> Vec<Control> {
        let mut s = Sheet { screen: self.screen, all: Vec::new() };
        match &self.page {
            Page::Play => self.playing(&mut s),
            Page::Controller => self.controller(&mut s),
            Page::Button(button, tab) => self.button_page(&mut s, button, *tab),
            Page::Stick(side) => self.stick_page(&mut s, *side),
            Page::StickKey(side, place, tab) => self.stick_key_page(&mut s, *side, *place, *tab),
            Page::Sets => self.sets_page(&mut s),
            Page::Ready => self.ready_page(&mut s),
            Page::Name => self.name_page(&mut s),
            Page::Options => self.options_page(&mut s),
        }
        s.fit();
        s.all
    }

    fn playing(&self, s: &mut Sheet) {
        // beside the buttons of the touch controls, which somebody may use too
        let middle = s.screen.0 / 2.0;
        let mut small = |label: &str| {
            let c = s.put("open", (middle + 162.0, 27.0), (112.0, 40.0));
            (c.label, c.look, c.opacity) = (label.into(), Look::Warning, 0.5);
        };
        if !self.may_listen {
            small("Not allowed");
        } else if !self.may_press {
            small("Keys are off");
        } else if self.sets.button || self.pads.is_empty() {
            let c = s.put("open", (middle + 130.0, 27.0), (48.0, 40.0));
            c.icon = Icon::named(if self.sets.on { "device-gamepad-2" } else { "player-pause" });
            c.opacity = 0.3;
        }
        if self.shows_name.is_some() {
            let c = s.put("name", (middle, 0.14 * s.screen.1), (190.0, 44.0));
            (c.label, c.look) = (self.sets.set().name.clone(), Look::Marked);
        }
    }

    fn controller(&self, s: &mut Sheet) {
        let mut bar = vec![
            choice("done", "Done", 84.0, Look::Pressed),
            choice("sets", &self.sets.set().name, 150.0, Look::Marked),
            choice("options", "Options", 92.0, Look::Plain),
            choice("switch", if self.sets.on { "Turn off" } else { "Turn on" }, 92.0, Look::Plain),
        ];
        if !self.may_listen {
            bar.push(choice("none", "Not allowed", 120.0, Look::Warning));
        } else if self.pads.is_empty() {
            bar.push(choice("none", "Connect one", 120.0, Look::Warning));
        }
        s.row(27.0, &bar);

        let pad = self.pad();
        let kind = pad.map_or(Kind::Xbox, |p| p.info.kind);
        let has = |button: &str| match pad {
            Some(p) => p.has(button),
            // what nearly all of them have
            None => !["share", "paddle", "more"].iter().any(|w| button.starts_with(w)),
        };
        let is_down = |button: &str| pad.is_some_and(|p| p.down.contains(button));
        // one that does not say what its buttons are has two rows of them, and needs the room
        let k = (s.screen.0 / 1280.0).min(s.screen.1 / 720.0).min(1.6) * if has("more-1") { 1.0 } else { 1.15 };
        let middle = (s.screen.0 / 2.0, s.screen.1 * 0.545);
        let at = |(x, y): (f64, f64)| (middle.0 + x * k, middle.1 + y * k);
        let nothing = Action::default();
        let set = self.sets.set();
        let keys = |button: &str| &set.buttons.get(button).unwrap_or(&nothing).keys;
        let look = |button: &str| if is_down(button) { Look::Pressed } else { Look::Plain };

        // its name, and beside it what it does
        let mut pair = |button: &str, (x, y): (f64, f64), wide: f64| {
            if !has(button) {
                return;
            }
            const TAG: f64 = 46.0;
            let (_, name) = names::printed(kind, button);
            let from = x - (TAG + 4.0 + wide) / 2.0;
            let tag = s.put(&format!("tag {button}"), at((from + TAG / 2.0, y)), (TAG * k, 36.0 * k));
            (tag.label, tag.style, tag.look) = (name, Style::Outline, look(button));
            let does = s.put(&format!("part {button}"), at((from + TAG + 4.0 + wide / 2.0, y)), (wide * k, 36.0 * k));
            does.look = look(button);
            match &keys(button)[..] {
                [] => does.label = "-".into(),
                [one] if names::icon(one).is_some() => does.icon = names::icon(one),
                more => does.label = names::together(more, 12),
            }
        };
        let spots = places(kind);
        for (button, at) in [
            ("left-trigger", (-330.0, -215.0)),
            ("right-trigger", (330.0, -215.0)),
            ("left-bumper", (-330.0, -170.0)),
            ("right-bumper", (330.0, -170.0)),
            ("left-stick", spots.press_left),
            ("right-stick", (184.0, 214.0)),
        ] {
            pair(button, at, 88.0);
        }
        for (button, at) in [
            ("guide", (0.0, -125.0)),
            ("select", (-82.0, -70.0)),
            ("start", (82.0, -70.0)),
            ("share", (0.0, -15.0)),
            ("paddle-3", (-410.0, 150.0)),
            ("paddle-4", (-410.0, 194.0)),
            ("paddle-1", (410.0, 150.0)),
            ("paddle-2", (410.0, 194.0)),
        ] {
            pair(button, at, 76.0);
        }
        let more: Vec<String> = (1..=14).map(|n| format!("more-{n}")).filter(|b| has(b)).collect();
        for (n, button) in more.iter().enumerate() {
            let (column, row) = ((n % 7) as f64, (n / 7) as f64);
            let many = (more.len() - n / 7 * 7).min(7) as f64;
            let across = (column - (many - 1.0) / 2.0) * 126.0;
            // one control for both, or there would be more of them than Zohara shows
            let c = s.put(&format!("part {button}"), at((across, 262.0 + row * 42.0)), (118.0 * k, 36.0 * k));
            (c.shape, c.look) = (Shape::Row, if is_down(button) { Look::Marked } else { Look::Plain });
            c.parts = vec![Part::Label(names::printed(kind, button).1), names::part(keys(button))];
        }

        for (button, (x, y)) in
            [("south", (0.0, 62.0)), ("east", (62.0, 0.0)), ("west", (-62.0, 0.0)), ("north", (0.0, -62.0))]
        {
            if has(button) {
                let c = s.put(&format!("part {button}"), at((330.0 + x, -30.0 + y)), (62.0 * k, 62.0 * k));
                (c.shape, c.color, c.look) = (Shape::Circle, names::color(kind, button), look(button));
                match &keys(button)[..] {
                    [] => c.label = "-".into(),
                    [one] if names::icon(one).is_some() => c.icon = names::icon(one),
                    more => c.label = names::together(more, 7),
                }
            }
        }
        if has("up") {
            let c = s.put("cross", at(spots.cross), (146.0 * k, 146.0 * k));
            c.shape = Shape::Cross;
            c.parts = ["up", "left", "down", "right"].map(|b| names::part(keys(b))).into();
            let way = |less: &str, more: &str| f64::from(i8::from(is_down(more)) - i8::from(is_down(less)));
            c.at = (way("left", "right"), way("up", "down"));
        }
        for (side, place) in [(Side::Left, spots.left), (Side::Right, spots.right)] {
            if pad.is_some_and(|p| !p.info.sticks.contains(&side)) {
                continue;
            }
            let (stick, name) = (set.stick(side), side_name(side));
            let c = s.put(&format!("stick {name}"), at(place), (146.0 * k, 146.0 * k));
            c.shape = Shape::Stick;
            c.at = pad.map_or((0.0, 0.0), |p| p.stick(side));
            if stick.job == Job::Keys {
                c.parts = stick.keys.iter().map(|key| names::part(std::slice::from_ref(key))).collect();
            }
            let job = Job::ALL.iter().find(|(job, _)| *job == stick.job).map_or("", |(_, name)| *name);
            s.put(&format!("does {name}"), at((place.0, place.1 - 88.0)), (92.0 * k, 26.0 * k)).label = job.into();
        }
    }

    fn tabs(tab: Tab) -> [Choice; 3] {
        [
            choice("tab keys", "Keys", 76.0, chosen(tab == Tab::Usual)),
            choice("tab more", "More keys", 100.0, chosen(tab == Tab::Rarer)),
            choice("tab mouse", "Mouse", 80.0, chosen(tab == Tab::Mouse)),
        ]
    }

    fn button_page(&self, s: &mut Sheet, button: &str, tab: Tab) {
        let (nothing, set) = (Action::default(), self.sets.set());
        let action = set.buttons.get(button).unwrap_or(&nothing);
        let kind = self.pad().map_or(Kind::Xbox, |p| p.info.kind);
        let is_down = self.pad().is_some_and(|p| p.down.contains(button));
        let title = match names::printed(kind, button).0 {
            // on its own a letter could be a key
            letter if letter.chars().count() < 3 => format!("Button {letter}"),
            name => name,
        };
        let mut bar = vec![
            choice("back", "Back", 84.0, Look::Pressed),
            choice("title", title, 130.0, if is_down { Look::Pressed } else { Look::Plain }),
        ];
        bar.extend(Self::tabs(tab));
        bar.push(choice("nothing", "Nothing", 92.0, chosen(action.keys.is_empty())));
        s.row(27.0, &bar);
        let ways = Way::ALL.map(|(way, name)| choice(format!("way {name}"), name, 104.0, chosen(action.way == way)));
        s.row(73.0, &ways);
        if TRIGGERS.contains(&button) {
            let mut row = vec![choice("title pull", "Pull it", 92.0, Look::Pressed)];
            row.extend(PULLS.map(|(far, name)| choice(format!("pull {name}"), name, 110.0, chosen(set.pull == far))));
            s.row(119.0, &row);
        }
        let is_chosen = |key: &str| action.keys.iter().any(|k| k == key);
        match tab {
            Tab::Usual => s.keys(&USUAL, is_chosen),
            Tab::Rarer => s.keys(&RARER, is_chosen),
            Tab::Mouse => s.acts(is_chosen, false),
        }
    }

    fn stick_page(&self, s: &mut Sheet, side: Side) {
        let stick = self.sets.set().stick(side);
        let title = if side == Side::Left { "Left stick" } else { "Right stick" };
        let mut bar = vec![choice("back", "Back", 84.0, Look::Pressed), choice("title", title, 116.0, Look::Plain)];
        bar.extend(Job::ALL.map(|(job, name)| choice(format!("job {name}"), name, 92.0, chosen(stick.job == job))));
        s.row(27.0, &bar);
        if stick.job == Job::Nothing {
            return;
        }
        let rest = format!("Rest {:.0}%", stick.rest * 100.0);
        let mut second = vec![
            choice("rest-less", "Rest -", 76.0, Look::Plain),
            choice("now rest", rest, 96.0, Look::Pressed),
            choice("rest-more", "Rest +", 76.0, Look::Plain),
        ];
        let at = self.pad().map_or((0.0, 0.0), |p| p.stick(side));
        let presses = stick.pressed(at);
        if stick.job == Job::Keys {
            second.push(choice("ways", if stick.four { "4 ways" } else { "8 ways" }, 84.0, Look::Plain));
            second.push(choice("wasd", "W A S D", 92.0, Look::Plain));
            second.push(choice("arrows", "Arrow keys", 104.0, Look::Plain));
            let one = |(n, (name, key)): (usize, (&str, &String))| {
                choice(
                    format!("place {n}"),
                    format!("{name}: {}", names::short(key)),
                    118.0,
                    chosen(presses.contains(&n)),
                )
            };
            s.row(119.0, &PLACES.into_iter().zip(&stick.keys).enumerate().map(one).collect::<Vec<_>>());
        } else {
            s.row(
                119.0,
                &[
                    choice("slower", "Slower", 84.0, Look::Plain),
                    choice("now speed", format!("Speed {:.0}", stick.speed), 100.0, Look::Pressed),
                    choice("faster", "Faster", 84.0, Look::Plain),
                    choice("fine", "Fine middle", 112.0, chosen(stick.fine)),
                    choice("flip", "Up is down", 112.0, chosen(stick.flip)),
                ],
            );
        }
        s.row(73.0, &second);
        // to try it
        let size = (s.screen.1 * 0.45).min(300.0);
        let middle = (s.screen.0 / 2.0, s.screen.1 * 0.56);
        let c = s.put("try", middle, (size, size));
        (c.shape, c.at) = (Shape::Stick, at);
        if stick.job == Job::Keys {
            c.parts = stick.keys.iter().map(|key| names::part(std::slice::from_ref(key))).collect();
        }
        let counts = stick.drive(at) != (0.0, 0.0) || !presses.is_empty();
        let c = s.put("counts", (middle.0, middle.1 + size / 2.0 + 26.0), (130.0, 32.0));
        (c.label, c.look) = (if counts { "It counts" } else { "It rests" }.into(), chosen(counts));
    }

    /// Which key a stick presses one way.
    fn stick_key_page(&self, s: &mut Sheet, side: Side, place: usize, tab: Tab) {
        let stick = self.sets.set().stick(side);
        let mut bar = vec![choice("back", "Back", 84.0, Look::Pressed)];
        bar.extend(Self::tabs(tab));
        s.row(27.0, &bar);
        let one = |(n, (name, key)): (usize, (&str, &String))| {
            choice(format!("place {n}"), format!("{name}: {}", names::short(key)), 118.0, chosen(n == place))
        };
        s.row(73.0, &PLACES.into_iter().zip(&stick.keys).enumerate().map(one).collect::<Vec<_>>());
        let is_chosen = |key: &str| stick.keys.get(place).is_some_and(|k| k == key);
        match tab {
            Tab::Usual => s.keys(&USUAL, is_chosen),
            Tab::Rarer => s.keys(&RARER, is_chosen),
            Tab::Mouse => s.acts(is_chosen, true),
        }
    }

    fn sets_page(&self, s: &mut Sheet) {
        let mut bar = vec![choice("back", "Back", 84.0, Look::Pressed), choice("rename", "Rename", 92.0, Look::Plain)];
        if self.sets.sets.len() < MOST_SETS {
            bar.push(choice("new", "New", 72.0, Look::Plain));
            bar.push(choice("copy", "Copy", 76.0, Look::Plain));
        }
        if self.sets.sets.len() > 1 {
            bar.push(choice("remove", "Remove", 92.0, Look::Warning));
        }
        s.row(27.0, &bar);
        for (row, sets) in self.sets.sets.chunks(4).enumerate() {
            let one = |(n, set): (usize, &crate::sets::Set)| {
                let n = row * 4 + n;
                choice(format!("set {n}"), &set.name, 180.0, chosen(n == self.sets.now))
            };
            s.row(s.screen.1 * 0.3 + row as f64 * 54.0, &sets.iter().enumerate().map(one).collect::<Vec<_>>());
        }
    }

    fn ready_page(&self, s: &mut Sheet) {
        s.row(27.0, &[choice("back", "Back", 84.0, Look::Pressed), choice("title", "Begin with", 116.0, Look::Plain)]);
        for (row, names) in READY.chunks(3).enumerate() {
            let one = |name: &&str| choice(format!("ready {name}"), *name, 180.0, Look::Plain);
            s.row(s.screen.1 * 0.3 + row as f64 * 54.0, &names.iter().map(one).collect::<Vec<_>>());
        }
    }

    fn name_page(&self, s: &mut Sheet) {
        s.row(
            27.0,
            &[
                choice("back", "Back", 84.0, Look::Pressed),
                choice("title", &self.sets.set().name, 220.0, Look::Marked),
                choice("clear", "Clear", 80.0, Look::Plain),
            ],
        );
        s.keys(&LETTERS, |_| false);
    }

    fn options_page(&self, s: &mut Sheet) {
        s.row(27.0, &[choice("back", "Back", 84.0, Look::Pressed)]);
        let (alone, button) = (self.sets.alone, self.sets.button);
        s.row(
            s.screen.1 * 0.3,
            &[
                choice("title others", "Other apps", 130.0, Look::Pressed),
                choice("alone no", "Hear it too", 130.0, chosen(!alone)),
                choice("alone yes", "Hear nothing", 130.0, chosen(alone)),
            ],
        );
        s.row(
            s.screen.1 * 0.3 + 54.0,
            &[
                choice("title button", "Small button", 130.0, Look::Pressed),
                choice("button yes", "Shown", 130.0, chosen(button)),
                choice("button no", "Hidden", 130.0, chosen(!button)),
            ],
        );
    }
}

/// Which arm of the cross a finger is on.
pub fn arm((x, y): (f64, f64)) -> &'static str {
    match (x.abs() > y.abs(), x < 0.0, y < 0.0) {
        (true, true, _) => "left",
        (true, false, _) => "right",
        (false, _, true) => "up",
        (false, _, false) => "down",
    }
}
