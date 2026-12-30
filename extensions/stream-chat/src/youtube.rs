//! YouTube. It only lets programs read through its Data API, with a key that everybody can make for free. The key and the channel are in a file
//! that the person writes. What a key may ask in a day is counted (10,000 points; reading the chat costs 5), so this does not ask too often.

use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::Value;

use crate::chat::{Chat, Message};
use crate::http::{Answer, form, get};
use crate::web::{On, Out, Web, patience};

const HOST: &str = "youtube.googleapis.com";
pub const FILE: &str = "youtube.json";
pub const EMPTY: &str = "{\n  \"key\": \"\",\n  \"channel\": \"\"\n}\n";
/// Between two looks into the chat: after new messages, and when there were none. The points of a day last for more than four hours of the first
/// kind.
const SOON: Duration = Duration::from_secs(8);
const QUIET: Duration = Duration::from_secs(15);
/// Between two looks for a stream. Searching is allowed a hundred times a day.
const LOOK: Duration = Duration::from_secs(60);
const LOOK_LATER: Duration = Duration::from_secs(300);
const LOOKS: u32 = 10;
const HOUR: Duration = Duration::from_secs(3600);

#[derive(Debug, Clone, PartialEq, Eq)]
enum Ask {
    Channel,
    Search,
    Video,
    Chat,
}

/// Whose stream, as the person wrote it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Whose {
    Handle(String),
    Channel(String),
    Video(String),
}

#[derive(Debug, Default, Deserialize)]
struct Settings {
    #[serde(default)]
    key: String,
    #[serde(default)]
    channel: String,
}

pub struct YouTube {
    key: String,
    whose: Option<Whose>,
    channel: String,
    video: String,
    chat: String,
    page: String,
    /// When to ask next. `None` while an answer is on its way, and when there is nothing to ask.
    next: Option<Instant>,
    looks: u32,
    failures: u32,
    say: String,
    web: Web<Ask>,
}

impl Default for YouTube {
    fn default() -> Self {
        let empty = String::new;
        Self {
            key: empty(),
            whose: None,
            channel: empty(),
            video: empty(),
            chat: empty(),
            page: empty(),
            next: None,
            looks: 0,
            failures: 0,
            say: empty(),
            web: Web::new("youtube"),
        }
    }
}

