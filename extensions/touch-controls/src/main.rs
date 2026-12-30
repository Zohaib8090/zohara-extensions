//! The first Zohara Extension: buttons and sticks on a touch screen that press the keys a person chooses, for games and programs
//! that only know a keyboard. See its README for how it is used.

mod app;
mod layout;

use std::path::PathBuf;

use app::{App, Do};
use layout::Layout;
use zohara_extension::{Access, Event, Extension};

fn main() -> zohara_extension::Result {
    // the one folder that is kept
    let file = PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| "/data".into())).join("layout.json");
    let mut app = App::new(Layout::read(&file));
    let mut zohara = Extension::start();
    let mut may_show = false;
    while let Some(event) = zohara.next() {
        let what = match event {
            Event::Access(all) => {
                let is_allowed = |api: &str| all.get(api) == Some(&Access::Allowed);
                may_show = is_allowed("overlay/1");
                app.may_press(is_allowed("keys/1"))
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
            _ => Vec::new(),
        };
        for one in what {
            match one {
                Do::Press(key) => zohara.press(&key)?,
                Do::Release(key) => zohara.release(&key)?,
                Do::Draw if may_show => zohara.show(&app.controls())?,
                Do::Draw => {}
                Do::Keep => app.layout.write(&file),
            }
        }
    }
    Ok(())
}
