//! What a controller does. What happens on it goes in; keys and controls to show come out, so that all of it can be tested without a
//! controller, a screen or a clock.

use std::collections::{BTreeMap, BTreeSet};

use zohara_extension::Touch;
use zohara_extension::controller::{Connected, Press, Pull, Side, Tilt};

use crate::names::{self, Act};
use crate::pages::arm;
use crate::sets::{Job, LONGEST_NAME, MOST_KEYS, MOST_SETS, PULLS, REST, SPEED, Set, Sets, TRIGGERS, WASD, Way};

/// How long a key is down that is only pressed for a moment, and how long each half of a key that repeats takes. In seconds.
const MOMENT: f64 = 0.05;
/// How long select and start have to be held together to open the page or to close it.
const TOGETHER: f64 = 0.8;
/// How long the name of a set is shown that was just chosen on the controller.
const NAME: f64 = 1.6;
/// How far the pointer goes in a second for each step of the speed, and how many steps the wheel turns.
const FAR: f64 = 180.0;
const TURNS: f64 = 2.5;
/// How much less a trigger has to be pulled to let go again, so that it does not flutter.
const SLACK: f64 = 0.08;

#[derive(Debug, Clone, PartialEq)]
pub enum Do {
    Press(String),
    Release(String),
    /// Moves the pointer.
    Move(f64, f64),
    /// Turns the wheel.
    Scroll(i32, i32),
    /// Hear the controllers from now on, and whether alone; or do not.
    Listen(Option<bool>),
    /// The screen looks different now.
    Draw,
    /// The sets changed for good.
    Keep,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Usual,
    Rarer,
    Mouse,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Page {
    /// The controller presses keys. On all others it does not.
    Play,
    /// The picture of it.
    Controller,
    /// What one button does, and which keys are shown.
    Button(String, Tab),
    /// What a stick does.
    Stick(Side),
    /// Which key it presses one way.
    StickKey(Side, usize, Tab),
    Sets,
    /// What a new set begins with.
    Ready,
    Name,
    Options,
}

/// A controller that is connected.
#[derive(Debug, Clone)]
pub struct Pad {
    pub info: Connected,
    /// Its buttons that are held, the triggers among them.
    pub down: BTreeSet<String>,
    /// Those that were held already when playing began: they count from the next time.
    stale: BTreeSet<String>,
    sticks: [(f64, f64); 2],
}

impl Pad {
    pub fn has(&self, button: &str) -> bool {
        match button {
            "left-trigger" => self.info.triggers.contains(&Side::Left),
            "right-trigger" => self.info.triggers.contains(&Side::Right),
            other => self.info.buttons.iter().any(|b| b == other),
        }
    }

    pub fn stick(&self, side: Side) -> (f64, f64) {
        self.sticks[side as usize]
    }

    /// The buttons that do something now.
    fn held(&self) -> impl Iterator<Item = &String> {
        self.down.difference(&self.stale)
    }
}

pub struct App {
    pub sets: Sets,
    pub page: Page,
    pub pads: BTreeMap<u32, Pad>,
    /// The one that was used last: its picture is shown.
    last: Option<u32>,
    pub screen: (f64, f64),
    /// What each finger on the screen went down on.
    fingers: BTreeMap<u32, String>,
    /// Buttons whose keys stay down without them.
    stays: BTreeSet<String>,
    /// Keys that are only down for a moment, and how much of it is left.
    moments: Vec<(Vec<String>, f64)>,
    /// How long select and start are held together.
    together: Option<f64>,
    /// For how much longer the name of the set is shown.
    pub shows_name: Option<f64>,
    /// Goes on while something repeats.
    clock: f64,
    /// What is left of a step of the wheel.
    rolled: (f64, f64),
    /// The keys that are down, in the order in which they went down.
    down: Vec<String>,
    pub may_listen: bool,
    pub may_press: bool,
    may_point: bool,
    /// What was last asked for with `Do::Listen`.
    listens: Option<bool>,
}

fn keys_for(name: &str) -> Option<Act> {
    names::act(name).filter(|a| matches!(a, Act::NextSet | Act::Page))
}

impl App {
    pub fn new(sets: Sets) -> Self {
        Self {
            sets,
            page: Page::Play,
            pads: BTreeMap::new(),
            last: None,
            screen: (1280.0, 720.0),
            fingers: BTreeMap::new(),
            stays: BTreeSet::new(),
            moments: Vec::new(),
            together: None,
            shows_name: None,
            clock: 0.0,
            rolled: (0.0, 0.0),
            down: Vec::new(),
            may_listen: false,
            may_press: false,
            may_point: false,
            listens: None,
        }
    }

