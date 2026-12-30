//! What a platform wants from the outside: questions on the web, connections, and files to keep. Nothing happens here; `main` does it.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use zohara_extension::{Control, TextBox};

use crate::http::{Answer, Reading};

const PATIENCE: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, PartialEq)]
pub enum Out {
    Show(Vec<Control>),
    Write(Vec<TextBox>),
    Open(String, String),
    Send(String, Vec<u8>),
    Close(String),
    /// Put this into a file of the extension's own.
    Keep(&'static str, String),
}

/// Something that happened on a connection.
#[derive(Debug, Clone, PartialEq)]
pub enum On {
    Opened,
    Data(Vec<u8>),
    Closed(Option<String>),
}

/// The questions of one platform that wait for an answer. `T` is what it asked.
pub struct Web<T> {
    name: &'static str,
    number: u64,
    open: BTreeMap<String, (T, Reading, Instant)>,
}

impl<T> Web<T> {
    /// The links are called `NAME-1` and so on.
    pub fn new(name: &'static str) -> Self {
        Self { name, number: 0, open: BTreeMap::new() }
    }

    pub fn ask(&mut self, what: T, host: &str, request: Vec<u8>, now: Instant, out: &mut Vec<Out>) {
        self.number += 1;
        let link = format!("{}-{}", self.name, self.number);
        out.push(Out::Open(link.clone(), host.into()));
        out.push(Out::Send(link.clone(), request));
        self.open.insert(link, (what, Reading::default(), now + PATIENCE));
    }

    /// Something came on a link. Gives the answer, once it is whole, with what was asked.
    pub fn hear(&mut self, link: &str, on: &On, out: &mut Vec<Out>) -> Option<(T, Result<Answer, String>)> {
        let (_, reading, _) = self.open.get_mut(link)?;
        let answer = match on {
            On::Opened => None,
            On::Data(data) => {
                reading.push(data);
                reading.answer(false)
            }
            On::Closed(Some(why)) => Some(Err(why.clone())),
            On::Closed(None) => reading.answer(true),
        }?;
        if !matches!(on, On::Closed(_)) {
            out.push(Out::Close(link.into()));
        }
        let (what, ..) = self.open.remove(link)?;
        Some((what, answer))
    }

    /// Gives a question that nobody answered in time.
    pub fn late(&mut self, now: Instant, out: &mut Vec<Out>) -> Option<T> {
        let link = self.open.iter().find(|(_, (.., until))| now >= *until).map(|(link, _)| link.clone())?;
        out.push(Out::Close(link.clone()));
        self.open.remove(&link).map(|(what, ..)| what)
    }

    /// Forgets all of them.
    pub fn stop(&mut self, out: &mut Vec<Out>) {
        out.extend(std::mem::take(&mut self.open).into_keys().map(Out::Close));
    }
}

/// How long to wait after the `n`th failure in a row: two seconds, then double, up to a minute.
pub fn patience(n: u32) -> Duration {
    Duration::from_secs(2u64.saturating_pow(n.max(1)).min(60))
}
