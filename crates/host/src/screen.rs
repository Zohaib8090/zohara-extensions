//! The connection to the desktop: `overlay/1` through the layer shell, and what `typing` needs. Each extension with controls has one
//! see-through surface over the whole screen, which takes touches only where its controls are.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use ab_glyph::FontVec;
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState, Region},
    delegate_registry,
    output::{OutputHandler, OutputState},
    reexports::client::{
        Connection, EventQueue, QueueHandle,
        globals::registry_queue_init,
        protocol::{
            wl_output, wl_pointer::WlPointer, wl_seat::WlSeat, wl_shm, wl_surface::WlSurface, wl_touch::WlTouch,
        },
    },
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        Capability, SeatHandler, SeatState,
        pointer::{BTN_LEFT, PointerEvent, PointerEventKind, PointerHandler},
        touch::TouchHandler,
    },
    shell::{
        WaylandSurface,
        wlr_layer::{
            Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface, LayerSurfaceConfigure,
        },
    },
    shm::{Shm, ShmHandler, slot::SlotPool},
};
use zohara_extension_protocol::overlay::{Control, Touch};
use zohara_extension_protocol::pointer;
use zohara_extension_protocol::text::TextBox;

use crate::draw;
use crate::hub::Finger;
use crate::pointing::Pointing;
use crate::text::{Canvas, Writer};
use crate::typing::{Layout, Typing};

/// How long a desktop has to ask for the next picture.
const PATIENCE: Duration = Duration::from_millis(100);
/// The mouse counts as one more finger.
const MOUSE: u32 = 1000;

/// Something the desktop said.
#[derive(Debug, Clone, PartialEq)]
pub enum Heard {
    Size((f64, f64)),
    Finger(String, Finger),
}

pub struct Screen {
    registry: RegistryState,
    outputs: OutputState,
    seats: SeatState,
    compositor: CompositorState,
    shm: Shm,
    layers: Option<LayerShell>,
    qh: QueueHandle<Self>,
    pub typing: Option<Typing>,
    pointing: Option<Pointing>,
    touch: Option<WlTouch>,
    pointer: Option<WlPointer>,
    keyboard: Option<smithay_client_toolkit::reexports::client::protocol::wl_keyboard::WlKeyboard>,
    font: Option<FontVec>,
    /// Made when there is something to write: it reads every typeface of the system.
    writer: Option<Writer>,
    overlays: BTreeMap<String, Overlay>,
    /// Which control each finger went down on: the extension, the control and where its middle was.
    fingers: BTreeMap<u32, (String, String, (f64, f64))>,
    size: Option<(f64, f64)>,
    pub heard: Vec<Heard>,
}

struct Overlay {
    layer: LayerSurface,
    pool: SlotPool,
    size: Option<(u32, u32)>,
    scale: i32,
    controls: Vec<Control>,
    /// Boxes with writing, and the name on them. They are below the controls, and never take a touch.
    boxes: Vec<TextBox>,
    name: String,
    /// Drawn, and the desktop has not asked for the next picture yet.
    waiting: Option<Instant>,
    changed: bool,
}

/// What answers each API here; `None` when nothing does.
pub type Answered = BTreeMap<(String, u32), Option<String>>;

