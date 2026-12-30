//! Stream chat: what the viewers of your own stream write, see-through over the game. It only reads.

mod app;
mod chat;
mod http;
mod twitch;
mod web;
mod youtube;

use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant, SystemTime};

use app::App;
use twitch::Twitch;
use web::{On, Out};
use zohara_extension::{Access, Event, Extension};

/// How often it is looked whether the person has changed the file for YouTube.
const LOOK: Duration = Duration::from_secs(2);

/// The one folder that is kept.
fn kept(name: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| "/data".into())).join(name)
}

fn read(name: &str) -> String {
    std::fs::read_to_string(kept(name)).unwrap_or_default()
}

/// Written beside and moved, so that nobody reads half of it. Only the person may read it: there are keys in some.
fn keep(name: &str, text: &str) -> std::io::Result<()> {
    let new = kept(&format!("{name}.new"));
    let mut file = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&new)?;
    file.write_all(text.as_bytes())?;
    std::fs::rename(new, kept(name))
}

/// What Twitch calls this program. It is no secret, and it is the same for everybody.
fn client() -> String {
    let beside = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.join("services.json")));
    let text = beside.and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    let json: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
    json["twitch-client-id"].as_str().unwrap_or_default().into()
}

fn main() -> zohara_extension::Result {
    let begin = Instant::now();
    let mut app = App::new(&read(app::FILE), Twitch::new(&client(), &read(twitch::FILE), begin));
    if !kept(youtube::FILE).exists() {
        keep(youtube::FILE, youtube::EMPTY)?;
    }
    // one thread waits for what Zohara says, so that this one can look at the time too
    let (to, from) = channel();
    std::thread::spawn(move || {
        let mut zohara = Extension::start();
        while let Some(event) = zohara.next() {
            if to.send(event).is_err() {
                break;
            }
        }
    });
    let mut zohara = Extension::on(std::io::empty(), std::io::stdout());
    let (mut may_show, mut may_write, mut out) = (false, false, Vec::new());
    let (mut looked, mut youtube): (Option<Instant>, Option<SystemTime>) = (None, None);
    loop {
        let event = match from.recv_timeout(app.rest()) {
            Ok(event) => Some(event),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        };
        let now = Instant::now();
        match event {
            Some(Event::Access(all)) => {
                let is_allowed = |api: &str| all.get(api) == Some(&Access::Allowed);
                (may_show, may_write) = (is_allowed("overlay/1"), is_allowed("text/1"));
                app.may(is_allowed("network/1"), now, &mut out);
            }
            Some(Event::Size(w, h)) => app.screen(w, h),
            Some(Event::Down(t)) => app.down(&t),
            Some(Event::Move(t)) => app.moved(&t),
            Some(Event::Up(t)) => app.up(t.touch, now, &mut out),
            Some(Event::Cancel(touch)) => app.cancel(touch),
            Some(Event::Opened(link)) => app.hear(&link, &On::Opened, now, &mut out),
            Some(Event::Data(link, data)) => app.hear(&link, &On::Data(data), now, &mut out),
            Some(Event::Closed(link, why)) => app.hear(&link, &On::Closed(why), now, &mut out),
            Some(Event::Refused(_, why)) => eprintln!("refused: {why}"),
            _ => {}
        }
        if looked.is_none_or(|last| now.duration_since(last) >= LOOK) {
            looked = Some(now);
            let changed = std::fs::metadata(kept(youtube::FILE)).and_then(|m| m.modified()).ok();
            if changed != youtube {
                youtube = changed;
                app.youtube_file(&read(youtube::FILE), now, &mut out);
            }
        }
        app.tick(now, &mut out);
        for one in out.drain(..) {
            match one {
                Out::Show(controls) if may_show => zohara.show(&controls)?,
                Out::Write(boxes) if may_write => zohara.write(&boxes)?,
                Out::Show(_) | Out::Write(_) => {}
                Out::Open(link, host) => zohara.open(&link, &host)?,
                Out::Send(link, data) => zohara.send(&link, &data)?,
                Out::Close(link) => zohara.close(&link)?,
                Out::Keep(file, text) => {
                    if let Err(e) = keep(file, &text) {
                        eprintln!("could not write {file}: {e}");
                    }
                }
            }
        }
    }
}
