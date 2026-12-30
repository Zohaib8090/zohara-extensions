//! A stand-in for the desktop: a Wayland server with only what the host uses. It has a touch screen that a test can put fingers on, and it
//! writes down every key.

use std::io::Read;
use std::os::fd::OwnedFd;
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use wayland_protocols_misc::zwp_virtual_keyboard_v1::server::{
    zwp_virtual_keyboard_manager_v1::{self, ZwpVirtualKeyboardManagerV1},
    zwp_virtual_keyboard_v1::{self, ZwpVirtualKeyboardV1},
};
use wayland_protocols_wlr::layer_shell::v1::server::{
    zwlr_layer_shell_v1::{self, ZwlrLayerShellV1},
    zwlr_layer_surface_v1::{self, KeyboardInteractivity, ZwlrLayerSurfaceV1},
};
use wayland_protocols_wlr::virtual_pointer::v1::server::{
    zwlr_virtual_pointer_manager_v1::{self, ZwlrVirtualPointerManagerV1},
    zwlr_virtual_pointer_v1::{self, ZwlrVirtualPointerV1},
};
use wayland_server::protocol::{
    wl_buffer::{self, WlBuffer},
    wl_callback::{self, WlCallback},
    wl_compositor::{self, WlCompositor},
    wl_keyboard::{self, WlKeyboard},
    wl_output::{self, WlOutput},
    wl_region::{self, WlRegion},
    wl_seat::{self, WlSeat},
    wl_shm::{self, WlShm},
    wl_shm_pool::{self, WlShmPool},
    wl_surface::{self, WlSurface},
    wl_touch::{self, WlTouch},
};
use wayland_server::{
    Client, DataInit, Dispatch, Display, DisplayHandle, GlobalDispatch, ListeningSocket, New, Resource, WEnum,
    backend::ClientData,
};

pub const SIZE: (i32, i32) = (1280, 720);

/// What the stand-in saw.
#[derive(Debug, Default, Clone)]
pub struct Seen {
    pub keys: Vec<(u32, bool)>,
    /// Buttons of the mouse, how far the pointer went, and the steps of the wheel.
    pub buttons: Vec<(u32, bool)>,
    pub moved: (f64, f64),
    pub scrolled: (i32, i32),
    pub modifiers: u32,
    pub has_layout: bool,
    /// Surfaces with a picture now.
    pub shown: usize,
    /// Pictures that were put on the screen so far.
    pub pictures: usize,
    /// Something a program must not do.
    pub wrong: Vec<String>,
}

enum Do {
    Down(i32, f64, f64, Sender<bool>),
    Move(i32, f64, f64),
    Up(i32),
}

type Rects = Vec<(i32, i32, i32, i32)>;

#[derive(Default)]
struct Surface {
    region: Rects,
    new_region: Rects,
    layer: Option<ZwlrLayerSurfaceV1>,
    told_size: bool,
    new_buffer: Option<Option<WlBuffer>>,
    frames: Vec<WlCallback>,
    shown: bool,
    gone: bool,
}

struct State {
    seen: Arc<Mutex<Seen>>,
    surfaces: Vec<(WlSurface, Arc<Mutex<Surface>>)>,
    touches: Vec<WlTouch>,
    serial: u32,
}

/// The desktop. It goes when this is dropped.
pub struct Desktop {
    seen: Arc<Mutex<Seen>>,
    to: Sender<Do>,
}

struct Nothing;
impl ClientData for Nothing {}

impl Desktop {
    /// Opens the socket at `path`. `keyboard` is whether it offers the virtual keyboard and mouse.
    pub fn open(path: &Path, keyboard: bool) -> Self {
        let (seen, (to, from)) = (Arc::new(Mutex::new(Seen::default())), channel());
        let socket = ListeningSocket::bind_absolute(path.to_owned()).unwrap();
        let state = State { seen: seen.clone(), surfaces: Vec::new(), touches: Vec::new(), serial: 0 };
        std::thread::spawn(move || serve(socket, state, from, keyboard));
        Self { seen, to }
    }

    pub fn seen(&self) -> Seen {
        self.seen.lock().unwrap().clone()
    }

