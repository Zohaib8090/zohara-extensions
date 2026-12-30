//! `network/1`: connections to the servers that `extension.json` names, each one encrypted.

use serde::{Deserialize, Serialize};

/// The port when a host is named without one: that of the web.
pub const USUAL_PORT: u16 = 443;
pub const MOST_HOSTS: usize = 8;
/// Connections that an extension may have at the same time.
pub const MOST_LINKS: usize = 4;
/// What one `send` may carry.
pub const MOST_SENT: usize = 32 * 1024;

/// A name on the internet with its port, as `extension.json` and `open` write it: `example.org` or `example.org:6697`.
///
/// Never a bare address: a certificate is made out to a name, and `192.168.1.1` is somebody's router.
pub fn host(text: &str) -> Option<(&str, u16)> {
    let (name, port) = match text.split_once(':') {
        Some((name, port)) => (name, port.parse().ok().filter(|p: &u16| *p > 0 && p.to_string() == port)?),
        None => (text, USUAL_PORT),
    };
    let part = |p: &str| {
        !p.is_empty()
            && p.len() <= 63
            && !p.starts_with('-')
            && !p.ends_with('-')
            && p.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    };
    let last = name.rsplit('.').next()?;
    let good = name.len() <= 253
        && name.contains('.')
        && name.split('.').all(part)
        && last.bytes().any(|b| b.is_ascii_lowercase())
        && !matches!(last, "local" | "localhost" | "internal" | "lan" | "home" | "arpa");
    good.then_some((name, port))
}

/// What `open` carries. `link` is the extension's own name for the connection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Open {
    pub link: String,
    pub host: String,
}

/// What `send` carries, and the event `data`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Data {
    pub link: String,
    /// In base64, since not everything that arrives is text.
    pub data: String,
}

/// What `close` carries, and the event `opened`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Link {
    pub link: String,
}

const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn to_base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for three in bytes.chunks(3) {
        let n = three.iter().fold(0u32, |n, b| n << 8 | u32::from(*b)) << (8 * (3 - three.len()));
        for i in 0..4 {
            let letter = LETTERS[(n >> (18 - 6 * i)) as usize & 63];
            out.push(if i <= three.len() { char::from(letter) } else { '=' });
        }
    }
    out
}

/// `None` when it is not base64.
pub fn from_base64(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(4) {
        return None;
    }
    let body = text.trim_end_matches('=');
    if text.len() - body.len() > 2 {
        return None;
    }
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut kept, mut bits) = (0u32, 0);
    for letter in body.bytes() {
        let six = match letter {
            b'A'..=b'Z' => letter - b'A',
            b'a'..=b'z' => letter - b'a' + 26,
            b'0'..=b'9' => letter - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        kept = kept << 6 | u32::from(six);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((kept >> bits) as u8);
            kept &= (1 << bits) - 1;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts() {
        assert_eq!(host("example.org"), Some(("example.org", 443)));
        assert_eq!(host("irc.example.org:6697"), Some(("irc.example.org", 6697)));
        for bad in [
            "",
            "localhost",
            "router.local",
            "example.org:",
            "example.org:0",
            "example.org:0443",
            "example.org:99999",
            "example.org:443:1",
            "https://example.org",
            "example.org/path",
            "Example.org",
            "*.example.org",
            "example..org",
            ".example.org",
            "-a.example.org",
            "192.168.1.1",
            "127.1",
            "[::1]:443",
            "me@example.org",
            "example.org ",
        ] {
            assert_eq!(host(bad), None, "{bad}");
        }
    }

    #[test]
    fn base64_as_everybody_writes_it() {
        for (plain, coded) in
            [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg=="), ("foobar", "Zm9vYmFy")]
        {
            assert_eq!(to_base64(plain.as_bytes()), coded);
            assert_eq!(from_base64(coded).unwrap(), plain.as_bytes());
        }
        let all: Vec<u8> = (0..=255).collect();
        assert_eq!(from_base64(&to_base64(&all)).unwrap(), all);
        for bad in ["Zg", "Zg=", "Z===", "====", "Zm9\n", "Zm-v"] {
            assert_eq!(from_base64(bad), None, "{bad}");
        }
    }
}
