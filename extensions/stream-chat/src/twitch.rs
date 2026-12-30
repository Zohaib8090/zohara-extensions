//! Twitch. It only allows ways in that dev.twitch.tv describes, so this signs in: the person types a short code on Twitch's own page, once, and
//! the only right that this asks for is to read chat. Then it reads the chat of that person's own channel.

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use zohara_extension::{Colour, Line};

use crate::chat::{Chat, Message};
use crate::http::{Answer, get, post};
use crate::web::{On, Out, Web, patience};

const ID: &str = "id.twitch.tv";
const IRC: &str = "irc.chat.twitch.tv:6697";
const LINK: &str = "twitch-chat";
const RIGHT: &str = "chat:read";
pub const FILE: &str = "twitch.json";
/// Twitch wants every program to ask once an hour whether the sign-in still holds.
const HOUR: Duration = Duration::from_secs(3600);
/// Twitch says something about every five minutes, also in an empty chat.
const SILENCE: Duration = Duration::from_secs(400);
const JOINING: Duration = Duration::from_secs(30);
/// No line of Twitch is longer.
const LONGEST: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Token {
    access: String,
    refresh: String,
}

enum Ask {
    /// For a code that the person types on Twitch's page.
    Code,
    /// Whether they have.
    Done,
    Check,
    Refresh,
    Goodbye,
}

#[derive(Debug, Clone, PartialEq)]
enum State {
    SignedOut,
    /// A question about the sign-in is on its way.
    Asking,
    /// The person has to type this.
    Code {
        user: String,
        device: String,
        every: Duration,
        next: Instant,
        until: Instant,
    },
    Joining {
        until: Instant,
    },
    Reading {
        heard: Instant,
    },
    /// Something went wrong. Tried again then.
    Later(Instant),
}

pub struct Twitch {
    client: String,
    token: Option<Token>,
    login: String,
    state: State,
    /// What the person should know about the last thing that went wrong.
    note: String,
    failures: u32,
    check: Option<Instant>,
    unread: Vec<u8>,
    web: Web<Ask>,
}

impl Twitch {
    /// `client` is what Twitch calls this program; without it there is no way in. `kept` is the file of the last time.
    pub fn new(client: &str, kept: &str, now: Instant) -> Self {
        let client = if client.bytes().all(|b| b.is_ascii_alphanumeric()) { client } else { "" };
        let token: Option<Token> = serde_json::from_str(kept).ok().filter(|t: &Token| is_token(&t.access));
        let state = if token.is_some() { State::Later(now) } else { State::SignedOut };
        Self {
            client: client.into(),
            token,
            login: String::new(),
            state,
            note: String::new(),
            failures: 0,
            check: None,
            unread: Vec::new(),
            web: Web::new("twitch"),
        }
    }

    pub fn is_there(&self) -> bool {
        !self.client.is_empty()
    }

    pub fn is_signed_in(&self) -> bool {
        self.token.is_some()
    }

    pub fn sign_in(&mut self, now: Instant, out: &mut Vec<Out>) {
        if self.is_there() && self.token.is_none() {
            self.web.stop(out);
            self.note.clear();
            self.state = State::Asking;
            let request = post(ID, "/oauth2/device", &[("client_id", &self.client), ("scopes", RIGHT)]);
            self.web.ask(Ask::Code, ID, request, now, out);
        }
    }

    pub fn sign_out(&mut self, now: Instant, out: &mut Vec<Out>) {
        self.stop(out);
        if let Some(token) = self.token.take() {
            let request = post(ID, "/oauth2/revoke", &[("client_id", &self.client), ("token", &token.access)]);
            self.web.ask(Ask::Goodbye, ID, request, now, out);
        }
        self.forget("", out);
    }

    fn forget(&mut self, note: &str, out: &mut Vec<Out>) {
        (self.token, self.state, self.note) = (None, State::SignedOut, note.into());
        out.push(Out::Keep(FILE, String::new()));
    }