    /// Whether anything took the finger, or it would have reached the program below.
    pub fn down(&self, finger: i32, x: f64, y: f64) -> bool {
        let (answer, taken) = channel();
        self.to.send(Do::Down(finger, x, y, answer)).unwrap();
        taken.recv().unwrap()
    }

    pub fn moved(&self, finger: i32, x: f64, y: f64) {
        self.to.send(Do::Move(finger, x, y)).unwrap();
    }

    pub fn up(&self, finger: i32) {
        self.to.send(Do::Up(finger)).unwrap();
    }
}

fn serve(socket: ListeningSocket, mut state: State, from: Receiver<Do>, keyboard: bool) {
    let mut display = Display::<State>::new().unwrap();
    let dh = display.handle();
    dh.create_global::<State, WlCompositor, _>(5, ());
    dh.create_global::<State, WlShm, _>(1, ());
    dh.create_global::<State, WlOutput, _>(4, ());
    dh.create_global::<State, WlSeat, _>(7, ());
    dh.create_global::<State, ZwlrLayerShellV1, _>(4, ());
    if keyboard {
        dh.create_global::<State, ZwpVirtualKeyboardManagerV1, _>(1, ());
        dh.create_global::<State, ZwlrVirtualPointerManagerV1, _>(2, ());
    }
    let mut on = std::collections::HashMap::new();
    loop {
        if let Ok(Some(stream)) = socket.accept() {
            display.handle().insert_client(stream, Arc::new(Nothing)).unwrap();
        }
        display.dispatch_clients(&mut state).unwrap();
        loop {
            match from.try_recv() {
                Ok(Do::Down(finger, x, y, answer)) => {
                    let taken = state.under(x, y);
                    if let Some(surface) = &taken {
                        state.serial += 1;
                        for t in state.of(surface) {
                            t.down(state.serial, 0, surface, finger, x, y);
                            t.frame();
                        }
                        on.insert(finger, surface.clone());
                    }
                    let _ = answer.send(taken.is_some());
                }
                Ok(Do::Move(finger, x, y)) => {
                    for t in on.get(&finger).map(|s| state.of(s)).unwrap_or_default() {
                        t.motion(0, finger, x, y);
                        t.frame();
                    }
                }
                Ok(Do::Up(finger)) => {
                    state.serial += 1;
                    for t in on.remove(&finger).map(|s| state.of(&s)).unwrap_or_default() {
                        t.up(state.serial, 0, finger);
                        t.frame();
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(_) => return,
            }
        }
        display.flush_clients().unwrap();
        std::thread::sleep(Duration::from_millis(1));
    }
}

impl State {
    fn under(&self, x: f64, y: f64) -> Option<WlSurface> {
        let hit = |r: &(i32, i32, i32, i32)| {
            x >= f64::from(r.0) && x < f64::from(r.0 + r.2) && y >= f64::from(r.1) && y < f64::from(r.1 + r.3)
        };
        let takes = |s: &Arc<Mutex<Surface>>| s.lock().map(|s| s.shown && !s.gone && s.region.iter().any(hit)).unwrap();
        self.surfaces.iter().rev().find(|(w, s)| w.is_alive() && takes(s)).map(|(w, _)| w.clone())
    }

    fn of(&self, surface: &WlSurface) -> Vec<WlTouch> {
        self.touches.iter().filter(|t| t.is_alive() && t.client() == surface.client()).cloned().collect()
    }

    fn count(&self) {
        let shown =
            self.surfaces.iter().filter(|(w, s)| w.is_alive() && s.lock().is_ok_and(|s| s.shown && !s.gone)).count();
        self.seen.lock().unwrap().shown = shown;
    }

    fn wrong(&self, what: &str) {
        self.seen.lock().unwrap().wrong.push(what.into());
    }
}

/// A global whose object needs nothing said when it is bound.
macro_rules! quiet {
    ($($i:ty),*) => {$(
        impl GlobalDispatch<$i, ()> for State {
            fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, new: New<$i>, _: &(), init: &mut DataInit<'_, Self>) {
                init.init(new, ());
            }
        }
    )*};
}
quiet!(WlCompositor, ZwlrLayerShellV1, ZwpVirtualKeyboardManagerV1, ZwlrVirtualPointerManagerV1);

impl GlobalDispatch<WlShm, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, new: New<WlShm>, _: &(), init: &mut DataInit<'_, Self>) {
        init.init(new, ()).format(wl_shm::Format::Argb8888);
    }
}