    /// The controller to show.
    pub fn pad(&self) -> Option<&Pad> {
        self.last.and_then(|n| self.pads.get(&n)).or_else(|| self.pads.values().next())
    }

    pub fn screen(&mut self, w: f64, h: f64) -> Vec<Do> {
        self.screen = (w, h);
        vec![Do::Draw]
    }

    /// What Settings lets it do and this desktop can.
    pub fn may(&mut self, listen: bool, press: bool, point: bool) -> Vec<Do> {
        if !listen {
            // Zohara has stopped it already, and let go of what it held
            (self.listens, self.last) = (None, None);
            self.pads.clear();
        }
        let let_go = (self.may_press && !press) || (self.may_point && !point) || (self.may_listen && !listen);
        (self.may_listen, self.may_press, self.may_point) = (listen, press, point);
        if let_go {
            self.stays.clear();
            self.moments.clear();
        }
        let mut what = self.settle();
        what.push(Do::Draw);
        what
    }

    pub fn connected(&mut self, info: Connected) -> Vec<Do> {
        let number = info.controller;
        let new = Pad { info, down: BTreeSet::new(), stale: BTreeSet::new(), sticks: [(0.0, 0.0); 2] };
        self.pads.insert(number, new);
        self.last = Some(number);
        vec![Do::Draw]
    }

    pub fn gone(&mut self, number: u32) -> Vec<Do> {
        self.pads.remove(&number);
        self.together = None;
        if self.pads.is_empty() {
            self.stays.clear();
            self.moments.clear();
        }
        let mut what = self.settle();
        what.push(Do::Draw);
        what
    }

    pub fn button(&mut self, press: &Press, down: bool) -> Vec<Do> {
        self.change(press.controller, &press.button, down)
    }

    pub fn pull(&mut self, pull: Pull) -> Vec<Do> {
        let name = TRIGGERS[pull.trigger as usize];
        let Some(pad) = self.pads.get(&pull.controller) else { return Vec::new() };
        let (enough, was) = (self.sets.set().pull, pad.down.contains(name));
        let is = pull.to >= if was { enough - SLACK } else { enough };
        if is == was { Vec::new() } else { self.change(pull.controller, name, is) }
    }

    pub fn tilt(&mut self, tilt: Tilt) -> Vec<Do> {
        let Some(pad) = self.pads.get_mut(&tilt.controller) else { return Vec::new() };
        pad.sticks[tilt.stick as usize] = (tilt.x, tilt.y);
        if tilt.x.hypot(tilt.y) > 0.5 {
            self.last = Some(tilt.controller);
        }
        if self.driven().1 == (0.0, 0.0) {
            self.rolled = (0.0, 0.0);
        }
        let mut what = self.settle();
        // the pictures of it are on these
        if matches!(self.page, Page::Controller | Page::Stick(_)) {
            what.push(Do::Draw);
        }
        what
    }