    /// Ends every connection, as when the internet is not allowed any more.
    pub fn stop(&mut self, out: &mut Vec<Out>) {
        self.web.stop(out);
        if matches!(self.state, State::Joining { .. } | State::Reading { .. }) {
            out.push(Out::Close(LINK.into()));
        }
        self.state = State::SignedOut;
        self.check = None;
    }

    /// The other way round.
    pub fn start(&mut self, now: Instant) {
        if self.token.is_some() && self.state == State::SignedOut {
            self.state = State::Later(now);
        }
    }

    fn fail(&mut self, why: &str, now: Instant) {
        self.failures += 1;
        self.note = why.into();
        self.state = State::Later(now + patience(self.failures));
    }

    fn ask_check(&mut self, now: Instant, out: &mut Vec<Out>) {
        let Some(token) = &self.token else { return };
        self.check = Some(now + HOUR);
        let request = get(ID, "/oauth2/validate", ("Authorization", &format!("OAuth {}", token.access)));
        self.web.ask(Ask::Check, ID, request, now, out);
    }

    fn ask_refresh(&mut self, now: Instant, out: &mut Vec<Out>) {
        let Some(token) = &self.token else { return };
        let fields =
            [("client_id", &*self.client), ("grant_type", "refresh_token"), ("refresh_token", &*token.refresh)];
        self.state = State::Asking;
        self.web.ask(Ask::Refresh, ID, post(ID, "/oauth2/token", &fields), now, out);
    }

    /// Gives whether what `lines` says may have changed.
    pub fn tick(&mut self, now: Instant, out: &mut Vec<Out>) -> bool {
        let before = self.state.clone();
        while let Some(late) = self.web.late(now, out) {
            self.answered(late, Err("Twitch does not answer".into()), now, out);
        }
        match &mut self.state {
            State::Code { until, .. } if now >= *until => {
                self.state = State::SignedOut;
                self.note = "The code was not used in time".into();
            }
            State::Code { device, every, next, .. } if now >= *next => {
                *next = now + *every;
                let fields = [
                    ("client_id", &*self.client),
                    ("scopes", RIGHT),
                    ("device_code", device),
                    ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                ];
                let request = post(ID, "/oauth2/token", &fields);
                self.web.ask(Ask::Done, ID, request, now, out);
            }
            State::Joining { until } if now >= *until => {
                out.push(Out::Close(LINK.into()));
                self.fail("Twitch's chat does not answer", now);
            }
            State::Reading { heard } if now.duration_since(*heard) >= SILENCE => {
                out.push(Out::Close(LINK.into()));
                self.fail("Twitch's chat went silent", now);
            }
            State::Reading { .. } if self.check.is_some_and(|at| now >= at) => self.ask_check(now, out),
            State::Later(at) if now >= *at => {
                self.state = State::Asking;
                self.ask_check(now, out);
            }
            _ => {}
        }
        before != self.state
    }

    /// Something came on a link. `None` when the link is not one of these; otherwise whether the screen may have changed.
    pub fn hear(&mut self, link: &str, on: &On, chat: &mut Chat, now: Instant, out: &mut Vec<Out>) -> Option<bool> {
        if link == LINK {
            return Some(self.hear_chat(on, chat, now, out));
        }
        if !link.starts_with("twitch-") {
            return None;
        }
        if let Some((what, answer)) = self.web.hear(link, on, out) {
            self.answered(what, answer, now, out);
        }
        Some(true)
    }

