//! `keys/1`: pressing keys, through whichever part `api.json` names and the desktop offers.

use std::collections::BTreeSet;
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::time::Instant;

use smithay_client_toolkit::reexports::client::globals::GlobalList;
use smithay_client_toolkit::reexports::client::protocol::wl_keyboard::{self, WlKeyboard};
use smithay_client_toolkit::reexports::client::protocol::wl_seat::WlSeat;
use smithay_client_toolkit::reexports::client::{Connection, Proxy, QueueHandle, WEnum};
use smithay_client_toolkit::dispatch2::Dispatch2;
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::{
    zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1, zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1,
};
use wayland_protocols_plasma::fake_input::client::org_kde_kwin_fake_input::OrgKdeKwinFakeInput;
use zohara_extension_protocol::keys;

use crate::screen::Screen;

/// For objects that never say anything.
pub struct Silent;

impl<I: Proxy> Dispatch2<I, Screen> for Silent {
    fn event(&self, _: &mut Screen, _: &I, _: I::Event, _: &Connection, _: &QueueHandle<Screen>) {}
}

/// The person's own keyboard is only asked for its layout. This program never has the keyboard, so it never hears a key.
pub struct Layout;

impl Dispatch2<WlKeyboard, Screen> for Layout {
    fn event(&self, screen: &mut Screen, _: &WlKeyboard, event: wl_keyboard::Event, _: &Connection, _: &QueueHandle<Screen>) {
        if let wl_keyboard::Event::Keymap { format: WEnum::Value(wl_keyboard::KeymapFormat::XkbV1), fd, size } = event
            && let Some(typing) = &mut screen.typing
        {
            typing.layout(fd, size);
        }
    }
}

pub enum Typing {
    Virtual(Virtual),
    /// KWin's own way. It knows the layout and the modifiers itself.
    Kde(OrgKdeKwinFakeInput),
}

pub struct Virtual {
    manager: ZwpVirtualKeyboardManagerV1,
    seat: Option<WlSeat>,
    /// Made with the first key: until then the desktop does not have one more keyboard.
    keyboard: Option<ZwpVirtualKeyboardV1>,
    layout: Option<Vec<u8>>,
    held: BTreeSet<u32>,
    start: Instant,
}

impl Typing {
    /// The first of `parts` that is there.
    pub fn find(parts: &[String], globals: &GlobalList, qh: &QueueHandle<Screen>) -> Option<(Self, String)> {
        parts.iter().find_map(|part| {
            let found = match part.as_str() {
                "virtual-keyboard" => Self::Virtual(Virtual {
                    manager: globals.bind(qh, 1..=1, Silent).ok()?,
                    seat: None,
                    keyboard: None,
                    layout: None,
                    held: BTreeSet::new(),
                    start: Instant::now(),
                }),
                "kde-fake-input" => {
                    let fake: OrgKdeKwinFakeInput = globals.bind(qh, 4..=4, Silent).ok()?;
                    fake.authenticate("Zohara Extensions".into(), "To press the keys of controls on the screen".into());
                    Self::Kde(fake)
                }
                other => {
                    eprintln!("zohara-extensions: this version does not know {other:?} for keys");
                    return None;
                }
            };
            Some((found, part.clone()))
        })
    }

    pub fn seat(&mut self, seat: &WlSeat) {
        if let Self::Virtual(v) = self {
            v.seat.get_or_insert_with(|| seat.clone());
        }
    }

    fn layout(&mut self, fd: OwnedFd, size: u32) {
        let Self::Virtual(v) = self else { return };
        let mut text = vec![0; size as usize];
        let mut file = std::fs::File::from(fd);
        if file.seek(SeekFrom::Start(0)).and_then(|_| file.read_exact(&mut text)).is_err() || v.layout.as_ref() == Some(&text) {
            return;
        }
        v.layout = Some(text);
        // the person changed the layout; without this ours would bring the old one back with the next key
        if v.keyboard.is_some() && v.held.is_empty() {
            v.send_layout();
        }
    }

    pub fn key(&mut self, code: u32, down: bool, qh: &QueueHandle<Screen>) {
        match self {
            Self::Virtual(v) => v.key(code, down, qh),
            Self::Kde(fake) => fake.keyboard_key(code, u32::from(down)),
        }
    }
}

/// The usual US layout, for a desktop without any keyboard, such as a tablet.
fn usual_layout() -> Option<Vec<u8>> {
    use xkbcommon::xkb;
    let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
    let map = xkb::Keymap::new_from_names(&context, "", "", "", "", None, xkb::KEYMAP_COMPILE_NO_FLAGS)?;
    let mut text = map.get_as_string(xkb::KEYMAP_FORMAT_TEXT_V1).into_bytes();
    text.push(0);
    Some(text)
}

/// The bits for the modifiers that are held, as every ordinary keymap has them.
fn modifiers(held: &BTreeSet<u32>) -> u32 {
    [(keys::SHIFT, 1), (keys::CTRL, 4), (keys::ALT, 8)].iter().filter(|(key, _)| held.contains(key)).map(|(_, bit)| bit).sum()
}

impl Virtual {
    fn send_layout(&mut self) {
        if self.layout.is_none() {
            self.layout = usual_layout();
        }
        let (Some(keyboard), Some(text)) = (&self.keyboard, &self.layout) else { return };
        let file = rustix::fs::memfd_create("zohara-keymap", rustix::fs::MemfdFlags::CLOEXEC).map(std::fs::File::from);
        let Ok(mut file) = file else { return };
        if file.write_all(text).is_ok() {
            keyboard.keymap(wl_keyboard::KeymapFormat::XkbV1.into(), file.as_fd(), text.len() as u32);
        }
    }

    fn key(&mut self, code: u32, down: bool, qh: &QueueHandle<Screen>) {
        if self.keyboard.is_none() {
            let Some(seat) = &self.seat else { return };
            self.keyboard = Some(self.manager.create_virtual_keyboard(seat, qh, Silent));
            self.send_layout();
        }
        let Some(keyboard) = &self.keyboard else { return };
        let before = modifiers(&self.held);
        if down { self.held.insert(code) } else { self.held.remove(&code) };
        let after = modifiers(&self.held);
        keyboard.key(self.start.elapsed().as_millis() as u32, code, u32::from(down));
        if before != after {
            keyboard.modifiers(after, 0, 0, 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modifier_bits() {
        let bits = |held: &[u32]| modifiers(&held.iter().copied().collect());
        assert_eq!((bits(&[17]), bits(&[keys::SHIFT, 17]), bits(&[keys::CTRL, keys::ALT])), (0, 1, 12));
    }

    #[test]
    fn there_is_a_layout_without_a_keyboard() {
        let text = usual_layout().unwrap();
        assert!(text.starts_with(b"xkb_keymap") && text.ends_with(b"\0"));
    }
}
