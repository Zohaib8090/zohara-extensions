//! Just enough of the web to ask a question and read the answer. One question on each connection.

use serde_json::Value;

/// No answer that is asked for here is anywhere near this long.
const LONGEST: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub status: u16,
    pub body: Vec<u8>,
}

impl Answer {
    /// The body as JSON; `Null` when it is something else.
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or_default()
    }
}

pub fn get(host: &str, path: &str, header: (&str, &str)) -> Vec<u8> {
    let (name, value) = header;
    format!("GET {path} HTTP/1.1\r\nHost: {host}\r\n{name}: {value}\r\nAccept: application/json\r\nConnection: close\r\n\r\n")
        .into_bytes()
}

/// Sends what a form on a page would.
pub fn post(host: &str, path: &str, fields: &[(&str, &str)]) -> Vec<u8> {
    let body = form(fields);
    let kind = "application/x-www-form-urlencoded";
    let length = body.len();
    format!(
        "POST {path} HTTP/1.1\r\nHost: {host}\r\nContent-Type: {kind}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}"
    )
    .into_bytes()
}

/// `a=1&b=two%20words`
pub fn form(fields: &[(&str, &str)]) -> String {
    let coded = |text: &str| {
        text.bytes().fold(String::new(), |mut all, b| {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                all.push(char::from(b));
            } else {
                all.push_str(&format!("%{b:02X}"));
            }
            all
        })
    };
    fields.iter().map(|(name, value)| format!("{}={}", coded(name), coded(value))).collect::<Vec<_>>().join("&")
}

/// An answer that is still arriving.
#[derive(Debug, Default)]
pub struct Reading {
    got: Vec<u8>,
}

impl Reading {
    pub fn push(&mut self, more: &[u8]) {
        self.got.extend_from_slice(more);
    }

    /// The answer, once all of it is there. `ended` is whether nothing more comes.
    pub fn answer(&self, ended: bool) -> Option<Result<Answer, String>> {
        if self.got.len() > LONGEST {
            return Some(Err("the answer is too long".into()));
        }
        let unfinished = || ended.then(|| Err("the answer broke off".to_owned()));
        let Some(end) = find(&self.got, b"\r\n\r\n") else { return unfinished() };
        let head = String::from_utf8_lossy(&self.got[..end]);
        let mut lines = head.split("\r\n");
        let status = lines.next().and_then(|l| l.strip_prefix("HTTP/1.")?.split(' ').nth(1)?.parse().ok());
        let Some(status) = status else { return Some(Err("the answer makes no sense".into())) };
        let header = |name: &str| {
            let mut named =
                lines.clone().filter_map(|l| l.split_once(':')).filter(|(n, _)| n.eq_ignore_ascii_case(name));
            named.next().map(|(_, value)| value.trim().to_ascii_lowercase())
        };
        let rest = &self.got[end + 4..];
        let body = if header("transfer-encoding").is_some_and(|v| v.ends_with("chunked")) {
            match chunks(rest) {
                Ok(Some(body)) => body,
                Ok(None) => return unfinished(),
                Err(()) => return Some(Err("the answer makes no sense".into())),
            }
        } else if let Some(length) = header("content-length").and_then(|v| v.parse::<usize>().ok()) {
            match rest.get(..length) {
                Some(body) => body.to_vec(),
                None => return unfinished(),
            }
        } else if ended || status == 204 {
            rest.to_vec()
        } else {
            return None;
        };
        Some(Ok(Answer { status, body }))
    }
}

fn find(all: &[u8], what: &[u8]) -> Option<usize> {
    all.windows(what.len()).position(|w| w == what)
}

/// A body that comes in pieces, each after its length. `None` when the last one is not there yet.
fn chunks(mut rest: &[u8]) -> Result<Option<Vec<u8>>, ()> {
    let mut body = Vec::new();
    loop {
        let Some(end) = find(rest, b"\r\n") else { return Ok(None) };
        let line = std::str::from_utf8(&rest[..end]).map_err(drop)?;
        let length = usize::from_str_radix(line.split(';').next().unwrap_or_default().trim(), 16).map_err(drop)?;
        if length == 0 {
            return Ok(Some(body));
        }
        if length > LONGEST {
            return Err(());
        }
        rest = &rest[end + 2..];
        let Some(piece) = rest.get(..length) else { return Ok(None) };
        body.extend_from_slice(piece);
        let Some(after) = rest.get(length + 2..) else { return Ok(None) };
        rest = after;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Gives the answer that came in single bytes, and checks that it was not there a byte too early.
    fn read(text: &str, ends: bool) -> Option<Result<Answer, String>> {
        let mut r = Reading::default();
        for (i, b) in text.bytes().enumerate() {
            assert!(i + 1 == text.len() || r.answer(false).is_none(), "done after {i} bytes");
            r.push(&[b]);
        }
        r.answer(ends)
    }

    fn ok(status: u16, body: &str) -> Option<Result<Answer, String>> {
        Some(Ok(Answer { status, body: body.into() }))
    }

    #[test]
    fn answers() {
        assert_eq!(read("HTTP/1.1 200 OK\r\ncontent-LENGTH: 5\r\n\r\nhello", false), ok(200, "hello"));
        assert_eq!(read("HTTP/1.1 401 No\r\nA: b\r\n\r\nhel", false), None);
        assert_eq!(read("HTTP/1.1 401 No\r\nA: b\r\n\r\nhel", true), ok(401, "hel"));
        let pieces =
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhe\r\nl\r\nA;x=y\r\n0123456789\r\n0\r\n";
        assert_eq!(read(pieces, false), ok(200, "he\r\nl0123456789"));
        assert_eq!(read("HTTP/1.1 204 No Content\r\n\r\n", false), ok(204, ""));
    }

    #[test]
    fn answers_that_are_none() {
        for (bad, ends) in [
            ("HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhe", true),
            ("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nzz\r\n", false),
            ("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nffffffffffff\r\n", false),
            ("hello\r\n\r\n", false),
            ("", true),
        ] {
            let mut r = Reading::default();
            r.push(bad.as_bytes());
            assert!(matches!(r.answer(ends), Some(Err(_))), "{bad}");
        }
    }

    #[test]
    fn nothing_in_a_field_becomes_another_field() {
        assert_eq!(
            form(&[("a", "b&c=d"), ("scopes", "chat:read"), ("e", "é \r\n")]),
            "a=b%26c%3Dd&scopes=chat%3Aread&e=%C3%A9%20%0D%0A"
        );
        let sent = String::from_utf8(post("id.example", "/x", &[("a", "1")])).unwrap();
        assert!(sent.ends_with("\r\n\r\na=1") && sent.contains("\r\nContent-Length: 3\r\n"), "{sent}");
    }
}