    fn answered(&mut self, what: Ask, answer: Result<Answer, String>, now: Instant, out: &mut Vec<Out>) {
        let answer = match answer {
            Ok(answer) => answer,
            // these are asked again by themselves, and what is being read goes on
            Err(_) if matches!(what, Ask::Done | Ask::Goodbye) || matches!(self.state, State::Reading { .. }) => return,
            Err(why) if matches!(what, Ask::Code) => {
                (self.state, self.note) = (State::SignedOut, why);
                return;
            }
            Err(why) => return self.fail(&why, now),
        };
        let json = answer.json();
        let word = |name: &str| json[name].as_str().unwrap_or_default().to_owned();
        match (what, answer.status) {
            (Ask::Code, 200) => {
                let seconds = |name: &str, usual| Duration::from_secs(json[name].as_u64().unwrap_or(usual));
                let every = seconds("interval", 5).max(Duration::from_secs(2));
                let (user, device) = (word("user_code"), word("device_code"));
                let until = now + seconds("expires_in", 1800);
                if user.is_empty() || user.len() > 20 || !is_token(&user) || device.is_empty() {
                    (self.state, self.note) = (State::SignedOut, "Twitch gave no code".into());
                } else {
                    self.state = State::Code { user, device, every, next: now + every, until };
                }
            }
            (Ask::Code, status) => {
                (self.state, self.note) = (State::SignedOut, format!("Twitch refused to give a code ({status})"));
            }
            (Ask::Done | Ask::Refresh, 200) => {
                let token = Token { access: word("access_token"), refresh: word("refresh_token") };
                if !is_token(&token.access) {
                    return self.fail("Twitch's answer makes no sense", now);
                }
                out.push(Out::Keep(FILE, serde_json::to_string(&token).unwrap_or_default()));
                self.token = Some(token);
                self.state = State::Asking;
                self.ask_check(now, out);
            }
            // not yet, or no
            (Ask::Done, 400) if word("message") == "authorization_pending" => {}
            (Ask::Done, 400 | 401 | 403) => {
                // an answer to a question from before the code was used says that it is used up
                if matches!(self.state, State::Code { .. }) {
                    (self.state, self.note) = (State::SignedOut, "Twitch did not accept the code".into());
                }
            }
            (Ask::Check, 200) => {
                let login = word("login");
                if !is_login(&login) {
                    return self.fail("Twitch's answer makes no sense", now);
                }
                self.login = login;
                if !matches!(self.state, State::Reading { .. } | State::Joining { .. }) {
                    self.unread.clear();
                    self.state = State::Joining { until: now + JOINING };
                    out.push(Out::Open(LINK.into(), IRC.into()));
                }
            }
            (Ask::Check, 401) => {
                if matches!(self.state, State::Reading { .. } | State::Joining { .. }) {
                    out.push(Out::Close(LINK.into()));
                }
                self.ask_refresh(now, out);
            }
            (Ask::Refresh, 400 | 401) => self.forget("Twitch ended the sign-in", out),
            (Ask::Done | Ask::Goodbye, _) => {}
            (_, status) if !matches!(self.state, State::Reading { .. }) => {
                self.fail(&format!("Twitch has trouble ({status})"), now);
            }
            _ => {}
        }
    }

    fn hear_chat(&mut self, on: &On, chat: &mut Chat, now: Instant, out: &mut Vec<Out>) -> bool {
        if !matches!(self.state, State::Joining { .. } | State::Reading { .. }) {
            return false;
        }
        match on {
            On::Opened => {
                let Some(token) = &self.token else { return false };
                let hello = format!(
                    "CAP REQ :twitch.tv/tags twitch.tv/commands\r\nPASS oauth:{}\r\nNICK {}\r\n",
                    token.access, self.login
                );
                out.push(Out::Send(LINK.into(), hello.into_bytes()));
                false
            }
            On::Closed(why) => {
                self.fail(why.as_deref().unwrap_or("Twitch ended the connection"), now);
                true
            }
            On::Data(data) => {
                if let State::Reading { heard } = &mut self.state {
                    *heard = now;
                }
                self.unread.extend_from_slice(data);
                let mut changed = false;
                while let Some(end) = self.unread.iter().position(|b| *b == b'\n') {
                    let line: Vec<u8> = self.unread.drain(..=end).collect();
                    changed |= self.read(&String::from_utf8_lossy(&line), chat, now, out);
                }
                if self.unread.len() > LONGEST {
                    out.push(Out::Close(LINK.into()));
                    self.fail("Twitch's answer makes no sense", now);
                }
                changed
            }
        }
    }

