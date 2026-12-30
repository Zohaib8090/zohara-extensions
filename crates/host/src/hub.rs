//! Every decision the host makes about a call: is it allowed, does it make sense, what is to be done. It does no input or output, so all
//! of it can be tested: calls and touches go in, `Effect`s come out.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{Value, json};
use zohara_extension_protocol::controller::{Connected, Gone, Listen, Side};
use zohara_extension_protocol::manifest::Manifest;
use zohara_extension_protocol::overlay::{Control, Scene, Touch};
use zohara_extension_protocol::pointer::{self, is_button};
use zohara_extension_protocol::{Access, Call, Error, Kind, Message, keys, split_call};

use crate::controllers::Said;

/// How long after the last finger has lifted a key may still be pressed.
const AFTER: Duration = Duration::from_millis(250);
/// How many different keys one touch is good for: the four of a stick, or a key with three modifiers. The same ones may be pressed again
/// and again, as a stick does when it goes round.
const KEYS_A_TOUCH: usize = 4;
/// How far a stick or a trigger of a controller has to be from its rest to count as held. Less than extensions count, so that none has to know it.
const HELD: f64 = 0.1;

/// Something the host has to do.
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    /// Tell an extension.
    Tell(String, Message),
    /// Put these controls of an extension on the screen, in place of the ones before.
    Show(String, Vec<Control>),
    Key(u32, bool),
    Button(u32, bool),
    Move(pointer::Move),
    Scroll(pointer::Scroll),
    /// Listen to controllers from now on, and whether alone; or to none.
    Controllers(Option<bool>),
}

/// What makes a key or a button of the mouse go down or up.
fn change(code: u32, down: bool) -> Effect {
    if is_button(code) { Effect::Button(code, down) } else { Effect::Key(code, down) }
}

/// What a finger did on a control.
#[derive(Debug, Clone, PartialEq)]
pub enum Finger {
    Down(Touch),
    Move(Touch),
    Up(Touch),
    Cancel(u32),
}

struct Running {
    manifest: Manifest,
    allow: BTreeSet<String>,
    scene: Scene,
    fingers: BTreeSet<u32>,
    lifted: Option<Instant>,
    /// Whether it listens to controllers, and wants them alone.
    listens: Option<Listen>,
    /// What the person holds on them: the controller, and which button, stick or trigger.
    holds: BTreeSet<(u32, String)>,
    /// The different keys pressed since the first of the fingers and controller buttons that are down now, and how many there may be.
    used: BTreeSet<u32>,
    room: usize,
    /// Keys and buttons of the mouse: no number is both.
    held: BTreeSet<u32>,
}

impl Running {
    /// Whether a finger is on one of its controls or a button of a controller that it hears is held, or was a moment ago.
    fn is_touched(&self, now: Instant) -> bool {
        self.is_held() || self.lifted.is_some_and(|t| now.duration_since(t) <= AFTER)
    }

    fn is_held(&self) -> bool {
        !self.fingers.is_empty() || !self.holds.is_empty()
    }

    /// One more finger or button is about to go down.
    fn is_about_to_be_touched(&mut self) {
        if !self.is_held() {
            self.used.clear();
            self.room = 0;
        }
        self.room += KEYS_A_TOUCH;
    }

    fn holds(&mut self, what: (u32, String), held: bool, now: Instant) {
        if held && !self.holds.contains(&what) {
            self.is_about_to_be_touched();
            self.holds.insert(what);
        } else if !held && self.holds.remove(&what) {
            self.lifted = Some(now);
        }
    }
}

#[derive(Default)]
pub struct Hub {
    /// The versions of APIs that something on this desktop answers.
    available: BTreeSet<(String, u32)>,
    running: BTreeMap<String, Running>,
    screen: Option<(f64, f64)>,
    /// The controllers that are connected, while anybody listens.
    controllers: BTreeMap<u32, Connected>,
    /// What was last asked for with `Effect::Controllers`.
    wants: Option<bool>,
    /// The screen is locked, or somebody else uses the computer now.
    away: bool,
}

fn event(name: &str, with: impl Serialize) -> Message {
    Message::Event { event: name.into(), with: serde_json::to_value(with).unwrap_or_default() }
}

fn read<T: serde::de::DeserializeOwned>(with: Value) -> Result<T, Error> {
    serde_json::from_value(with).map_err(|e| Error::invalid(e.to_string()))
}

impl Hub {
    pub fn new(available: impl IntoIterator<Item = (String, u32)>) -> Self {
        Self { available: available.into_iter().collect(), ..Self::default() }
    }

    /// An extension was started. The first thing it hears is what it may do.
    pub fn started(&mut self, manifest: Manifest, allow: BTreeSet<String>) -> Vec<Effect> {
        let id = manifest.id.clone();
        let new = Running {
            manifest,
            allow,
            scene: Scene::default(),
            fingers: BTreeSet::new(),
            lifted: None,
            listens: None,
            holds: BTreeSet::new(),
            used: BTreeSet::new(),
            room: 0,
            held: BTreeSet::new(),
        };
        self.running.insert(id.clone(), new);
        self.tell_access(&id)
    }