impl YouTube {
    /// The person's file was read, at the start or because it changed.
    pub fn set(&mut self, file: &str, now: Instant, out: &mut Vec<Out>) {
        self.stop(out);
        *self = Self::default();
        let settings: Settings = match serde_json::from_str(file) {
            Ok(settings) => settings,
            Err(_) if file.trim().is_empty() => Settings::default(),
            Err(e) => {
                self.say = format!("{FILE} has a mistake in line {}", e.line());
                return;
            }
        };
        let (key, channel) = (settings.key.trim(), settings.channel.trim());
        if key.is_empty() && channel.is_empty() {
            return;
        }
        if key.is_empty() || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b)) {
            self.say = format!("{FILE} needs a key");
            return;
        }
        self.whose = whose(channel);
        if self.whose.is_none() {
            self.say = format!("{FILE} needs your channel, like @name, or the stream's link");
            return;
        }
        self.key = key.into();
        self.start(now);
    }

    /// Whether the person has written anything into the file.
    pub fn is_set(&self) -> bool {
        self.whose.is_some() || !self.say.is_empty()
    }

    pub fn start(&mut self, now: Instant) {
        if !self.key.is_empty() {
            (self.next, self.say) = (Some(now), "connecting".into());
        }
    }

    /// Ends every connection, as when the internet is not allowed any more.
    pub fn stop(&mut self, out: &mut Vec<Out>) {
        self.web.stop(out);
        self.next = None;
    }

    pub fn is_reading(&self) -> bool {
        !self.chat.is_empty()
    }

    /// How things stand, in a few words.
    pub fn say(&self) -> &str {
        &self.say
    }

    fn ask(&mut self, now: Instant, out: &mut Vec<Out>) {
        let (what, path, mut fields) = if self.is_reading() {
            let part = ("part", "id,snippet,authorDetails");
            (Ask::Chat, "liveChat/messages", vec![("liveChatId", &*self.chat), part, ("maxResults", "200")])
        } else if !self.video.is_empty() {
            (Ask::Video, "videos", vec![("part", "liveStreamingDetails"), ("id", &*self.video)])
        } else if !self.channel.is_empty() {
            let live = [("eventType", "live"), ("type", "video"), ("maxResults", "1")];
            (Ask::Search, "search", [("part", "id"), ("channelId", &*self.channel)].into_iter().chain(live).collect())
        } else {
            match &self.whose {
                Some(Whose::Handle(name)) => (Ask::Channel, "channels", vec![("part", "id"), ("forHandle", &**name)]),
                Some(Whose::Channel(id)) => {
                    self.channel = id.clone();
                    return self.ask(now, out);
                }
                Some(Whose::Video(id)) => {
                    self.video = id.clone();
                    return self.ask(now, out);
                }
                None => return,
            }
        };
        if what == Ask::Chat && !self.page.is_empty() {
            fields.push(("pageToken", &self.page));
        }
        let request = get(HOST, &format!("/youtube/v3/{path}?{}", form(&fields)), ("X-Goog-Api-Key", &self.key));
        self.web.ask(what, HOST, request, now, out);
    }

    /// Gives whether what `say` says may have changed.
    pub fn tick(&mut self, now: Instant, out: &mut Vec<Out>) -> bool {
        let late = self.web.late(now, out).is_some();
        if late {
            self.fail("YouTube does not answer", now);
        }
        if self.next.is_some_and(|at| now >= at) {
            self.next = None;
            self.ask(now, out);
        }
        late
    }

    /// Something came on a link. `None` when the link is not one of these; otherwise whether the screen may have changed.
    pub fn hear(&mut self, link: &str, on: &On, chat: &mut Chat, now: Instant, out: &mut Vec<Out>) -> Option<bool> {
        if !link.starts_with("youtube-") {
            return None;
        }
        let Some((what, answer)) = self.web.hear(link, on, out) else { return Some(false) };
        match answer {
            Ok(answer) if answer.status == 200 => self.answered(&what, &answer.json(), chat, now),
            Ok(answer) => self.refused(&answer, now),
            Err(why) => self.fail(&why, now),
        }
        Some(true)
    }

    fn fail(&mut self, why: &str, now: Instant) {
        self.failures += 1;
        self.say = format!("{why}. Trying again");
        // what is asked too often costs points
        self.next = Some(now + patience(self.failures).max(SOON));
    }

    /// Goes back to looking for a stream.
    fn look_again(&mut self, now: Instant) {
        self.looks += 1;
        for old in [&mut self.video, &mut self.chat, &mut self.page] {
            old.clear();
        }
        self.say = "waiting for your stream to start".into();
        self.next = Some(now + if self.looks < LOOKS { LOOK } else { LOOK_LATER });
    }

    fn answered(&mut self, what: &Ask, json: &Value, chat: &mut Chat, now: Instant) {
        self.failures = 0;
        let word = |v: &Value| v.as_str().unwrap_or_default().to_owned();
        let first = &json["items"][0];
        self.next = Some(now);
        match what {
            Ask::Channel => {
                self.channel = word(&first["id"]);
                if self.channel.is_empty() {
                    self.say = format!("there is no channel with the name in {FILE}");
                    self.next = None;
                }
            }
            Ask::Search => {
                self.video = word(&first["id"]["videoId"]);
                if self.video.is_empty() {
                    self.look_again(now);
                }
            }
            Ask::Video => {
                self.chat = word(&first["liveStreamingDetails"]["activeLiveChatId"]);
                if self.chat.is_empty() {
                    self.look_again(now);
                } else {
                    (self.say, self.looks) = ("reading your stream".into(), 0);
                }
            }
            Ask::Chat => {
                self.page = word(&json["nextPageToken"]);
                let items = json["items"].as_array().map(Vec::as_slice).unwrap_or_default();
                items.iter().for_each(|item| take(item, chat));
                if json["offlineAt"].is_string() {
                    return self.look_again(now);
                }
                self.say = "reading your stream".into();
                let wanted = Duration::from_millis(json["pollingIntervalMillis"].as_u64().unwrap_or(0));
                let usual = if items.is_empty() { QUIET } else { SOON };
                self.next = Some(now + wanted.clamp(usual, HOUR));
            }
        }
    }

    fn refused(&mut self, answer: &Answer, now: Instant) {
        let json = answer.json();
        let error = &json["error"];
        let details = error["details"].as_array().map(Vec::as_slice).unwrap_or_default();
        let reasons: Vec<&str> = [&error["errors"][0]["reason"]]
            .into_iter()
            .chain(details.iter().map(|d| &d["reason"]))
            .filter_map(Value::as_str)
            .collect();
        let is = |names: &[&str]| reasons.iter().any(|r| names.contains(r));
        if is(&["quotaExceeded", "dailyLimitExceeded"]) {
            self.say = "the key's free points for today are used up".into();
            self.next = Some(now + HOUR);
        } else if is(&["keyInvalid", "API_KEY_INVALID"]) && answer.status == 400 {
            (self.say, self.next) = (format!("YouTube does not know the key in {FILE}"), None);
        } else if is(&["accessNotConfigured", "SERVICE_DISABLED", "API_KEY_SERVICE_BLOCKED"]) {
            (self.say, self.next) = ("the key is not allowed to use YouTube Data API v3 yet".into(), None);
        } else if is(&["liveChatDisabled"]) {
            self.look_again(now);
            self.say = "this stream has no chat".into();
        } else if is(&["liveChatEnded", "liveChatNotFound"]) {
            self.look_again(now);
        } else {
            self.fail(&format!("YouTube has trouble ({})", answer.status), now);
        }
    }
}

