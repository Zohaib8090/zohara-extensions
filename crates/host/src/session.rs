//! Whether the person is there: not while the screen is locked, nor while somebody else uses the computer. A touch on a control needs no such
//! question, since the lock is above every control. A controller does: its buttons would go on typing, into the password.
//!
//! `logind` knows, and Plasma tells it. Zohara's own desktop drops the keys of extensions behind its lock by itself.

use std::time::Duration;

use calloop::channel::Sender;
use dbus::Path;
use dbus::arg::{PropMap, RefArg};
use dbus::blocking::Connection;
use dbus::blocking::stdintf::org_freedesktop_dbus::{Properties, PropertiesPropertiesChanged};
use dbus::message::SignalArgs;

const LOGIND: &str = "org.freedesktop.login1";
const SESSION: &str = "org.freedesktop.login1.Session";
const PATIENCE: Duration = Duration::from_secs(5);

/// Tells whether the person is away, first and whenever that changes, from a thread of its own.
pub fn watch(tell: Sender<bool>) {
    std::thread::spawn(move || {
        if let Err(e) = listen(&tell) {
            eprintln!("zohara-extensions: nobody says when the screen is locked: {e}");
            // a lock that was heard of and then no more must not last for ever
            let _ = tell.send(false);
        }
    });
}

fn listen(tell: &Sender<bool>) -> Result<(), dbus::Error> {
    let bus = Connection::new_system()?;
    // `auto` is the one we are in, but what changes is told under its own name
    let auto = bus.with_proxy(LOGIND, "/org/freedesktop/login1/session/auto", PATIENCE);
    let name: String = auto.get(SESSION, "Id")?;
    let manager = bus.with_proxy(LOGIND, "/org/freedesktop/login1", PATIENCE);
    let (path,): (Path<'static>,) = manager.method_call("org.freedesktop.login1.Manager", "GetSession", (name,))?;
    let (changed, changes) = std::sync::mpsc::channel();
    let rule = PropertiesPropertiesChanged::match_rule(Some(&LOGIND.into()), Some(&path)).static_clone();
    bus.add_match(rule, move |p: PropertiesPropertiesChanged, _, _| {
        let _ = changed.send(p.changed_properties);
        true
    })?;
    let session = bus.with_proxy(LOGIND, path.clone(), PATIENCE);
    let (mut locked, mut active): (bool, bool) = (session.get(SESSION, "LockedHint")?, session.get(SESSION, "Active")?);
    let mut told = None;
    loop {
        let away = locked || !active;
        if told != Some(away) {
            if tell.send(away).is_err() {
                return Ok(());
            }
            told = Some(away);
        }
        bus.process(Duration::from_secs(3600))?;
        for new in changes.try_iter() {
            let flag = |name: &str, now: bool| flag(&new, name).unwrap_or(now);
            (locked, active) = (flag("LockedHint", locked), flag("Active", active));
        }
    }
}

fn flag(all: &PropMap, name: &str) -> Option<bool> {
    all.get(name)?.0.as_i64().map(|v| v != 0)
}