    fn read(&mut self, line: &str, chat: &mut Chat, now: Instant, out: &mut Vec<Out>) -> bool {
        let Some(line) = Irc::parse(line) else { return false };
        let last = line.last();
        match line.command {
            "PING" => out.push(Out::Send(LINK.into(), format!("PONG :{last}\r\n").into_bytes())),
            // signed in
            "001" => out.push(Out::Send(LINK.into(), format!("JOIN #{}\r\n", self.login).into_bytes())),
            "ROOMSTATE" | "366" if matches!(self.state, State::Joining { .. }) => {
                (self.state, self.failures) = (State::Reading { heard: now }, 0);
                self.note.clear();
                return true;
            }
            "NOTICE" if matches!(self.state, State::Joining { .. }) && last.contains("authentication failed") => {
                out.push(Out::Close(LINK.into()));
                self.ask_refresh(now, out);
                return true;
            }
            // Twitch asks to come again, for its own repairs
            "RECONNECT" => {
                out.push(Out::Close(LINK.into()));
                self.state = State::Later(now + patience(1));
                return true;
            }
            "PRIVMSG" => {
                let text = last.strip_prefix("\u{1}ACTION ").map_or(last, |t| t.trim_end_matches('\u{1}'));
                let shown = line.tag("display-name");
                let login = line.from.split('!').next().unwrap_or_default();
                let name = if shown.trim().is_empty() { login.to_owned() } else { shown };
                chat.add(Message { id: line.tag("id"), author: line.tag("user-id"), name, text: text.into() });
            }
            // somebody subscribed, or came with many others: Twitch says it in a sentence
            "USERNOTICE" => {
                let said = if line.params.len() > 1 { format!(" {last}") } else { String::new() };
                let text = line.tag("system-msg") + &said;
                chat.add(Message { id: line.tag("id"), author: line.tag("user-id"), name: String::new(), text });
            }
            "CLEARMSG" => {
                let id = line.tag("target-msg-id");
                return !id.is_empty() && chat.remove(|m| m.id == id);
            }
            "CLEARCHAT" => {
                let author = line.tag("target-user-id");
                // without a name it is for everybody
                return chat.remove(|m| author.is_empty() || m.author == author);
            }
            _ => {}
        }
        false
    }

    pub fn is_reading(&self) -> bool {
        matches!(self.state, State::Reading { .. })
    }

    /// The code that the person has to type. It is shown whatever else there is.
    pub fn code(&self) -> Option<Vec<Line>> {
        let State::Code { user, .. } = &self.state else { return None };
        let strong = |lead: &str, colour| Line { lead: lead.into(), colour, text: String::new() };
        let first = Line::new("Open this page, on your phone or here, and type the code:");
        Some(vec![first, strong("twitch.tv/activate", Colour::Blue), strong(user, Colour::Amber)])
    }

    /// How things stand, in a few words.
    pub fn say(&self) -> String {
        if !self.is_there() {
            return "not available in this version yet".into();
        }
        let because = |text: &str| if self.note.is_empty() { text.into() } else { format!("{}. {text}", self.note) };
        match &self.state {
            State::SignedOut => because("Sign in from the menu"),
            State::Asking | State::Joining { .. } => "connecting".into(),
            State::Code { .. } => "waiting for the code".into(),
            State::Reading { .. } => format!("reading {}", self.login),
            State::Later(_) if self.note.is_empty() => "connecting".into(),
            State::Later(_) => format!("{}. Trying again", self.note),
        }
    }
}