/// Puts one item into the chat, or takes away what it says was removed.
fn take(item: &Value, chat: &mut Chat) {
    let (id, snippet, author) = (&item["id"], &item["snippet"], &item["authorDetails"]);
    let word = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    match snippet["type"].as_str().unwrap_or_default() {
        "tombstone" => drop(chat.remove(|m| Some(&*m.id) == id.as_str())),
        "messageDeletedEvent" => {
            let gone = &snippet["messageDeletedDetails"]["deletedMessageId"];
            chat.remove(|m| Some(&*m.id) == gone.as_str());
        }
        "userBannedEvent" => {
            let gone = &snippet["userBannedDetails"]["bannedUserDetails"]["channelId"];
            chat.remove(|m| Some(&*m.author) == gone.as_str());
        }
        _ if snippet["hasDisplayContent"] != Value::Bool(false) => chat.add(Message {
            id: word(id),
            author: word(&author["channelId"]),
            name: word(&author["displayName"]).trim_start_matches('@').into(),
            text: word(&snippet["displayMessage"]),
        }),
        _ => {}
    }
}

/// `@name`, `name`, the number of a channel (`UC…`), or a link to a stream or a channel.
fn whose(text: &str) -> Option<Whose> {
    let plain =
        |t: &str| !t.is_empty() && t.len() <= 64 && t.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b));
    let video = |id: &str| (id.len() == 11 && plain(id)).then(|| Whose::Video(id.into()));
    let channel = |id: &str| (id.len() == 24 && id.starts_with("UC") && plain(id)).then(|| Whose::Channel(id.into()));
    // a name can be in any script
    let handle = |name: &str| {
        let good =
            (3..=40).contains(&name.chars().count()) && name.chars().all(|c| c.is_alphanumeric() || "-_.·".contains(c));
        good.then(|| Whose::Handle(format!("@{name}")))
    };
    let Some((_, address)) = text.split_once("://").or_else(|| text.contains('/').then_some(("", text))) else {
        return channel(text).or_else(|| handle(text.strip_prefix('@').unwrap_or(text)));
    };
    let (host, path) = address.split_once('/')?;
    let (path, query) = path.split_once('?').unwrap_or((path, ""));
    let mut parts = path.split('/');
    match (host.trim_start_matches("www.").trim_start_matches("m."), parts.next()?) {
        ("youtu.be", id) => video(id),
        ("youtube.com", "watch") => video(query.split('&').find_map(|q| q.strip_prefix("v="))?),
        ("youtube.com", "live") => video(parts.next()?),
        ("youtube.com", "channel") => channel(parts.next()?),
        ("youtube.com", name) => handle(name.strip_prefix('@')?),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Try {
        youtube: YouTube,
        chat: Chat,
        now: Instant,
        out: Vec<Out>,
    }

    fn begin(channel: &str) -> Try {
        let mut t = Try { youtube: YouTube::default(), chat: Chat::default(), now: Instant::now(), out: Vec::new() };
        let file = format!(r#"{{"key":"Key-1_a","channel":"{channel}"}}"#);
        t.youtube.set(&file, t.now, &mut t.out);
        t
    }

    impl Try {
        /// What is asked after so many seconds: the path, or nothing.
        fn asks(&mut self, seconds: u64) -> String {
            self.now += Duration::from_secs(seconds);
            self.youtube.tick(self.now, &mut self.out);
            let sent = self.out.iter().find_map(|o| match o {
                Out::Send(_, data) => Some(String::from_utf8(data.clone()).unwrap()),
                _ => None,
            });
            let Some(sent) = sent else { return String::new() };
            assert!(sent.contains("\r\nX-Goog-Api-Key: Key-1_a\r\n"));
            let path = sent.split(' ').nth(1).unwrap().to_owned();
            assert!(!path.contains("Key-1_a"), "a key in an address ends up in somebody's log");
            path.strip_prefix("/youtube/v3/").unwrap().to_owned()
        }

        fn answer(&mut self, status: u16, json: &str) {
            let link = self.out.iter().find_map(|o| match o {
                Out::Open(link, host) if host == HOST => Some(link.clone()),
                _ => None,
            });
            self.out.clear();
            let text = format!(
                "HTTP/1.1 {status} X\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{json}\r\n0\r\n\r\n",
                json.len()
            );
            let on = On::Data(text.into_bytes());
            assert_eq!(self.youtube.hear(&link.unwrap(), &on, &mut self.chat, self.now, &mut self.out), Some(true));
            self.out.clear();
        }

        fn texts(&mut self) -> Vec<String> {
            for i in 0..99 {
                self.chat.tick(self.now + Duration::from_secs(i));
            }
            self.chat.lines().into_iter().map(|l| format!("{}: {}", l.lead, l.text)).collect()
        }

        fn reading() -> Self {
            let mut t = begin("https://www.youtube.com/watch?v=abcdefghijk&t=5");
            assert_eq!(t.asks(0), "videos?part=liveStreamingDetails&id=abcdefghijk");
            t.answer(200, r#"{"items":[{"liveStreamingDetails":{"activeLiveChatId":"Chat.1"}}]}"#);
            assert_eq!(
                t.asks(0),
                "liveChat/messages?liveChatId=Chat.1&part=id%2Csnippet%2CauthorDetails&maxResults=200"
            );
            t
        }
    }

    #[test]
    fn whose_stream() {
        let (video, handle) = (|id: &str| Some(Whose::Video(id.into())), |name: &str| Some(Whose::Handle(name.into())));
        for (text, expected) in [
            ("@zohaib.plays", handle("@zohaib.plays")),
            ("zohaib", handle("@zohaib")),
            ("@زوہیب", handle("@زوہیب")),
            ("https://www.youtube.com/@zohaib/live", handle("@zohaib")),
            ("youtube.com/@zohaib", handle("@zohaib")),
            ("https://youtu.be/abcdefghi-_?si=x", video("abcdefghi-_")),
            ("https://youtube.com/live/abcdefghijk?feature=share", video("abcdefghijk")),
            ("https://m.youtube.com/watch?app=x&v=abcdefghijk", video("abcdefghijk")),
            ("UCabcdefghijklmnopqrstuv", Some(Whose::Channel("UCabcdefghijklmnopqrstuv".into()))),
            ("https://example.org/@zohaib", None),
            ("https://youtu.be/../x", None),
            ("a b", None),
            ("", None),
        ] {
            assert_eq!(whose(text), expected, "{text}");
        }
    }

    #[test]
    fn from_a_name_to_the_chat() {
        let mut t = begin("@zohaib");
        assert_eq!(t.asks(0), "channels?part=id&forHandle=%40zohaib");
        t.answer(200, r#"{"items":[{"id":"UC1"}]}"#);
        assert_eq!(t.asks(0), "search?part=id&channelId=UC1&eventType=live&type=video&maxResults=1");
        t.answer(200, r#"{"items":[]}"#);
        assert_eq!(t.youtube.say(), "waiting for your stream to start");
        assert_eq!(t.asks(59), "");
        assert!(t.asks(1).starts_with("search?"));
        t.answer(200, r#"{"items":[{"id":{"videoId":"abcdefghijk"}}]}"#);
        assert!(t.asks(0).starts_with("videos?"));
        t.answer(200, r#"{"items":[{"liveStreamingDetails":{"activeLiveChatId":"Chat.1"}}]}"#);
        assert!(t.youtube.is_reading() && t.asks(0).starts_with("liveChat/messages?"));
    }

    #[test]
    fn searching_all_day_stays_within_what_is_allowed() {
        let mut t = begin("UCabcdefghijklmnopqrstuv");
        let mut searches = 0;
        for _ in 0..8 * 3600 / 20 {
            if t.asks(20).starts_with("search?") {
                searches += 1;
                t.answer(200, r#"{"items":[]}"#);
            }
        }
        assert!((90..=108).contains(&searches), "{searches} in eight hours");
    }

    #[test]
    fn messages_and_their_pages() {
        let mut t = Try::reading();
        let said = |id: &str, kind: &str, who: &str, text: &str| {
            format!(
                r#"{{"id":"{id}","snippet":{{"type":"{kind}","hasDisplayContent":true,"displayMessage":"{text}"}},
                "authorDetails":{{"channelId":"c-{who}","displayName":"@{who}"}}}}"#
            )
        };
        let items = [
            said("1", "textMessageEvent", "hamza", "salam"),
            said("2", "textMessageEvent", "bad", "spam"),
            said("3", "superChatEvent", "aisha", "Rs 100 from aisha"),
        ];
        t.answer(
            200,
            &format!(r#"{{"pollingIntervalMillis":3000,"nextPageToken":"p2","items":[{}]}}"#, items.join(",")),
        );
        assert_eq!(t.texts(), ["hamza: salam", "bad: spam", "aisha: Rs 100 from aisha"]);
        assert_eq!(t.asks(7), "", "less often than YouTube would allow, for the points");
        assert!(t.asks(1).ends_with("&pageToken=p2"));
        let gone = r#"{"id":"1","snippet":{"type":"tombstone"}},
            {"id":"9","snippet":{"type":"userBannedEvent","userBannedDetails":{"bannedUserDetails":{"channelId":"c-bad"}}}}"#;
        t.answer(200, &format!(r#"{{"pollingIntervalMillis":20000,"nextPageToken":"p3","items":[{gone}]}}"#));
        assert_eq!(t.texts(), ["aisha: Rs 100 from aisha"]);
        assert_eq!(t.asks(19), "", "and never more often than it asks for");
        assert!(t.asks(1).ends_with("&pageToken=p3"));
        t.answer(200, r#"{"offlineAt":"2026-12-30T15:00:00Z","items":[]}"#);
        assert!(!t.youtube.is_reading());
        assert_eq!(t.youtube.say(), "waiting for your stream to start");
    }

    #[test]
    fn what_youtube_refuses() {
        let error = |reason: &str| format!(r#"{{"error":{{"code":403,"errors":[{{"reason":"{reason}"}}]}}}}"#);
        let after = |status: u16, json: &str| {
            let mut t = Try::reading();
            t.answer(status, json);
            (t.youtube.say().to_owned(), t.asks(3599), t.asks(1))
        };
        let (say, before, then) = after(403, &error("quotaExceeded"));
        assert!(say.contains("used up") && before.is_empty() && !then.is_empty());
        let (say, before, then) = after(400, r#"{"error":{"details":[{"reason":"API_KEY_INVALID"}]}}"#);
        assert!(say.contains("does not know the key") && before.is_empty() && then.is_empty());
        let (say, before, _) = after(403, &error("accessNotConfigured"));
        assert!(say.contains("Data API v3") && before.is_empty());
        let (say, before, _) = after(403, &error("liveChatEnded"));
        assert!(say.contains("waiting") && before.starts_with("videos?"));
        let (say, ..) = after(503, "");
        assert_eq!(say, "YouTube has trouble (503). Trying again");
    }

    #[test]
    fn what_the_person_wrote() {
        let say = |file: &str| {
            let (mut y, mut out) = (YouTube::default(), Vec::new());
            y.set(file, Instant::now(), &mut out);
            (y.is_set(), y.say().to_owned())
        };
        assert_eq!(say(EMPTY), (false, String::new()));
        assert_eq!(say(""), (false, String::new()));
        assert_eq!(say("{\n\"key\": \"a\"\n\"channel\": 1}").1, "youtube.json has a mistake in line 3");
        assert_eq!(say(r#"{"channel":"@zohaib"}"#).1, "youtube.json needs a key");
        assert_eq!(say(r#"{"key":"a\r\nHost: b","channel":"@zohaib"}"#).1, "youtube.json needs a key");
        assert!(say(r#"{"key":"a"}"#).1.starts_with("youtube.json needs your channel"));
    }
}
