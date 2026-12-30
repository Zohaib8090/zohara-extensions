//! The messages. They come from anybody, so they are cleaned, cut and slowed down here before they get to the screen.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use zohara_extension::{Colour, Line};

const LONGEST_NAME: usize = 25;
const LONGEST_TEXT: usize = 200;
/// Marks that may stand on one letter. More than that is a tower over the lines above.
const MOST_MARKS: usize = 2;
/// Messages on the screen; how many of them there is room for, the host sees.
const MOST_SHOWN: usize = 30;
/// Messages waiting for their turn. In a flood the oldest of them are left out.
const MOST_WAITING: usize = 40;
/// Between two new messages, so that they can be read: eight in a second.
const PACE: Duration = Duration::from_millis(125);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    /// Given by the platform, to take it away again.
    pub id: String,
    pub author: String,
    pub name: String,
    pub text: String,
}

#[derive(Debug, Default)]
pub struct Chat {
    shown: VecDeque<Message>,
    waiting: VecDeque<Message>,
    last: Option<Instant>,
}

impl Chat {
    pub fn add(&mut self, message: Message) {
        let (name, text) = (clean(&message.name, LONGEST_NAME), clean(&message.text, LONGEST_TEXT));
        // YouTube gives some again after a connection was lost
        let known = |m: &Message| !m.id.is_empty() && m.id == message.id;
        if text.is_empty() || self.shown.iter().chain(&self.waiting).any(known) {
            return;
        }
        if self.waiting.len() >= MOST_WAITING {
            self.waiting.pop_front();
        }
        self.waiting.push_back(Message { name, text, ..message });
    }

    /// Takes away what a moderator removed: whatever `gone` says yes to. Gives whether anything on the screen changed.
    pub fn remove(&mut self, gone: impl Fn(&Message) -> bool) -> bool {
        let before = self.shown.len();
        self.shown.retain(|m| !gone(m));
        self.waiting.retain(|m| !gone(m));
        before != self.shown.len()
    }

    /// Lets the next one in when its time has come. Gives whether anything on the screen changed.
    pub fn tick(&mut self, now: Instant) -> bool {
        if self.last.is_some_and(|last| now.duration_since(last) < PACE) {
            return false;
        }
        let Some(next) = self.waiting.pop_front() else { return false };
        self.last = Some(now);
        self.shown.push_back(next);
        if self.shown.len() > MOST_SHOWN {
            self.shown.pop_front();
        }
        true
    }

    pub fn is_waiting(&self) -> bool {
        !self.waiting.is_empty()
    }

    pub fn is_empty(&self) -> bool {
        self.shown.is_empty()
    }

    pub fn lines(&self) -> Vec<Line> {
        let line = |m: &Message| Line { lead: m.name.clone(), colour: colour(&m.author), text: m.text.clone() };
        self.shown.iter().map(line).collect()
    }
}

/// Always the same for the same person, so that a conversation can be followed.
fn colour(author: &str) -> Colour {
    const ALL: [Colour; 6] = [Colour::Amber, Colour::Green, Colour::Blue, Colour::Coral, Colour::Violet, Colour::Teal];
    // FNV-1a; its upper half, as numbers that follow each other differ little in the lower one
    let sum = author.bytes().fold(0x811c_9dc5u32, |sum, b| (sum ^ u32::from(b)).wrapping_mul(0x0100_0193));
    ALL[(sum >> 16) as usize % ALL.len()]
}

/// One line of plain words, `most` characters at most.
pub fn clean(text: &str, most: usize) -> String {
    let mut all = String::new();
    let (mut count, mut marks, mut space) = (0, 0, false);
    for c in text.chars() {
        if c.is_whitespace() || c.is_control() {
            space = !all.is_empty();
            continue;
        }
        if turns_direction(c) {
            continue;
        }
        marks = if is_mark(c) { marks + 1 } else { 0 };
        if marks > MOST_MARKS {
            continue;
        }
        if count + usize::from(space) >= most {
            all.pop();
            all.push('…');
            break;
        }
        if std::mem::take(&mut space) {
            all.push(' ');
            count += 1;
        }
        all.push(c);
        count += 1;
    }
    all
}