impl GlobalDispatch<WlOutput, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, new: New<WlOutput>, _: &(), init: &mut DataInit<'_, Self>) {
        let o = init.init(new, ());
        o.geometry(
            0,
            0,
            300,
            170,
            wl_output::Subpixel::Unknown,
            "Zohara".into(),
            "Test".into(),
            wl_output::Transform::Normal,
        );
        o.mode(wl_output::Mode::Current, SIZE.0, SIZE.1, 60_000);
        o.scale(1);
        o.done();
    }
}

impl GlobalDispatch<WlSeat, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, new: New<WlSeat>, _: &(), init: &mut DataInit<'_, Self>) {
        init.init(new, ()).capabilities(wl_seat::Capability::Touch);
    }
}

type Shared = Arc<Mutex<Surface>>;

macro_rules! requests {
    ($i:ty, $data:ty, |$state:ident, $object:ident, $request:ident, $value:ident, $init:ident| $body:expr) => {
        impl Dispatch<$i, $data> for State {
            #[allow(unused_variables)]
            fn request(
                $state: &mut Self,
                _: &Client,
                $object: &$i,
                $request: <$i as Resource>::Request,
                $value: &$data,
                _: &DisplayHandle,
                $init: &mut DataInit<'_, Self>,
            ) {
                $body
            }
        }
    };
}

requests!(WlCompositor, (), |state, object, request, data, init| match request {
    wl_compositor::Request::CreateSurface { id } => {
        let shared = Shared::default();
        let surface = init.init(id, shared.clone());
        state.surfaces.push((surface, shared));
    }
    wl_compositor::Request::CreateRegion { id } => drop(init.init(id, Arc::new(Mutex::new(Rects::new())))),
    _ => {}
});

requests!(WlRegion, Arc<Mutex<Rects>>, |state, object, request, data, init| if let wl_region::Request::Add {
    x,
    y,
    width,
    height,
} = request
{
    data.lock().unwrap().push((x, y, width, height));
});

requests!(WlSurface, Shared, |state, object, request, data, init| {
    match request {
        wl_surface::Request::SetInputRegion { region } => {
            let all = vec![(0, 0, SIZE.0, SIZE.1)];
            let given = region.map(|r| r.data::<Arc<Mutex<Rects>>>().unwrap().lock().unwrap().clone());
            data.lock().unwrap().new_region = given.unwrap_or(all);
        }
        wl_surface::Request::Attach { buffer, .. } => data.lock().unwrap().new_buffer = Some(buffer),
        wl_surface::Request::Frame { callback } => {
            let callback = init.init(callback, ());
            data.lock().unwrap().frames.push(callback);
        }
        wl_surface::Request::Commit => {
            let mut s = data.lock().unwrap();
            s.region = s.new_region.clone();
            if let Some(layer) = s.layer.clone()
                && !s.told_size
            {
                s.told_size = true;
                layer.configure(1, SIZE.0 as u32, SIZE.1 as u32);
            }
            if let Some(buffer) = s.new_buffer.take() {
                s.shown = buffer.is_some();
                state.seen.lock().unwrap().pictures += usize::from(s.shown);
                if let Some(b) = buffer {
                    b.release();
                }
            }
            for f in s.frames.drain(..) {
                f.done(0);
            }
        }
        wl_surface::Request::Destroy => data.lock().unwrap().gone = true,
        _ => {}
    }
    state.count();
});

requests!(ZwlrLayerShellV1, (), |state, object, request, data, init| {
    if let zwlr_layer_shell_v1::Request::GetLayerSurface { id, surface, .. } = request {
        let shared = surface.data::<Shared>().unwrap().clone();
        let layer = init.init(id, shared.clone());
        shared.lock().unwrap().layer = Some(layer);
    }
});

