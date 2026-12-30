//! The first Zohara Extension: buttons and sticks on a touch screen that press the keys a person chooses, for games and programs
//! that only know a keyboard. See its README for how it is used.

mod app;
mod kinds;
mod layout;
mod mouse;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use app::{App, Do};
use layout::Layout;
use mouse::Act;
use zohara_extension::{Access, Event, Extension};

/// How often something that goes by the clock takes its turn: a button that repeats is down for one and up for one.
const TICK: Duration = Duration::from_millis(40);

fn main() -> zohara_extension::Result {
    // the one folder that is kept
    let file = PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| "/data".into())).join("layout.json");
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
                let is_allowed = |api: &str| all.get(api) == Some(&Access::Allowed);
                may_show = is_allowed("overlay/1");
                app.may_use(is_allowed("keys/1"), is_allowed("pointer/1"))
            }
            Event::Size(w, h) => app.screen(w, h),
            Event::Down(t) => app.down(&t),
            Event::Move(t) => app.moved(&t),
            Event::Up(t) => app.up(t.touch),
            Event::Cancel(touch) => app.cancel(touch),
            Event::Refused(_, why) => {
                eprintln!("refused: {why}");
                Vec::new()
            }
            // nothing happened, or nothing for this one
            _ => Vec::new(),
        };
        // also while other fingers have much to say
        if last.elapsed() >= TICK && app.ticks() {
            last = Instant::now();
            what.extend(app.tick());
        }
        for one in what {
            match one {
                Do::Press(key) => match mouse::act(&key) {
                    Some(Act::Button(button)) => zohara.press_button(button)?,
                    Some(Act::Wheel(x, y)) => zohara.scroll(x, y)?,
                    None => zohara.press(&key)?,
                },
                Do::Release(key) => match mouse::act(&key) {
                    Some(Act::Button(button)) => zohara.release_button(button)?,
                    Some(Act::Wheel(..)) => {}
                    None => zohara.release(&key)?,
                },
                Do::Move(x, y) => zohara.move_pointer(x, y)?,
                Do::Scroll(x, y) => zohara.scroll(x, y)?,
                Do::Draw if may_show => zohara.show(&app.controls())?,
                Do::Draw => {}
                Do::Keep => app.layout.write(&file),
            }
        }
    }
}
