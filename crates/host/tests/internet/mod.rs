//! A stand-in for the internet: one server that is Twitch and YouTube, as far as Stream chat asks them. It writes down what it was asked.
#![allow(dead_code)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::{ServerConfig, ServerConnection, StreamOwned};

pub const CLIENT: &str = "testclient";
/// The code that the person would have to type.
pub const CODE: &str = "KXWTRBPQ";

type Stream = StreamOwned<ServerConnection, TcpStream>;

/// What viewers write, each a moment after the one before.
pub const SAID: [(&str, &str); 7] = [
    ("Hamza", "bhai kya scene hai 🔥🔥"),
    ("aisha_plays", "go left go left GO LEFT"),
    ("علی رضا", "سلام، کیا حال ہے؟"),
    ("Rahul", "सही है भाई, next level"),
    (
        "NightOwl92",
        "that jump was insane 😂 how long did it take you to learn that one, I have been stuck there for a week",
    ),
    ("Maria", "❤️ hello from Lahore"),
    ("Danish", "one more round please"),
];

pub struct Internet {
    pub address: SocketAddr,
    pub certificate: PathBuf,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Internet {
    /// `names` are the servers that the certificate is made out to.
    pub fn open(folder: &Path, names: &[&str]) -> Self {
        let names: Vec<String> = names.iter().map(|n| n.to_string()).collect();
        let made = rcgen::generate_simple_self_signed(names).unwrap();
        let certificate = folder.join("internet.pem");
        std::fs::write(&certificate, made.cert.pem()).unwrap();
        let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(made.signing_key.serialize_der()));
        let config = ServerConfig::builder_with_provider(Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![made.cert.der().clone()], key)
            .unwrap();
        let (config, listener) = (Arc::new(config), TcpListener::bind("127.0.0.1:0").unwrap());
        let (address, asked) = (listener.local_addr().unwrap(), Arc::new(Mutex::new(Vec::new())));
        let notes = asked.clone();
        std::thread::spawn(move || {
            for tcp in listener.incoming().flatten() {
                let (config, notes) = (config.clone(), notes.clone());
                std::thread::spawn(move || {
                    let mut tls = StreamOwned::new(ServerConnection::new(config).unwrap(), tcp);
                    // who is asked for is known once hands are shaken
                    while tls.conn.is_handshaking() {
                        if tls.conn.complete_io(&mut tls.sock).is_err() {
                            return;
                        }
                    }
                    let name = tls.conn.server_name().unwrap_or_default().to_owned();
                    // that the other side hangs up is no mistake
                    let _ = if name.starts_with("irc") { chat(tls, &notes) } else { web(&name, tls, &notes) };
                });
            }
        });
        Self { address, certificate, asked }
    }

    /// Everything that was asked so far.
    pub fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }

    pub fn was_asked(&self, what: &str) -> bool {
        self.asked().iter().any(|line| line.contains(what))
    }
}

fn web(name: &str, tls: Stream, notes: &Mutex<Vec<String>>) -> std::io::Result<()> {
    let mut from = BufReader::new(tls);
    let (mut head, mut length) = (String::new(), 0);
    loop {
        let mut line = String::new();
        if from.read_line(&mut line)? == 0 || line == "\r\n" {
            break;
        }
        if let Some(n) = line.to_ascii_lowercase().strip_prefix("content-length:") {
            length = n.trim().parse().unwrap_or(0);
        }
        head.push_str(&line);
    }
    let mut body = vec![0; length];
    from.read_exact(&mut body)?;
    let asked = format!("{name} {head}{}", String::from_utf8_lossy(&body));
    let before = {
        let mut notes = notes.lock().unwrap();
        let code = |line: &&String| line.contains("device_code=dev1");
        let before = notes.iter().filter(code).count();
        notes.push(asked.clone());
        before
    };
    let has = |what: &str| asked.contains(what);
    let (status, answer) = if has("POST /oauth2/device ") {
        (200, format!(r#"{{"device_code":"dev1","user_code":"{CODE}","interval":2,"expires_in":600}}"#))
    } else if has("device_code=dev1") && before == 0 {
        (400, r#"{"status":400,"message":"authorization_pending"}"#.into())
    } else if has("device_code=dev1") {
        (200, r#"{"access_token":"tok1","refresh_token":"ref1","expires_in":14000}"#.into())
    } else if has("GET /oauth2/validate ") && has("Authorization: OAuth tok1\r\n") {
        (200, r#"{"login":"zohaib","scopes":["chat:read"],"expires_in":14000}"#.into())
    } else if has("/youtube/v3/videos?") && has("X-Goog-Api-Key: key1\r\n") {
        (200, r#"{"items":[{"liveStreamingDetails":{"activeLiveChatId":"Chat1"}}]}"#.into())
    } else if has("/youtube/v3/liveChat/messages?liveChatId=Chat1") {
        let item = r#"{"id":"y1","snippet":{"type":"textMessageEvent","displayMessage":"from YouTube"},"authorDetails":{"displayName":"@sana","channelId":"c1"}}"#;
        (200, format!(r#"{{"nextPageToken":"p2","pollingIntervalMillis":2000,"items":[{item}]}}"#))
    } else {
        (404, "{}".into())
    };
    // in pieces, as YouTube does it
    let (first, second) = answer.as_bytes().split_at(answer.len() / 2);
    let to = from.get_mut();
    write!(to, "HTTP/1.1 {status} X\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n", first.len())?;
    to.write_all(first)?;
    write!(to, "\r\n{:x}\r\n", second.len())?;
    to.write_all(second)?;
    to.write_all(b"\r\n0\r\n\r\n")?;
    to.flush()
}

fn chat(tls: Stream, notes: &Mutex<Vec<String>>) -> std::io::Result<()> {
    let mut from = BufReader::new(tls);
    loop {
        let mut line = String::new();
        if from.read_line(&mut line)? == 0 {
            return Ok(());
        }
        notes.lock().unwrap().push(format!("irc {}", line.trim_end()));
        let to = from.get_mut();
        if line.starts_with("NICK ") {
            to.write_all(b":tmi.twitch.tv CAP * ACK :twitch.tv/tags twitch.tv/commands\r\n:tmi.twitch.tv 001 zohaib :Welcome\r\n")?;
        } else if line.starts_with("JOIN ") {
            to.write_all(b"@room-id=1 :tmi.twitch.tv ROOMSTATE #zohaib\r\nPING :tmi.twitch.tv\r\n")?;
        } else if line.starts_with("PONG ") {
            for (i, (name, text)) in SAID.iter().enumerate() {
                std::thread::sleep(Duration::from_millis(100));
                write!(to, "@display-name={name};id=m{i};user-id={i} :v!v@v PRIVMSG #zohaib :{text}\r\n")?;
                to.flush()?;
            }
        }
        to.flush()?;
    }
}
