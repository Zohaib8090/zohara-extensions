//! The same on a real desktop: Sway, KWin or whatever `WAYLAND_DISPLAY` is. A window has the keyboard, something presses a control of the
//! touch controls, and the window has to get the key. The shortcut pad has to copy and paste in a text editor.
//!
//! Not run by itself: `cargo test --test live -- --ignored --nocapture`, with `ZOHARA_EXTENSIONS` as the installed program and `ZOHARA_TRY` as the
//! folder of the touch controls. `ZOHARA_RUN` starts it as Settings does instead, with the choices in the settings file: Zohara's own desktop gives
//! keys only to one that it started itself. `ZOHARA_OUTSIDE` is the desktop to press on when the one that is tested is a window there. `ZOHARA_PICTURE` is a command that takes a picture of the screen.

use std::os::fd::AsFd;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

use wayland_client::globals::{GlobalList, GlobalListContents, registry_queue_init};
use wayland_client::protocol::{
    wl_buffer::WlBuffer,
    wl_compositor::WlCompositor,
    wl_keyboard::{self, WlKeyboard},
    wl_output::{self, WlOutput},
    wl_pointer::{self, WlPointer},
    wl_registry::{self, WlRegistry},
    wl_seat::{self, WlSeat},
    wl_shm::{self, WlShm},
    wl_shm_pool::WlShmPool,
    wl_surface::WlSurface,
};
use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle, WEnum, delegate_noop};
use wayland_protocols::xdg::shell::client::{
    xdg_surface::{self, XdgSurface},
    xdg_toplevel::XdgToplevel,
    xdg_wm_base::{self, XdgWmBase},
};
use wayland_protocols_plasma::fake_input::client::org_kde_kwin_fake_input::OrgKdeKwinFakeInput;
use wayland_protocols_wlr::virtual_pointer::v1::client::{
    zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1, zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1,
};

#[derive(Default)]
struct State {
    size: (u32, u32),
    drawn: bool,
    has_keyboard: bool,
    keyboard: Option<WlKeyboard>,
    keys: Vec<(u32, bool)>,
    shift: bool,
    pointer: Option<WlPointer>,
    /// Whether the pointer is over the window, and what it did there.
    is_over: bool,
    motions: usize,
    /// How far from its left edge.
    at: f64,
    buttons: Vec<(u32, bool)>,
    wheel: f64,
    buffer: Option<(WlSurface, WlBuffer)>,
}

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
delegate_noop!(State: ignore WlCompositor);
delegate_noop!(State: ignore WlShm);
delegate_noop!(State: ignore WlShmPool);
delegate_noop!(State: ignore WlBuffer);
delegate_noop!(State: ignore WlSurface);
delegate_noop!(State: ignore XdgToplevel);
delegate_noop!(State: ignore OrgKdeKwinFakeInput);
delegate_noop!(State: ignore ZwlrVirtualPointerManagerV1);
delegate_noop!(State: ignore ZwlrVirtualPointerV1);

impl Dispatch<XdgWmBase, ()> for State {
    fn event(_: &mut Self, base: &XdgWmBase, event: xdg_wm_base::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            base.pong(serial);
        }
    }
}

impl Dispatch<XdgSurface, ()> for State {
    fn event(
        state: &mut Self,
        xdg: &XdgSurface,
        event: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            xdg.ack_configure(serial);
            if let Some((surface, buffer)) = &state.buffer {
                surface.attach(Some(buffer), 0, 0);
                surface.damage_buffer(0, 0, i32::MAX, i32::MAX);
                surface.commit();
                state.drawn = true;
            }
        }
    }
}

impl Dispatch<WlOutput, ()> for State {
    fn event(state: &mut Self, _: &WlOutput, event: wl_output::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wl_output::Event::Mode { width, height, .. } = event {
            state.size = (width as u32, height as u32);
        }
    }
}

impl Dispatch<WlSeat, ()> for State {
    fn event(state: &mut Self, seat: &WlSeat, event: wl_seat::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        if let wl_seat::Event::Capabilities { capabilities: WEnum::Value(c) } = event {
            if c.contains(wl_seat::Capability::Pointer) && state.pointer.is_none() {
                state.pointer = Some(seat.get_pointer(qh, ()));
            }
            let has = c.contains(wl_seat::Capability::Keyboard);
            if has && state.keyboard.is_none() {
                state.keyboard = Some(seat.get_keyboard(qh, ()));
            }
        }
    }
}

