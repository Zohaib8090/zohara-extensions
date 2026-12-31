//! The words Zohara Extensions and their host speak (`docs/API.md`), and the files both sides read.

pub mod apis;
pub mod choices;
pub mod icons;
pub mod keyboard_theme;
pub mod keys;
pub mod manifest;
pub mod network;
pub mod overlay;
pub mod permissions;
pub mod pointer;
pub mod text;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The longest line either side may send.
pub const LONGEST_LINE: usize = 64 * 1024;

/// What an extension sends.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Call {
    #[serde(default)]
    pub id: u64,
    pub call: String,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub with: Value,
}

/// What the host sends.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Message {
    Event {
        event: String,
        #[serde(default)]
        with: Value,
    },
    Refused {
        answer: u64,
        error: Error,
    },
    Done {
        answer: u64,
        ok: Value,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Denied,
    Unavailable,
    Invalid,
    NotNow,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Error {
    pub kind: Kind,
    pub message: String,
}

impl Error {
    pub fn new(kind: Kind, message: impl Into<String>) -> Self {
        Self { kind, message: message.into() }
    }

    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(Kind::Invalid, message)
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

/// Whether an extension may use an API now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Access {
    Allowed,
    Denied,
    Unavailable,
}

/// `overlay/1.show` is the call `show` of version 1 of `overlay`.
pub fn split_call(call: &str) -> Option<(&str, u32, &str)> {
    let (api, rest) = call.split_once('/')?;
    let (version, name) = rest.split_once('.')?;
    let plain = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_lowercase() || b == b'-');
    // `01` is not another way to write 1
    let version = version.parse::<u32>().ok().filter(|v| *v > 0 && v.to_string() == version)?;
    (plain(api) && plain(name)).then_some((api, version, name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn calls_are_named_by_api_version_and_name() {
        assert_eq!(split_call("overlay/1.show"), Some(("overlay", 1, "show")));
        assert_eq!(split_call("keys/12.release-all"), Some(("keys", 12, "release-all")));
        for bad in [
            "overlay.show",
            "overlay/.show",
            "overlay/0.show",
            "overlay/01.show",
            "overlay/1",
            "/1.show",
            "a/1.",
            "A/1.b",
            "",
        ] {
            assert_eq!(split_call(bad), None, "{bad}");
        }
    }

    #[test]
    fn lines_look_as_documented() {
        let line = |m: Message| serde_json::to_string(&m).unwrap();
        assert_eq!(line(Message::Done { answer: 1, ok: Value::Null }), r#"{"answer":1,"ok":null}"#);
        let refused = Message::Refused { answer: 2, error: Error::new(Kind::NotNow, "no") };
        assert_eq!(line(refused.clone()), r#"{"answer":2,"error":{"kind":"not-now","message":"no"}}"#);
        for m in [
            refused,
            Message::Done { answer: 1, ok: json!(1) },
            Message::Event { event: "a/1.b".into(), with: json!({"c": 1}) },
        ] {
            assert_eq!(serde_json::from_str::<Message>(&line(m.clone())).unwrap(), m);
        }
        let call: Call = serde_json::from_str(r#"{"call":"keys/1.release-all"}"#).unwrap();
        assert_eq!((call.id, call.with), (0, Value::Null));
    }
}