    /// A button or a trigger went down or up.
    fn change(&mut self, number: u32, button: &str, down: bool) -> Vec<Do> {
        let Some(pad) = self.pads.get_mut(&number) else { return Vec::new() };
        let changed = if down { pad.down.insert(button.into()) } else { pad.down.remove(button) };
        if !changed {
            return Vec::new();
        }
        let stale = !down && pad.stale.remove(button);
        let both = ["select", "start"].iter().all(|b| pad.down.contains(*b));
        self.together = match both {
            false => None,
            true if down && ["select", "start"].contains(&button) => Some(0.0),
            true => self.together,
        };
        self.last = Some(number);
        if self.page != Page::Play {
            // on the page about a button, another one is chosen by pressing it
            let chooses = matches!(self.page, Page::Controller | Page::Button(..) | Page::Stick(_));
            if chooses && !down && !stale {
                let tab = if let Page::Button(_, tab) = self.page { tab } else { Tab::Usual };
                return self.go(Page::Button(button.into(), tab));
            }
            return vec![Do::Draw];
        }
        if down && let Some(action) = self.sets.set().buttons.get(button).cloned() {
            match action.keys.iter().find_map(|k| keys_for(k)) {
                Some(Act::Page) => return self.go(Page::Controller),
                Some(Act::NextSet) => return self.next_set(),
                _ => {}
            }
            match action.way {
                Way::Stays => {
                    if !self.stays.remove(button) {
                        self.stays.insert(button.into());
                    }
                }
                Way::Once => self.moments.push((action.keys, MOMENT)),
                // begins with its key down
                Way::Repeats if !self.repeats() || self.clock > MOMENT * 2.0 => self.clock = 0.0,
                Way::Repeats | Way::Hold => {}
            }
        }
        self.settle()
    }

    fn next_set(&mut self) -> Vec<Do> {
        self.sets.now = (self.sets.now + 1) % self.sets.sets.len();
        let mut what = self.go(Page::Play);
        self.shows_name = Some(NAME);
        what.push(Do::Keep);
        what
    }

    /// Whether any button that is held repeats its keys.
    fn repeats(&self) -> bool {
        let set = self.sets.set();
        let repeats = |b: &String| set.buttons.get(b).is_some_and(|a| a.way == Way::Repeats && !a.keys.is_empty());
        self.plays() && self.pads.values().flat_map(Pad::held).any(repeats)
    }

    fn plays(&self) -> bool {
        self.page == Page::Play && self.sets.on && self.may_listen
    }

    /// The keys that are to be down now.
    fn wanted(&self) -> Vec<String> {
        if !self.plays() {
            return Vec::new();
        }
        let set = self.sets.set();
        let mut all: Vec<&String> = Vec::new();
        for pad in self.pads.values() {
            for action in pad.held().filter_map(|b| set.buttons.get(b)) {
                let is_down = match action.way {
                    Way::Hold => true,
                    Way::Repeats => (self.clock / MOMENT) as u64 % 2 == 0,
                    Way::Stays | Way::Once => false,
                };
                all.extend(action.keys.iter().filter(|_| is_down));
            }
            for side in [Side::Left, Side::Right] {
                let stick = set.stick(side);
                all.extend(stick.pressed(pad.stick(side)).into_iter().map(|n| &stick.keys[n]));
            }
        }
        all.extend(self.stays.iter().filter_map(|b| set.buttons.get(b)).flat_map(|a| &a.keys));
        all.extend(self.moments.iter().flat_map(|(keys, _)| keys));
        let may = |k: &&String| if names::act(k).is_some() { self.may_point } else { self.may_press };
        all.into_iter().filter(|k| keys_for(k).is_none()).filter(may).cloned().collect()
    }

    /// Presses and releases what is needed for the right keys to be down, and asks for the controllers or lets go of them. Letting go
    /// goes backwards: Ctrl after C.
    fn settle(&mut self) -> Vec<Do> {
        let wanted = self.wanted();
        let mut what: Vec<Do> =
            self.down.iter().rev().filter(|k| !wanted.contains(k)).cloned().map(Do::Release).collect();
        self.down.retain(|k| wanted.contains(k));
        for key in wanted {
            if !self.down.contains(&key) {
                self.down.push(key.clone());
                what.push(Do::Press(key));
            }
        }
        // also on the pages, where it can be tried
        let listens = (self.may_listen && (self.sets.on || self.page != Page::Play)).then_some(self.sets.alone);
        if listens != self.listens && self.may_listen {
            self.listens = listens;
            if listens.is_none() {
                self.pads.clear();
            }
            what.push(Do::Listen(listens));
        }
        what
    }