impl Screen {
    /// Connects to the desktop. `parts` gives what `api.json` lists for a version of an API.
    pub fn connect(
        parts: impl Fn(&str, u32) -> Vec<String>,
    ) -> Result<(Connection, EventQueue<Self>, Self, Answered), String> {
        let connection = Connection::connect_to_env().map_err(|e| format!("there is no Wayland desktop: {e}"))?;
        let (globals, queue) = registry_queue_init::<Self>(&connection).map_err(|e| e.to_string())?;
        let qh = queue.handle();
        let missing = |e| format!("the desktop lacks something every desktop has: {e}");
        let mut answered = Answered::new();

        let mut layers = None;
        for api in ["overlay", "text"] {
            for part in parts(api, 1) {
                match part.as_str() {
                    "layer-shell" if layers.is_none() => layers = LayerShell::bind(&globals, &qh).ok(),
                    "layer-shell" => {}
                    other => eprintln!("zohara-extensions: this version does not know {other:?} for {api}"),
                }
                if part == "layer-shell" && layers.is_some() {
                    answered.insert((api.into(), 1), Some(part));
                    break;
                }
            }
            answered.entry((api.into(), 1)).or_default();
        }
        let (typing, by) = Typing::find(&parts("keys", 1), &globals, &qh).unzip();
        answered.insert(("keys".into(), 1), by);
        let (pointing, by) = Pointing::find(&parts("pointer", 1), &globals, &qh).unzip();
        answered.insert(("pointer".into(), 1), by);

        let screen = Self {
            registry: RegistryState::new(&globals),
            outputs: OutputState::new(&globals, &qh),
            seats: SeatState::new(&globals, &qh),
            compositor: CompositorState::bind(&globals, &qh).map_err(missing)?,
            shm: Shm::bind(&globals, &qh).map_err(missing)?,
            layers,
            qh,
            typing,
            pointing,
            touch: None,
            pointer: None,
            keyboard: None,
            font: draw::typeface(),
            writer: None,
            overlays: BTreeMap::new(),
            fingers: BTreeMap::new(),
            size: None,
            heard: Vec::new(),
        };
        Ok((connection, queue, screen, answered))
    }

    pub fn show(&mut self, extension: &str, controls: Vec<Control>) {
        if controls.is_empty() {
            self.fingers.retain(|_, (whose, ..)| whose != extension);
        }
        self.change(extension, controls.is_empty(), |o| o.controls = controls);
    }

    /// Puts boxes with writing on the screen, with the extension's name on them.
    pub fn write(&mut self, extension: &str, name: String, boxes: Vec<TextBox>) {
        self.change(extension, boxes.is_empty(), |o| (o.boxes, o.name) = (boxes, name));
    }

    /// Changes what an extension shows. Its surface is there for as long as there is anything on it.
    fn change(&mut self, extension: &str, to_nothing: bool, change: impl FnOnce(&mut Overlay)) {
        if !self.overlays.contains_key(extension) {
            if to_nothing {
                return;
            }
            let Some(new) = self.new_overlay() else { return };
            self.overlays.insert(extension.into(), new);
        }
        if let Some(o) = self.overlays.get_mut(extension) {
            change(o);
            o.changed = true;
            if o.controls.is_empty() && o.boxes.is_empty() {
                self.overlays.remove(extension);
            }
        }
        self.draw(extension);
    }

    pub fn key(&mut self, code: u32, down: bool) {
        let seat = self.seats.seats().next();
        if let Some(typing) = &mut self.typing {
            typing.key(code, down, seat.as_ref(), &self.qh);
        }
    }

    /// Whether the person uses the mouse itself on a control. The pointer is then there and nowhere else: moving it would move that
    /// finger too, without end, and a click would only hit the control.
    fn with_the_mouse(&self) -> bool {
        self.fingers.contains_key(&MOUSE)
    }

    pub fn button(&mut self, code: u32, down: bool) {
        let (seat, may) = (self.seats.seats().next(), !self.with_the_mouse());
        if let Some(pointing) = &mut self.pointing {
            pointing.button(code, down, may, seat.as_ref(), &self.qh);
        }
    }

    pub fn move_pointer(&mut self, by: pointer::Move) {
        let (seat, may) = (self.seats.seats().next(), !self.with_the_mouse());
        if let Some(pointing) = self.pointing.as_mut().filter(|_| may) {
            pointing.move_by(by, seat.as_ref(), &self.qh);
        }
    }

    pub fn scroll(&mut self, by: pointer::Scroll) {
        let (seat, may) = (self.seats.seats().next(), !self.with_the_mouse());
        if let Some(pointing) = self.pointing.as_mut().filter(|_| may) {
            pointing.scroll(by, seat.as_ref(), &self.qh);
        }
    }

