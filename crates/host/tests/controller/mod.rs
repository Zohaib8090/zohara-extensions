//! Controllers that are not there: one that Linux takes from a program (`uinput`), and one whose reports go through the driver that the real
//! one has (`uhid`). And a stand-in for `logind`, which says when the screen is locked.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

use dbus::arg::Variant;
use dbus::blocking::Connection;
use dbus::channel::{MatchingReceiver, Sender as _};
use dbus::message::MatchRule;
use evdev::uinput::VirtualDevice;
use evdev::{
    AbsInfo, AbsoluteAxisCode, AttributeSet, BusType, EventType, InputEvent, InputId, KeyCode, UinputAbsSetup,
};

pub struct Made(VirtualDevice);

impl Made {
    /// What Linux's `xpad` says about an Xbox 360 controller, by number and range.
    pub fn xbox() -> Self {
        let keys = [0x130, 0x131, 0x133, 0x134, 0x136, 0x137, 0x13a, 0x13b, 0x13c, 0x13d, 0x13e];
        let stick = |code| (code, -32768, 32767);
        let axes = [stick(0), stick(1), (2, 0, 255), stick(3), stick(4), (5, 0, 255), (16, -1, 1), (17, -1, 1)];
        Self::new("Microsoft X-Box 360 pad", InputId::new(BusType::BUS_USB, 0x045e, 0x028e, 0x110), &keys, &axes)
    }

    /// A keyboard that has the parts of a controller too.
    pub fn keyboard() -> Self {
        let keys: Vec<u16> = (1..=120).chain(0x130..=0x13e).collect();
        let axes = [(0, 0, 255), (1, 0, 255)];
        Self::new("Test keyboard", InputId::new(BusType::BUS_USB, 0x1234, 1, 1), &keys, &axes)
    }

    fn new(name: &str, id: InputId, keys: &[u16], axes: &[(u16, i32, i32)]) -> Self {
        let all: AttributeSet<KeyCode> = keys.iter().map(|k| KeyCode(*k)).collect();
        let mut new = VirtualDevice::builder().expect("/dev/uinput").name(name).input_id(id).with_keys(&all).unwrap();
        for (code, least, most) in axes {
            let info = AbsInfo::new(0, *least, *most, 0, 0, 0);
            new = new.with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisCode(*code), info)).unwrap();
        }
        Self(new.build().unwrap())
    }

    /// Its file in `/dev/input`.
    pub fn file(&mut self) -> std::path::PathBuf {
        self.0.enumerate_dev_nodes_blocking().unwrap().next().unwrap().unwrap()
    }

    pub fn key(&mut self, code: u16, down: bool) {
        self.0.emit(&[InputEvent::new(EventType::KEY.0, code, i32::from(down))]).unwrap();
    }

    pub fn axis(&mut self, code: u16, value: i32) {
        self.0.emit(&[InputEvent::new(EventType::ABSOLUTE.0, code, value)]).unwrap();
    }
}

/// A PlayStation 5 controller on a cable, as Linux's own driver `hid-playstation` takes it.
pub struct DualSense(File);

/// Input report 1: both sticks in the middle, no trigger pulled, the cross at rest (8).
const AT_REST: [u8; 11] = [1, 0x80, 0x80, 0x80, 0x80, 0, 0, 0, 0x08, 0, 0];

