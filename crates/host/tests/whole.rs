//! The whole of it: the real host, the real sandbox and the real touch controls, on a stand-in for the desktop. A finger goes down on the
//! screen, and a key comes out.

mod desktop;
mod internet;

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use desktop::Desktop;
use internet::Internet;
use serde_json::{Value, json};

const TOUCH: &str = "os.zohara.touch-controls";
const CHAT: &str = "os.zohara.stream-chat";
const REPOSITORY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

struct World {
    folder: PathBuf,
    desktop: Desktop,
    host: Option<Child>,
    internet: Option<Internet>,
}

/// The program of an extension. Cargo does not build it for the tests of another crate.
fn program(name: &str) -> PathBuf {
    static BUILT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    let folder = BUILT.get_or_init(|| {
        let folder = Path::new(env!("CARGO_BIN_EXE_zohara-extensions")).parent().unwrap();
        let mut cargo = Command::new(env!("CARGO"));
        cargo
            .args(["build", "--quiet", "--locked", "-p", "touch-controls", "-p", "stream-chat", "--target-dir"])
            .arg(folder.parent().unwrap());
        if folder.ends_with("release") {
            cargo.arg("--release");
        }
        assert!(cargo.status().unwrap().success());
        folder.to_owned()
    });
    folder.join(name)
}

impl World {
    fn new(name: &str, keyboard: bool) -> Self {
        let folder = std::env::temp_dir().join(format!("zohara-whole-{name}-{}", std::process::id()));
        for made in ["run", "config/zohara", "extensions"] {
            std::fs::create_dir_all(folder.join(made)).unwrap();
        }
        let desktop = Desktop::open(&folder.join("run/wayland-0"), keyboard);
        Self { folder, desktop, host: None, internet: None }
    }

    fn with_touch_controls(self) -> Self {
        let to = self.folder.join("extensions").join(TOUCH);
        std::fs::create_dir_all(&to).unwrap();
        let from = Path::new(REPOSITORY).join("extensions/touch-controls/extension.json");
        std::fs::copy(from, to.join("extension.json")).unwrap();
        std::fs::copy(program("touch-controls"), to.join("touch-controls")).unwrap();
        self
    }

    /// Stream chat, and an internet for it whose certificate is made out to `names`.
    fn with_stream_chat(mut self, names: &[&str]) -> Self {
        let to = self.folder.join("extensions").join(CHAT);
        std::fs::create_dir_all(&to).unwrap();
        let from = Path::new(REPOSITORY).join("extensions/stream-chat/extension.json");
        std::fs::copy(from, to.join("extension.json")).unwrap();
        std::fs::copy(program("stream-chat"), to.join("stream-chat")).unwrap();
        std::fs::write(to.join("services.json"), json!({"twitch-client-id": internet::CLIENT}).to_string()).unwrap();
        self.internet = Some(Internet::open(&self.folder, names));
        self
    }

    /// Puts a file into the folder that an extension keeps.
    fn keep(&self, id: &str, file: &str, text: &str) {
        let folder = self.folder.join(".local/share/zohara/extensions").join(id);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(file), text).unwrap();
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
        if let Some(internet) = &self.internet {
            c.arg("--stand-in").arg(internet.address.to_string()).arg(&internet.certificate);
        }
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
    tap(640.0 + 88.0, 29.0); // Change
    tap(640.0 - 4.0 * 76.0, 0.55 * 720.0 - 0.5 * 60.0); // Q: second in the third row
    tap(640.0, 0.06 * 720.0); // Back
    tap(640.0, 29.0); // Done
    assert_eq!(w.keys(), [], "nothing was pressed on the way");
    w.desktop.down(0, SPACE.0, SPACE.1);
    wait("Q", || w.keys() == [(16, true)]);
    let kept: Value = serde_json::from_str(&w.kept(TOUCH, "layout.json")).unwrap();
    assert_eq!(kept["items"][1]["does"]["keys"], json!(["Q"]));
}

#[test]
fn a_desktop_without_a_way_to_press_keys() {
    let mut w = World::new("nokeys", false).with_touch_controls();
    w.allow(TOUCH, &["overlay", "keys"]);
    w.start();
    wait("the controls", || w.desktop.seen().shown == 1);
    assert_eq!(
        w.status()["apis"],
        json!({"overlay/1": "layer-shell", "text/1": "layer-shell", "network/1": "tls", "keys/1": null})
    );
}

// where Stream chat has them on a screen of 1280 by 720
const HANDLE: (f64, f64) = (1252.0, 28.0);
const SIGN_IN: (f64, f64) = (898.0, 109.0);
const TWITCH: [&str; 2] = ["id.twitch.tv", "irc.chat.twitch.tv"];

