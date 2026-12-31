//! Every decision the host makes about a call: is it allowed, does it make sense, what is to be done. It does no input or output, so all
//! of it can be tested: calls and touches go in, `Effect`s come out.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{Value, json};
use zohara_extension_protocol::manifest::Manifest;
use zohara_extension_protocol::overlay::{Control, Scene, Touch};
use zohara_extension_protocol::pointer::{self, is_button};
use zohara_extension_protocol::text::{Page, TextBox};
use zohara_extension_protocol::{Access, Call, Error, Kind, Message, keys, network, split_call};

use crate::network::What;

/// How long after the last finger has lifted a key may still be pressed.
const AFTER: Duration = Duration::from_millis(250);
/// How many different keys one touch is good for: the four of a stick, or a key with three modifiers. The same ones may be pressed again
/// and again, as a stick does when it goes round.
const KEYS_A_TOUCH: usize = 4;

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
    /// Put these boxes of an extension on the screen, in place of the ones before. The second one is its name.
    Write(String, String, Vec<TextBox>),
    /// Connect an extension's link to a server.
    Open(String, String, String),
    Send(String, String, Vec<u8>),
    Close(String, String),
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
    /// The different keys pressed since the first of the fingers that are down now, and how many there may be.
    used: BTreeSet<u32>,
    room: usize,
    /// Keys and buttons of the mouse: no number is both.
    held: BTreeSet<u32>,
    page: Page,
    links: BTreeSet<String>,
}

impl Running {
    /// Whether a finger is on one of its controls, or was a moment ago.
    fn is_touched(&self, now: Instant) -> bool {
        !self.fingers.is_empty() || self.lifted.is_some_and(|t| now.duration_since(t) <= AFTER)
    }
}