impl DualSense {
    pub fn plug_in() -> Self {
        // it says what it is, and that it has one report of 63 bytes and three that can be asked for
        #[rustfmt::skip]
        let about = [
            0x05, 0x01, 0x09, 0x05, 0xa1, 0x01,
            0x85, 0x01, 0x06, 0x00, 0xff, 0x09, 0x20, 0x15, 0x00, 0x26, 0xff, 0x00, 0x75, 0x08, 0x95, 0x3f, 0x81, 0x02,
            0x85, 0x05, 0x09, 0x22, 0x95, 0x28, 0xb1, 0x02,
            0x85, 0x09, 0x09, 0x24, 0x95, 0x13, 0xb1, 0x02,
            0x85, 0x20, 0x09, 0x26, 0x95, 0x3f, 0xb1, 0x02,
            0xc0,
        ];
        let mut file = File::options().read(true).write(true).open("/dev/uhid").expect("/dev/uhid");
        // `struct uhid_event` with UHID_CREATE2
        let mut event = 11u32.to_ne_bytes().to_vec();
        let mut text = [0u8; 128 + 64 + 64];
        text[..DUALSENSE.len()].copy_from_slice(DUALSENSE.as_bytes());
        event.extend(text);
        event.extend((about.len() as u16).to_ne_bytes());
        event.extend(3u16.to_ne_bytes());
        [0x054cu32, 0x0ce6, 0x100, 0].iter().for_each(|n| event.extend(n.to_ne_bytes()));
        event.extend(about);
        file.write_all(&event).unwrap();
        let mut asks = file.try_clone().unwrap();
        std::thread::spawn(move || {
            let mut event = [0u8; 8192];
            while let Ok(n @ 9..) = asks.read(&mut event) {
                // UHID_GET_REPORT: which one, and for which question
                if n > 0 && event[..4] == 9u32.to_ne_bytes() {
                    let size: u16 = match event[8] {
                        0x05 => 41,
                        0x09 => 20,
                        _ => 64,
                    };
                    let mut answer = 10u32.to_ne_bytes().to_vec();
                    answer.extend(&event[4..8]);
                    answer.extend(0u16.to_ne_bytes());
                    answer.extend(size.to_ne_bytes());
                    // its number, and in one of them the address, which only has to be there
                    let mut report = vec![0u8; size.into()];
                    (report[0], report[1]) = (event[8], 0x42);
                    answer.extend(report);
                    let _ = asks.write_all(&answer);
                }
            }
        });
        Self(file)
    }

    /// Sends one report. `change` gets the first eleven bytes: the sticks from 1, the triggers at 5 and 6, the buttons from 8.
    pub fn report(&mut self, change: impl FnOnce(&mut [u8; 11])) {
        let mut first = AT_REST;
        change(&mut first);
        let mut event = 12u32.to_ne_bytes().to_vec();
        event.extend(64u16.to_ne_bytes());
        event.extend(first);
        event.extend([0; 64 - 11]);
        self.0.write_all(&event).unwrap();
    }
}

pub const DUALSENSE: &str = "Sony Interactive Entertainment DualSense Wireless Controller";

/// `logind` on a system bus of its own.
pub struct Logind {
    daemon: Child,
    pub address: String,
    tell: Sender<bool>,
}

impl Logind {
    pub fn start() -> Self {
        let mut command = Command::new("dbus-daemon");
        command.args(["--session", "--nofork", "--print-address=1"]).stdout(Stdio::piped());
        let mut daemon = command.spawn().expect("dbus-daemon");
        let mut address = String::new();
        std::io::BufRead::read_line(&mut std::io::BufReader::new(daemon.stdout.as_mut().unwrap()), &mut address)
            .unwrap();
        let address = address.trim().to_owned();
        let (tell, told) = channel::<bool>();
        let (ready, is_ready) = channel();
        let bus = address.clone();
        std::thread::spawn(move || {
            const SESSION: &str = "/org/freedesktop/login1/session/_37";
            let bus = Connection::new_address(&bus).unwrap();
            bus.request_name("org.freedesktop.login1", false, false, false).unwrap();
            let answer = |call: dbus::Message, bus: &Connection| {
                let answer = match (&*call.member().unwrap(), call.read2::<&str, &str>()) {
                    ("GetSession", _) => call.method_return().append1(dbus::Path::from(SESSION)),
                    ("Get", Ok((_, "Id"))) => call.method_return().append1(Variant("7")),
                    ("Get", Ok((_, what))) => call.method_return().append1(Variant(what == "Active")),
                    _ => call.method_return(),
                };
                bus.send(answer).unwrap();
                true
            };
            bus.start_receive(MatchRule::new_method_call(), Box::new(answer));
            ready.send(()).unwrap();
            loop {
                if bus.process(Duration::from_millis(20)).is_err() {
                    return;
                }
                for locked in told.try_iter() {
                    let new = HashMap::from([("LockedHint", Variant(locked))]);
                    let signal =
                        dbus::Message::new_signal(SESSION, "org.freedesktop.DBus.Properties", "PropertiesChanged")
                            .unwrap();
                    let gone: Vec<&str> = Vec::new();
                    bus.send(signal.append3("org.freedesktop.login1.Session", new, gone)).unwrap();
                }
            }
        });
        is_ready.recv_timeout(Duration::from_secs(5)).unwrap();
        Self { daemon, address, tell }
    }

    pub fn locks(&self, locked: bool) {
        self.tell.send(locked).unwrap();
    }
}

impl Drop for Logind {
    fn drop(&mut self) {
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}
