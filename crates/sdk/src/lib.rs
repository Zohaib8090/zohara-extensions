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
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::Duration;

use serde::Serialize;
use serde_json::{Value, json};
pub use zohara_extension_protocol::icons;
pub use zohara_extension_protocol::overlay::{Color, Control, Icon, Look, Part, Scene, Shape, Style, Touch};
pub use zohara_extension_protocol::pointer::Button;
pub use zohara_extension_protocol::text::{Colour, Hold, Line, Page, TextBox};
pub use zohara_extension_protocol::{Access, Error, Kind, keys, network};
use zohara_extension_protocol::{Call, Message};

/// The only thing that can fail is speaking to Zohara, and then it is time to end.
pub type Result<T = ()> = std::result::Result<T, std::io::Error>;

/// More are added with new APIs, so a `match` needs a `_`.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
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
    /// The connection with this name is there.
    Opened(String),
    /// Something arrived on it. Where one piece ends says nothing: a sentence can come in two.
    Data(String, Vec<u8>),
    /// It ended, or could not be made. With the reason, unless the server simply ended it.
    Closed(String, Option<String>),
    /// The call with this number was refused.
    Refused(u64, Error),
    /// Nothing happened for as long as [`Extension::next_within`] was told to wait.
    Quiet,
}

pub struct Extension<W = std::io::Stdout> {
    events: Receiver<Event>,
    to: W,
    calls: u64,
}

impl Extension {
    /// Speaks on standard input and output, which are for nothing else: print for people with `eprintln!`.
    pub fn start() -> Self {
        Self::on(std::io::BufReader::new(std::io::stdin()), std::io::stdout())
    }
}

impl<W: Write> Extension<W> {
    /// Speaks on something else, for tests.
    pub fn on(mut from: impl BufRead + Send + 'static, to: W) -> Self {
        let (tell, events) = channel();
        std::thread::spawn(move || {
            let mut line = String::new();
            while from.read_line(&mut line).is_ok_and(|n| n > 0) {
                // an event of a newer system that this does not know is passed over
                if let Some(event) = serde_json::from_str(&line).ok().and_then(read)
                    && tell.send(event).is_err()
                {
                    return;
                }
                line.clear();
            }
        });
        Self { events, to, calls: 0 }
    }

    /// Waits for the next event. `None` when it is time to end.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Option<Event> {
        self.events.recv().ok()
    }

    /// The same, but gives [`Event::Quiet`] when nothing happens for this long: for what an extension does by the clock.
    pub fn next_within(&mut self, time: Duration) -> Option<Event> {
        match self.events.recv_timeout(time) {
            Ok(event) => Some(event),
            Err(RecvTimeoutError::Timeout) => Some(Event::Quiet),
            Err(RecvTimeoutError::Disconnected) => None,
        }
    }

    /// Makes any call, also one that has no function here. Gives its number.
    pub fn call(&mut self, call: &str, with: impl Serialize) -> Result<u64> {
        self.calls += 1;
        // the name stays readable in the finished program, for `zohara-extensions check`
        let call = std::hint::black_box(call);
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

    /// Puts these boxes with writing on the screen, in place of the ones before.
    pub fn write(&mut self, boxes: &[TextBox]) -> Result {
        self.call("text/1.show", json!({ "boxes": boxes })).map(drop)
    }

    /// Connects to a server that `extension.json` names. `link` is your own name for the connection.
    pub fn open(&mut self, link: &str, host: &str) -> Result {
        self.call("network/1.open", network::Open { link: link.into(), host: host.into() }).map(drop)
    }

    pub fn send(&mut self, link: &str, data: &[u8]) -> Result {
        for part in data.chunks(network::MOST_SENT) {
            let data = network::to_base64(part);
            self.call("network/1.send", network::Data { link: link.into(), data })?;
        }
        Ok(())
    }

    pub fn close(&mut self, link: &str) -> Result {
        self.call("network/1.close", network::Link { link: link.into() }).map(drop)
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

    pub fn press_button(&mut self, button: Button) -> Result {
        self.call("pointer/1.press", json!({ "button": button })).map(drop)
    }

    pub fn release_button(&mut self, button: Button) -> Result {
        self.call("pointer/1.release", json!({ "button": button })).map(drop)
    }

    /// Moves the pointer this far to the right and down.
    pub fn move_pointer(&mut self, x: f64, y: f64) -> Result {
        self.call("pointer/1.move", json!({ "x": x, "y": y })).map(drop)
    }

    /// Turns the wheel this many steps to the right and down.
    pub fn scroll(&mut self, x: i32, y: i32) -> Result {
        self.call("pointer/1.scroll", json!({ "x": x, "y": y })).map(drop)
    }
}

fn read(message: Message) -> Option<Event> {
    let (event, with) = match message {
        Message::Event { event, with } => (event, with),
        Message::Refused { answer, error } => return Some(Event::Refused(answer, error)),
        Message::Done { .. } => return None,
    };
    let touch = |with| serde_json::from_value::<Touch>(with).ok();
    let link = |with: &Value| with["link"].as_str().map(str::to_owned);
    Some(match event.as_str() {
        "host/1.access" => Event::Access(serde_json::from_value(with).ok()?),
        "network/1.opened" => Event::Opened(link(&with)?),
        "network/1.data" => Event::Data(link(&with)?, network::from_base64(with["data"].as_str()?)?),
        "network/1.closed" => Event::Closed(link(&with)?, with["why"].as_str().map(str::to_owned)),
        "overlay/1.size" | "text/1.size" => Event::Size(with["w"].as_f64()?, with["h"].as_f64()?),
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
            "{\"event\":\"network/1.data\",\"with\":{\"link\":\"a\",\"data\":\"aGk=\"}}\n",
            "{\"event\":\"network/1.closed\",\"with\":{\"link\":\"a\",\"why\":null}}\n",
        );
        let mut out = Vec::new();
        let mut zohara = Extension::on(lines.as_bytes(), &mut out);
        assert_eq!(zohara.next(), Some(Event::Access([("keys/1".into(), Access::Denied)].into())));
        assert_eq!(zohara.next(), Some(Event::Refused(2, Error::new(Kind::Denied, "no"))));
        assert_eq!(zohara.next(), Some(Event::Down(Touch { control: "a".into(), touch: 0, x: 1.5, y: -2.0 })));
        assert_eq!(zohara.next(), Some(Event::Data("a".into(), b"hi".to_vec())));
        assert_eq!(zohara.next(), Some(Event::Closed("a".into(), None)));
        assert_eq!(zohara.next(), None);
        assert_eq!(zohara.next_within(Duration::from_secs(9)), None);
        zohara.press("W").unwrap();
        zohara.release_all().unwrap();
        let sent = String::from_utf8(out).unwrap();
        assert_eq!(
            sent,
            "{\"id\":1,\"call\":\"keys/1.press\",\"with\":{\"key\":\"W\"}}\n{\"id\":2,\"call\":\"keys/1.release-all\"}\n"
        );
    }
}
