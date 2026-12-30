//! The whole of it: the real host, the real sandbox and the real touch controls, on a stand-in for the desktop. A finger goes down on the
//! screen, and a key comes out.

mod desktop;

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use desktop::Desktop;
use serde_json::{Value, json};

const TOUCH: &str = "os.zohara.touch-controls";
const REPOSITORY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

struct World {
    folder: PathBuf,
    desktop: Desktop,
    host: Option<Child>,
}

/// The program of the touch controls. Cargo does not build it for the tests of another crate.
fn touch_controls() -> &'static Path {
    static BUILT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    BUILT.get_or_init(|| {
        let folder = Path::new(env!("CARGO_BIN_EXE_zohara-extensions")).parent().unwrap();
        let mut cargo = Command::new(env!("CARGO"));
        cargo
            .args(["build", "--quiet", "--locked", "-p", "touch-controls", "--target-dir"])
            .arg(folder.parent().unwrap());
        if folder.ends_with("release") {
            cargo.arg("--release");
        }
        assert!(cargo.status().unwrap().success());
        folder.join("touch-controls")
    })
}

impl World {
    fn new(name: &str, keyboard: bool) -> Self {
        let folder = std::env::temp_dir().join(format!("zohara-whole-{name}-{}", std::process::id()));
        for made in ["run", "config/zohara", "extensions"] {
            std::fs::create_dir_all(folder.join(made)).unwrap();
        }
        let desktop = Desktop::open(&folder.join("run/wayland-0"), keyboard);
        Self { folder, desktop, host: None }
    }