    /// An extension ended, whatever the reason: nothing of it stays on the screen or held down.
    pub fn ended(&mut self, id: &str) -> Vec<Effect> {
        let mut effects = self.release_all(id, |_| true);
        if let Some(gone) = self.running.remove(id)
            && !gone.scene.controls.is_empty()
        {
            effects.push(Effect::Show(id.into(), Vec::new()));
        }
        effects.extend(self.rethink_controllers());
        effects
    }

    /// The person changed what an extension may do.
    pub fn allow(&mut self, id: &str, allow: BTreeSet<String>) -> Vec<Effect> {
        let Some(r) = self.running.get_mut(id) else { return Vec::new() };
        if r.allow == allow {
            return Vec::new();
        }
        r.allow = allow;
        let mut effects = Vec::new();
        if !r.allow.contains("overlay") && !r.scene.controls.is_empty() {
            r.scene = Scene::default();
            r.fingers.clear();
            effects.push(Effect::Show(id.into(), Vec::new()));
        }
        if !r.allow.contains("keys") {
            effects.extend(self.release_all(id, |code| !is_button(code)));
        }
        if !self.running.get(id).is_some_and(|r| r.allow.contains("pointer")) {
            effects.extend(self.release_all(id, is_button));
        }
        if self.running.get(id).is_some_and(|r| r.listens.is_some() && !r.allow.contains("controller")) {
            effects.extend(self.stop_listening(id));
        }
        effects.extend(self.tell_access(id));
        effects
    }

    /// The screen is locked, or somebody else uses the computer: a controller must not type there. Or that is over.
    pub fn away(&mut self, away: bool) -> Vec<Effect> {
        self.away = away;
        self.rethink_controllers()
    }

    /// Asks for the controllers when somebody listens, and lets go of them when nobody does.
    fn rethink_controllers(&mut self) -> Vec<Effect> {
        let listens: Vec<Listen> = self.running.values().filter_map(|r| r.listens).collect();
        let wants = (!listens.is_empty() && !self.away).then(|| listens.iter().any(|l| l.alone));
        if wants == self.wants {
            return Vec::new();
        }
        self.wants = wants;
        let mut effects = Vec::new();
        if wants.is_none() {
            // for those that still listen it is as if all were unplugged
            let gone = std::mem::take(&mut self.controllers);
            for id in self.running.keys().cloned().collect::<Vec<_>>() {
                if self.running[&id].listens.is_some() {
                    effects.extend(
                        gone.keys()
                            .map(|n| Effect::Tell(id.clone(), event("controller/1.gone", Gone { controller: *n }))),
                    );
                    effects.extend(self.let_go_of_controllers(&id));
                }
            }
        }
        effects.push(Effect::Controllers(wants));
        effects
    }

    /// Nothing counts as held on a controller any more, and what it holds down for the person goes up.
    fn let_go_of_controllers(&mut self, id: &str) -> Vec<Effect> {
        let Some(r) = self.running.get_mut(id) else { return Vec::new() };
        r.holds.clear();
        r.lifted = None;
        if r.fingers.is_empty() { self.release_all(id, |_| true) } else { Vec::new() }
    }

    fn listen(&mut self, id: &str, how: Listen) -> Vec<Effect> {
        let r = self.running.get_mut(id).expect("checked by the caller");
        let is_new = r.listens.replace(how).is_none();
        let mut effects = Vec::new();
        if is_new {
            let there = self.controllers.values();
            effects.extend(there.map(|c| Effect::Tell(id.into(), event("controller/1.connected", c))));
        }
        effects.extend(self.rethink_controllers());
        effects
    }

    fn stop_listening(&mut self, id: &str) -> Vec<Effect> {
        let Some(r) = self.running.get_mut(id).filter(|r| r.listens.is_some()) else { return Vec::new() };
        r.listens = None;
        let mut effects = self.let_go_of_controllers(id);
        effects.extend(self.rethink_controllers());
        effects
    }

    /// Something happened on a controller. Everyone who listens hears it.
    pub fn controller(&mut self, said: Said, now: Instant) -> Vec<Effect> {
        // what was still on its way when the last one stopped listening
        if self.wants.is_none() {
            return Vec::new();
        }
        let side = |s: Side, what: &str| format!("{what} {}", if s == Side::Left { "left" } else { "right" });
        let (message, held) = match said {
            Said::Connected(c) => {
                let message = event("controller/1.connected", &c);
                self.controllers.insert(c.controller, c);
                (message, None)
            }
            Said::Gone(gone) => {
                self.controllers.remove(&gone.controller);
                for r in self.running.values_mut() {
                    let before = r.holds.len();
                    r.holds.retain(|(n, _)| *n != gone.controller);
                    if r.holds.len() < before {
                        // long enough to let go; nothing new begins with a controller that is not there
                        r.lifted = Some(now);
                    }
                }
                (event("controller/1.gone", gone), None)
            }
            Said::Down(p) => (event("controller/1.down", &p), Some(((p.controller, p.button), true))),
            Said::Up(p) => (event("controller/1.up", &p), Some(((p.controller, p.button), false))),
            Said::Tilt(t) => {
                let held = t.x.hypot(t.y) >= HELD;
                (event("controller/1.tilt", t), Some(((t.controller, side(t.stick, "stick")), held)))
            }
            Said::Pull(p) => {
                (event("controller/1.pull", p), Some(((p.controller, side(p.trigger, "trigger")), p.to >= HELD)))
            }
        };
        let mut effects = Vec::new();
        for (id, r) in self.running.iter_mut().filter(|(_, r)| r.listens.is_some()) {
            if let Some((what, held)) = held.clone() {
                r.holds(what, held, now);
            }
            effects.push(Effect::Tell(id.clone(), message.clone()));
        }
        effects
    }