#[derive(Default)]
pub struct Hub {
    /// The versions of APIs that something on this desktop answers.
    available: BTreeSet<(String, u32)>,
    running: BTreeMap<String, Running>,
    screen: Option<(f64, f64)>,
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
            used: BTreeSet::new(),
            room: 0,
            held: BTreeSet::new(),
            page: Page::default(),
            links: BTreeSet::new(),
        };
        self.running.insert(id.clone(), new);
        self.tell_access(&id)
    }

    /// An extension ended, whatever the reason: nothing of it stays on the screen or held down.
    pub fn ended(&mut self, id: &str) -> Vec<Effect> {
        let mut effects = self.release_all(id, |_| true);
        effects.extend(self.erase(id));
        effects.extend(self.close_all(id));
        if let Some(gone) = self.running.remove(id)
            && !gone.scene.controls.is_empty()
        {
            effects.push(Effect::Show(id.into(), Vec::new()));
        }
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
        let may = |api: &str| r.allow.contains(api);
        let (keys, pointer, text, network) = (may("keys"), may("pointer"), may("text"), may("network"));
        if !keys {
            effects.extend(self.release_all(id, |code| !is_button(code)));
        }
        if !pointer {
            effects.extend(self.release_all(id, is_button));
        }
        if !text {
            effects.extend(self.erase(id));
        }
        if !network {
            effects.extend(self.close_all(id));
        }
        effects.extend(self.tell_access(id));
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
            if self.running.get(&id).is_some_and(|r| !r.page.fits(size)) {
                effects.extend(self.erase(&id));
            }
            effects.extend(self.tell_size(&id));
        }
        effects
    }

    pub fn finger(&mut self, id: &str, finger: Finger, now: Instant) -> Vec<Effect> {
        let Some(r) = self.running.get_mut(id) else { return Vec::new() };
        let message = match finger {
            Finger::Down(t) => {
                if r.fingers.is_empty() {
                    r.used.clear();
                    r.room = 0;
                }
                r.fingers.insert(t.touch);
                r.room += KEYS_A_TOUCH;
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
            ("text", 1, "show") => self.write(id, read(call.with)?),
            ("network", 1, "open") => self.open(id, read(call.with)?),
            ("network", 1, "send") => self.send(id, read(call.with)?),
            ("network", 1, "close") => self.close(id, read(call.with)?),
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
        // the same for both, and whoever has both hears it once
        let may = |api: &str| r.manifest.uses(api) == Some(1) && self.access(r, api, 1) == Access::Allowed;
        let name = ["overlay", "text"].into_iter().find(|api| may(api))?;
        Some(Effect::Tell(id.into(), event(&format!("{name}/1.size"), json!({ "w": w, "h": h }))))
    }

    fn show(&mut self, id: &str, scene: Scene) -> Result<Vec<Effect>, Error> {
        scene.check(self.screen).map_err(Error::invalid)?;
        let r = self.running.get_mut(id).expect("checked by the caller");
        r.scene = scene.clone();
        Ok(vec![Effect::Show(id.into(), scene.controls)])
    }

    fn write(&mut self, id: &str, page: Page) -> Result<Vec<Effect>, Error> {
        page.check(self.screen).map_err(Error::invalid)?;
        let r = self.running.get_mut(id).expect("checked by the caller");
        r.page = page.clone();
        Ok(vec![Effect::Write(id.into(), r.manifest.name.clone(), page.boxes)])
    }

    fn erase(&mut self, id: &str) -> Option<Effect> {
        let r = self.running.get_mut(id)?;
        let page = std::mem::take(&mut r.page);
        (!page.boxes.is_empty()).then(|| Effect::Write(id.into(), r.manifest.name.clone(), Vec::new()))
    }

    fn open(&mut self, id: &str, open: network::Open) -> Result<Vec<Effect>, Error> {
        let r = self.running.get_mut(id).expect("checked by the caller");
        if open.link.is_empty() || open.link.chars().count() > 32 || open.link.chars().any(char::is_control) {
            return Err(Error::invalid("a link has 1 to 32 characters"));
        }
        // compared as names, so that the usual port may be written or not
        let asked = network::host(&open.host);
        if asked.is_none() || !r.manifest.hosts.iter().any(|h| network::host(h) == asked) {
            return Err(Error::invalid(format!("extension.json does not name {:?} in hosts", open.host)));
        }
        if r.links.contains(&open.link) {
            return Err(Error::invalid(format!("there is a link {} already", open.link)));
        }
        if r.links.len() >= network::MOST_LINKS {
            return Err(Error::new(Kind::NotNow, format!("more than {} connections", network::MOST_LINKS)));
        }
        r.links.insert(open.link.clone());
        Ok(vec![Effect::Open(id.into(), open.link, open.host)])
    }

    fn send(&mut self, id: &str, sent: network::Data) -> Result<Vec<Effect>, Error> {
        let data = network::from_base64(&sent.data).ok_or_else(|| Error::invalid("data is not base64"))?;
        if data.len() > network::MOST_SENT {
            return Err(Error::invalid(format!("more than {} bytes at once", network::MOST_SENT)));
        }
        // the server may have ended it a moment ago, and the event is on its way
        if !self.running.get(id).is_some_and(|r| r.links.contains(&sent.link)) {
            return Err(Error::new(Kind::NotNow, format!("there is no link {}", sent.link)));
        }
        Ok(vec![Effect::Send(id.into(), sent.link, data)])
    }

    fn close(&mut self, id: &str, which: network::Link) -> Result<Vec<Effect>, Error> {
        let had = self.running.get_mut(id).is_some_and(|r| r.links.remove(&which.link));
        Ok(had.then(|| Effect::Close(id.into(), which.link)).into_iter().collect())
    }

    fn close_all(&mut self, id: &str) -> Vec<Effect> {
        let links = self.running.get_mut(id).map(|r| std::mem::take(&mut r.links)).unwrap_or_default();
        links.into_iter().map(|link| Effect::Close(id.into(), link)).collect()
    }

    /// Something happened on a link.
    pub fn link(&mut self, id: &str, link: &str, what: What) -> Vec<Effect> {
        let Some(r) = self.running.get_mut(id).filter(|r| r.links.contains(link)) else { return Vec::new() };
        let message = match what {
            What::Opened => event("network/1.opened", network::Link { link: link.into() }),
            What::Data(data) => {
                event("network/1.data", network::Data { link: link.into(), data: network::to_base64(&data) })
            }
            What::Closed(why) => {
                r.links.remove(link);
                event("network/1.closed", json!({ "link": link, "why": why }))
            }
        };
        vec![Effect::Tell(id.into(), message)]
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
            return Err(Error::new(Kind::NotNow, "keys can only be pressed while a finger is on one of the controls"));
        }
        if !r.used.contains(&code) && r.used.len() >= r.room {
            return Err(Error::new(Kind::NotNow, format!("one touch is good for {KEYS_A_TOUCH} different keys")));
        }
        r.used.insert(code);
        r.held.insert(code);
        Ok(if elsewhere { Vec::new() } else { vec![Effect::Key(code, true)] })
    }

    fn only_touched(&self, id: &str, now: Instant) -> Result<(), Error> {
        if self.running.get(id).is_some_and(|r| r.is_touched(now)) {
            return Ok(());
        }
        Err(Error::new(Kind::NotNow, "the mouse can only be used while a finger is on one of the controls"))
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

    /// `check` looks for the calls of this list in a program, so it has to have all of them.
    #[test]
    fn the_list_of_calls_is_what_the_host_answers() {
        use zohara_extension_protocol::permissions::CALLS;
        let source = include_str!("hub.rs").split("mod tests").next().unwrap();
        for call in CALLS {
            let (api, version, name) = split_call(call).unwrap();
            assert!(source.contains(&format!("(\"{api}\", {version}, \"{name}\") =>")), "{call}");
        }
        assert_eq!(source.matches(", 1, \"").count(), CALLS.len(), "a call is missing in CALLS");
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

    const READER: &str = "org.example.reader";

    fn reader(allowed: &[&str]) -> Hub {
        let json = json!({"format": 1, "id": READER, "name": "Reader", "summary": "A", "publisher": "A", "version": "1", "run": "a",
            "needs": {"text": 1, "network": 1}, "hosts": ["example.org", "irc.example.org:6697"]});
        let mut hub = Hub::new([("text".into(), 1), ("network".into(), 1)]);
        hub.screen((1280.0, 720.0));
        hub.started(Manifest::parse(&json.to_string()).unwrap(), allow(allowed));
        hub
    }

    fn open(hub: &mut Hub, link: &str, host: &str) -> (Result<(), Kind>, Vec<Effect>) {
        call(hub, READER, "network/1.open", json!({"link": link, "host": host}), Instant::now())
    }

    #[test]
    fn only_the_servers_it_names() {
        let mut hub = reader(&["network"]);
        for no in
            ["example.com", "www.example.org", "example.org:80", "irc.example.org", "127.0.0.1", "", "example.org/"]
        {
            assert_eq!(open(&mut hub, "a", no), (Err(Kind::Invalid), vec![]), "{no}");
        }
        let opened = |link: &str, host: &str| (Ok(()), vec![Effect::Open(READER.into(), link.into(), host.into())]);
        assert_eq!(open(&mut hub, "a", "example.org"), opened("a", "example.org"));
        assert_eq!(open(&mut hub, "b", "example.org:443"), opened("b", "example.org:443"), "the same server");
        assert_eq!(open(&mut hub, "a", "example.org").0, Err(Kind::Invalid), "the link is there");
        assert_eq!(open(&mut hub, "", "example.org").0, Err(Kind::Invalid));
        assert_eq!(open(&mut hub, "c", "irc.example.org:6697").0, Ok(()));
        assert_eq!(open(&mut hub, "d", "example.org").0, Ok(()));
        assert_eq!(open(&mut hub, "e", "example.org").0, Err(Kind::NotNow), "too many");
        hub.link(READER, "d", What::Closed(None));
        assert_eq!(open(&mut hub, "e", "example.org").0, Ok(()));
    }

    #[test]
    fn what_a_link_carries() {
        let (mut hub, now) = (reader(&["network"]), Instant::now());
        let send = |hub: &mut Hub, link: &str, data: &str| {
            call(hub, READER, "network/1.send", json!({"link": link, "data": data}), now)
        };
        assert_eq!(send(&mut hub, "a", "aGk=").0, Err(Kind::NotNow), "it is not open");
        assert_eq!(open(&mut hub, "a", "example.org").0, Ok(()));
        assert_eq!(
            send(&mut hub, "a", "aGk="),
            (Ok(()), vec![Effect::Send(READER.into(), "a".into(), b"hi".to_vec())])
        );
        assert_eq!(send(&mut hub, "a", "hi!").0, Err(Kind::Invalid));
        assert_eq!(send(&mut hub, "a", &"AAAA".repeat(12_000)).0, Err(Kind::Invalid), "too much at once");
        let told = |name: &str, with: Value| vec![Effect::Tell(READER.into(), event(name, with))];
        assert_eq!(hub.link(READER, "a", What::Opened), told("network/1.opened", json!({"link": "a"})));
        let data = told("network/1.data", json!({"link": "a", "data": "aGk="}));
        assert_eq!(hub.link(READER, "a", What::Data(b"hi".to_vec())), data);
        let closed = told("network/1.closed", json!({"link": "a", "why": "lost"}));
        assert_eq!(hub.link(READER, "a", What::Closed(Some("lost".into()))), closed);
        assert_eq!(hub.link(READER, "a", What::Data(b"hi".to_vec())), [], "it is over");
    }

    #[test]
    fn without_the_permission_every_connection_ends() {
        let mut hub = reader(&["text"]);
        assert_eq!(open(&mut hub, "a", "example.org").0, Err(Kind::Denied));
        hub.allow(READER, allow(&["network"]));
        assert_eq!(open(&mut hub, "a", "example.org").0, Ok(()));
        let effects = hub.allow(READER, allow(&["text"]));
        assert_eq!(effects[0], Effect::Close(READER.into(), "a".into()));
        hub.allow(READER, allow(&["network"]));
        assert_eq!(open(&mut hub, "a", "example.org").0, Ok(()));
        assert_eq!(hub.ended(READER), [Effect::Close(READER.into(), "a".into())]);
    }

    #[test]
    fn writing_has_its_own_permission_and_carries_the_name() {
        let (mut hub, now) = (reader(&["network"]), Instant::now());
        let page = json!({"boxes": [{"x": 1, "y": 0, "w": 300, "h": 300, "lines": [{"text": "hello"}]}]});
        let write = |hub: &mut Hub| call(hub, READER, "text/1.show", page.clone(), now);
        assert_eq!(write(&mut hub).0, Err(Kind::Denied));
        let effects = hub.allow(READER, allow(&["text"]));
        assert!(matches!(&effects[1], Effect::Tell(_, Message::Event { event, .. }) if event == "text/1.size"));
        let (result, effects) = write(&mut hub);
        assert_eq!(result, Ok(()));
        assert!(matches!(&effects[..], [Effect::Write(_, name, b)] if name == "Reader" && b.len() == 1), "{effects:?}");
        let gone = Effect::Write(READER.into(), "Reader".into(), vec![]);
        assert_eq!(hub.screen((400.0, 300.0))[0], gone, "too much of a small screen");
        hub.screen((1280.0, 720.0));
        assert_eq!(write(&mut hub).0, Ok(()));
        assert_eq!(hub.allow(READER, allow(&[]))[0], gone);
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
}