requests!(ZwlrLayerSurfaceV1, Shared, |state, object, request, data, init| match request {
    zwlr_layer_surface_v1::Request::SetKeyboardInteractivity { keyboard_interactivity: k }
        if k != WEnum::Value(KeyboardInteractivity::None) =>
    {
        state.wrong("an overlay asked for the keyboard");
    }
    zwlr_layer_surface_v1::Request::Destroy => {
        data.lock().unwrap().gone = true;
        state.count();
    }
    _ => {}
});

requests!(WlSeat, (), |state, object, request, data, init| match request {
    wl_seat::Request::GetTouch { id } => {
        let touch = init.init(id, ());
        state.touches.push(touch);
    }
    wl_seat::Request::GetKeyboard { id } => drop(init.init(id, ())),
    _ => {}
});

requests!(ZwpVirtualKeyboardManagerV1, (), |state, object, request, data, init| {
    let zwp_virtual_keyboard_manager_v1::Request::CreateVirtualKeyboard { id, .. } = request else { return };
    init.init(id, ());
});

requests!(ZwpVirtualKeyboardV1, (), |state, object, request, data, init| match request {
    zwp_virtual_keyboard_v1::Request::Keymap { fd, size, .. } => {
        state.seen.lock().unwrap().has_layout = is_a_layout(fd, size);
    }
    zwp_virtual_keyboard_v1::Request::Key { key, state: down, .. } => {
        if !state.seen.lock().unwrap().has_layout {
            state.wrong("a key before a layout");
        }
        state.seen.lock().unwrap().keys.push((key, down == 1));
    }
    zwp_virtual_keyboard_v1::Request::Modifiers { mods_depressed, .. } =>
        state.seen.lock().unwrap().modifiers = mods_depressed,
    _ => {}
});

requests!(ZwlrVirtualPointerManagerV1, (), |state, object, request, data, init| {
    if let zwlr_virtual_pointer_manager_v1::Request::CreateVirtualPointer { id, .. } = request {
        init.init(id, ());
    }
});

requests!(ZwlrVirtualPointerV1, (), |state, object, request, data, init| {
    let mut seen = state.seen.lock().unwrap();
    match request {
        zwlr_virtual_pointer_v1::Request::Motion { dx, dy, .. } => {
            seen.moved = (seen.moved.0 + dx, seen.moved.1 + dy);
        }
        zwlr_virtual_pointer_v1::Request::Button { button, state: s, .. } => {
            seen.buttons.push((button, s == WEnum::Value(wayland_server::protocol::wl_pointer::ButtonState::Pressed)));
        }
        zwlr_virtual_pointer_v1::Request::AxisDiscrete { axis, discrete, .. } => {
            if axis == WEnum::Value(wayland_server::protocol::wl_pointer::Axis::VerticalScroll) {
                seen.scrolled.1 += discrete;
            } else {
                seen.scrolled.0 += discrete;
            }
        }
        _ => {}
    }
});

fn is_a_layout(fd: OwnedFd, size: u32) -> bool {
    use std::io::Seek;
    let (mut file, mut text) = (std::fs::File::from(fd), String::new());
    file.rewind().unwrap();
    file.read_to_string(&mut text).unwrap();
    text.starts_with("xkb_keymap") && text.len() == size as usize
}

requests!(WlShm, (), |state, object, request, data, init| if let wl_shm::Request::CreatePool { id, .. } = request {
    init.init(id, ());
});
requests!(WlShmPool, (), |state, object, request, data, init| if let wl_shm_pool::Request::CreateBuffer { id, .. } =
    request
{
    init.init(id, ());
});
requests!(WlBuffer, (), |state, object, request, data, init| {
    let _: wl_buffer::Request = request;
});
requests!(WlOutput, (), |state, object, request, data, init| {
    let _: wl_output::Request = request;
});
requests!(WlTouch, (), |state, object, request, data, init| {
    let _: wl_touch::Request = request;
});
requests!(WlKeyboard, (), |state, object, request, data, init| {
    let _: wl_keyboard::Request = request;
});
requests!(WlCallback, (), |state, object, request, data, init| {
    let _: wl_callback::Request = request;
});
