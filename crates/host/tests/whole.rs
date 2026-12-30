//! The whole of it: the real host, the real sandbox and the real touch controls, on a stand-in for the desktop. A finger goes down on the
//! screen, and a key comes out.

mod controller;
mod desktop;

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use controller::{DUALSENSE, DualSense, Logind, Made};
use desktop::Desktop;
use serde_json::{Value, json};

const TOUCH: &str = "os.zohara.touch-controls";
const CONTROLLER: &str = "os.zohara.controller-to-keys";
const REPOSITORY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

struct World {
    folder: PathBuf,
    desktop: Desktop,
    host: Option<Child>,
    /// Where it finds `logind`: usually nowhere, so that nothing depends on the computer that the test runs on.
    bus: String,
}

/// The folder with the programs of the extensions. Cargo does not build them for the tests of another crate.
fn programs() -> &'static Path {
    static BUILT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    BUILT.get_or_init(|| {
        let folder = Path::new(env!("CARGO_BIN_EXE_zohara-extensions")).parent().unwrap();
        let mut cargo = Command::new(env!("CARGO"));
        cargo
            .args(["build", "--quiet", "--locked", "-p", "touch-controls", "-p", "controller-to-keys", "--target-dir"])
            .arg(folder.parent().unwrap());
        if folder.ends_with("release") {
            cargo.arg("--release");
        }
        assert!(cargo.status().unwrap().success());
        folder.to_owned()
    })
}

impl World {
    fn new(name: &str, keyboard: bool) -> Self {
        let folder = std::env::temp_dir().join(format!("zohara-whole-{name}-{}", std::process::id()));
        for made in ["run", "config/zohara", "extensions"] {
            std::fs::create_dir_all(folder.join(made)).unwrap();
        }
        let desktop = Desktop::open(&folder.join("run/wayland-0"), keyboard);
        Self { folder, desktop, host: None, bus: "unix:path=/nowhere".into() }
    }

    fn with_touch_controls(self) -> Self {
        self.with(TOUCH, "touch-controls")
    }

    /// One of the extensions here.
    fn with(self, id: &str, name: &str) -> Self {
        let to = self.folder.join("extensions").join(id);
        std::fs::create_dir_all(&to).unwrap();
        let from = Path::new(REPOSITORY).join("extensions").join(name).join("extension.json");
        std::fs::copy(from, to.join("extension.json")).unwrap();
        std::fs::copy(programs().join(name), to.join(name)).unwrap();
        self
    }

    /// An extension that is a shell script.
    fn with_script(self, id: &str, script: &str) -> Self {
        use std::os::unix::fs::PermissionsExt;
        let to = self.folder.join("extensions").join(id);
        std::fs::create_dir_all(&to).unwrap();
        let manifest = json!({"format": 1, "id": id, "name": id, "summary": "A test", "publisher": "Me", "version": "1", "run": "run",
            "needs": {"overlay": 1, "keys": 1}});
        std::fs::write(to.join("extension.json"), manifest.to_string()).unwrap();
        std::fs::write(to.join("run"), format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(to.join("run"), std::fs::Permissions::from_mode(0o755)).unwrap();
        self
    }

    /// Writes the choices as Settings does: beside, then moved.
    fn choose(&self, choices: Value) {
        let file = self.folder.join("config/zohara/extensions.json");
        std::fs::write(file.with_extension("new"), choices.to_string()).unwrap();
        std::fs::rename(file.with_extension("new"), file).unwrap();
    }

    fn allow(&self, id: &str, allow: &[&str]) {
        self.choose(json!({"format": 1, "enabled": true, "extensions": {id: {"on": true, "allow": allow}}}));
    }

    fn command(&self) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_zohara-extensions"));
        c.arg("run").arg("--extensions").arg(self.folder.join("extensions"));
        c.arg("--apis").arg(Path::new(REPOSITORY).join("data/api.json"));
        c.env_clear().env("HOME", &self.folder).env("XDG_CONFIG_HOME", self.folder.join("config"));
        c.env("XDG_RUNTIME_DIR", self.folder.join("run"))
            .env("WAYLAND_DISPLAY", "wayland-0")
            .env("XDG_CURRENT_DESKTOP", "Zohara")
            .env("DBUS_SYSTEM_BUS_ADDRESS", &self.bus);
        c.stdin(Stdio::null());
        c
    }

