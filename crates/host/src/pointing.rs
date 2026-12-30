//! `pointer/1`: the mouse, through whichever part `api.json` names and the desktop offers.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use smithay_client_toolkit::reexports::client::QueueHandle;
use smithay_client_toolkit::reexports::client::globals::GlobalList;
use smithay_client_toolkit::reexports::client::protocol::wl_pointer::{Axis, AxisSource, ButtonState};
use smithay_client_toolkit::reexports::client::protocol::wl_seat::WlSeat;
use wayland_protocols_plasma::fake_input::client::org_kde_kwin_fake_input::OrgKdeKwinFakeInput;
use wayland_protocols_wlr::virtual_pointer::v1::client::{
    zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1, zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1,
};
use zohara_extension_protocol::pointer::{Move, Scroll};

use crate::screen::Screen;
use crate::typing::Silent;

/// How far a step of a wheel is, as on most mice.
const STEP: f64 = 15.0;

pub struct Pointing {
    way: Way,
    /// The buttons that are down on the desktop.
    held: BTreeSet<u32>,
    last: Option<Instant>,
    /// Moved since the last `rest`.
    moved: bool,
}

enum Way {
    Virtual {
        manager: ZwlrVirtualPointerManagerV1,
        /// Made with the first use: until then the desktop does not have one more mouse.
        pointer: Option<ZwlrVirtualPointerV1>,
        start: Instant,
    },
    Kde(OrgKdeKwinFakeInput),
}

impl Pointing {
    /// The first of `parts` that is there.
    pub fn find(parts: &[String], globals: &GlobalList, qh: &QueueHandle<Screen>) -> Option<(Self, String)> {
        parts.iter().find_map(|part| {
            let way = match part.as_str() {
                "virtual-pointer" => Way::Virtual {
                    manager: globals.bind(qh, 1..=2, Silent).ok()?,
                    pointer: None,
                    start: Instant::now(),
                },
                "kde-fake-input" => {
                    let fake: OrgKdeKwinFakeInput = globals.bind(qh, 4..=4, Silent).ok()?;
                    fake.authenticate(
                        "Zohara Extensions".into(),
                        "To move the pointer and click with controls on the screen".into(),
                    );
                    Way::Kde(fake)
                }
                other => {
                    eprintln!("zohara-extensions: this version does not know {other:?} for the pointer");
                    return None;
                }
            };
            Some((Self { way, held: BTreeSet::new(), last: None, moved: false }, part.clone()))
        })
    }

    /// The mouse to use, and the time for it.
    fn mouse(&mut self, seat: Option<&WlSeat>, qh: &QueueHandle<Screen>) -> Option<(&ZwlrVirtualPointerV1, u32)> {
        let Way::Virtual { manager, pointer, start } = &mut self.way else { return None };
        let pointer = pointer.get_or_insert_with(|| manager.create_virtual_pointer(seat, qh, Silent));
        Some((pointer, start.elapsed().as_millis() as u32))
    }

    /// Whether a click that is heard now is most likely one made here. When the pointer is over one of our own controls such a click comes
    /// back to us, and taking it for a finger would make the next one of it, without end.
    pub fn just_clicked(&self) -> bool {
        !self.held.is_empty() || self.last.is_some_and(|t| t.elapsed() < Duration::from_millis(400))
    }

    /// `may_press` is false when a click would only hit the control under the pointer. What is down can always go up.
    pub fn button(&mut self, code: u32, down: bool, may_press: bool, seat: Option<&WlSeat>, qh: &QueueHandle<Screen>) {
        let changes = if down { may_press && self.held.insert(code) } else { self.held.remove(&code) };
        if !changes {
            return;
        }
        self.last = Some(Instant::now());
        if let Way::Kde(fake) = &self.way {
            fake.button(code, u32::from(down));
        } else if let Some((mouse, now)) = self.mouse(seat, qh) {
            mouse.button(now, code, if down { ButtonState::Pressed } else { ButtonState::Released });
            mouse.frame();
        }
    }

    /// The last finger has left the screen. KWin and Sway do not look what is under the pointer while the screen is touched, and a click would
    /// then go to the window it was over before; a movement by nothing makes them look.
    pub fn rest(&mut self, seat: Option<&WlSeat>, qh: &QueueHandle<Screen>) {
        if std::mem::take(&mut self.moved) {
            self.move_by(Move { x: 0.0, y: 0.0 }, seat, qh);
            self.moved = false;
        }
    }

    pub fn move_by(&mut self, by: Move, seat: Option<&WlSeat>, qh: &QueueHandle<Screen>) {
        self.moved = true;
        if let Way::Kde(fake) = &self.way {
            fake.pointer_motion(by.x, by.y);
        } else if let Some((mouse, now)) = self.mouse(seat, qh) {
            mouse.motion(now, by.x, by.y);
            mouse.frame();
        }
    }

    pub fn scroll(&mut self, by: Scroll, seat: Option<&WlSeat>, qh: &QueueHandle<Screen>) {
        for (axis, steps) in [(Axis::HorizontalScroll, by.x), (Axis::VerticalScroll, by.y)] {
            if steps == 0 {
                continue;
            }
            let far = f64::from(steps) * STEP;
            if let Way::Kde(fake) = &self.way {
                fake.axis(axis.into(), far);
            } else if let Some((mouse, now)) = self.mouse(seat, qh) {
                mouse.axis_source(AxisSource::Wheel);
                mouse.axis_discrete(now, axis, far, steps);
                mouse.frame();
            }
        }
    }
}