    fn new_overlay(&mut self) -> Option<Overlay> {
        let surface = self.compositor.create_surface(&self.qh);
        // nothing is taken until there is something to touch
        if let Ok(nowhere) = Region::new(&self.compositor) {
            surface.set_input_region(Some(nowhere.wl_region()));
        }
        let layer = self.layers.as_ref()?.create_layer_surface(
            &self.qh,
            surface,
            Layer::Overlay,
            Some("zohara-extension"),
            None,
        );
        layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        // over the taskbar too: a part of the screen is the same place whether the bar is there or not
        layer.set_exclusive_zone(-1);
        layer.commit();
        let pool = SlotPool::new(4096, &self.shm)
            .inspect_err(|e| eprintln!("zohara-extensions: no memory to draw in: {e}"))
            .ok()?;
        Some(Overlay {
            layer,
            pool,
            size: None,
            scale: 1,
            controls: Vec::new(),
            boxes: Vec::new(),
            name: String::new(),
            waiting: None,
            changed: false,
        })
    }

    fn draw(&mut self, extension: &str) {
        let Some(o) = self.overlays.get_mut(extension) else { return };
        let Some((w, h)) = o.size else { return };
        if !o.changed || o.waiting.is_some_and(|since| since.elapsed() < PATIENCE) {
            return;
        }
        o.changed = false;
        let (across, down) = (w * o.scale as u32, h * o.scale as u32);
        let made = o.pool.create_buffer(across as i32, down as i32, across as i32 * 4, wl_shm::Format::Argb8888);
        let Ok((buffer, canvas)) = made else {
            eprintln!("zohara-extensions: no memory to draw in");
            return;
        };
        canvas.fill(0);
        let size = (f64::from(w), f64::from(h));
        if !o.boxes.is_empty() {
            let mut canvas = Canvas { data: &mut *canvas, across: across as usize, down: down as usize };
            self.writer.get_or_insert_default().boxes(&mut canvas, &o.boxes, &o.name, size, o.scale);
        }
        if let Some(mut pixels) = tiny_skia::PixmapMut::from_bytes(canvas, across, down) {
            draw::controls(&mut pixels, &o.controls, size, o.scale, self.font.as_ref());
        }
        let surface = o.layer.wl_surface();
        if let Ok(region) = Region::new(&self.compositor) {
            for c in &o.controls {
                for (x, y, w, h) in touchable(c, size) {
                    region.add(x, y, w, h);
                }
            }
            surface.set_input_region(Some(region.wl_region()));
        }
        surface.set_buffer_scale(o.scale);
        surface.damage_buffer(0, 0, across as i32, down as i32);
        surface.frame(&self.qh, smithay_client_toolkit::compositor::FrameCallbackData(surface.clone()));
        if buffer.attach_to(surface).is_ok() {
            o.waiting = Some(Instant::now());
            o.layer.commit();
        }
    }

    /// Draws what has waited for too long. A desktop may never ask for the next picture, as when it thinks that this one cannot be seen; but what can
    /// be touched has to change all the same.
    pub fn draw_late(&mut self) {
        for extension in self.overlays.keys().cloned().collect::<Vec<_>>() {
            self.draw(&extension);
        }
    }

    fn whose(&self, surface: &WlSurface) -> Option<String> {
        self.overlays.iter().find(|(_, o)| o.layer.wl_surface() == surface).map(|(id, _)| id.clone())
    }

    fn finger_down(&mut self, surface: &WlSurface, finger: u32, (x, y): (f64, f64)) {
        let Some(extension) = self.whose(surface) else { return };
        let o = &self.overlays[&extension];
        let Some(size) = o.size.map(|(w, h)| (f64::from(w), f64::from(h))) else { return };
        // the last one is drawn on top
        let Some(control) = o.controls.iter().rev().find(|c| is_on(c, size, (x, y))) else { return };
        let (left, top, w, h) = control.place(size);
        let middle = (left + w / 2.0, top + h / 2.0);
        self.fingers.insert(finger, (extension, control.id.clone(), middle));
        self.finger(finger, (x, y), Finger::Down);
    }

    fn finger(&mut self, finger: u32, (x, y): (f64, f64), what: fn(Touch) -> Finger) {
        if let Some((extension, control, middle)) = self.fingers.get(&finger) {
            let touch = Touch { control: control.clone(), touch: finger, x: x - middle.0, y: y - middle.1 };
            self.heard.push(Heard::Finger(extension.clone(), what(touch)));
        }
    }