/// Letters and digits only: it goes into a line of its own, where anything else could begin another one.
fn is_token(text: &str) -> bool {
    !text.is_empty() && text.len() <= 200 && text.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn is_login(text: &str) -> bool {
    !text.is_empty() && text.len() <= 50 && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// `@tag=value;… :from COMMAND param param :last one with spaces`
struct Irc<'a> {
    tags: &'a str,
    from: &'a str,
    command: &'a str,
    params: Vec<&'a str>,
}

impl<'a> Irc<'a> {
    fn parse(line: &'a str) -> Option<Self> {
        let mut rest = line.trim_end_matches(['\r', '\n']);
        let mut head = |mark: char| {
            let Some(marked) = rest.strip_prefix(mark) else { return "" };
            let (first, after) = marked.split_once(' ').unwrap_or((marked, ""));
            rest = after.trim_start_matches(' ');
            first
        };
        let (tags, from) = (head('@'), head(':'));
        let (words, last) = match rest.split_once(" :") {
            Some((words, last)) => (words, Some(last)),
            None => (rest, None),
        };
        let mut words = words.split(' ').filter(|w| !w.is_empty());
        let command = words.next()?;
        Some(Self { tags, from, command, params: words.chain(last).collect() })
    }

    fn last(&self) -> &'a str {
        self.params.last().copied().unwrap_or_default()
    }

    /// A tag's value, with what stands for a space or a semicolon turned back. Empty when it is not there.
    fn tag(&self, name: &str) -> String {
        let mut tags = self.tags.split(';').filter_map(|t| t.split_once('='));
        let Some((_, value)) = tags.find(|(n, _)| *n == name) else { return String::new() };
        let (mut all, mut letters) = (String::new(), value.chars());
        while let Some(c) = letters.next() {
            all.extend(if c == '\\' {
                letters.next().map(|c| match c {
                    's' => ' ',
                    ':' => ';',
                    'r' => '\r',
                    'n' => '\n',
                    other => other,
                })
            } else {
                Some(c)
            });
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEPT: &str = r#"{"access":"tok1","refresh":"ref1"}"#;

    struct Try {
        twitch: Twitch,
        chat: Chat,
        now: Instant,
        out: Vec<Out>,
    }

    fn begin(kept: &str) -> Try {
        let now = Instant::now();
        Try { twitch: Twitch::new("client1", kept, now), chat: Chat::default(), now, out: Vec::new() }
    }

    impl Try {
        fn wait(&mut self, seconds: u64) -> Vec<Out> {
            self.now += Duration::from_secs(seconds);
            self.twitch.tick(self.now, &mut self.out);
            std::mem::take(&mut self.out)
        }

        /// Answers the question that was asked last, and gives what came of it.
        fn answer(&mut self, asked: &[Out], status: u16, json: &str) -> Vec<Out> {
            let link = asked.iter().rev().find_map(|o| match o {
                Out::Open(link, host) if host == ID => Some(link.clone()),
                _ => None,
            });
            let length = json.len();
            let text = format!("HTTP/1.1 {status} X\r\nContent-Length: {length}\r\n\r\n{json}");
            self.hear(&link.expect("a question"), On::Data(text.into_bytes()))
        }

        fn hear(&mut self, link: &str, on: On) -> Vec<Out> {
            self.twitch.hear(link, &on, &mut self.chat, self.now, &mut self.out).expect("one of Twitch's links");
            std::mem::take(&mut self.out)
        }

        fn line(&mut self, line: &str) -> Vec<Out> {
            self.hear(LINK, On::Data(format!("{line}\r\n").into_bytes()))
        }

        fn texts(&mut self) -> Vec<(String, String)> {
            for i in 0..99 {
                self.chat.tick(self.now + Duration::from_secs(i));
            }
            self.chat.lines().into_iter().map(|l| (l.lead, l.text)).collect()
        }

        fn reading() -> Self {
            let mut t = begin(KEPT);
            let asked = t.wait(0);
            assert_eq!(
                t.answer(&asked, 200, r#"{"login":"zohaib","scopes":["chat:read"]}"#).last(),
                Some(&open_chat())
            );
            t.hear(LINK, On::Opened);
            t.line(":tmi.twitch.tv 001 zohaib :Welcome, GLHF!");
            t.line("@room-id=1 :tmi.twitch.tv ROOMSTATE #zohaib");
            assert!(t.twitch.is_reading());
            t
        }
    }

    fn open_chat() -> Out {
        Out::Open(LINK.into(), IRC.into())
    }

    fn sent(out: &[Out]) -> String {
        let all = out.iter().filter_map(|o| match o {
            Out::Send(_, data) => Some(String::from_utf8_lossy(data).into_owned()),
            _ => None,
        });
        all.collect()
    }

    #[test]
    fn signing_in_with_a_code() {
        let mut t = begin("");
        assert_eq!(t.wait(0), [], "nothing happens until the person wants it");
        t.twitch.sign_in(t.now, &mut t.out);
        let asked = std::mem::take(&mut t.out);
        assert!(sent(&asked).ends_with("client_id=client1&scopes=chat%3Aread"));
        t.answer(&asked, 200, r#"{"device_code":"dev1","user_code":"ABCDEFGH","interval":5,"expires_in":1800}"#);
        assert_eq!(t.twitch.code().unwrap()[2].lead, "ABCDEFGH");
        assert_eq!(t.wait(4), []);
        let asked = t.wait(1);
        assert!(
            sent(&asked).contains("device_code=dev1&grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Adevice_code")
        );
        t.answer(&asked, 400, r#"{"status":400,"message":"authorization_pending"}"#);
        assert!(t.twitch.code().is_some());
        let asked = t.wait(5);
        let then = t.answer(&asked, 200, r#"{"access_token":"tok1","refresh_token":"ref1","expires_in":14000}"#);
        assert!(then.contains(&Out::Keep(FILE, KEPT.into())), "{then:?}");
        assert!(sent(&then).contains("Authorization: OAuth tok1\r\n"));
        assert!(t.answer(&then, 200, r#"{"login":"zohaib"}"#).contains(&open_chat()));
        let hello = t.hear(LINK, On::Opened);
        assert_eq!(sent(&hello), "CAP REQ :twitch.tv/tags twitch.tv/commands\r\nPASS oauth:tok1\r\nNICK zohaib\r\n");
        assert_eq!(sent(&t.line(":tmi.twitch.tv 001 zohaib :Welcome")), "JOIN #zohaib\r\n");
    }

    #[test]
    fn a_code_that_nobody_uses() {
        let mut t = begin("");
        t.twitch.sign_in(t.now, &mut t.out);
        let asked = std::mem::take(&mut t.out);
        t.answer(&asked, 200, r#"{"device_code":"dev1","user_code":"ABCDEFGH","interval":5,"expires_in":60}"#);
        t.wait(61);
        assert!(t.twitch.code().is_none() && t.twitch.say().starts_with("The code was not used in time"));
    }

    #[test]
    fn messages() {
        let mut t = Try::reading();
        t.line("@display-name=Hamza;id=m1;user-id=1 :hamza!hamza@hamza.tmi.twitch.tv PRIVMSG #zohaib :go left :) now");
        t.line("@display-name=;id=m2;user-id=2 :aisha!a@a PRIVMSG #zohaib :\u{1}ACTION waves\u{1}");
        t.line("@system-msg=Danish\\ssubscribed\\:\\sthanks;id=m3;user-id=3 :tmi.twitch.tv USERNOTICE #zohaib :hello");
        t.line("PRIVMSG");
        t.line("");
        let expected = [("Hamza", "go left :) now"), ("aisha", "waves"), ("", "Danish subscribed; thanks hello")]
            .map(|(a, b)| (a.to_owned(), b.to_owned()));
        assert_eq!(t.texts(), expected);
        t.line("@login=hamza;target-msg-id=m1 :tmi.twitch.tv CLEARMSG #zohaib :go left :) now");
        t.line("@ban-duration=600;target-user-id=2 :tmi.twitch.tv CLEARCHAT #zohaib :aisha");
        assert_eq!(t.texts().len(), 1);
        t.line("@room-id=9 :tmi.twitch.tv CLEARCHAT #zohaib");
        assert_eq!(t.texts().len(), 0);
    }

    #[test]
    fn a_message_in_two_pieces() {
        let mut t = Try::reading();
        let whole = "@id=m1;display-name=A :a!a@a PRIVMSG #zohaib :سلام دوست\r\n".as_bytes();
        for piece in whole.chunks(7) {
            t.hear(LINK, On::Data(piece.to_vec()));
        }
        assert_eq!(t.texts(), [("A".to_owned(), "سلام دوست".to_owned())]);
    }

    #[test]
    fn it_answers_and_checks_every_hour() {
        let mut t = Try::reading();
        assert_eq!(sent(&t.line("PING :tmi.twitch.tv")), "PONG :tmi.twitch.tv\r\n");
        for _ in 0..9 {
            t.now += Duration::from_secs(390);
            t.line("PING :tmi.twitch.tv");
        }
        let asked = t.wait(100);
        assert!(sent(&asked).contains("GET /oauth2/validate"), "{asked:?}");
        assert_eq!(
            t.answer(&asked, 503, ""),
            [Out::Close("twitch-2".into())],
            "Twitch's trouble does not end the reading"
        );
        assert!(t.twitch.is_reading());
    }

    #[test]
    fn a_token_that_has_ended_is_renewed_or_given_up() {
        let mut t = begin(KEPT);
        let asked = t.wait(0);
        let asked = t.answer(&asked, 401, r#"{"status":401,"message":"invalid access token"}"#);
        assert!(sent(&asked).contains("grant_type=refresh_token&refresh_token=ref1"));
        let then = t.answer(&asked, 200, r#"{"access_token":"tok2","refresh_token":"ref2"}"#);
        assert!(then.contains(&Out::Keep(FILE, r#"{"access":"tok2","refresh":"ref2"}"#.into())));
        let asked = t.answer(&then, 401, "");
        let then = t.answer(&asked, 400, r#"{"status":400,"message":"Invalid refresh token"}"#);
        assert!(then.contains(&Out::Keep(FILE, String::new())));
        assert!(!t.twitch.is_signed_in());
        assert_eq!(t.twitch.say(), "Twitch ended the sign-in. Sign in from the menu");
    }

    #[test]
    fn a_lost_connection_is_made_again() {
        let mut t = Try::reading();
        t.hear(LINK, On::Closed(Some("the connection was lost".into())));
        assert_eq!(t.twitch.say(), "the connection was lost. Trying again");
        assert_eq!(t.wait(1), []);
        let asked = t.wait(1);
        assert!(t.answer(&asked, 200, r#"{"login":"zohaib"}"#).contains(&open_chat()));
        // and nobody is at the other end
        assert!(t.wait(31).contains(&Out::Close(LINK.into())));
        let mut t = Try::reading();
        assert!(t.wait(401).contains(&Out::Close(LINK.into())), "silent for too long");
        let mut t = Try::reading();
        assert_eq!(t.line(":tmi.twitch.tv RECONNECT"), [Out::Close(LINK.into())]);
        assert!(!t.wait(2).is_empty());
    }

    #[test]
    fn signing_out_leaves_nothing() {
        let mut t = Try::reading();
        t.twitch.sign_out(t.now, &mut t.out);
        let out = std::mem::take(&mut t.out);
        assert!(out.contains(&Out::Close(LINK.into())) && out.contains(&Out::Keep(FILE, String::new())));
        assert!(sent(&out).contains("POST /oauth2/revoke") && sent(&out).ends_with("client_id=client1&token=tok1"));
        assert!(!t.twitch.is_signed_in());
    }

    #[test]
    fn nothing_from_outside_gets_into_a_line_of_ours() {
        for bad in [r#"{"login":"a\r\nJOIN #b"}"#, r#"{"login":""}"#, "{}", "no json"] {
            let mut t = begin(KEPT);
            let asked = t.wait(0);
            assert!(!t.answer(&asked, 200, bad).contains(&open_chat()), "{bad}");
        }
        assert!(!begin(r#"{"access":"a b","refresh":""}"#).twitch.is_signed_in());
        assert!(!Twitch::new("a&b", "", Instant::now()).is_there());
    }
}