    /// The sticks that move the pointer or turn the wheel, and how much.
    fn driven(&self) -> ((f64, f64), (f64, f64)) {
        let (mut pointer, mut wheel) = ((0.0, 0.0), (0.0, 0.0));
        if !self.plays() || !self.may_point {
            return (pointer, wheel);
        }
        for pad in self.pads.values() {
            for side in [Side::Left, Side::Right] {
                let stick = self.sets.set().stick(side);
                let (x, y) = stick.drive(pad.stick(side));
                let to = if stick.job == Job::Wheel { &mut wheel } else { &mut pointer };
                // the farthest of them, not all together: some programs show each controller a second time
                let far = |now: f64, new: f64| if new.abs() > now.abs() { new } else { now };
                *to = (far(to.0, x * stick.speed), far(to.1, y * stick.speed));
            }
        }
        (pointer, wheel)
    }

    /// Whether something here goes by the clock now, and wants `tick`.
    pub fn ticks(&self) -> bool {
        const NONE: (f64, f64) = (0.0, 0.0);
        !self.moments.is_empty()
            || self.together.is_some()
            || self.shows_name.is_some()
            || self.repeats()
            || self.driven() != (NONE, NONE)
    }

    /// This many seconds went by.
    pub fn tick(&mut self, time: f64) -> Vec<Do> {
        let mut what = Vec::new();
        self.moments.iter_mut().for_each(|(_, left)| *left -= time);
        self.moments.retain(|(_, left)| *left > 0.0);
        self.clock += time;
        if let Some(left) = &mut self.shows_name {
            *left -= time;
            if *left <= 0.0 {
                self.shows_name = None;
                what.push(Do::Draw);
            }
        }
        if let Some(held) = &mut self.together {
            *held += time;
            if *held >= TOGETHER {
                self.together = None;
                what.extend(self.go(if self.page == Page::Play { Page::Controller } else { Page::Play }));
                return what;
            }
        }
        what.extend(self.settle());
        let (pointer, wheel) = self.driven();
        // hundredths are finer than any screen
        let far = |v: f64| (v * FAR * time * 100.0).round() / 100.0;
        if (far(pointer.0), far(pointer.1)) != (0.0, 0.0) {
            what.push(Do::Move(far(pointer.0), far(pointer.1)));
        }
        let turn = |rolled: &mut f64, by: f64| {
            *rolled += by * TURNS * time;
            let steps = rolled.trunc();
            *rolled -= steps;
            steps as i32
        };
        let steps = (turn(&mut self.rolled.0, wheel.0), turn(&mut self.rolled.1, wheel.1));
        if steps != (0, 0) {
            what.push(Do::Scroll(steps.0.clamp(-10, 10), steps.1.clamp(-10, 10)));
        }
        what
    }

    /// To another page. Nothing stays down.
    fn go(&mut self, page: Page) -> Vec<Do> {
        self.stays.clear();
        self.moments.clear();
        self.fingers.clear();
        self.shows_name = None;
        self.rolled = (0.0, 0.0);
        let new_kind = (self.page == Page::Play) != (page == Page::Play);
        if new_kind || page == Page::Play {
            // what is held now was not meant for there
            self.pads.values_mut().for_each(|p| p.stale = p.down.clone());
        }
        self.page = page;
        let mut what = self.settle();
        what.push(Do::Draw);
        what
    }

    pub fn finger_down(&mut self, t: &Touch) -> Vec<Do> {
        // one control, but four buttons
        let what = if t.control == "cross" { format!("part {}", arm((t.x, t.y))) } else { t.control.clone() };
        self.fingers.insert(t.touch, what);
        Vec::new()
    }

    pub fn finger_up(&mut self, touch: u32) -> Vec<Do> {
        match self.fingers.remove(&touch) {
            Some(control) => self.tapped(&control),
            None => Vec::new(),
        }
    }

    pub fn finger_cancel(&mut self, touch: u32) {
        self.fingers.remove(&touch);
    }

    /// Changes the set in use, for good.
    fn edit(&mut self, how: impl FnOnce(&mut Set)) -> Vec<Do> {
        how(self.sets.set_mut());
        vec![Do::Draw, Do::Keep]
    }

