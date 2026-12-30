//! The same on a real desktop: Sway, KWin or whatever `WAYLAND_DISPLAY` is. A window has the keyboard, something presses a control of the
//! touch controls, and the window has to get the key.
//!
//! Not run by itself: `cargo test --test live -- --ignored --nocapture`, with `ZOHARA_EXTENSIONS` as the installed program and `ZOHARA_TRY` as the
//! folder of the touch controls. `ZOHARA_RUN` starts it as Settings does instead, with the choices in the settings file: Zohara's own desktop gives
//! keys only to one that it started itself. `ZOHARA_OUTSIDE` is the desktop to press on when the one that is tested is a window there. `ZOHARA_PICTURE` is a command that takes a picture of the screen.
//!
//! And Stream chat (`ZOHARA_CHAT` is its folder) over a window that fills the screen, with a stand-in for Twitch: clicks on the chat reach the window.

mod internet;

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
    wl_touch::{self, WlTouch},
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
    /// Clicks and touches that the window got.
    clicks: usize,
    touch: Option<WlTouch>,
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
            let has = c.contains(wl_seat::Capability::Keyboard);
            if has && state.keyboard.is_none() {
                state.keyboard = Some(seat.get_keyboard(qh, ()));
            }
            if c.contains(wl_seat::Capability::Pointer) && state.pointer.is_none() {
                state.pointer = Some(seat.get_pointer(qh, ()));
            }
            if c.contains(wl_seat::Capability::Touch) && state.touch.is_none() {
                state.touch = Some(seat.get_touch(qh, ()));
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
                let down = s == WEnum::Value(wl_pointer::ButtonState::Pressed);
                state.clicks += usize::from(down);
                state.buttons.push((button, down));
            }
            wl_pointer::Event::Axis { axis: WEnum::Value(wl_pointer::Axis::VerticalScroll), value, .. } => {
                state.wheel += value;
            }
            _ => {}
        }
    }
}

impl Dispatch<WlTouch, ()> for State {
    fn event(state: &mut Self, _: &WlTouch, event: wl_touch::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wl_touch::Event::Down { .. } = event {
            state.clicks += 1;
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
                m.button(0, 0x110, wl_pointer::ButtonState::Pressed);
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
                m.button(0, 0x110, wl_pointer::ButtonState::Released);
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
    let outside = std::env::var_os("ZOHARA_OUTSIDE").map(|display| {
        let folder = std::path::PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap());
        let stream = std::os::unix::net::UnixStream::connect(folder.join(display)).unwrap();
        let connection = Connection::from_socket(stream).unwrap();
        let (globals, queue) = registry_queue_init::<State>(&connection).unwrap();
        (connection, globals, queue)
    });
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
    let mut host = Host(command.spawn().unwrap());
    std::thread::sleep(Duration::from_millis(3000));
    if runs {
        assert!(
            host.0.try_wait().unwrap().is_some_and(|s| s.success()),
            "the desktop started another one in its place"
        );
    }
    if let Ok(picture) = std::env::var("ZOHARA_PICTURE") {
        assert!(Command::new("sh").arg("-c").arg(picture).status().unwrap().success());
    }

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

/// Something like a game, so that the picture shows whether the chat can be read over it. Four bytes for each pixel, blue first.
fn a_game((w, h): (u32, u32)) -> Vec<u8> {
    let (fw, fh) = (f64::from(w), f64::from(h));
    let mut all = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (f64::from(x) / fw, f64::from(y) / fh);
            let hill = |base: f64, high: f64, often: f64, from: f64| {
                base - high * ((fx * often + from).sin() * 0.6 + (fx * often * 2.3).sin() * 0.4)
            };
            let block = f64::from((x / 32 * 7 + y / 32 * 13) % 5) * 4.0;
            let (r, g, b) = if fy > hill(0.86, 0.03, 9.0, 0.0) {
                (92.0 + block, 148.0 + block, 70.0)
            } else if fy > hill(0.66, 0.09, 6.0, 1.0) {
                (66.0 + block, 118.0 + block, 84.0)
            } else if fy > hill(0.5, 0.14, 4.0, 2.4) {
                (110.0, 142.0, 160.0)
            } else if (fx - 0.86).hypot((fy - 0.16) * fh / fw) < 0.05 {
                (255.0, 244.0, 200.0)
            } else {
                (120.0 + 120.0 * fy, 180.0 + 80.0 * fy, 236.0)
            };
            all.extend([b as u8, g as u8, r as u8, 255]);
        }
    }
    all
}