#[test]
fn stream_chat_signs_in_to_twitch_and_reads() {
    let mut w = World::new("twitch", true).with_stream_chat(&TWITCH);
    w.allow(CHAT, &["overlay", "text", "network"]);
    w.start();
    wait("the chat", || w.desktop.seen().shown == 1);
    let internet = w.internet.as_ref().unwrap();
    a_moment();
    assert_eq!(internet.asked(), [""; 0], "nothing is asked before the person signs in");
    for (x, y) in [(1100.0, 28.0), (1000.0, 50.0), (640.0, 360.0)] {
        assert!(!w.desktop.down(9, x, y), "the chat lets touches through");
    }
    let tap = |(x, y): (f64, f64)| {
        assert!(w.desktop.down(0, x, y), "nothing at {x} {y}");
        w.desktop.up(0);
    };
    tap(HANDLE);
    wait("the menu", || w.desktop.down(1, SIGN_IN.0, SIGN_IN.1));
    w.desktop.up(1);
    wait("Twitch is asked for a code", || internet.was_asked("client_id=testclient&scopes=chat%3Aread"));
    wait("it joins the person's own channel", || internet.was_asked("irc JOIN #zohaib"));
    assert!(internet.was_asked("irc PASS oauth:tok1"));
    wait("it answers", || internet.was_asked("irc PONG :tmi.twitch.tv"));
    let before = w.desktop.seen().pictures;
    wait("messages are drawn", || w.desktop.seen().pictures >= before + 5);
    let kept: Value = serde_json::from_str(&w.kept(CHAT, "twitch.json")).unwrap();
    assert_eq!(kept, json!({"access": "tok1", "refresh": "ref1"}));
    let sent: Vec<String> = internet.asked().into_iter().filter(|l| l.starts_with("irc ")).collect();
    assert!(sent.iter().all(|l| !l.contains("PRIVMSG")), "it only reads: {sent:?}");
    assert_eq!(w.desktop.seen().wrong, [""; 0]);

    // the chat goes where the handle is dragged
    assert!(w.desktop.down(0, HANDLE.0, HANDLE.1));
    w.desktop.moved(0, HANDLE.0 - 400.0, HANDLE.1 + 300.0);
    w.desktop.moved(0, HANDLE.0 - 940.0, HANDLE.1 + 340.0);
    a_moment();
    w.desktop.up(0);
    a_moment();
    assert!(!w.desktop.down(1, HANDLE.0, HANDLE.1), "it is not there any more");
    assert!(w.desktop.down(1, 12.0 + 320.0 - 16.0, 708.0 - 16.0), "it is at the bottom left");
    w.desktop.up(1);
    let look: Value = serde_json::from_str(&w.kept(CHAT, "look.json")).unwrap();
    assert_eq!((&look["x"], &look["y"]), (&json!(0.0), &json!(1.0)));
}

#[test]
fn stream_chat_reads_youtube_with_the_persons_key() {
    let mut w = World::new("youtube", true).with_stream_chat(&["youtube.googleapis.com"]);
    w.allow(CHAT, &["overlay", "text", "network"]);
    w.start();
    wait("a file to write into", || w.kept(CHAT, "youtube.json").contains("\"key\": \"\""));
    // written while it runs
    a_moment();
    w.keep(CHAT, "youtube.json", r#"{"key":"key1","channel":"https://youtu.be/abcdefghijk"}"#);
    let internet = w.internet.as_ref().unwrap();
    wait("the chat is read", || internet.was_asked("/liveChat/messages?liveChatId=Chat1"));
    assert!(internet.asked().iter().all(|l| l.starts_with("youtube.googleapis.com ")), "Twitch is not asked anything");

    w.allow(CHAT, &["overlay", "text"]);
    a_moment();
    let before = internet.asked().len();
    std::thread::sleep(Duration::from_secs(9));
    assert_eq!(internet.asked().len(), before, "without the permission nothing goes out");
}

#[test]
fn a_server_with_somebody_elses_certificate_is_told_nothing() {
    let mut w = World::new("certificate", true).with_stream_chat(&["id.example.org"]);
    w.keep(CHAT, "twitch.json", r#"{"access":"tok1","refresh":"ref1"}"#);
    w.allow(CHAT, &["overlay", "text", "network"]);
    w.start();
    wait("the chat", || w.desktop.seen().shown == 1);
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(w.internet.as_ref().unwrap().asked(), [""; 0]);
    assert_eq!(w.status()["extensions"][CHAT]["running"], true);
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

#[test]
fn there_is_only_one_host() {
    let mut w = World::new("one", true);
    w.choose(json!({"format": 1, "enabled": true}));
    w.start();
    wait("it runs", || w.status() != Value::Null);
    let second = w.command().output().unwrap();
    assert!(!second.status.success() && String::from_utf8_lossy(&second.stderr).contains("running already"));
}