    fn kept(&mut self, page: Page) -> Vec<Do> {
        let mut what = self.go(page);
        what.push(Do::Keep);
        what
    }

    fn tapped(&mut self, control: &str) -> Vec<Do> {
        let (word, rest) = control.split_once(' ').unwrap_or((control, ""));
        let side = if rest == "left" { Side::Left } else { Side::Right };
        match (word, self.page.clone()) {
            ("open", Page::Play) => self.go(Page::Controller),
            ("back", Page::Name | Page::Ready) => self.go(Page::Sets),
            ("back", Page::Button(..) | Page::Stick(_) | Page::Sets | Page::Options) => self.go(Page::Controller),
            ("back", Page::StickKey(side, ..)) => self.go(Page::Stick(side)),

            ("done", Page::Controller) => self.go(Page::Play),
            ("sets", Page::Controller) => self.go(Page::Sets),
            ("options", Page::Controller) => self.go(Page::Options),
            ("switch", Page::Controller) => {
                self.sets.on = !self.sets.on;
                self.kept(Page::Controller)
            }
            ("part" | "tag", Page::Controller) => self.go(Page::Button(rest.into(), Tab::Usual)),
            ("stick" | "does", Page::Controller) => self.go(Page::Stick(side)),

            ("tab", Page::Button(button, _)) => self.go(Page::Button(button, tab(rest))),
            ("nothing", Page::Button(button, _)) => self.edit(|s| {
                s.buttons.remove(&button);
            }),
            ("key", Page::Button(button, _)) if names::is_known(rest) => {
                self.edit(|s| toggle(&mut s.buttons.entry(button).or_default().keys, rest))
            }
            ("way", Page::Button(button, _)) => match Way::ALL.iter().find(|(_, name)| *name == rest) {
                Some((way, _)) => self.edit(|s| s.buttons.entry(button).or_default().way = *way),
                None => Vec::new(),
            },
            ("pull", Page::Button(..)) => match PULLS.iter().find(|(_, name)| *name == rest) {
                Some((far, _)) => self.edit(|s| s.pull = *far),
                None => Vec::new(),
            },

            ("tab", Page::StickKey(side, place, _)) => self.go(Page::StickKey(side, place, tab(rest))),
            ("place", Page::Stick(side)) => self.choose_place(side, rest, Tab::Usual),
            ("place", Page::StickKey(side, _, tab)) => self.choose_place(side, rest, tab),
            ("key", Page::StickKey(side, place, _)) if names::is_known(rest) && keys_for(rest).is_none() => {
                self.edit(|s| s.stick_mut(side).keys[place] = rest.into())
            }
            ("job", Page::Stick(side)) => match Job::ALL.iter().find(|(_, name)| *name == rest) {
                Some((job, _)) => self.edit(|s| s.stick_mut(side).job = *job),
                None => Vec::new(),
            },
            ("wasd", Page::Stick(side)) => self.edit(|s| s.stick_mut(side).keys = WASD.map(String::from)),
            ("arrows", Page::Stick(side)) => {
                self.edit(|s| s.stick_mut(side).keys = crate::sets::PLACES.map(String::from))
            }
            ("ways", Page::Stick(side)) => self.edit(|s| s.stick_mut(side).four ^= true),
            ("fine", Page::Stick(side)) => self.edit(|s| s.stick_mut(side).fine ^= true),
            ("flip", Page::Stick(side)) => self.edit(|s| s.stick_mut(side).flip ^= true),
            ("slower" | "faster", Page::Stick(side)) => {
                let by = if word == "faster" { 1.0 } else { -1.0 };
                self.edit(|s| {
                    let speed = &mut s.stick_mut(side).speed;
                    *speed = (*speed + by).clamp(*SPEED.start(), *SPEED.end());
                })
            }
            ("rest-less" | "rest-more", Page::Stick(side)) => {
                let by = if word == "rest-more" { 0.02 } else { -0.02 };
                self.edit(|s| {
                    let rest = &mut s.stick_mut(side).rest;
                    *rest = ((*rest + by) * 100.0).round() / 100.0;
                    *rest = rest.clamp(*REST.start(), *REST.end());
                })
            }

            ("set", Page::Sets) => match rest.parse::<usize>() {
                Ok(n) if n < self.sets.sets.len() => {
                    self.sets.now = n;
                    self.kept(Page::Sets)
                }
                _ => Vec::new(),
            },
            ("rename", Page::Sets) => self.go(Page::Name),
            ("new", Page::Sets) if self.sets.sets.len() < MOST_SETS => self.go(Page::Ready),
            ("copy", Page::Sets) if self.sets.sets.len() < MOST_SETS => self.add(self.sets.set().clone()),
            ("remove", Page::Sets) if self.sets.sets.len() > 1 => {
                self.sets.sets.remove(self.sets.now);
                self.sets.now = self.sets.now.min(self.sets.sets.len() - 1);
                self.kept(Page::Sets)
            }
            ("ready", Page::Ready) => match Set::ready(rest) {
                Some(set) => self.add(set),
                None => Vec::new(),
            },

            ("clear", Page::Name) => self.edit(|s| s.name.clear()),
            ("key", Page::Name) => self.edit(|s| write(&mut s.name, rest)),

            ("alone", Page::Options) => {
                self.sets.alone = rest == "yes";
                self.kept(Page::Options)
            }
            ("button", Page::Options) => {
                self.sets.button = rest == "yes";
                self.kept(Page::Options)
            }
            _ => Vec::new(),
        }
    }

