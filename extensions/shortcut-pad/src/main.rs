//! Shortcut pad: copy, paste, undo and any other shortcut as floating buttons, for people who touch the screen and have no keyboard at
//! hand. See its README for how it is used.

mod app;
mod pad;
mod ready;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use app::{App, Do};
use pad::Layout;
use zohara_extension::{Access, Event, Extension};

/// How often something that goes by the clock takes its turn.
const TICK: Duration = Duration::from_millis(40);

fn main() -> zohara_extension::Result {
    // the one folder that is kept
    let file = PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| "/data".into())).join("pads.json");
    let mut app = App::new(Layout::read(&file));
    let mut zohara = Extension::start();
    let mut may_show = false;
    let mut last = Instant::now();
    loop {
        let event = if app.ticks() {
            zohara.next_within(TICK.saturating_sub(last.elapsed()))
        } else {
            let event = zohara.next();
            last = Instant::now();
            event
        };
        let Some(event) = event else { return Ok(()) };
        let mut what = match event {
            Event::Access(all) => {
                may_show = all.get("overlay/1") == Some(&Access::Allowed);
                app.may_press(all.get("keys/1") == Some(&Access::Allowed))
            }
            Event::Size(w, h) => app.screen(w, h),
            Event::Down(t) => app.down(&t),
            Event::Move(t) => app.moved(&t),
            Event::Up(t) => app.up(t.touch),
            Event::Cancel(touch) => app.cancel(touch),
            Event::Quiet => Vec::new(),
            Event::Refused(_, why) => {
                eprintln!("refused: {why}");
                Vec::new()
            }
        };
        // also while a finger has much to say
        if last.elapsed() >= TICK && app.ticks() {
            last = Instant::now();
            what.extend(app.tick());
        }
        for one in what {
            match one {
                Do::Press(key) => zohara.press(&key)?,
                Do::Release(key) => zohara.release(&key)?,
                Do::Draw if may_show => zohara.show(&app.controls())?,
                Do::Draw => {}
                Do::Keep => zohara_extension_pages::keep(&file, &app.layout),
            }
        }
    }
}