    fn finger_up(&mut self, finger: u32, at: Option<(f64, f64)>) {
        // Wayland does not say where a finger lifts; it is where it last was, which the extension knows
        let middle = self.fingers.get(&finger).map(|(.., middle)| *middle);
        if let Some(at) = at.or(middle) {
            self.finger(finger, at, Finger::Up);
        }
        self.fingers.remove(&finger);
        if self.fingers.is_empty()
            && let Some(pointing) = &mut self.pointing
        {
            pointing.rest(self.seats.seats().next().as_ref(), &self.qh);
        }
    }

    fn cancel(&mut self, finger: u32) {
        if let Some((extension, ..)) = self.fingers.remove(&finger) {
            self.heard.push(Heard::Finger(extension, Finger::Cancel(finger)));
        }
    }

    fn cancel_all(&mut self) {
        for finger in self.fingers.keys().copied().collect::<Vec<_>>() {
            self.cancel(finger);
        }
    }

    fn sized(&mut self, size: (f64, f64)) {
        if self.size != Some(size) && size.0 > 0.0 && size.1 > 0.0 {
            self.size = Some(size);
            self.heard.push(Heard::Size(size));
        }
    }
}

/// Whether a point is on a control: a circle has no corners.
fn is_on(c: &Control, size: (f64, f64), (x, y): (f64, f64)) -> bool {
    let (left, top, w, h) = c.place(size);
    let (u, v) = ((x - left) / w * 2.0 - 1.0, (y - top) / h * 2.0 - 1.0);
    v.abs() <= 1.0 && u.abs() <= c.shape.reach(v, (w, h))
}

/// The rectangles of the screen that a control takes touches in. What is no box is made of flat strips.
fn touchable(c: &Control, size: (f64, f64)) -> Vec<(i32, i32, i32, i32)> {
    const STRIP: f64 = 4.0;
    let (left, top, w, h) = c.place(size);
    let strips = (h / STRIP).ceil() as usize;
    let mut all: Vec<(f64, f64, f64)> = Vec::new();
    for n in 0..strips {
        let y = n as f64 * STRIP;
        let (half, tall) = (c.shape.reach((y + STRIP / 2.0) / h * 2.0 - 1.0, (w, h)), STRIP.min(h - y));
        match all.last_mut() {
            Some(last) if last.0 == half => last.2 += tall,
            _ => all.push((half, y, tall)),
        }
    }
    let whole = |(half, y, tall): (f64, f64, f64)| {
        let x = left + w / 2.0 * (1.0 - half);
        (x.round() as i32, (top + y).round() as i32, (w * half).round() as i32, tall.ceil() as i32)
    };
    all.into_iter().map(whole).collect()
}

impl CompositorHandler for Screen {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, surface: &WlSurface, scale: i32) {
        let Some(id) = self.whose(surface) else { return };
        if let Some(o) = self.overlays.get_mut(&id)
            && o.scale != scale
        {
            (o.scale, o.changed) = (scale.max(1), true);
        }
        self.draw(&id);
    }

    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: wl_output::Transform) {}

    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, surface: &WlSurface, _: u32) {
        let Some(id) = self.whose(surface) else { return };
        if let Some(o) = self.overlays.get_mut(&id) {
            o.waiting = None;
        }
        self.draw(&id);
    }

    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: &wl_output::WlOutput) {}

    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: &wl_output::WlOutput) {}
}

impl LayerShellHandler for Screen {
    /// The screen it was on is gone. What was on it comes back on another one, if there is any.
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        let Some(id) = self.whose(layer.wl_surface()) else { return };
        self.cancel_all();
        let Some(gone) = self.overlays.remove(&id) else { return };
        if self.outputs.outputs().next().is_some() {
            self.show(&id, gone.controls);
            self.write(&id, gone.name, gone.boxes);
        }
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        layer: &LayerSurface,
        new: LayerSurfaceConfigure,
        _: u32,
    ) {
        let Some(id) = self.whose(layer.wl_surface()) else { return };
        let size = (new.new_size.0, new.new_size.1);
        if size.0 == 0 || size.1 == 0 {
            return;
        }
        if let Some(o) = self.overlays.get_mut(&id) {
            // answered with a picture even when nothing changed, as the protocol wants
            (o.size, o.changed) = (Some(size), true);
        }
        self.sized((f64::from(size.0), f64::from(size.1)));
        self.draw(&id);
    }
}