impl Dispatch<WlKeyboard, ()> for State {
    fn event(
        state: &mut Self,
        _: &WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_keyboard::Event::Enter { .. } => state.has_keyboard = true,
            wl_keyboard::Event::Leave { .. } => state.has_keyboard = false,
            wl_keyboard::Event::Key { key, state: down, .. } => {
                state.keys.push((key, down == WEnum::Value(wl_keyboard::KeyState::Pressed)));
            }
            wl_keyboard::Event::Modifiers { mods_depressed, .. } => state.shift = mods_depressed & 1 == 1,
            _ => {}
        }
    }
}

impl Dispatch<WlPointer, ()> for State {
    fn event(state: &mut Self, _: &WlPointer, event: wl_pointer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match event {
            wl_pointer::Event::Enter { surface_x, .. } => (state.is_over, state.at) = (true, surface_x),
            wl_pointer::Event::Leave { .. } => state.is_over = false,
            wl_pointer::Event::Motion { surface_x, .. } => {
                state.motions += 1;
                state.at = surface_x;
            }
            wl_pointer::Event::Button { button, state: s, .. } => {
                state.buttons.push((button, s == WEnum::Value(wl_pointer::ButtonState::Pressed)));
            }
            wl_pointer::Event::Axis { axis: WEnum::Value(wl_pointer::Axis::VerticalScroll), value, .. } => {
                state.wheel += value;
            }
            _ => {}
        }
    }
}

/// Something that presses on the screen the way a person does.
enum Hand {
    Touch(OrgKdeKwinFakeInput),
    Mouse(ZwlrVirtualPointerV1),
}

impl Hand {
    fn find(globals: &GlobalList, seat: &WlSeat, qh: &QueueHandle<State>) -> Self {
        if let Ok(fake) = globals.bind::<OrgKdeKwinFakeInput, _, _>(qh, 4..=4, ()) {
            fake.authenticate("Test".into(), "Test".into());
            return Self::Touch(fake);
        }
        let mouse: ZwlrVirtualPointerManagerV1 = globals.bind(qh, 1..=2, ()).expect("a way to touch the screen");
        Self::Mouse(mouse.create_virtual_pointer(Some(seat), qh, ()))
    }

    fn down(&self, (x, y): (f64, f64), size: (u32, u32)) {
        match self {
            Self::Touch(t) => {
                t.touch_down(0, x, y);
                t.touch_frame();
            }
            Self::Mouse(m) => {
                m.motion_absolute(0, x as u32, y as u32, size.0, size.1);
                m.frame();
                m.button(0, 0x110, wayland_client::protocol::wl_pointer::ButtonState::Pressed);
                m.frame();
            }
        }
    }

    fn up(&self) {
        match self {
            Self::Touch(t) => {
                t.touch_up(0);
                t.touch_frame();
            }
            Self::Mouse(m) => {
                m.button(0, 0x110, wayland_client::protocol::wl_pointer::ButtonState::Released);
                m.frame();
            }
        }
    }
}

/// Fingers on the glass, where there is a way to have some.
struct Glass<'a> {
    touch: &'a OrgKdeKwinFakeInput,
    flush: &'a dyn Fn(),
}

impl Glass<'_> {
    fn pause(&self) {
        self.touch.touch_frame();
        (self.flush)();
        std::thread::sleep(Duration::from_millis(16));
    }

    fn tap(&self, (x, y): (f64, f64)) {
        self.touch.touch_down(0, x, y);
        self.pause();
        self.touch.touch_up(0);
        self.pause();
    }

    /// Slides this many fingers beside each other.
    fn slide(&self, fingers: u32, (x, y): (f64, f64), (dx, dy): (f64, f64)) {
        let at = |n: u32| x + f64::from(n) * 50.0;
        (0..fingers).for_each(|n| self.touch.touch_down(n, at(n), y));
        self.pause();
        for step in 1..=10 {
            let part = f64::from(step) / 10.0;
            (0..fingers).for_each(|n| self.touch.touch_motion(n, at(n) + dx * part, y + dy * part));
            self.pause();
        }
        (0..fingers).for_each(|n| self.touch.touch_up(n));
        self.pause();
    }
}

