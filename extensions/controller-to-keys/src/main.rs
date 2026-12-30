//! A Zohara Extension: the buttons and sticks of a game controller press keys and work the mouse, for games that do not know
//! controllers. See its README for how it is used.

mod app;
mod names;
mod pages;
mod sets;
#[cfg(test)]
mod tests;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use app::{App, Do};
use names::Act;
use sets::Sets;
use zohara_extension::{Access, Event, Extension};

/// How often what goes by the clock takes its turn: as often as a fast screen shows a new picture, so that the pointer moves smoothly.
const TICK: Duration = Duration::from_millis(8);
/// How often a picture of the controller is drawn while its sticks move.
const PICTURE: Duration = Duration::from_millis(30);

fn main() -> zohara_extension::Result {
    // the one folder that is kept
    let file = PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| "/data".into())).join("sets.json");
    let mut app = App::new(Sets::read(&file));
    let mut zohara = Extension::start();
    let mut may_show = false;
    // when the clock was last looked at, when the screen was last drawn, and whether it is to be drawn again
    let (mut last, mut drawn, mut draw) = (Instant::now(), Instant::now(), false);
    loop {
        let event = if app.ticks() {
            zohara.next_within(TICK.saturating_sub(last.elapsed()))
        } else {
            let event = if draw { zohara.next_within(PICTURE.saturating_sub(drawn.elapsed())) } else { zohara.next() };
            last = Instant::now();
            event
        };
        let Some(event) = event else { return Ok(()) };
        let mut what = match event {
            Event::Access(all) => {
                let is_allowed = |api: &str| all.get(api) == Some(&Access::Allowed);
                may_show = is_allowed("overlay/1");
                app.may(is_allowed("controller/1"), is_allowed("keys/1"), is_allowed("pointer/1"))
            }
            Event::Size(w, h) => app.screen(w, h),
            Event::Down(t) => app.finger_down(&t),
            Event::Up(t) => app.finger_up(t.touch),
            Event::Cancel(touch) => {
                app.finger_cancel(touch);
                Vec::new()
            }
            Event::Connected(info) => app.connected(info),
            Event::Gone(number) => app.gone(number),
            Event::ButtonDown(press) => app.button(&press, true),
            Event::ButtonUp(press) => app.button(&press, false),
            Event::Tilt(tilt) => app.tilt(tilt),
            Event::Pull(pull) => app.pull(pull),
            Event::Refused(_, why) => {
                eprintln!("refused: {why}");
                Vec::new()
            }
            _ => Vec::new(),
        };
        if last.elapsed() >= TICK && app.ticks() {
            // a computer that was busy for long does not make the pointer jump
            let time = last.elapsed().min(TICK * 6).as_secs_f64();
            last = Instant::now();
            what.extend(app.tick(time));
        }
        for one in what {
            match one {
                Do::Press(key) => match names::act(&key) {
                    Some(Act::Click(button)) => zohara.press_button(button)?,
                    Some(Act::Wheel(x, y)) => zohara.scroll(x, y)?,
                    Some(_) => {}
                    None => zohara.press(&key)?,
                },
                Do::Release(key) => match names::act(&key) {
                    Some(Act::Click(button)) => zohara.release_button(button)?,
                    Some(_) => {}
                    None => zohara.release(&key)?,
                },
                Do::Move(x, y) => zohara.move_pointer(x, y)?,
                Do::Scroll(x, y) => zohara.scroll(x, y)?,
                Do::Listen(Some(alone)) => zohara.listen(alone)?,
                Do::Listen(None) => zohara.stop_listening()?,
                Do::Draw => draw = true,
                Do::Keep => app.sets.write(&file),
            }
        }
        if draw && drawn.elapsed() >= PICTURE {
            (draw, drawn) = (false, Instant::now());
            if may_show {
                zohara.show(&app.controls())?;
            }
        }
    }
}