impl OutputHandler for Screen {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }

    /// The first screen's size, until a surface says it exactly.
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, output: wl_output::WlOutput) {
        if self.size.is_none()
            && let Some(info) = self.outputs.info(&output)
        {
            // a desktop that does not say it in its own units says at least how many pixels there are
            let pixels = info.modes.iter().find(|m| m.current).map(|m| m.dimensions);
            let scale = info.scale_factor.max(1);
            let Some((w, h)) = info.logical_size.or(pixels.map(|(w, h)| (w / scale, h / scale))) else { return };
            self.sized((f64::from(w), f64::from(h)));
        }
    }

    fn update_output(&mut self, c: &Connection, qh: &QueueHandle<Self>, output: wl_output::WlOutput) {
        self.new_output(c, qh, output);
    }

    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl SeatHandler for Screen {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seats
    }

    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat) {}

    fn new_capability(&mut self, _: &Connection, qh: &QueueHandle<Self>, seat: WlSeat, what: Capability) {
        match what {
            Capability::Touch if self.touch.is_none() => self.touch = self.seats.get_touch(qh, &seat).ok(),
            Capability::Pointer if self.pointer.is_none() => self.pointer = self.seats.get_pointer(qh, &seat).ok(),
            Capability::Keyboard if self.keyboard.is_none() => self.keyboard = Some(seat.get_keyboard(qh, Layout)),
            _ => {}
        }
    }

    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat, what: Capability) {
        match what {
            Capability::Touch => {
                self.touch = None;
                self.cancel_all();
            }
            Capability::Pointer => {
                self.pointer = None;
                self.cancel(MOUSE);
            }
            Capability::Keyboard => self.keyboard = None,
            _ => {}
        }
    }

    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat) {}
}

impl TouchHandler for Screen {
    fn down(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlTouch,
        _: u32,
        _: u32,
        surface: WlSurface,
        id: i32,
        at: (f64, f64),
    ) {
        self.finger_down(&surface, id as u32, at);
    }

    fn up(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlTouch, _: u32, _: u32, id: i32) {
        self.finger_up(id as u32, None);
    }

    fn motion(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlTouch, _: u32, id: i32, at: (f64, f64)) {
        self.finger(id as u32, at, Finger::Move);
    }

    fn shape(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlTouch, _: i32, _: f64, _: f64) {}

    fn orientation(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlTouch, _: i32, _: f64) {}

    fn cancel(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlTouch) {
        self.cancel_all();
    }
}

impl PointerHandler for Screen {
    fn pointer_frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlPointer, events: &[PointerEvent]) {
        for e in events {
            match e.kind {
                PointerEventKind::Press { .. } if self.pointing.as_ref().is_some_and(Pointing::just_clicked) => {}
                PointerEventKind::Press { button: BTN_LEFT, .. } => self.finger_down(&e.surface, MOUSE, e.position),
                PointerEventKind::Release { button: BTN_LEFT, .. } => self.finger_up(MOUSE, Some(e.position)),
                PointerEventKind::Motion { .. } => self.finger(MOUSE, e.position, Finger::Move),
                PointerEventKind::Leave { .. } => self.cancel(MOUSE),
                _ => {}
            }
        }
    }
}

impl ShmHandler for Screen {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl ProvidesRegistryState for Screen {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }

    registry_handlers![OutputState, SeatState];
}

delegate_registry!(Screen);
smithay_client_toolkit::delegate_dispatch2!(Screen);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn where_a_circle_can_be_touched() {
        let (size, c) = ((1000.0, 500.0), Control::circle("a", 0.5, 0.5, 100.0));
        assert!(is_on(&c, size, (500.0, 250.0)) && is_on(&c, size, (549.0, 250.0)));
        assert!(!is_on(&c, size, (452.0, 202.0)), "the corner");
        let strips = touchable(&c, size);
        assert_eq!(strips.len(), 25);
        assert_eq!((strips[0].1, strips[24].1 + strips[24].3), (200, 300));
        let area: i32 = strips.iter().map(|(_, _, w, h)| w * h).sum();
        assert!((area - 7854).abs() < 160, "about that of the circle, not {area}");
        assert_eq!(touchable(&Control::square("a", 0.5, 0.5, 60.0, 40.0), size), [(470, 230, 60, 40)]);
    }
}