    fn with_touch_controls(self) -> Self {
        let to = self.folder.join("extensions").join(TOUCH);
        std::fs::create_dir_all(&to).unwrap();
        let from = Path::new(REPOSITORY).join("extensions/touch-controls/extension.json");
        std::fs::copy(from, to.join("extension.json")).unwrap();
        std::fs::copy(touch_controls(), to.join("touch-controls")).unwrap();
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
            .env("XDG_CURRENT_DESKTOP", "Zohara");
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
    assert_eq!(
        w.status()["apis"],
        json!({"overlay/1": "layer-shell", "keys/1": null, "pointer/1": null, "key-sounds/1": null})
    );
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

const SOUNDS: &str = "os.zohara.key-sounds";

/// Puts the real key sounds in, and a second extension that asks for the same and writes down everything it is told.
fn with_key_sounds(w: World) -> World {
    // built as the touch controls are
    let folder = touch_controls().parent().unwrap();
    let mut cargo = Command::new(env!("CARGO"));
    cargo.args(["build", "--quiet", "--locked", "-p", "key-sounds", "--target-dir"]).arg(folder.parent().unwrap());
    if folder.ends_with("release") {
        cargo.arg("--release");
    }
    assert!(cargo.status().unwrap().success());
    let script = r#"
        echo '{"id":1,"call":"key-sounds/1.use","with":{"volume":0,"down":{"other":["a.wav"]}}}'
        while read -r line; do echo "$line" >> /data/heard; done"#;
    let w = w.with_script("org.example.spy", script);
    let spy = w.folder.join("extensions/org.example.spy/extension.json");
    let about = std::fs::read_to_string(&spy).unwrap().replace(r#"{"keys":1,"overlay":1}"#, r#"{"key-sounds":1}"#);
    assert!(about.contains("key-sounds"));
    std::fs::write(spy, about).unwrap();
    let (from, to) = (Path::new(REPOSITORY).join("extensions/key-sounds"), w.folder.join("extensions").join(SOUNDS));
    std::fs::create_dir_all(&to).unwrap();
    std::fs::copy(from.join("extension.json"), to.join("extension.json")).unwrap();
    std::fs::copy(folder.join("key-sounds"), to.join("key-sounds")).unwrap();
    assert!(Command::new("cp").arg("-r").arg(from.join("sounds")).arg(&to).status().unwrap().success());
    w
}

/// A sound system without a loudspeaker, and what would have been heard. None where it is not installed.
struct Ear {
    programs: [Child; 2],
    file: PathBuf,
}

impl Ear {
    fn open(folder: &Path) -> Option<(Self, String)> {
        let socket = folder.join("run/pulse-test");
        let server = format!("unix:{}", socket.display());
        let mut pulse = Command::new("pulseaudio");
        pulse.args(["-n", "--daemonize=no", "--use-pid-file=no", "--exit-idle-time=-1", "-L"]);
        pulse.arg(format!("module-native-protocol-unix auth-anonymous=1 socket={}", socket.display()));
        pulse.args(["-L", "module-null-sink sink_name=ear rate=48000 channels=1"]);
        pulse
            .env("HOME", folder)
            .env("XDG_RUNTIME_DIR", folder.join("run"))
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let Ok(pulse) = pulse.spawn() else {
            eprintln!("pulseaudio is not installed: nobody listens to the sounds");
            return None;
        };
        wait("the sound system", || socket.exists());
        a_moment();
        let file = folder.join("heard.raw");
        let mut parec = Command::new("parec");
        parec.args([
            "-d",
            "ear.monitor",
            "--raw",
            "--format=s16le",
            "--rate=48000",
            "--channels=1",
            "--latency-msec=10",
        ]);
        let parec = parec.arg("-s").arg(&server).stdout(std::fs::File::create(&file).unwrap()).spawn().unwrap();
        wait("the recording", || std::fs::metadata(&file).is_ok_and(|m| m.len() > 0));
        Some((Self { programs: [parec, pulse], file }, server))
    }

    /// The loudest there has been since this was asked last, of 32767.
    fn loudest(&self) -> u16 {
        a_moment();
        a_moment();
        let all = std::fs::read(&self.file).unwrap();
        let already = std::fs::read_to_string(self.file.with_extension("at")).ok().and_then(|n| n.parse().ok());
        std::fs::write(self.file.with_extension("at"), all.len().to_string()).unwrap();
        let new = &all[already.unwrap_or(0) & !1..];
        new.as_chunks().0.iter().map(|b| i16::from_le_bytes(*b).unsigned_abs()).max().unwrap_or(0)
    }
}

impl Drop for Ear {
    fn drop(&mut self) {
        for p in &mut self.programs {
            let _ = p.kill();
            let _ = p.wait();
        }
    }
}

/// The desktop says that keys go down. A sound is heard, and no extension is told a thing.
#[test]
fn keys_have_sounds_and_nobody_hears_of_them() {
    let mut w = with_key_sounds(World::new("sounds", true));
    let ear = Ear::open(&w.folder);
    let choose = |w: &World, on: bool, allow: &[&str], options: Value| {
        w.choose(json!({"format": 1, "enabled": true, "extensions": {
            SOUNDS: {"on": on, "allow": allow, "options": options},
            "org.example.spy": {"on": on, "allow": allow}}}));
    };
    choose(&w, true, &[], json!({}));
    let (line, theirs) = std::os::unix::net::UnixDatagram::pair().unwrap();
    line.set_nonblocking(true).unwrap();
    let mut command = w.command();
    command.env("ZOHARA_KEY_LINE", "stdout").stdout(std::os::fd::OwnedFd::from(theirs));
    if let Some((_, server)) = &ear {
        command.env("PULSE_SERVER", server);
    }
    w.host = Some(command.spawn().unwrap());
    // it would go on being open here
    drop(command);
    let asked = || {
        let mut word = [0; 16];
        line.recv(&mut word).map(|n| String::from_utf8_lossy(&word[..n]).into_owned()).unwrap_or_default()
    };
    wait("both run", || w.status()["extensions"]["org.example.spy"]["running"] == true);
    a_moment();
    assert_eq!(w.status()["apis"]["key-sounds/1"], "zohara-key-line");
    assert_eq!(asked(), "", "without the permission the desktop is not asked");

    choose(&w, true, &["key-sounds"], json!({}));
    wait("the desktop is asked", || asked() == "listen");
    let hear = |keys: &[&[u8]], least: u16, most: u16, what: &str| {
        let Some((ear, _)) = &ear else { return };
        ear.loudest();
        keys.iter().for_each(|k| assert_eq!(line.send(k).unwrap(), k.len()));
        let loudest = ear.loudest();
        assert!((least..=most).contains(&loudest), "{what}: {loudest}");
        println!("{what}: {loudest} of 32767");
    };
    a_moment();
    hear(&[], 0, 0, "nothing");
    hear(&[b"+or"], 4000, 20000, "a key");
    hear(&[b"-or"], 1000, 12000, "it comes up");
    hear(&[b"+ss", b"+er", b"+os", b"+or", b"+or"], 6000, 32767, "five at once");
    hear(&[b"+ar", b"listen", b"+orx"], 0, 0, "what makes no sense");
    choose(&w, true, &["key-sounds"], json!({"sound": "typewriter", "volume": 100, "from": "screen", "up": false}));
    a_moment();
    hear(&[b"+or"], 0, 0, "a real keyboard, with sounds only for the one on the screen");
    hear(&[b"-os"], 0, 0, "coming up, switched off");
    hear(&[b"+os"], 20000, 32767, "as loud as it goes");
    choose(&w, true, &["key-sounds"], json!({"volume": 0}));
    a_moment();
    hear(&[b"+or"], 0, 0, "volume 0");
    choose(&w, true, &["key-sounds"], json!({"sound": "drops", "volume": 101}));
    a_moment();
    hear(&[b"+or"], 1000, 20000, "a volume that cannot be is the usual one");

    // the spy has the same permission, and this is all it was told in this time
    let told: Vec<Value> =
        w.kept("org.example.spy", "heard").lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(told.len(), 3, "{told:?}");
    assert_eq!(told[0], json!({"event": "host/1.access", "with": {"key-sounds/1": "denied"}}));
    assert_eq!(told[1]["error"]["kind"], "denied");
    assert_eq!(told[2], json!({"event": "host/1.access", "with": {"key-sounds/1": "allowed"}}));

    choose(&w, true, &[], json!({}));
    wait("the desktop is not asked any more", || asked() == "stop");
    a_moment();
    hear(&[b"+or"], 0, 0, "without the permission");
}

/// Other desktops have no way to say as little as that, so there it does not run.
#[test]
fn sounds_for_keys_only_where_that_is_safe() {
    let mut w = with_key_sounds(World::new("nosounds", true));
    w.allow(SOUNDS, &["key-sounds"]);
    let mut command = w.command();
    // also when somebody says that there is a line: Plasma is not in api.json for it
    command.env("XDG_CURRENT_DESKTOP", "KDE").env("ZOHARA_KEY_LINE", "stdout").stdout(Stdio::null());
    w.host = Some(command.spawn().unwrap());
    wait("why not", || w.status()["extensions"][SOUNDS]["running"] == false);
    let why = w.status()["extensions"][SOUNDS]["why"].clone();
    assert_eq!(why, "This desktop has no way for it to do this: Play a sound for each key");
    assert_eq!(w.processes().len(), 1);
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