/// The trackpad that `tests/on-desktop.sh` puts at the lower left: it moves the pointer, clicks and scrolls.
fn the_mouse(glass: &Glass<'_>, queue: &mut EventQueue<State>, state: &mut State) {
    let pad = (0.2 * f64::from(state.size.0) - 30.0, 0.75 * f64::from(state.size.1) - 30.0);
    // to the left edge, wherever it was, and from there to the right until it is well over the window
    (0..5).for_each(|_| glass.slide(1, (pad.0 + 60.0, pad.1), (-150.0, 0.0)));
    // new windows are in the middle of KWin's screen, and higher up on Zohara's: this is a height that both have
    glass.slide(1, (pad.0, pad.1 + 40.0), (0.0, -100.0));
    let settle = |queue: &mut EventQueue<State>, state: &mut State| {
        std::thread::sleep(Duration::from_millis(100));
        queue.roundtrip(state).unwrap();
        queue.roundtrip(state).unwrap();
    };
    settle(queue, state);
    state.motions = 0;
    let is_well_over = |s: &State| s.is_over && s.at > 60.0 && s.at < 340.0;
    for _ in 0..30 {
        if is_well_over(state) && state.motions > 5 {
            break;
        }
        glass.slide(1, pad, (30.0, 0.0));
        settle(queue, state);
    }
    assert!(is_well_over(state) && state.motions > 5, "the pointer never came to the window");
    std::thread::sleep(Duration::from_millis(500));
    state.buttons.clear();

    let (left, right) = (0x110, 0x111);
    glass.tap(pad);
    wait(queue, state, "a tap clicks", |s| s.buttons == [(left, true), (left, false)]);
    // the button of the trackpad below it at the right
    let button = (pad.0 + 90.0, pad.1 + 95.0);
    glass.touch.touch_down(0, button.0, button.1);
    glass.pause();
    wait(queue, state, "right goes down", |s| s.buttons[2..] == [(right, true)]);
    glass.touch.touch_up(0);
    glass.pause();
    wait(queue, state, "right goes up", |s| s.buttons[3..] == [(right, false)]);
    glass.slide(2, (pad.0, pad.1 + 30.0), (0.0, -80.0));
    wait(queue, state, "the wheel", |s| s.wheel > 0.0);
    assert_eq!(state.buttons.len(), 4, "scrolling is no click");
}

struct Host(Child);

impl Host {
    /// Starts the extensions, and gives them time to be there.
    fn start() -> Self {
        let program = std::env::var("ZOHARA_EXTENSIONS").unwrap_or(env!("CARGO_BIN_EXE_zohara-extensions").into());
        let mut command = Command::new(program);
        let runs = std::env::var_os("ZOHARA_RUN").is_some();
        if runs {
            command.arg("run");
        } else {
            command.arg("try").arg(std::env::var("ZOHARA_TRY").expect("the folder of the touch controls"));
        }
        if let Ok(apis) = std::env::var("ZOHARA_APIS") {
            command.arg("--apis").arg(apis);
        }
        if let Ok(log) = std::env::var("ZOHARA_HOST_LOG") {
            command.env("WAYLAND_DEBUG", "1").stderr(std::fs::File::create(log).unwrap());
        }
        let mut host = Self(command.spawn().unwrap());
        std::thread::sleep(Duration::from_millis(3000));
        if runs {
            assert!(
                host.0.try_wait().unwrap().is_some_and(|s| s.success()),
                "the desktop started another one in its place"
            );
        }
        host
    }
}

/// Takes a picture of the screen, if somebody wants one. `step` is a part of its name.
fn picture(step: &str) {
    if let Ok(picture) = std::env::var("ZOHARA_PICTURE") {
        assert!(Command::new("sh").arg("-c").arg(picture).env("STEP", step).status().unwrap().success());
    }
}

/// The desktop to press on when the one that is tested is a window there.
fn outside() -> Option<(Connection, GlobalList, EventQueue<State>)> {
    std::env::var_os("ZOHARA_OUTSIDE").map(|display| {
        let folder = std::path::PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap());
        let stream = std::os::unix::net::UnixStream::connect(folder.join(display)).unwrap();
        let connection = Connection::from_socket(stream).unwrap();
        let (globals, queue) = registry_queue_init::<State>(&connection).unwrap();
        (connection, globals, queue)
    })
}