    /// The screen has another size.
    pub fn screen(&mut self, size: (f64, f64)) -> Vec<Effect> {
        if self.screen == Some(size) {
            return Vec::new();
        }
        self.screen = Some(size);
        let mut effects = Vec::new();
        for id in self.running.keys().cloned().collect::<Vec<_>>() {
            // what was a small part of a large screen may be most of a small one
            if let Some(r) = self.running.get_mut(&id)
                && !r.scene.fits(size)
            {
                r.scene = Scene::default();
                effects.push(Effect::Show(id.clone(), Vec::new()));
            }
            effects.extend(self.tell_size(&id));
        }
        effects
    }

    pub fn finger(&mut self, id: &str, finger: Finger, now: Instant) -> Vec<Effect> {
        let Some(r) = self.running.get_mut(id) else { return Vec::new() };
        let message = match finger {
            Finger::Down(t) => {
                r.is_about_to_be_touched();
                r.fingers.insert(t.touch);
                event("overlay/1.down", t)
            }
            // a finger that this extension does not have (any more) is none of its business
            Finger::Move(t) if r.fingers.contains(&t.touch) => event("overlay/1.move", t),
            Finger::Up(t) if r.fingers.remove(&t.touch) => {
                r.lifted = Some(now);
                event("overlay/1.up", t)
            }
            Finger::Cancel(touch) if r.fingers.remove(&touch) => event("overlay/1.cancel", json!({ "touch": touch })),
            _ => return Vec::new(),
        };
        vec![Effect::Tell(id.into(), message)]
    }

    pub fn call(&mut self, id: &str, call: Call, now: Instant) -> Vec<Effect> {
        if !self.running.contains_key(id) {
            return Vec::new();
        }
        let answer = call.id;
        match self.carry_out(id, call, now) {
            Ok(mut effects) => {
                effects.push(Effect::Tell(id.into(), Message::Done { answer, ok: Value::Null }));
                effects
            }
            Err(error) => vec![Effect::Tell(id.into(), Message::Refused { answer, error })],
        }
    }

    fn carry_out(&mut self, id: &str, call: Call, now: Instant) -> Result<Vec<Effect>, Error> {
        let named = split_call(&call.call);
        let (api, version, name) = named
            .ok_or_else(|| Error::invalid(format!("{:?} is not a call; they look like overlay/1.show", call.call)))?;
        let r = self.running.get(id).expect("checked by the caller");
        if r.manifest.uses(api) != Some(version) {
            return Err(Error::invalid(format!("extension.json does not name {api} with version {version}")));
        }
        match self.access(r, api, version) {
            Access::Allowed => {}
            Access::Denied => return Err(Error::new(Kind::Denied, format!("{api} is not allowed in Settings"))),
            Access::Unavailable => {
                return Err(Error::new(Kind::Unavailable, format!("nothing on this desktop answers {api}/{version}")));
            }
        }
        match (api, version, name) {
            ("overlay", 1, "show") => self.show(id, read(call.with)?),
            ("keys", 1, "press") => self.press(id, read(call.with)?, now),
            ("keys", 1, "release") => self.release(id, read(call.with)?),
            ("keys", 1, "release-all") => Ok(self.release_all(id, |code| !is_button(code))),
            ("pointer", 1, "press") => self.press_button(id, read(call.with)?, now),
            ("pointer", 1, "release") => {
                let press: pointer::Press = read(call.with)?;
                Ok(self.let_go(id, press.button.code()).into_iter().collect())
            }
            ("pointer", 1, "release-all") => Ok(self.release_all(id, is_button)),
            ("pointer", 1, "move") => {
                let by = read::<pointer::Move>(call.with)?.check().map_err(Error::invalid)?;
                self.only_touched(id, now)?;
                Ok(vec![Effect::Move(by)])
            }
            ("pointer", 1, "scroll") => {
                let by = read::<pointer::Scroll>(call.with)?.check().map_err(Error::invalid)?;
                self.only_touched(id, now)?;
                Ok(vec![Effect::Scroll(by)])
            }
            ("controller", 1, "listen") => {
                let how = if call.with.is_null() { Listen::default() } else { read(call.with)? };
                Ok(self.listen(id, how))
            }
            ("controller", 1, "stop") => Ok(self.stop_listening(id)),
            _ => Err(Error::invalid(format!("{api}/{version} has no call {name}"))),
        }
    }