    fn choose_place(&mut self, side: Side, place: &str, tab: Tab) -> Vec<Do> {
        match place.parse() {
            Ok(place @ 0..4) => self.go(Page::StickKey(side, place, tab)),
            _ => Vec::new(),
        }
    }

    /// One more set, with a name that no other has, and it is the one in use.
    fn add(&mut self, mut set: Set) -> Vec<Do> {
        let is_taken = |name: &str| self.sets.sets.iter().any(|s| s.name == name);
        let first = set.name.clone();
        let another = |n: usize| {
            let number = format!(" {n}");
            let room = LONGEST_NAME - number.len();
            first.trim_end().chars().take(room).collect::<String>().trim_end().to_owned() + &number
        };
        if is_taken(&set.name) {
            set.name = (2..).map(another).find(|name| !is_taken(name)).expect("there are only a few");
        }
        self.sets.sets.push(set);
        self.sets.now = self.sets.sets.len() - 1;
        self.kept(Page::Sets)
    }
}

fn tab(name: &str) -> Tab {
    match name {
        "more" => Tab::Rarer,
        "mouse" => Tab::Mouse,
        _ => Tab::Usual,
    }
}

/// Adds a key to those a button presses together, or takes it away. Shift, Ctrl and Alt go with another one; any other takes the place of
/// the one before.
fn toggle(keys: &mut Vec<String>, key: &str) {
    if let Some(n) = keys.iter().position(|k| k == key) {
        keys.remove(n);
        return;
    }
    let goes_with = |k: &str| ["Shift", "Ctrl", "Alt"].contains(&k);
    if keys_for(key).is_some() || keys.iter().any(|k| keys_for(k).is_some()) {
        keys.clear();
    }
    if goes_with(key) {
        // it has to go down first
        let first = keys.iter().take_while(|k| goes_with(k)).count();
        keys.insert(first, key.into());
    } else {
        keys.retain(|k| goes_with(k));
        keys.push(key.into());
    }
    keys.truncate(MOST_KEYS);
}

/// Types on the name of a set. Words begin with a large letter.
fn write(name: &mut String, key: &str) {
    if key == "Backspace" {
        name.pop();
        return;
    }
    if name.chars().count() >= LONGEST_NAME {
        return;
    }
    let begins = name.is_empty() || name.ends_with([' ', '-']);
    match key {
        "Space" if begins => {}
        "Space" => name.push(' '),
        one if one.len() == 1 => name.push_str(&if begins { one.to_uppercase() } else { one.to_lowercase() }),
        _ => {}
    }
}