impl Drop for Host {
    fn drop(&mut self) {
        let _ = Command::new("kill").arg(self.0.id().to_string()).status();
        let _ = self.0.wait();
    }
}

#[track_caller]
fn wait(queue: &mut EventQueue<State>, state: &mut State, what: &str, is: impl Fn(&State) -> bool) {
    let until = Instant::now() + Duration::from_secs(8);
    while !is(state) {
        assert!(
            Instant::now() < until,
            "waited in vain: {what}. Keys: {:?}, buttons: {:?}, over: {}",
            state.keys,
            state.buttons,
            state.is_over
        );
        queue.roundtrip(state).unwrap();
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
#[ignore = "needs a desktop"]
fn a_real_desktop_passes_the_keys_on() {
    let connection = Connection::connect_to_env().unwrap();
    let (globals, mut queue) = registry_queue_init::<State>(&connection).unwrap();
    let (qh, mut state) = (queue.handle(), State::default());
    let compositor: WlCompositor = globals.bind(&qh, 4..=5, ()).unwrap();
    let base: XdgWmBase = globals.bind(&qh, 1..=1, ()).unwrap();
    let shm: WlShm = globals.bind(&qh, 1..=1, ()).unwrap();
    let seat: WlSeat = globals.bind(&qh, 1..=5, ()).unwrap();
    let _output: WlOutput = globals.bind(&qh, 1..=2, ()).unwrap();
    if std::env::var_os("ZOHARA_RUN").is_some() {
        let offered = globals.contents().with_list(|l| l.iter().any(|g| g.interface.contains("virtual_keyboard")));
        assert!(!offered, "a program that the desktop did not start itself is not offered to press keys");
    }
    let outside = outside();
    let hand = match &outside {
        Some((_, globals, queue)) => {
            Hand::find(globals, &globals.bind(&queue.handle(), 1..=5, ()).unwrap(), &queue.handle())
        }
        None => Hand::find(&globals, &seat, &qh),
    };
    // what the hand does goes out with everything else only if it is on the same connection
    let flush = || {
        if let Some((connection, ..)) = &outside {
            connection.flush().unwrap();
        }
    };

    // a window that the person is using
    const SIDE: i32 = 400;
    let file = std::fs::File::from(rustix::fs::memfd_create("window", rustix::fs::MemfdFlags::CLOEXEC).unwrap());
    file.set_len(4 * (SIDE * SIDE) as u64).unwrap();
    let pool = shm.create_pool(file.as_fd(), 4 * SIDE * SIDE, &qh, ());
    let buffer = pool.create_buffer(0, SIDE, SIDE, 4 * SIDE, wl_shm::Format::Xrgb8888, &qh, ());
    let surface = compositor.create_surface(&qh, ());
    let xdg = base.get_xdg_surface(&surface, &qh, ());
    let _top = xdg.get_toplevel(&qh, ());
    state.buffer = Some((surface.clone(), buffer));
    surface.commit();
    wait(&mut queue, &mut state, "the window", |s| s.drawn && s.size.0 > 0);
    // its picture has to be on its way before anything else happens, or it opens in the middle of the first press
    queue.roundtrip(&mut state).unwrap();

    let _host = Host::start();
    picture("");

    let at = |x: f64, y: f64| (x * f64::from(state.size.0), y * f64::from(state.size.1));
    // a desktop that had no pointer until now takes a moment to notice this one
    flush();
    std::thread::sleep(Duration::from_millis(500));
    let (space, shift, size) = (at(0.93, 0.80), at(0.05, 0.50), state.size);
    // a desktop without a keyboard has one only once the first key is there, and that key is then missed
    hand.down(space, size);
    flush();
    wait(&mut queue, &mut state, "the window has the keyboard", |s| s.has_keyboard);
    hand.up();
    flush();
    queue.roundtrip(&mut state).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    queue.roundtrip(&mut state).unwrap();
    state.keys.clear();

    for (place, key, name) in [(space, 57, "Space"), (shift, 42, "Shift")] {
        hand.down(place, size);
        flush();
        wait(&mut queue, &mut state, &format!("{name} goes down"), |s| s.keys == [(key, true)]);
        if key == 42 {
            wait(&mut queue, &mut state, "Shift is a modifier", |s| s.shift);
        }
        hand.up();
        flush();
        wait(&mut queue, &mut state, &format!("{name} goes up"), |s| s.keys == [(key, true), (key, false)]);
        assert!(state.has_keyboard, "touching a control must not take the keyboard from the window");
        state.keys.clear();
    }
    wait(&mut queue, &mut state, "no modifier stays", |s| !s.shift);
    if let Hand::Touch(touch) = &hand {
        connection.flush().unwrap();
        let flush = || {
            flush();
            connection.flush().unwrap();
        };
        the_mouse(&Glass { touch, flush: &flush }, &mut queue, &mut state);
    }
}

/// The shortcut pad and a real text editor (`ZOHARA_EDITOR`). What the editor saves says whether copy, paste, undo and redo happened in it.
#[test]
#[ignore = "needs a desktop"]
fn the_shortcut_pad_works_in_a_text_editor() {
    let connection = Connection::connect_to_env().unwrap();
    let (globals, mut queue) = registry_queue_init::<State>(&connection).unwrap();
    let (qh, mut state) = (queue.handle(), State::default());
    let seat: WlSeat = globals.bind(&qh, 1..=5, ()).unwrap();
    let _output: WlOutput = globals.bind(&qh, 1..=2, ()).unwrap();
    wait(&mut queue, &mut state, "the size of the screen", |s| s.size.0 > 0);
    let outside = outside();
    let hand = match &outside {
        Some((_, globals, queue)) => {
            Hand::find(globals, &globals.bind(&queue.handle(), 1..=5, ()).unwrap(), &queue.handle())
        }
        None => Hand::find(&globals, &seat, &qh),
    };
    let flush = || {
        connection.flush().unwrap();
        if let Some((connection, ..)) = &outside {
            connection.flush().unwrap();
        }
    };

    const TEXT: &str = "Copied without a keyboard. ";
    let file = std::env::temp_dir().join("shortcut-pad.txt");
    std::fs::write(&file, TEXT).unwrap();
    let editor = std::env::var("ZOHARA_EDITOR").expect("the text editor");
    // what the desktop tells it, for when something goes wrong
    let log = std::fs::File::create("pictures/editor.log").or_else(|_| std::fs::File::create("/dev/null")).unwrap();
    let mut command = Command::new(editor);
    let _editor = Host(command.arg(&file).env("WAYLAND_DEBUG", "1").stderr(log).spawn().unwrap());
    std::thread::sleep(Duration::from_secs(5));
    let _host = Host::start();
    flush();
    std::thread::sleep(Duration::from_millis(500));

    let size = state.size;
    let (w, h) = (f64::from(size.0), f64::from(size.1));
    let tap = |x: f64, y: f64| {
        hand.down((x, y), size);
        flush();
        std::thread::sleep(Duration::from_millis(100));
        hand.up();
        flush();
        std::thread::sleep(Duration::from_millis(500));
    };
    let (x, y) = (0.955 * w, 0.2 * h);
    let button = |n: usize| tap(x, y + 46.5 + 60.0 * n as f64);
    let (copy, paste, select_all, undo, redo, save) = (0, 1, 3, 4, 5, 6);
    // a desktop without a keyboard has one only once the first key is there
    button(copy);
    button(copy);
    picture("-pad");
    // Save is not on the pad yet: the pencil, Shortcuts, Save, Back, Done
    tap(x, y + 393.0);
    picture("-pad-changes");
    tap(w / 2.0 - 88.0, 27.0);
    tap(w / 2.0 - 225.0, 296.0);
    picture("-pad-shortcuts");
    tap(w / 2.0 - 56.0, 27.0);
    // a button that is chosen, and everything about the pad
    button(copy);
    picture("-pad-chosen");
    tap(w / 2.0 + 12.0, 27.0);
    picture("-pad-settings");
    tap(w / 2.0 - 54.0, 27.0);
    tap(w / 2.0 + 100.0, 27.0);

    let saved = |what: &str, times: usize| {
        button(save);
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            let now = std::fs::read_to_string(&file).unwrap();
            if now.trim_end_matches('\n') == TEXT.repeat(times) {
                return;
            }
            if Instant::now() > until {
                picture("-pad-failed");
                panic!("{what}: the file has {now:?}");
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    [select_all, copy, paste, paste, paste].into_iter().for_each(button);
    saved("pasted over itself and then twice", 3);
    button(undo);
    saved("undo", 2);
    button(redo);
    saved("redo", 3);
    picture("-pad-used");
}