#[test]
#[ignore = "needs a desktop"]
fn stream_chat_over_a_window_that_fills_the_screen() {
    use std::io::Write;
    let connection = Connection::connect_to_env().unwrap();
    let (globals, mut queue) = registry_queue_init::<State>(&connection).unwrap();
    let (qh, mut state) = (queue.handle(), State::default());
    let compositor: WlCompositor = globals.bind(&qh, 4..=5, ()).unwrap();
    let base: XdgWmBase = globals.bind(&qh, 1..=1, ()).unwrap();
    let shm: WlShm = globals.bind(&qh, 1..=1, ()).unwrap();
    let seat: WlSeat = globals.bind(&qh, 1..=5, ()).unwrap();
    let _output: WlOutput = globals.bind(&qh, 1..=2, ()).unwrap();
    let hand = Hand::find(&globals, &seat, &qh);
    wait(&mut queue, &mut state, "the screen", |s| s.size.0 > 0);
    let size = state.size;
    assert_eq!(size, (1280, 720), "the places below are for this size");
    let (w, h) = (size.0 as i32, size.1 as i32);
    let mut file = std::fs::File::from(rustix::fs::memfd_create("game", rustix::fs::MemfdFlags::CLOEXEC).unwrap());
    file.write_all(&a_game(size)).unwrap();
    let pool = shm.create_pool(file.as_fd(), 4 * w * h, &qh, ());
    let buffer = pool.create_buffer(0, w, h, 4 * w, wl_shm::Format::Xrgb8888, &qh, ());
    let surface = compositor.create_surface(&qh, ());
    let xdg = base.get_xdg_surface(&surface, &qh, ());
    let top = xdg.get_toplevel(&qh, ());
    top.set_fullscreen(None);
    state.buffer = Some((surface.clone(), buffer));
    surface.commit();
    wait(&mut queue, &mut state, "the window", |s| s.drawn);
    queue.roundtrip(&mut state).unwrap();

    // the installed one, with a name for Twitch in it, and a home of its own
    let home = std::env::temp_dir().join(format!("zohara-live-chat-{}", std::process::id()));
    let folder = home.join("os.zohara.stream-chat");
    std::fs::create_dir_all(&folder).unwrap();
    let installed = std::path::PathBuf::from(std::env::var("ZOHARA_CHAT").expect("the folder of Stream chat"));
    for file in ["extension.json", "stream-chat"] {
        std::fs::copy(installed.join(file), folder.join(file)).unwrap();
    }
    let services = format!(r#"{{"twitch-client-id":"{}"}}"#, internet::CLIENT);
    std::fs::write(folder.join("services.json"), services).unwrap();
    let internet = internet::Internet::open(&home, &["id.twitch.tv", "irc.chat.twitch.tv"]);
    let program = std::env::var("ZOHARA_EXTENSIONS").unwrap_or(env!("CARGO_BIN_EXE_zohara-extensions").into());
    let mut command = Command::new(program);
    command.arg("try").arg(&folder).arg("--stand-in").arg(internet.address.to_string()).arg(&internet.certificate);
    command.env("XDG_DATA_HOME", home.join("data")).env("XDG_STATE_HOME", home.join("state"));
    let _host = Host(command.spawn().unwrap());
    std::thread::sleep(Duration::from_millis(1500));

    let mut press = |state: &mut State, x: f64, y: f64| {
        let before = state.clicks;
        hand.down((x, y), size);
        queue.roundtrip(state).unwrap();
        std::thread::sleep(Duration::from_millis(80));
        hand.up();
        queue.roundtrip(state).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        queue.roundtrip(state).unwrap();
        state.clicks - before
    };
    let picture = |name: &str| {
        if let Ok(take) = std::env::var("ZOHARA_PICTURE") {
            let take = take.replace(".png", &format!("-{name}.png"));
            assert!(Command::new("sh").arg("-c").arg(take).status().unwrap().success());
        }
    };
    assert_eq!(press(&mut state, 640.0, 400.0), 1, "the window gets clicks");
    assert_eq!(press(&mut state, 1050.0, 40.0), 1, "also those on the chat");
    assert_eq!(press(&mut state, 1252.0, 28.0), 0, "but not those on the handle");
    picture("menu");
    // a desktop that draws without a graphics card can take a while to show the menu; until then the window gets the click
    let asked = Instant::now();
    while press(&mut state, 898.0, 109.0) != 0 {
        let look = std::fs::read_to_string(home.join("data/zohara/extensions/os.zohara.stream-chat/look.json"));
        assert!(asked.elapsed() < Duration::from_secs(6), "there is no Sign in. The chat is at {look:?}");
    }
    println!("Sign in was there after {} ms", asked.elapsed().as_millis());
    let until = Instant::now() + Duration::from_secs(15);
    let mut with_code = false;
    while !internet.was_asked("irc PONG") {
        assert!(Instant::now() < until, "{:?}", internet.asked());
        if !with_code && internet.was_asked("/oauth2/device") {
            std::thread::sleep(Duration::from_millis(600));
            picture("code");
            with_code = true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    std::thread::sleep(Duration::from_secs(3));
    picture("chat");
    assert_eq!(press(&mut state, 1050.0, 100.0), 1, "clicks on the messages reach the window");
    let _ = std::fs::remove_dir_all(&home);
}