/// These change the order of the words around them, with which a message could look like somebody else's.
fn turns_direction(c: char) -> bool {
    matches!(c, '\u{200e}' | '\u{200f}' | '\u{061c}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
}

/// Marks that go on any letter and can be piled up. Those that belong to a script, as in Hindi and Urdu, are not among them.
fn is_mark(c: char) -> bool {
    matches!(c, '\u{0300}'..='\u{036f}' | '\u{0483}'..='\u{0489}' | '\u{1ab0}'..='\u{1aff}' | '\u{1dc0}'..='\u{1dff}'
        | '\u{20d0}'..='\u{20ff}' | '\u{fe20}'..='\u{fe2f}')
}

#[cfg(test)]
pub fn message(id: &str, author: &str, text: &str) -> Message {
    Message { id: id.into(), author: author.into(), name: author.to_uppercase(), text: text.into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(chat: &Chat) -> Vec<String> {
        chat.lines().into_iter().map(|l| l.text).collect()
    }

    /// Lets everything in that waits.
    fn wait(chat: &mut Chat, from: Instant) {
        for i in 1..200 {
            chat.tick(from + PACE * i);
        }
    }

    #[test]
    fn strangers_words_become_one_plain_line() {
        assert_eq!(clean("  a\r\n\tb \u{7}  c ", 99), "a b c");
        assert_eq!(clean("pay \u{202e}olleh\u{2066}", 99), "pay olleh");
        assert_eq!(clean("H\u{300}\u{301}\u{302}\u{303}\u{304}i", 99), "H\u{300}\u{301}i");
        assert_eq!(clean("سلام، کیا حال ہے؟", 99), "سلام، کیا حال ہے؟");
        assert_eq!(clean("सही है भाई", 99), "सही है भाई");
        assert_eq!(clean("👨‍👩‍👧 ❤️", 99), "👨‍👩‍👧 ❤️");
        assert_eq!(clean("abcdef", 6), "abcdef");
        assert_eq!(clean("abcdefg", 6), "abcde…");
        assert_eq!(clean(" \n ", 6), "");
        for text in ["a".repeat(9999), "a ".repeat(999), "g\u{316}\u{335}".repeat(500)] {
            assert!(clean(&text, 200).chars().count() <= 200);
        }
    }

    #[test]
    fn a_flood_is_slowed_down_and_cut() {
        let (mut chat, now) = (Chat::default(), Instant::now());
        (0..1000).for_each(|i| chat.add(message(&i.to_string(), "a", &format!("n{i}"))));
        assert!(chat.tick(now) && !chat.tick(now) && !chat.tick(now + PACE / 2) && chat.tick(now + PACE));
        assert_eq!(texts(&chat), ["n960", "n961"]);
        wait(&mut chat, now);
        assert_eq!(texts(&chat).len(), MOST_SHOWN);
        assert_eq!(texts(&chat).last().unwrap(), "n999");
    }

    #[test]
    fn what_a_moderator_removes_goes() {
        let (mut chat, now) = (Chat::default(), Instant::now());
        for (id, author) in [("1", "ali"), ("2", "bad"), ("3", "bad"), ("4", "ali")] {
            chat.add(message(id, author, id));
        }
        chat.tick(now);
        assert!(!chat.remove(|m| m.author == "bad"), "they had not been shown yet");
        wait(&mut chat, now);
        assert_eq!(texts(&chat), ["1", "4"]);
        assert!(chat.remove(|m| m.id == "4"));
        assert_eq!(texts(&chat), ["1"]);
    }

    #[test]
    fn the_same_message_is_shown_once() {
        let (mut chat, now) = (Chat::default(), Instant::now());
        (0..3).for_each(|_| chat.add(message("1", "a", "x")));
        (0..2).for_each(|_| chat.add(message("", "a", "no id")));
        wait(&mut chat, now);
        assert_eq!(texts(&chat), ["x", "no id", "no id"]);
    }

    #[test]
    fn a_person_keeps_the_colour() {
        assert_eq!(colour("aisha"), colour("aisha"));
        let different: std::collections::HashSet<String> = ["a", "b", "c", "aisha", "hamza", "1001", "1002", "1003"]
            .iter()
            .map(|n| format!("{:?}", colour(n)))
            .collect();
        assert!(different.len() >= 4, "{different:?}");
    }
}