    fn access(&self, r: &Running, api: &str, version: u32) -> Access {
        if !self.available.contains(&(api.to_owned(), version)) {
            Access::Unavailable
        } else if r.allow.contains(api) {
            Access::Allowed
        } else {
            Access::Denied
        }
    }

    fn tell_access(&self, id: &str) -> Vec<Effect> {
        let Some(r) = self.running.get(id) else { return Vec::new() };
        let all: BTreeMap<String, Access> =
            r.manifest.all().map(|(api, version)| (format!("{api}/{version}"), self.access(r, api, version))).collect();
        let mut effects = vec![Effect::Tell(id.into(), event("host/1.access", all))];
        effects.extend(self.tell_size(id));
        effects
    }

    fn tell_size(&self, id: &str) -> Option<Effect> {
        let (w, h) = self.screen?;
        let r = self.running.get(id)?;
        let may = r.manifest.uses("overlay") == Some(1) && self.access(r, "overlay", 1) == Access::Allowed;
        may.then(|| Effect::Tell(id.into(), event("overlay/1.size", json!({ "w": w, "h": h }))))
    }

    fn show(&mut self, id: &str, scene: Scene) -> Result<Vec<Effect>, Error> {
        scene.check(self.screen).map_err(Error::invalid)?;
        let r = self.running.get_mut(id).expect("checked by the caller");
        r.scene = scene.clone();
        Ok(vec![Effect::Show(id.into(), scene.controls)])
    }

    fn code(press: &keys::Press) -> Result<u32, Error> {
        keys::code(&press.key)
            .ok_or_else(|| Error::invalid(format!("there is no key {:?}, or it cannot be pressed", press.key)))
    }

    fn press(&mut self, id: &str, press: keys::Press, now: Instant) -> Result<Vec<Effect>, Error> {
        let code = Self::code(&press)?;
        // whoever holds Ctrl and Alt, a console must not open
        if keys::is_the_systems(|key| self.running.values().any(|r| r.held.contains(&key)), code) {
            return Err(Error::new(Kind::Denied, "this combination belongs to the system"));
        }
        let elsewhere = self.running.iter().any(|(other, r)| other != id && r.held.contains(&code));
        let r = self.running.get_mut(id).expect("checked by the caller");
        if r.held.contains(&code) {
            return Ok(Vec::new());
        }
        if !r.is_touched(now) {
            return Err(Error::new(
                Kind::NotNow,
                "keys can only be pressed while a finger is on one of the controls or a button of a controller is held",
            ));
        }
        if !r.used.contains(&code) && r.used.len() >= r.room {
            return Err(Error::new(
                Kind::NotNow,
                format!("one touch or press is good for {KEYS_A_TOUCH} different keys"),
            ));
        }
        r.used.insert(code);
        r.held.insert(code);
        Ok(if elsewhere { Vec::new() } else { vec![Effect::Key(code, true)] })
    }

    fn only_touched(&self, id: &str, now: Instant) -> Result<(), Error> {
        if self.running.get(id).is_some_and(|r| r.is_touched(now)) {
            return Ok(());
        }
        Err(Error::new(
            Kind::NotNow,
            "the mouse can only be used while a finger is on one of the controls or a button of a controller is held",
        ))
    }

    fn press_button(&mut self, id: &str, press: pointer::Press, now: Instant) -> Result<Vec<Effect>, Error> {
        let code = press.button.code();
        let elsewhere = self.running.iter().any(|(other, r)| other != id && r.held.contains(&code));
        if self.running.get(id).is_some_and(|r| r.held.contains(&code)) {
            return Ok(Vec::new());
        }
        self.only_touched(id, now)?;
        self.running.get_mut(id).expect("checked by the caller").held.insert(code);
        Ok(if elsewhere { Vec::new() } else { vec![change(code, true)] })
    }

    fn release(&mut self, id: &str, press: keys::Press) -> Result<Vec<Effect>, Error> {
        let code = Self::code(&press)?;
        Ok(self.let_go(id, code).into_iter().collect())
    }

    /// Lets go of what `which` picks out.
    fn release_all(&mut self, id: &str, which: impl Fn(u32) -> bool) -> Vec<Effect> {
        let held = self.running.get(id).map(|r| r.held.clone()).unwrap_or_default();
        held.into_iter().filter(|code| which(*code)).filter_map(|code| self.let_go(id, code)).collect()
    }

