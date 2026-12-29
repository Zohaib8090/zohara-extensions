//! For writing a Zohara Extension in Rust. `docs/WRITE-ONE.md` begins from nothing; this is a whole one:
//!
//! ```no_run
//! use zohara_extension::{Control, Event, Extension};
//!
//! fn main() -> zohara_extension::Result {
//!     let mut zohara = Extension::start();
//!     zohara.show(&[Control::circle("space", 0.9, 0.8, 90.0).label("Space")])?;
//!     while let Some(event) = zohara.next() {
//!         match event {
//!             Event::Down(touch) if touch.control == "space" => zohara.press("Space")?,
//!             Event::Up(_) | Event::Cancel(_) => zohara.release_all()?,
//!             _ => {}
//!         }
//!     }
//!     Ok(())
//! }
//! ```
//!
//! A call does not wait for its answer. One that is refused comes back as [`Event::Refused`]; most extensions can ignore those, since
//! [`Event::Access`] says what is allowed before anything else.

use std::collections::BTreeMap;
use std::io::{BufRead, Write};

use serde::Serialize;
use serde_json::{Value, json};
pub use zohara_extension_protocol::overlay::{Control, Icon, Look, Scene, Shape, Touch};
pub use zohara_extension_protocol::{Access, Error, Kind, keys};
use zohara_extension_protocol::{Call, Message};

/// The only thing that can fail is speaking to Zohara, and then it is time to end.
pub type Result<T = ()> = std::result::Result<T, std::io::Error>;

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// What this extension may do, by API and version (`keys/1`). The first event, and again when the person changes something.
    Access(BTreeMap<String, Access>),
    /// The size of the screen.
    Size(f64, f64),
    /// A finger went down on a control, moved, or lifted.
    Down(Touch),
    Move(Touch),
    Up(Touch),
    /// The desktop took this finger away.
    Cancel(u32),
    /// The call with this number was refused.
    Refused(u64, Error),
}

pub struct Extension<R = std::io::StdinLock<'static>, W = std::io::Stdout> {
    from: R,
    to: W,
    calls: u64,
}

impl Extension {
    /// Speaks on standard input and output, which are for nothing else: print for people with `eprintln!`.
    pub fn start() -> Self {
        Self::on(std::io::stdin().lock(), std::io::stdout())
    }
}

impl<R: BufRead, W: Write> Extension<R, W> {
    /// Speaks on something else, for tests.
    pub fn on(from: R, to: W) -> Self {
        Self { from, to, calls: 0 }
    }

    /// Waits for the next event. `None` when it is time to end.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Option<Event> {
        let mut line = String::new();
        loop {
            line.clear();
            if self.from.read_line(&mut line).ok()? == 0 {
                return None;
            }
            // an event of a newer system that this does not know is passed over
            if let Some(event) = serde_json::from_str(&line).ok().and_then(read) {
                return Some(event);
            }
        }
    }

    /// Makes any call, also one that has no function here. Gives its number.
    pub fn call(&mut self, call: &str, with: impl Serialize) -> Result<u64> {
        self.calls += 1;
        let call = Call { id: self.calls, call: call.into(), with: serde_json::to_value(with)? };
        let mut line = serde_json::to_vec(&call)?;
        line.push(b'\n');
        self.to.write_all(&line)?;
        self.to.flush()?;
        Ok(self.calls)
    }

    /// Puts these controls on the screen, in place of the ones before.
    pub fn show(&mut self, controls: &[Control]) -> Result {
        self.call("overlay/1.show", json!({ "controls": controls })).map(drop)
    }

    pub fn press(&mut self, key: &str) -> Result {
        self.call("keys/1.press", json!({ "key": key })).map(drop)
    }

    pub fn release(&mut self, key: &str) -> Result {
        self.call("keys/1.release", json!({ "key": key })).map(drop)
    }

    pub fn release_all(&mut self) -> Result {
        self.call("keys/1.release-all", Value::Null).map(drop)
    }
}

fn read(message: Message) -> Option<Event> {
    let (event, with) = match message {
        Message::Event { event, with } => (event, with),
        Message::Refused { answer, error } => return Some(Event::Refused(answer, error)),
        Message::Done { .. } => return None,
    };
    let touch = |with| serde_json::from_value::<Touch>(with).ok();
    Some(match event.as_str() {
        "host/1.access" => Event::Access(serde_json::from_value(with).ok()?),
        "overlay/1.size" => Event::Size(with["w"].as_f64()?, with["h"].as_f64()?),
        "overlay/1.down" => Event::Down(touch(with)?),
        "overlay/1.move" => Event::Move(touch(with)?),
        "overlay/1.up" => Event::Up(touch(with)?),
        "overlay/1.cancel" => Event::Cancel(with["touch"].as_u64()?.try_into().ok()?),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_in_calls_out() {
        let lines = concat!(
            "{\"event\":\"host/1.access\",\"with\":{\"keys/1\":\"denied\"}}\n",
            "{\"event\":\"later/1.thing\",\"with\":{}}\n",
            "not json\n",
            "{\"answer\":1,\"ok\":null}\n",
            "{\"answer\":2,\"error\":{\"kind\":\"denied\",\"message\":\"no\"}}\n",
            "{\"event\":\"overlay/1.down\",\"with\":{\"control\":\"a\",\"touch\":0,\"x\":1.5,\"y\":-2}}\n",
        );
        let mut out = Vec::new();
        let mut zohara = Extension::on(lines.as_bytes(), &mut out);
        assert_eq!(zohara.next(), Some(Event::Access([("keys/1".into(), Access::Denied)].into())));
        assert_eq!(zohara.next(), Some(Event::Refused(2, Error::new(Kind::Denied, "no"))));
        assert_eq!(zohara.next(), Some(Event::Down(Touch { control: "a".into(), touch: 0, x: 1.5, y: -2.0 })));
        assert_eq!(zohara.next(), None);
        zohara.press("W").unwrap();
        zohara.release_all().unwrap();
        let sent = String::from_utf8(out).unwrap();
        assert_eq!(
            sent,
            "{\"id\":1,\"call\":\"keys/1.press\",\"with\":{\"key\":\"W\"}}\n{\"id\":2,\"call\":\"keys/1.release-all\"}\n"
        );
    }
}