    fn start(&mut self) {
        self.host = Some(self.command().spawn().unwrap());
    }

    fn status(&self) -> Value {
        let text = std::fs::read_to_string(self.folder.join("run/zohara-extensions/status.json")).unwrap_or_default();
        serde_json::from_str(&text).unwrap_or_default()
    }

    fn kept(&self, id: &str, file: &str) -> String {
        std::fs::read_to_string(self.folder.join(".local/share/zohara/extensions").join(id).join(file))
            .unwrap_or_default()
    }

    /// The processes that have this test's folder in their command: the host, and the sandboxes.
    fn processes(&self) -> Vec<String> {
        let all = std::fs::read_dir("/proc").unwrap().flatten();
        let command =
            |p: PathBuf| std::fs::read(p.join("cmdline")).ok().map(|c| String::from_utf8_lossy(&c).replace('\0', " "));
        all.filter_map(|p| command(p.path())).filter(|c| c.contains(self.folder.to_str().unwrap())).collect()
    }

    fn keys(&self) -> Vec<(u32, bool)> {
        self.desktop.seen().keys
    }
}

impl Drop for World {
    fn drop(&mut self) {
        if let Some(mut host) = self.host.take() {
            let _ = host.kill();
            let _ = host.wait();
        }
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

#[track_caller]
fn wait(what: &str, mut is: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(10);
    while !is() {
        assert!(Instant::now() < until, "waited in vain: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Long enough for something that must not happen to have happened.
fn a_moment() {
    std::thread::sleep(Duration::from_millis(300));
}

// where the usual layout has them on a screen of 1280 by 720
const SPACE: (f64, f64) = (0.93 * 1280.0, 0.80 * 720.0);
const STICK: (f64, f64) = (0.13 * 1280.0, 0.74 * 720.0);
const SHIFT: (f64, f64) = (0.05 * 1280.0, 0.50 * 720.0);

#[test]
fn a_finger_on_the_screen_presses_a_key() {
    let mut w = World::new("finger", true).with_touch_controls();
    w.allow(TOUCH, &["overlay", "keys"]);
    w.start();
    wait("the controls", || w.desktop.seen().shown == 1);
    assert_eq!(w.status()["extensions"][TOUCH]["running"], true);

    assert!(!w.desktop.down(9, 640.0, 360.0), "between the controls a touch belongs to the program below");
    assert!(w.desktop.down(0, SPACE.0, SPACE.1));
    wait("Space goes down", || w.keys() == [(57, true)]);
    w.desktop.up(0);
    wait("Space goes up", || w.keys() == [(57, true), (57, false)]);

    // run with Shift, forward and then to the right, with three fingers
    assert!(w.desktop.down(1, SHIFT.0, SHIFT.1) && w.desktop.down(2, STICK.0, STICK.1));
    wait("Shift", || w.desktop.seen().modifiers == 1);
    w.desktop.moved(2, STICK.0, STICK.1 - 60.0);
    wait("W", || w.keys().last() == Some(&(17, true)));
    w.desktop.moved(2, STICK.0 + 60.0, STICK.1);
    wait("D in place of W", || w.keys().ends_with(&[(17, false), (32, true)]));
    assert!(w.desktop.down(3, SPACE.0, SPACE.1));
    wait("Space too", || w.keys().last() == Some(&(57, true)));
    [1, 2, 3].iter().for_each(|finger| w.desktop.up(*finger));
    wait("everything up", || w.keys().iter().filter(|(_, down)| !down).count() == 5);
    assert_eq!(w.desktop.seen().modifiers, 0);
    assert_eq!(w.desktop.seen().wrong, [""; 0]);
}

#[test]
fn when_it_is_off_nothing_runs() {
    let mut w = World::new("off", true).with_touch_controls();
    // never switched on, damaged, and off with everything below it still on
    for choices in [
        "",
        "{",
        r#"{"format":1,"enabled":false,"extensions":{"os.zohara.touch-controls":{"on":true,"allow":["overlay","keys"]}}}"#,
    ] {
        std::fs::write(w.folder.join("config/zohara/extensions.json"), choices).unwrap();
        assert!(w.command().status().unwrap().success(), "it ends by itself");
        assert_eq!(w.processes(), [""; 0]);
        assert_eq!(w.status(), Value::Null);
    }

    w.allow(TOUCH, &["overlay", "keys"]);
    w.start();
    wait("the controls", || w.desktop.seen().shown == 1);
    assert!(w.processes().len() >= 2, "the host and a sandbox");
    w.desktop.down(0, SPACE.0, SPACE.1);
    wait("Space goes down", || w.keys() == [(57, true)]);

    // off, with a finger on the screen
    w.choose(json!({"format": 1, "enabled": false, "extensions": {TOUCH: {"on": true, "allow": ["overlay", "keys"]}}}));
    wait("the host ends", || w.host.as_mut().unwrap().try_wait().unwrap().is_some());
    assert_eq!(w.keys(), [(57, true), (57, false)], "the key is not left down");
    assert_eq!(w.processes(), [""; 0], "no extension outlives it");
    assert_eq!(w.status(), Value::Null);
    wait("the controls are gone", || !w.desktop.down(1, SPACE.0, SPACE.1));
}

#[test]
fn permissions_count_at_once() {
    let mut w = World::new("permissions", true).with_touch_controls();
    w.allow(TOUCH, &["overlay"]);
    w.start();
    wait("the controls", || w.desktop.seen().shown == 1);
    w.desktop.down(0, SPACE.0, SPACE.1);
    a_moment();
    w.desktop.up(0);
    assert_eq!(w.keys(), [], "it may show, not press");

    w.allow(TOUCH, &["overlay", "keys"]);
    a_moment();
    w.desktop.down(0, SPACE.0, SPACE.1);
    wait("Space", || w.keys() == [(57, true)]);

    w.allow(TOUCH, &["keys"]);
    wait("nothing on the screen", || w.desktop.seen().shown == 0);
    w.allow(TOUCH, &["overlay", "keys"]);
    wait("and back", || w.desktop.seen().shown == 1);

    w.choose(json!({"format": 1, "enabled": true, "extensions": {TOUCH: {"on": false, "allow": ["overlay", "keys"]}}}));
    wait("this one is off", || w.desktop.seen().shown == 0 && w.processes().len() == 1);
}

#[test]
fn a_key_is_mapped_on_the_screen_and_kept() {
    let mut w = World::new("mapping", true).with_touch_controls();
    w.allow(TOUCH, &["overlay", "keys"]);
    w.start();
    wait("the controls", || w.desktop.seen().shown == 1);
    let tap = |x: f64, y: f64| {
        assert!(w.desktop.down(0, x, y), "nothing at {x} {y}");
        w.desktop.up(0);
        a_moment();
    };
    tap(640.0 + 26.0, 29.0); // Edit
    tap(SPACE.0, SPACE.1);
    tap(501.0, 73.0); // Keys
    tap(640.0 - 4.0 * 76.0, 0.58 * 720.0 - 60.0); // Q: second in the second row
    tap(538.0, 27.0); // Back
    tap(680.0, 27.0); // Done
    assert_eq!(w.keys(), [], "nothing was pressed on the way");
    w.desktop.down(0, SPACE.0, SPACE.1);
    wait("Q", || w.keys() == [(16, true)]);
    let kept: Value = serde_json::from_str(&w.kept(TOUCH, "layout.json")).unwrap();
    assert_eq!(kept["items"][1]["keys"], json!(["Q"]));

    // and a new control of another kind
    w.desktop.up(0);
    tap(640.0 + 26.0, 29.0); // Edit
    tap(598.0, 27.0); // Add
    tap(640.0 + 150.0, 264.0); // Switch: the fifth in the second row
    tap(680.0, 27.0); // Done
    tap(640.0, 360.0);
    assert_eq!(w.keys().last(), Some(&(33, true)), "F stays down without a finger");
    tap(640.0, 360.0);
    assert_eq!(w.keys().last(), Some(&(33, false)));
    assert_eq!(w.desktop.seen().wrong, [""; 0]);
}

#[test]
fn a_button_that_repeats() {
    let mut w = World::new("repeats", true).with_touch_controls();
    let folder = w.folder.join(".local/share/zohara/extensions").join(TOUCH);
    std::fs::create_dir_all(&folder).unwrap();
    let one =
        json!({"x": 0.5, "y": 0.5, "size": 90, "kind": "hexagon", "keys": ["X"], "way": "repeats", "icon": "sword"});
    std::fs::write(folder.join("layout.json"), json!({"items": [one], "opacity": 0.5}).to_string()).unwrap();
    w.allow(TOUCH, &["overlay", "keys"]);
    w.start();
    wait("the control", || w.desktop.seen().shown == 1);
    assert!(!w.desktop.down(9, 640.0 - 50.0, 360.0 - 42.0), "outside of a corner of the hexagon");
    w.desktop.down(0, 640.0, 360.0);
    let begun = Instant::now();
    wait("five times", || w.keys().iter().filter(|k| **k == (45, true)).count() == 5);
    // 80 ms for each, and a busy computer may take longer, but never less
    assert!(begun.elapsed() > Duration::from_millis(250), "{:?}", begun.elapsed());
    w.desktop.up(0);
    a_moment();
    let keys = w.keys();
    assert_eq!(keys.last(), Some(&(45, false)));
    a_moment();
    assert_eq!(w.keys().len(), keys.len(), "it ends with the finger");
}

/// Two trackpads and a click button of their own, as somebody might have them in a game.
#[test]
fn trackpads_and_clicks() {
    let mut w = World::new("mouse", true).with_touch_controls();
    let folder = w.folder.join(".local/share/zohara/extensions").join(TOUCH);
    std::fs::create_dir_all(&folder).unwrap();
    let pad = json!({"x": 0.3, "y": 0.5, "size": 170, "kind": "trackpad", "keys": []});
    let other = json!({"x": 0.7, "y": 0.5, "size": 170, "kind": "trackpad", "keys": [], "pad": {"left": false, "speed": 1.0, "tap": "right"}});
    let click = json!({"x": 0.5, "y": 0.8, "size": 80, "keys": ["Right click"]});
    std::fs::write(folder.join("layout.json"), json!({"items": [pad, other, click], "opacity": 0.5}).to_string())
        .unwrap();
    w.allow(TOUCH, &["overlay", "keys", "pointer"]);
    w.start();
    wait("the controls", || w.desktop.seen().shown == 1);
    let ((x, y), (left, right)) = ((0.3 * 1280.0, 330.0), (0x110, 0x111));
    let buttons = || w.desktop.seen().buttons;

    w.desktop.down(0, x, y);
    w.desktop.up(0);
    wait("a tap clicks", || buttons() == [(left, true), (left, false)]);
    a_moment();
    w.desktop.down(0, x, y);
    [10.0, 20.0, 60.0].iter().for_each(|by| w.desktop.moved(0, x + by, y));
    wait("the pointer goes", || w.desktop.seen().moved == (80.0, 0.0));
    w.desktop.up(0);
    // its left button, held
    assert!(w.desktop.down(0, x - 50.0, 435.0));
    wait("left goes down", || buttons().last() == Some(&(left, true)));
    w.desktop.up(0);
    wait("and up", || buttons().last() == Some(&(left, false)));
    // the other one has only the right button, as wide as itself, and a tap is a right click
    w.desktop.down(0, 0.7 * 1280.0 - 50.0, 435.0);
    wait("right goes down", || buttons().last() == Some(&(right, true)));
    w.desktop.up(0);
    wait("and up", || buttons().len() == 6);
    w.desktop.down(0, 640.0, 0.8 * 720.0);
    wait("the button", || buttons().len() == 7 && buttons()[6] == (right, true));
    w.desktop.up(0);
    wait("and up", || buttons().len() == 8);
    // two fingers
    w.desktop.down(0, x - 40.0, y);
    w.desktop.down(1, x + 40.0, y);
    for by in 1..=6 {
        w.desktop.moved(0, x - 40.0, y - f64::from(by) * 10.0);
        w.desktop.moved(1, x + 40.0, y - f64::from(by) * 10.0);
    }
    wait("the wheel", || w.desktop.seen().scrolled == (0, 2));
    // the permission is taken back while a button is held
    w.desktop.up(0);
    w.desktop.up(1);
    w.desktop.down(0, 640.0, 0.8 * 720.0);
    wait("the button again", || buttons().len() == 9);
    w.allow(TOUCH, &["overlay", "keys"]);
    wait("it goes up", || buttons().len() == 10 && buttons()[9] == (right, false));
    w.desktop.up(0);
    w.desktop.down(0, x, y);
    w.desktop.up(0);
    a_moment();
    assert_eq!((buttons().len(), w.keys()), (10, vec![]));
}

#[test]
fn a_desktop_without_a_way_to_press_keys() {
    let mut w = World::new("nokeys", false).with_touch_controls();
    w.allow(TOUCH, &["overlay", "keys"]);
    w.start();
    wait("the controls", || w.desktop.seen().shown == 1);
    let mut apis = w.status()["apis"].clone();
    apis.as_object_mut().unwrap().remove("controller/1");
    assert_eq!(apis, json!({"overlay/1": "layer-shell", "keys/1": null, "pointer/1": null}));
}

#[test]
fn a_dishonest_extension() {
    const BAD: &str = "org.example.bad";
    let script = r#"
        echo '{"id":1,"call":"keys/1.press","with":{"key":"A"}}'
        echo '{"id":2,"call":"microphone/1.listen"}'
        echo '{"id":3,"call":"overlay/1.show","with":{"controls":[{"id":"all","x":0.5,"y":0.5,"w":9999,"h":9999}]}}'
        echo 'no json at all'
        while read -r line; do echo "$line" >> /data/heard; done"#;
    let mut w = World::new("bad", true).with_script(BAD, script);
    w.allow(BAD, &["overlay", "keys"]);
    w.start();
    let refused =
        || w.kept(BAD, "heard").lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).collect::<Vec<_>>();
    wait("four answers", || refused().iter().filter(|m| !m["error"].is_null()).count() == 4);
    let kinds: Vec<Value> =
        refused().iter().filter(|m| !m["error"].is_null()).map(|m| m["error"]["kind"].clone()).collect();
    assert_eq!(kinds, ["not-now", "invalid", "invalid", "invalid"]);
    assert_eq!((w.keys(), w.desktop.seen().shown), (vec![], 0));
}

#[test]
fn one_that_crashes_is_started_three_times_and_one_that_floods_is_stopped() {
    let mut w = World::new("crash", true)
        .with_script("org.example.crash", "echo x >> /data/starts; exit 3")
        .with_script("org.example.flood", "while :; do echo '{\"call\":\"keys/1.release-all\"}'; done");
    let on = json!({"on": true, "allow": ["keys"]});
    w.choose(json!({"format": 1, "enabled": true, "extensions": {"org.example.crash": on, "org.example.flood": on}}));
    w.start();
    let why = |w: &World, id: &str| w.status()["extensions"][id]["why"].as_str().unwrap_or_default().to_owned();
    wait("both are left alone", || {
        !why(&w, "org.example.crash").is_empty() && !why(&w, "org.example.flood").is_empty()
    });
    assert_eq!(w.kept("org.example.crash", "starts").lines().count(), 3);
    assert_eq!(why(&w, "org.example.crash"), "It stopped 3 times in a minute");
    assert_eq!(why(&w, "org.example.flood"), "It made more than 2000 calls in a second");
    wait("their sandboxes are gone", || w.processes().len() == 1);
}

/// The example in the documentation, word for word.
#[test]
fn the_python_example_works() {
    let page = std::fs::read_to_string(Path::new(REPOSITORY).join("docs/WRITE-ONE.md")).unwrap();
    let example = page.split("```python\n").nth(1).unwrap().split("```").next().unwrap();
    let mut w = World::new("python", true).with_script("org.example.hello", "");
    std::fs::write(w.folder.join("extensions/org.example.hello/run"), example).unwrap();
    w.allow("org.example.hello", &["overlay", "keys"]);
    w.start();
    wait("its button", || w.desktop.seen().shown == 1);
    assert!(w.desktop.down(0, 0.9 * 1280.0, 0.8 * 720.0));
    wait("Space goes down", || w.keys() == [(57, true)]);
    w.desktop.up(0);
    wait("Space goes up", || w.keys() == [(57, true), (57, false)]);
}

/// Zohara's own desktop gives keys only to a program that it started itself.
#[test]
fn it_asks_zoharas_desktop_to_start_it() {
    let mut w = World::new("asks", true).with_touch_controls();
    let control = std::os::unix::net::UnixDatagram::bind(w.folder.join("run/zohara-control-wayland-0")).unwrap();
    control.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    w.allow(TOUCH, &["overlay", "keys"]);
    let mut asking = w.command().spawn().unwrap();
    let mut line = [0; 64];
    let n = control.recv(&mut line).unwrap();
    assert_eq!(&line[..n], b"extensions start");
    // what the desktop does with it: another one, on a connection of its own as its standard input
    let own = std::os::unix::net::UnixStream::connect(w.folder.join("run/wayland-0")).unwrap();
    let mut command = w.command();
    command.env_remove("WAYLAND_DISPLAY").env("WAYLAND_SOCKET", "0").stdin(std::os::fd::OwnedFd::from(own));
    w.host = Some(command.spawn().unwrap());
    assert!(asking.wait().unwrap().success(), "the first one ends, content");
    wait("the controls", || w.desktop.seen().shown == 1);
    w.desktop.down(0, SPACE.0, SPACE.1);
    wait("Space goes down", || w.keys() == [(57, true)]);
    control.set_nonblocking(true).unwrap();
    assert!(control.recv(&mut line).is_err(), "the second one does not ask again");
}

/// One that does not know the question leaves it as it was: controls, and whatever keys there are.
#[test]
fn an_older_desktop_does_not_answer() {
    let mut w = World::new("older", false).with_touch_controls();
    let _control = std::os::unix::net::UnixDatagram::bind(w.folder.join("run/zohara-control-wayland-0")).unwrap();
    w.allow(TOUCH, &["overlay", "keys"]);
    w.start();
    wait("the controls", || w.desktop.seen().shown == 1);
}

#[test]
fn there_is_only_one_host() {
    let mut w = World::new("one", true);
    w.choose(json!({"format": 1, "enabled": true}));
    w.start();
    wait("it runs", || w.status() != Value::Null);
    let second = w.command().output().unwrap();
    assert!(!second.status.success() && String::from_utf8_lossy(&second.stderr).contains("running already"));
}

impl World {
    /// With the controller extension, allowed everything it asks for, and running.
    fn playing(name: &str, bus: Option<&Logind>) -> Self {
        let mut w = World::new(name, true).with(CONTROLLER, "controller-to-keys");
        if let Some(bus) = bus {
            w.bus = bus.address.clone();
        }
        w.allow(CONTROLLER, &["controller", "keys", "overlay", "pointer"]);
        w.start();
        wait("its small button", || w.desktop.seen().shown == 1);
        w
    }

    /// Whether the host has this file open.
    fn has_open(&self, file: &Path) -> bool {
        let files = std::fs::read_dir(format!("/proc/{}/fd", self.host.as_ref().unwrap().id())).unwrap().flatten();
        files.filter_map(|f| std::fs::read_link(f.path()).ok()).any(|to| to == file)
    }

    fn tap(&self, x: f64, y: f64) {
        assert!(self.desktop.down(0, x, y), "nothing at {x} {y}");
        self.desktop.up(0);
        a_moment();
    }
}

const A: u16 = 0x130;

#[test]
#[ignore = "needs /dev/uinput, and to be allowed to open the controller it makes"]
fn a_controller_presses_keys() {
    let w = World::playing("controller", None);
    // plugged in while it runs, together with something that could hear somebody type
    let (mut pad, mut keyboard) = (Made::xbox(), Made::keyboard());
    let (its_file, no_controller) = (pad.file(), keyboard.file());
    wait("the controller is open", || w.has_open(&its_file));
    a_moment();
    keyboard.key(A, true);
    keyboard.key(30, true);
    pad.key(A, true);
    wait("Space goes down", || w.keys() == [(57, true)]);
    assert!(!w.has_open(&no_controller), "a keyboard is never opened, whatever else it is");
    pad.key(A, false);
    wait("Space goes up", || w.keys() == [(57, true), (57, false)]);

    // forward and to the right, then a click with a trigger while it looks around
    pad.axis(1, -32768);
    wait("W", || w.keys().last() == Some(&(17, true)));
    pad.axis(0, 32767);
    wait("and D", || w.keys().last() == Some(&(32, true)));
    pad.axis(3, 32767);
    wait("the pointer goes and goes", || w.desktop.seen().moved.0 > 300.0);
    pad.axis(5, 255);
    wait("the left button", || w.desktop.seen().buttons == [(0x110, true)]);
    pad.axis(16, -1);
    wait("the cross: 2", || w.keys().last() == Some(&(3, true)));
    pad.axis(3, 0);
    a_moment();
    let moved = w.desktop.seen().moved;
    a_moment();
    assert_eq!(w.desktop.seen().moved, moved, "it rests with the stick");

    // unplugged with all of this held
    drop(pad);
    wait("everything goes up", || w.keys().iter().filter(|(_, down)| !down).count() == 4);
    assert_eq!(w.desktop.seen().buttons, [(0x110, true), (0x110, false)]);
    let mut again = Made::xbox();
    let file = again.file();
    wait("it is heard again", || w.has_open(&file));
    a_moment();
    again.key(A, true);
    wait("Space", || w.keys().last() == Some(&(57, true)));

    // the permission is taken back, and the controller is let go
    w.allow(CONTROLLER, &["keys", "overlay", "pointer"]);
    wait("Space goes up", || w.keys().last() == Some(&(57, false)));
    wait("nobody listens", || !w.has_open(&file));
    w.allow(CONTROLLER, &["controller", "keys", "overlay", "pointer"]);
    wait("and again", || w.has_open(&file));
    w.choose(json!({"format": 1, "enabled": true, "extensions": {CONTROLLER: {"on": false}}}));
    wait("switched off", || !w.has_open(&file));
    assert_eq!(w.desktop.seen().wrong, [""; 0]);
}

#[test]
#[ignore = "needs /dev/uinput, and to be allowed to open the controller it makes"]
fn what_a_button_does_is_changed_on_the_screen_and_kept() {
    let w = World::playing("remap", None);
    let mut pad = Made::xbox();
    let file = pad.file();
    wait("the controller is open", || w.has_open(&file));
    a_moment();
    w.tap(640.0 + 130.0, 27.0); // the small button
    // B itself says that it is the one to change
    pad.key(0x131, true);
    a_moment();
    pad.key(0x131, false);
    a_moment();
    w.tap(336.0, 386.0); // Q
    w.tap(381.0, 27.0); // Back
    w.tap(461.0, 27.0); // Done
    assert_eq!(w.keys(), [], "nothing was pressed on the way");
    pad.key(0x131, true);
    wait("Q", || w.keys() == [(16, true)]);
    let kept: Value = serde_json::from_str(&w.kept(CONTROLLER, "sets.json")).unwrap();
    assert_eq!(kept["sets"][0]["buttons"]["east"]["keys"], json!(["Q"]));
    pad.key(0x131, false);

    // another program hears it too, until it is told not to
    let mut other = evdev::Device::open(&file).unwrap();
    other.set_nonblocking(true).unwrap();
    let mut hears = |pad: &mut Made| {
        pad.key(A, true);
        pad.key(A, false);
        a_moment();
        other.fetch_events().is_ok_and(|all| all.count() > 0)
    };
    assert!(hears(&mut pad));
    w.tap(640.0 + 130.0, 27.0);
    w.tap(715.0, 27.0); // Options
    w.tap(778.0, 216.0); // Hear nothing
    assert!(!hears(&mut pad), "it is for this one alone");
    w.tap(640.0, 27.0); // Back
    w.tap(461.0, 27.0); // Done
    let before = w.keys().len();
    pad.key(A, true);
    wait("Space", || w.keys().len() > before);
    pad.key(A, false);
    w.allow(CONTROLLER, &["keys", "overlay", "pointer"]);
    wait("nobody listens", || !w.has_open(&file));
    assert!(hears(&mut pad), "and given back");
}

#[test]
#[ignore = "needs /dev/uinput, and to be allowed to open the controller it makes"]
fn a_controller_does_not_type_on_a_locked_screen() {
    let logind = Logind::start();
    let w = World::playing("locked", Some(&logind));
    let mut pad = Made::xbox();
    let file = pad.file();
    wait("the controller is open", || w.has_open(&file));
    a_moment();
    pad.key(A, true);
    wait("Space goes down", || w.keys() == [(57, true)]);
    logind.locks(true);
    wait("Space goes up", || w.keys() == [(57, true), (57, false)]);
    wait("nobody listens", || !w.has_open(&file));
    pad.key(A, false);
    pad.key(A, true);
    pad.key(A, false);
    a_moment();
    assert_eq!(w.keys().len(), 2);
    logind.locks(false);
    wait("it is heard again", || w.has_open(&file));
    a_moment();
    pad.key(A, true);
    wait("Space", || w.keys().len() == 3);
}

/// Through the driver that a real one has.
#[test]
#[ignore = "needs /dev/uhid, and to be allowed to open the controller it makes"]
fn a_playstation_controller() {
    let w = World::playing("playstation", None);
    let mut pad = DualSense::plug_in();
    let its_name = |n: &str| std::fs::read_to_string(format!("/sys/class/input/{n}/device/name")).unwrap_or_default();
    let open = || {
        let files = std::fs::read_dir("/dev/input").unwrap().flatten().map(|f| f.path());
        let names = files.filter(|f| w.has_open(f)).map(|f| its_name(f.file_name().unwrap().to_str().unwrap()));
        names.map(|n| n.trim().to_owned()).collect::<Vec<_>>()
    };
    wait("the controller is open", || !open().is_empty());
    assert_eq!(open(), [DUALSENSE], "and not its touchpad or its sensors");
    a_moment();
    pad.report(|_| {});
    // the cross, then the triangle, which is at the top. In one report the new button may come before the old one is let go
    pad.report(|r| r[8] = 0x28);
    wait("Space", || w.keys() == [(57, true)]);
    pad.report(|r| r[8] = 0x88);
    wait("E", || w.keys().contains(&(18, true)));
    pad.report(|r| r[8] = 0x48);
    wait("C", || w.keys().contains(&(46, true)));
    // the cross to the left, and the left stick up
    pad.report(|r| r[8] = 0x06);
    wait("2", || w.keys().contains(&(3, true)));
    pad.report(|r| r[2] = 0);
    wait("W", || w.keys().contains(&(17, true)));
    pad.report(|r| (r[3], r[6]) = (0xff, 0xff));
    wait("the pointer and a click", || {
        let seen = w.desktop.seen();
        seen.moved.0 > 100.0 && seen.moved.1 == 0.0 && seen.buttons == [(0x110, true)]
    });
    pad.report(|_| {});
    wait("everything up", || w.keys().iter().filter(|(_, down)| !down).count() == 5);
}