    /// The key or button goes up once nobody holds it.
    fn let_go(&mut self, id: &str, code: u32) -> Option<Effect> {
        let had = self.running.get_mut(id)?.held.remove(&code);
        let elsewhere = self.running.values().any(|r| r.held.contains(&code));
        (had && !elsewhere).then_some(change(code, false))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "org.example.a";
    const B: &str = "org.example.b";

    fn manifest(id: &str) -> Manifest {
        let json = json!({"format": 1, "id": id, "name": "A", "summary": "A", "publisher": "A", "version": "1", "run": "a",
            "needs": {"overlay": 1}, "can-use": {"keys": 1, "pointer": 1}});
        Manifest::parse(&json.to_string()).unwrap()
    }

    fn allow(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    fn hub() -> Hub {
        let mut hub = Hub::new([("overlay".into(), 1), ("keys".into(), 1), ("pointer".into(), 1)]);
        hub.screen((1280.0, 720.0));
        hub.started(manifest(A), allow(&["overlay", "keys", "pointer"]));
        hub
    }

    fn touch(n: u32) -> Touch {
        Touch { control: "c".into(), touch: n, x: 0.0, y: 0.0 }
    }

    fn call(hub: &mut Hub, id: &str, call: &str, with: Value, now: Instant) -> (Result<(), Kind>, Vec<Effect>) {
        let mut effects = hub.call(id, Call { id: 7, call: call.into(), with }, now);
        match effects.pop() {
            Some(Effect::Tell(to, Message::Done { answer: 7, .. })) if to == id => (Ok(()), effects),
            Some(Effect::Tell(to, Message::Refused { answer: 7, error })) if to == id => (Err(error.kind), effects),
            other => panic!("no answer but {other:?}"),
        }
    }

    fn press(hub: &mut Hub, id: &str, key: &str, now: Instant) -> (Result<(), Kind>, Vec<Effect>) {
        call(hub, id, "keys/1.press", json!({ "key": key }), now)
    }

    #[test]
    fn an_extension_first_hears_what_it_may_do() {
        let mut hub = Hub::new([("overlay".into(), 1)]);
        hub.screen((1280.0, 720.0));
        let told = |effects: Vec<Effect>| -> Vec<(String, Value)> {
            let one = |e| match e {
                Effect::Tell(_, Message::Event { event, with }) => (event, with),
                other => panic!("{other:?}"),
            };
            effects.into_iter().map(one).collect()
        };
        let first = told(hub.started(manifest(A), allow(&["overlay", "keys"])));
        assert_eq!(
            first[0],
            (
                "host/1.access".into(),
                json!({"overlay/1": "allowed", "keys/1": "unavailable", "pointer/1": "unavailable"})
            )
        );
        assert_eq!(first[1], ("overlay/1.size".into(), json!({"w": 1280.0, "h": 720.0})));
        let denied = told(hub.started(manifest(B), allow(&[])));
        assert_eq!(
            denied,
            [(
                "host/1.access".into(),
                json!({"overlay/1": "denied", "keys/1": "unavailable", "pointer/1": "unavailable"})
            )]
        );
    }

    #[test]
    fn nothing_works_without_permission() {
        let (mut hub, now) = (hub(), Instant::now());
        hub.started(manifest(B), allow(&[]));
        assert_eq!(call(&mut hub, B, "overlay/1.show", json!({"controls": []}), now), (Err(Kind::Denied), vec![]));
        assert_eq!(press(&mut hub, B, "A", now), (Err(Kind::Denied), vec![]));
        assert_eq!(call(&mut hub, B, "keys/1.release-all", Value::Null, now).0, Err(Kind::Denied));
    }

    #[test]
    fn only_what_the_manifest_names_with_its_version() {
        let (mut hub, now) = (hub(), Instant::now());
        for no in ["microphone/1.listen", "overlay/2.show", "overlay/1.paint", "overlay.show", ""] {
            assert_eq!(call(&mut hub, A, no, Value::Null, now).0, Err(Kind::Invalid), "{no}");
        }
    }

    #[test]
    fn keys_need_a_finger() {
        let (mut hub, now) = (hub(), Instant::now());
        assert_eq!(press(&mut hub, A, "W", now), (Err(Kind::NotNow), vec![]));
        hub.finger(A, Finger::Down(touch(1)), now);
        assert_eq!(press(&mut hub, A, "W", now), (Ok(()), vec![Effect::Key(17, true)]));
        assert_eq!(press(&mut hub, A, "W", now), (Ok(()), vec![]), "it is down already");
        hub.finger(A, Finger::Up(touch(1)), now);
        assert_eq!(press(&mut hub, A, "E", now + Duration::from_millis(200)).0, Ok(()), "a tap");
        assert_eq!(press(&mut hub, A, "R", now + Duration::from_millis(300)).0, Err(Kind::NotNow));
        let release = call(&mut hub, A, "keys/1.release", json!({"key": "W"}), now + Duration::from_secs(9));
        assert_eq!(release, (Ok(()), vec![Effect::Key(17, false)]), "letting go is always possible");
    }

    #[test]
    fn a_finger_the_desktop_took_back_is_no_reason_for_keys() {
        let (mut hub, now) = (hub(), Instant::now());
        hub.finger(A, Finger::Down(touch(1)), now);
        hub.finger(A, Finger::Cancel(1), now);
        assert_eq!(press(&mut hub, A, "W", now).0, Err(Kind::NotNow));
    }

    #[test]
    fn one_touch_cannot_type_a_command() {
        let (mut hub, now) = (hub(), Instant::now());
        hub.finger(A, Finger::Down(touch(1)), now);
        let typed = "RM-RF/HOME".chars().filter(|c| {
            let ok = press(&mut hub, A, &c.to_string(), now).0.is_ok();
            let _ = call(&mut hub, A, "keys/1.release", json!({"key": c.to_string()}), now);
            ok
        });
        assert_eq!(typed.collect::<String>(), "RM-RFM");
        hub.finger(A, Finger::Down(touch(2)), now);
        assert_eq!(press(&mut hub, A, "H", now).0, Ok(()));
    }

    #[test]
    fn a_stick_can_go_round_all_day_while_other_fingers_tap() {
        let (mut hub, now) = (hub(), Instant::now());
        let tap = |hub: &mut Hub, key: &str| {
            assert_eq!(press(hub, A, key, now).0, Ok(()), "{key}");
            assert_eq!(call(hub, A, "keys/1.release", json!({ "key": key }), now).0, Ok(()));
        };
        hub.finger(A, Finger::Down(touch(0)), now);
        for key in ["Space", "E", "R", "Q", "1", "2", "3", "4", "5"].iter().cycle().take(100) {
            ["W", "D", "S", "A"].iter().for_each(|key| tap(&mut hub, key));
            hub.finger(A, Finger::Down(touch(1)), now);
            tap(&mut hub, key);
            hub.finger(A, Finger::Up(touch(1)), now);
        }
    }

    #[test]
    fn a_finger_of_one_extension_is_not_one_of_another() {
        let (mut hub, now) = (hub(), Instant::now());
        hub.started(manifest(B), allow(&["overlay", "keys"]));
        hub.finger(A, Finger::Down(touch(1)), now);
        assert_eq!(press(&mut hub, B, "W", now).0, Err(Kind::NotNow));
        assert_eq!(hub.finger(B, Finger::Move(touch(1)), now), []);
        assert_eq!(hub.finger(B, Finger::Up(touch(1)), now), []);
        assert_eq!(press(&mut hub, B, "W", now).0, Err(Kind::NotNow));
    }

    #[test]
    fn combinations_of_the_system_also_with_two_helpers() {
        let (mut hub, now) = (hub(), Instant::now());
        hub.started(manifest(B), allow(&["overlay", "keys"]));
        hub.finger(A, Finger::Down(touch(1)), now);
        hub.finger(B, Finger::Down(touch(2)), now);
        assert_eq!(press(&mut hub, A, "Ctrl", now).0, Ok(()));
        assert_eq!(press(&mut hub, B, "Alt", now).0, Ok(()));
        assert_eq!(press(&mut hub, B, "F2", now), (Err(Kind::Denied), vec![]));
        assert_eq!(press(&mut hub, B, "Super", now).0, Err(Kind::Invalid));
    }

    #[test]
    fn a_key_goes_up_once_nobody_holds_it() {
        let (mut hub, now) = (hub(), Instant::now());
        hub.started(manifest(B), allow(&["overlay", "keys"]));
        hub.finger(A, Finger::Down(touch(1)), now);
        hub.finger(B, Finger::Down(touch(2)), now);
        assert_eq!(press(&mut hub, A, "W", now).1, [Effect::Key(17, true)]);
        assert_eq!(press(&mut hub, B, "W", now), (Ok(()), vec![]));
        assert_eq!(hub.ended(A), []);
        assert_eq!(hub.ended(B), [Effect::Key(17, false)]);
    }

    #[test]
    fn taking_a_permission_back_works_at_once() {
        let (mut hub, now) = (hub(), Instant::now());
        let one = json!({"controls": [{"id": "c", "x": 0.5, "y": 0.5, "w": 80, "h": 80}]});
        assert!(matches!(&call(&mut hub, A, "overlay/1.show", one, now).1[..], [Effect::Show(_, c)] if c.len() == 1));
        hub.finger(A, Finger::Down(touch(1)), now);
        assert_eq!(press(&mut hub, A, "W", now).0, Ok(()));
        let effects = hub.allow(A, allow(&["overlay"]));
        assert_eq!(effects[0], Effect::Key(17, false));
        assert_eq!(press(&mut hub, A, "W", now).0, Err(Kind::Denied));
        let effects = hub.allow(A, allow(&["keys"]));
        assert_eq!(effects[0], Effect::Show(A.into(), vec![]));
        assert_eq!(press(&mut hub, A, "W", now).0, Err(Kind::NotNow), "its fingers went with the controls");
        assert_eq!(hub.allow(A, allow(&["keys"])), [], "nothing changed, nothing said");
    }

    #[test]
    fn the_mouse_needs_a_finger_and_its_own_permission() {
        let (mut hub, now) = (hub(), Instant::now());
        let left = json!({"button": "left"});
        let by = json!({"x": 3.5, "y": -2});
        assert_eq!(call(&mut hub, A, "pointer/1.move", by.clone(), now).0, Err(Kind::NotNow));
        assert_eq!(call(&mut hub, A, "pointer/1.press", left.clone(), now).0, Err(Kind::NotNow));
        assert_eq!(call(&mut hub, A, "pointer/1.scroll", json!({"y": 1}), now).0, Err(Kind::NotNow));
        hub.finger(A, Finger::Down(touch(1)), now);
        let moved = Effect::Move(pointer::Move { x: 3.5, y: -2.0 });
        assert_eq!(call(&mut hub, A, "pointer/1.move", by.clone(), now), (Ok(()), vec![moved]));
        let turned = Effect::Scroll(pointer::Scroll { x: 0, y: 1 });
        assert_eq!(call(&mut hub, A, "pointer/1.scroll", json!({"y": 1}), now), (Ok(()), vec![turned]));
        for (name, no) in
            [("move", json!({"x": 9999, "y": 0})), ("scroll", json!({"y": 99})), ("press", json!({"button": "power"}))]
        {
            assert_eq!(call(&mut hub, A, &format!("pointer/1.{name}"), no, now).0, Err(Kind::Invalid), "{name}");
        }
        assert_eq!(
            call(&mut hub, A, "pointer/1.press", left.clone(), now),
            (Ok(()), vec![Effect::Button(0x110, true)])
        );
        assert_eq!(press(&mut hub, A, "W", now).0, Ok(()));
        // letting go of the keys is not letting go of the mouse, and one permission is not the other
        assert_eq!(call(&mut hub, A, "keys/1.release-all", Value::Null, now).1, [Effect::Key(17, false)]);
        assert_eq!(press(&mut hub, A, "W", now).0, Ok(()));
        assert_eq!(hub.allow(A, allow(&["overlay", "keys"]))[0], Effect::Button(0x110, false));
        assert_eq!(call(&mut hub, A, "pointer/1.move", by, now).0, Err(Kind::Denied));
        assert_eq!(hub.ended(A), [Effect::Key(17, false)]);
    }

    #[test]
    fn an_end_leaves_nothing_behind() {
        let (mut hub, now) = (hub(), Instant::now());
        let one = json!({"controls": [{"id": "c", "x": 0.5, "y": 0.5, "w": 80, "h": 80}]});
        assert_eq!(call(&mut hub, A, "overlay/1.show", one, now).0, Ok(()));
        hub.finger(A, Finger::Down(touch(1)), now);
        assert_eq!(press(&mut hub, A, "Shift", now).0, Ok(()));
        assert_eq!(hub.ended(A), [Effect::Key(keys::SHIFT, false), Effect::Show(A.into(), vec![])]);
        assert_eq!(hub.ended(A), []);
        assert_eq!(hub.call(A, Call { id: 1, call: "keys/1.press".into(), with: json!({"key": "A"}) }, now), []);
    }

    #[test]
    fn controls_that_do_not_fit_a_smaller_screen_go() {
        let (mut hub, now) = (hub(), Instant::now());
        let big = json!({"controls": [{"id": "c", "x": 0.5, "y": 0.5, "w": 400, "h": 400}]});
        assert_eq!(call(&mut hub, A, "overlay/1.show", big, now).0, Ok(()));
        let effects = hub.screen((480.0, 320.0));
        assert_eq!(effects[0], Effect::Show(A.into(), vec![]));
        assert!(matches!(&effects[1], Effect::Tell(_, Message::Event { event, .. }) if event == "overlay/1.size"));
    }

    const C: &str = "org.example.c";

    /// One that uses a controller, and has no control on the screen.
    fn with_controllers() -> Hub {
        let mut hub = Hub::new(["controller", "keys", "pointer"].map(|api| (api.to_owned(), 1)));
        let json = json!({"format": 1, "id": C, "name": "C", "summary": "C", "publisher": "C", "version": "1", "run": "c",
            "needs": {"controller": 1, "keys": 1}});
        hub.started(Manifest::parse(&json.to_string()).unwrap(), allow(&["controller", "keys"]));
        hub
    }

    fn connected(controller: u32) -> Said {
        let (name, buttons) = ("Test".into(), vec!["south".into()]);
        Said::Connected(Connected {
            controller,
            name,
            kind: Default::default(),
            buttons,
            sticks: vec![],
            triggers: vec![],
        })
    }

    fn south(down: bool) -> Said {
        let press = zohara_extension_protocol::controller::Press { controller: 1, button: "south".into() };
        if down { Said::Down(press) } else { Said::Up(press) }
    }

    fn tilt(x: f64) -> Said {
        Said::Tilt(zohara_extension_protocol::controller::Tilt { controller: 1, stick: Side::Left, x, y: 0.0 })
    }

    fn heard(effects: &[Effect], id: &str) -> Vec<String> {
        let name = |e: &Effect| match e {
            Effect::Tell(to, Message::Event { event, .. }) if to == id => Some(event.clone()),
            _ => None,
        };
        effects.iter().filter_map(name).collect()
    }

    #[test]
    fn controllers_are_only_listened_to_when_somebody_asks_and_may() {
        let (mut hub, now) = (with_controllers(), Instant::now());
        assert_eq!(hub.controller(connected(1), now), [], "nobody asked");
        hub.allow(C, allow(&["keys"]));
        assert_eq!(call(&mut hub, C, "controller/1.listen", Value::Null, now), (Err(Kind::Denied), vec![]));
        hub.allow(C, allow(&["controller", "keys"]));
        assert_eq!(
            call(&mut hub, C, "controller/1.listen", Value::Null, now),
            (Ok(()), vec![Effect::Controllers(Some(false))])
        );
        assert_eq!(call(&mut hub, C, "controller/1.listen", json!({"everything": true}), now).0, Err(Kind::Invalid));
        assert_eq!(heard(&hub.controller(connected(1), now), C), ["controller/1.connected"]);
        let alone = call(&mut hub, C, "controller/1.listen", json!({"alone": true}), now);
        assert_eq!(alone, (Ok(()), vec![Effect::Controllers(Some(true))]), "and what is there is not told twice");
        assert_eq!(heard(&hub.controller(south(true), now), C), ["controller/1.down"]);
        assert_eq!(press(&mut hub, C, "W", now).0, Ok(()));
        // taken back while a button is held
        let effects = hub.allow(C, allow(&["keys"]));
        assert_eq!(effects[..2], [Effect::Key(17, false), Effect::Controllers(None)]);
        assert_eq!(hub.controller(south(false), now), []);
        assert_eq!(press(&mut hub, C, "W", now).0, Err(Kind::NotNow));
    }

    #[test]
    fn a_button_of_a_controller_is_as_good_as_a_finger_and_no_better() {
        let (mut hub, now) = (with_controllers(), Instant::now());
        call(&mut hub, C, "controller/1.listen", Value::Null, now).0.unwrap();
        hub.controller(connected(1), now);
        assert_eq!(press(&mut hub, C, "W", now).0, Err(Kind::NotNow));
        hub.controller(south(true), now);
        for key in ["W", "A", "S", "D"] {
            assert_eq!(press(&mut hub, C, key, now).0, Ok(()));
        }
        assert_eq!(press(&mut hub, C, "E", now).0, Err(Kind::NotNow), "four for each press");
        hub.controller(south(false), now);
        assert_eq!(press(&mut hub, C, "W", now + Duration::from_millis(200)).0, Ok(()));
        let later = now + Duration::from_secs(1);
        assert_eq!(press(&mut hub, C, "Q", later).0, Err(Kind::NotNow));
        // a stick that nobody touches is never quite in the middle
        hub.controller(tilt(0.06), later);
        assert_eq!(press(&mut hub, C, "Q", later).0, Err(Kind::NotNow));
        // and one that is held may press the same ones for as long as it likes
        for _ in 0..50 {
            hub.controller(tilt(0.5), later);
            hub.controller(tilt(-0.7), later);
            for key in ["1", "2", "3", "4"] {
                assert_eq!(press(&mut hub, C, key, later).0, Ok(()));
                call(&mut hub, C, "keys/1.release", json!({ "key": key }), later).0.unwrap();
            }
        }
        assert_eq!(press(&mut hub, C, "5", later).0, Err(Kind::NotNow));
        // unplugged while it is held
        hub.controller(Said::Gone(Gone { controller: 1 }), later);
        assert_eq!(press(&mut hub, C, "1", later + Duration::from_secs(1)).0, Err(Kind::NotNow));
    }

    #[test]
    fn who_does_not_listen_gets_nothing_from_a_controller() {
        let (mut hub, now) = (with_controllers(), Instant::now());
        let mut other = manifest(A);
        other.can_use.insert("controller".into(), 1);
        hub.started(other, allow(&["controller", "keys"]));
        call(&mut hub, C, "controller/1.listen", Value::Null, now).0.unwrap();
        hub.controller(connected(1), now);
        assert_eq!(heard(&hub.controller(south(true), now), A), [""; 0]);
        assert_eq!(press(&mut hub, A, "W", now).0, Err(Kind::NotNow), "the button is not held for this one");
        let (_, effects) = call(&mut hub, A, "controller/1.listen", Value::Null, now);
        assert_eq!(heard(&effects, A), ["controller/1.connected"], "it is told what is there");
        assert!(hub.ended(C).iter().all(|e| !matches!(e, Effect::Controllers(_))), "one still listens");
        assert_eq!(hub.ended(A), [Effect::Controllers(None)]);
    }

    #[test]
    fn nothing_of_a_controller_reaches_a_locked_screen() {
        let (mut hub, now) = (with_controllers(), Instant::now());
        call(&mut hub, C, "controller/1.listen", Value::Null, now).0.unwrap();
        hub.controller(connected(1), now);
        hub.controller(south(true), now);
        press(&mut hub, C, "W", now).0.unwrap();
        let effects = hub.away(true);
        assert_eq!(heard(&effects, C), ["controller/1.gone"]);
        assert_eq!(effects[1..], [Effect::Key(17, false), Effect::Controllers(None)]);
        assert_eq!(hub.controller(south(true), now), []);
        assert_eq!(press(&mut hub, C, "W", now).0, Err(Kind::NotNow));
        assert_eq!(call(&mut hub, C, "controller/1.listen", Value::Null, now).1, [], "asking again does not help");
        assert_eq!(hub.away(false), [Effect::Controllers(Some(false))]);
        assert_eq!(heard(&hub.controller(connected(1), now), C), ["controller/1.connected"]);
        hub.away(true);
        call(&mut hub, C, "controller/1.stop", Value::Null, now).0.unwrap();
        assert_eq!(hub.away(false), []);
    }
}
