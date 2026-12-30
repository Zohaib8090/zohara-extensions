//! Puts the parts together: the files the person's choices are in, the processes, the decisions (`hub`) and the desktop (`screen`).

use std::collections::BTreeMap;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixDatagram;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use calloop::generic::Generic;
use calloop::signals::{Signal, Signals};
use calloop::timer::{TimeoutAction, Timer};
use calloop::{EventLoop, Interest, LoopHandle, LoopSignal, Mode, PostAction, RegistrationToken};
use calloop_wayland_source::WaylandSource;
use rustix::fs::inotify;
use serde_json::{Value, json};
use zohara_extension_protocol::apis::Apis;
use zohara_extension_protocol::choices::{self, Choice, Choices};
use zohara_extension_protocol::manifest::Manifest;
use zohara_extension_protocol::{Error, Message};

use crate::controllers::{self, Controllers, Said};
use crate::hub::{Effect, Hub};
use crate::runner::{Ending, Runner};
use crate::screen::{Answered, Heard, Screen};
use crate::session;

const OFTEN: Duration = Duration::from_millis(100);
/// Starts within `WITHIN` after which it is left alone.
const MOST_STARTS: usize = 3;
const WITHIN: Duration = Duration::from_secs(60);

/// What to run and where to look.
pub struct Setup {
    pub apis: Apis,
    /// Where installed extensions are.
    pub extensions: PathBuf,
    /// `extensions.json`; `None` to run one extension with everything allowed (`try`).
    pub choices: Option<PathBuf>,
}

struct Installed {
    folder: PathBuf,
    manifest: Manifest,
}

struct Process {
    runner: Runner,
    source: RegistrationToken,
}

pub struct Host {
    setup: Setup,
    screen: Screen,
    controllers: Controllers,
    /// Where the event loop hears each of them.
    controller_lines: BTreeMap<u32, RegistrationToken>,
    hub: Hub,
    answered: Answered,
    choices: Choices,
    processes: BTreeMap<String, Process>,
    ending: Vec<Ending>,
    starts: BTreeMap<String, Vec<Instant>>,
    /// Extensions that are not to be started again, and why. Switching one off and on forgets it.
    stopped: BTreeMap<String, String>,
    handle: LoopHandle<'static, Host>,
    stop: LoopSignal,
}

fn log(text: &str) {
    eprintln!("zohara-extensions: {text}");
}

fn runtime_folder() -> Result<PathBuf, String> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|p| p.is_absolute());
    let folder = runtime.ok_or("XDG_RUNTIME_DIR is not set")?.join("zohara-extensions");
    std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    Ok(folder)
}

/// Held for as long as this program runs, so that there is only one.
fn only_one(folder: &Path) -> Result<std::fs::File, String> {
    let file = std::fs::File::create(folder.join("lock")).map_err(|e| e.to_string())?;
    rustix::fs::flock(&file, rustix::fs::FlockOperation::NonBlockingLockExclusive)
        .map_err(|_| "it is running already")?;
    Ok(file)
}

/// On Zohara's own desktop only a program that the compositor started itself may press keys. So this one asks it to start another, and
/// says whether that one runs now. An older compositor does not know the question; then this one goes on, without keys.
fn started_by_the_desktop(runtime: &Path) -> bool {
    // this is the one that it started
    if std::env::var_os("WAYLAND_SOCKET").is_some() {
        return false;
    }
    let display = std::env::var_os("WAYLAND_DISPLAY").map(PathBuf::from).and_then(|d| Some(d.file_name()?.to_owned()));
    let (Some(display), Some(folder)) = (display, runtime.parent()) else { return false };
    let mut name = std::ffi::OsString::from("zohara-control-");
    name.push(display);
    let asked = UnixDatagram::unbound().and_then(|s| s.send_to(b"extensions start", folder.join(name)));
    if asked.is_err() {
        return false;
    }
    let until = Instant::now() + Duration::from_secs(3);
    while Instant::now() < until {
        if only_one(runtime).is_err() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

/// Runs until the main switch is off, or the desktop or a signal ends it.
pub fn run(setup: Setup) -> Result<(), String> {
    let choices = match &setup.choices {
        Some(file) => Choices::read(file),
        None => Choices { format: 1, enabled: true, ..Choices::default() },
    };
    // before anything else is touched: off is off
    if !choices.enabled {
        log("extensions are off in Settings");
        return Ok(());
    }
    let runtime = runtime_folder()?;
    // looked at first, so that a second one says that it is running, on every desktop
    drop(only_one(&runtime)?);
    if setup.choices.is_some() && started_by_the_desktop(&runtime) {
        log("the desktop started it");
        return Ok(());
    }
    let _lock = only_one(&runtime)?;
    let desktops = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let parts = |api: &str, version| setup.apis.parts(api, version, &desktops).unwrap_or_default().to_vec();
    let (connection, queue, screen, mut answered) = Screen::connect(parts)?;
    let evdev = parts("controller", 1).into_iter().find(|p| p == "evdev" && Path::new(controllers::FILES).is_dir());
    answered.insert(("controller".into(), 1), evdev);
    for ((api, version), by) in &answered {
        log(&format!("{api}/{version}: {}", by.as_deref().unwrap_or("nothing on this desktop answers it")));
    }

    let mut events: EventLoop<'static, Host> = EventLoop::try_new().map_err(|e| e.to_string())?;
    let handle = events.handle();
    let failed = |e: calloop::Error| e.to_string();
    handle
        .insert_source(WaylandSource::new(connection, queue), |(), queue, host| {
            let done = queue.dispatch_pending(&mut host.screen);
            host.listen_to_the_desktop();
            done
        })
        .map_err(|e| failed(e.error))?;
    let signals = Signals::new(&[Signal::SIGTERM, Signal::SIGINT, Signal::SIGHUP]).map_err(failed)?;
    handle.insert_source(signals, |_, (), host| host.stop.stop()).map_err(|e| failed(e.error))?;
    handle.insert_source(Timer::from_duration(OFTEN), |_, (), host| host.often()).map_err(|e| failed(e.error))?;
    let watch = watch(&setup)?;
    let watched = Generic::new(watch, Interest::READ, Mode::Level);
    handle
        .insert_source(watched, |_, fd, host| {
            read_all(fd);
            host.read_choices();
            Ok(PostAction::Continue)
        })
        .map_err(|e| failed(e.error))?;

    if answered[&("controller".into(), 1)].is_some() {
        let plugged = Generic::new(watch_controllers()?, Interest::READ, Mode::Level);
        handle
            .insert_source(plugged, |_, fd, host| {
                read_all(fd);
                host.look_for_controllers();
                Ok(PostAction::Continue)
            })
            .map_err(|e| failed(e.error))?;
        let (tell, away) = calloop::channel::channel();
        session::watch(tell);
        handle
            .insert_source(away, |said, (), host| {
                if let calloop::channel::Event::Msg(away) = said {
                    let effects = host.hub.away(away);
                    host.carry_out(effects);
                }
            })
            .map_err(|e| e.error.to_string())?;
    }

    let there = answered.iter().filter(|(_, by)| by.is_some()).map(|(api, _)| api.clone());
    let mut host = Host {
        hub: Hub::new(there.collect::<Vec<_>>()),
        setup,
        screen,
        controllers: Controllers::default(),
        controller_lines: BTreeMap::new(),
        answered,
        choices,
        processes: BTreeMap::new(),
        ending: Vec::new(),
        starts: BTreeMap::new(),
        stopped: BTreeMap::new(),
        handle,
        stop: events.get_signal(),
    };
    host.reconcile();
    let result = events.run(None, &mut host, |_| {}).map_err(|e| format!("the desktop ended the connection: {e}"));
    host.end_everything();
    // once more, so that the last keys go up; without a desktop there is nobody to tell
    let _ = events.dispatch(Duration::ZERO, &mut host);
    let _ = std::fs::remove_file(runtime.join("status.json"));
    result
}

/// What `inotify` says is only that something changed.
fn read_all(fd: &OwnedFd) {
    let mut block = [0; 4096];
    while matches!(rustix::io::read(fd, &mut block), Ok(1..)) {}
}

/// Hears of controllers that are plugged in. Their files are there a moment before this person may open them, which is one more change.
fn watch_controllers() -> Result<OwnedFd, String> {
    use inotify::{CreateFlags, WatchFlags};
    let fd = inotify::init(CreateFlags::NONBLOCK | CreateFlags::CLOEXEC).map_err(|e| e.to_string())?;
    inotify::add_watch(&fd, controllers::FILES, WatchFlags::CREATE | WatchFlags::ATTRIB)
        .map_err(|e| format!("{}: {e}", controllers::FILES))?;
    Ok(fd)
}

fn watch(setup: &Setup) -> Result<OwnedFd, String> {
    use inotify::{CreateFlags, WatchFlags};
    let fd = inotify::init(CreateFlags::NONBLOCK | CreateFlags::CLOEXEC).map_err(|e| e.to_string())?;
    let what = WatchFlags::CLOSE_WRITE
        | WatchFlags::MOVED_TO
        | WatchFlags::MOVED_FROM
        | WatchFlags::DELETE
        | WatchFlags::CREATE;
    // the folder and not the file: a file that is written anew is another file
    if let Some(folder) = setup.choices.as_deref().and_then(Path::parent) {
        inotify::add_watch(&fd, folder, what).map_err(|e| format!("{}: {e}", folder.display()))?;
        // extensions that the Store adds or removes; the folder is not there before the first one
        let _ = inotify::add_watch(&fd, &setup.extensions, what);
    }
    Ok(fd)
}

impl Host {
    fn installed(&self) -> BTreeMap<String, Result<Installed, String>> {
        if self.setup.choices.is_none() {
            let folder = self.setup.extensions.clone();
            let one = Manifest::read(&folder, true).map(|manifest| Installed { folder, manifest });
            return BTreeMap::from([(one.as_ref().map_or("?".into(), |i| i.manifest.id.clone()), one)]);
        }
        let entries = std::fs::read_dir(&self.setup.extensions).into_iter().flatten().flatten();
        let folders = entries.map(|e| e.path()).filter(|p| p.is_dir());
        folders
            .filter_map(|folder| {
                let name = folder.file_name()?.to_str()?.to_owned();
                Some((name, Manifest::read(&folder, false).map(|manifest| Installed { folder, manifest })))
            })
            .collect()
    }

    fn choice(&self, manifest: &Manifest) -> Choice {
        if self.setup.choices.is_none() {
            return Choice { on: true, allow: manifest.all().map(|(api, _)| api.to_owned()).collect() };
        }
        self.choices.of(&manifest.id)
    }

    /// Something was written: the choices, or what is installed.
    fn read_choices(&mut self) {
        let Some(file) = &self.setup.choices else { return };
        let new = Choices::read(file);
        if !new.enabled {
            log("extensions were switched off in Settings");
            self.stop.stop();
            return;
        }
        for (id, choice) in &self.choices.extensions {
            if choice.on && !new.of(id).on {
                self.stopped.remove(id);
                self.starts.remove(id);
            }
        }
        self.choices = new;
        self.reconcile();
    }

    /// Starts what should run, ends what should not, and passes on what each may do.
    fn reconcile(&mut self) {
        let installed = self.installed();
        for id in self.processes.keys().cloned().collect::<Vec<_>>() {
            let stays = matches!(installed.get(&id), Some(Ok(i)) if self.choice(&i.manifest).on);
            if !stays {
                self.end(&id);
            }
        }
        for (id, found) in installed {
            match found {
                Err(why) => {
                    if self.stopped.insert(id.clone(), why.clone()).as_ref() != Some(&why) {
                        log(&format!("{id}: {why}"));
                    }
                }
                Ok(found) => {
                    let choice = self.choice(&found.manifest);
                    if self.processes.contains_key(&id) {
                        let effects = self.hub.allow(&id, choice.allow);
                        self.carry_out(effects);
                    } else if choice.on && !self.stopped.contains_key(&id) {
                        self.start(&found, choice);
                    }
                }
            }
        }
        self.write_status();
    }

    fn start(&mut self, found: &Installed, choice: Choice) {
        let (m, id) = (&found.manifest, found.manifest.id.clone());
        let missing = m.needs.iter().find(|(api, version)| !self.answered.contains_key(&((*api).clone(), **version)));
        if let Some((api, version)) = missing {
            self.leave(&id, format!("It needs {api} version {version}, which this system does not have"));
            return;
        }
        let now = Instant::now();
        let starts = self.starts.entry(id.clone()).or_default();
        starts.retain(|t| now.duration_since(*t) < WITHIN);
        if starts.len() >= MOST_STARTS {
            self.leave(&id, format!("It stopped {MOST_STARTS} times in a minute"));
            return;
        }
        starts.push(now);
        match self.start_process(found) {
            Ok(process) => {
                log(&format!("{id}: started"));
                self.processes.insert(id, process);
                let effects = self.hub.started(m.clone(), choice.allow);
                self.carry_out(effects);
            }
            Err(why) => self.leave(&id, why),
        }
    }

    fn start_process(&mut self, found: &Installed) -> Result<Process, String> {
        let (m, id) = (&found.manifest, found.manifest.id.clone());
        let data = choices::folder("XDG_DATA_HOME", ".local/share").ok_or("there is no home folder")?;
        let state = choices::folder("XDG_STATE_HOME", ".local/state").ok_or("there is no home folder")?;
        let keeps = data.join("zohara/extensions").join(&id);
        let printed = state.join("zohara/extensions").join(format!("{id}.log"));
        let runner = Runner::start(&found.folder, &keeps, &m.run, &printed)?;
        let line = runner.line().map_err(|e| e.to_string())?;
        let source = self
            .handle
            .insert_source(Generic::new(line, Interest::READ, Mode::Level), move |_, _, host| Ok(host.listen_to(&id)));
        Ok(Process { runner, source: source.map_err(|e| e.error.to_string())? })
    }

    fn leave(&mut self, id: &str, why: String) {
        log(&format!("{id}: {why}"));
        self.stopped.insert(id.into(), why);
    }

    /// An extension wrote something.
    fn listen_to(&mut self, id: &str) -> PostAction {
        let Some(process) = self.processes.get_mut(id) else { return PostAction::Remove };
        let now = Instant::now();
        let (calls, closed) = match process.runner.hear(now) {
            Ok(heard) => heard,
            Err(fault) => {
                self.leave(id, fault);
                self.end_process(id);
                return PostAction::Remove;
            }
        };
        for call in calls {
            let effects = match call {
                Ok(call) => self.hub.call(id, call, now),
                Err(e) => vec![Effect::Tell(id.into(), Message::Refused { answer: 0, error: Error::invalid(e) })],
            };
            self.carry_out(effects);
        }
        if closed && self.processes.contains_key(id) {
            self.ended_by_itself(id);
            return PostAction::Remove;
        }
        PostAction::Continue
    }

    /// The line was closed from the other side: it ended, or crashed. Started again unless it does that all the time.
    fn ended_by_itself(&mut self, id: &str) {
        let Some(mut process) = self.processes.remove(id) else { return };
        let effects = self.hub.ended(id);
        self.carry_out(effects);
        // the line closes a moment before the process is gone
        let until = Instant::now() + Duration::from_millis(200);
        let mut status = process.runner.has_ended();
        while status.is_none() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
            status = process.runner.has_ended();
        }
        log(&format!("{id}: ended ({})", status.map_or("it closed its line".into(), |s| s.to_string())));
        self.ending.push(process.runner.end());
        if status.is_some_and(|s| s.success()) {
            self.leave(id, "It ended by itself".into());
        }
        // from the loop and not from here: this may be the source of the very process
        self.handle.insert_idle(Self::reconcile);
    }

    fn end(&mut self, id: &str) {
        log(&format!("{id}: switched off"));
        if let Some(process) = self.processes.get(id) {
            self.handle.remove(process.source);
        }
        self.end_process(id);
    }

    fn end_process(&mut self, id: &str) {
        let effects = self.hub.ended(id);
        self.carry_out(effects);
        if let Some(process) = self.processes.remove(id) {
            self.ending.push(process.runner.end());
        }
        self.write_status();
    }

    fn end_everything(&mut self) {
        for id in self.processes.keys().cloned().collect::<Vec<_>>() {
            self.end(&id);
        }
        while !self.ending.is_empty() {
            self.ending.retain_mut(|e| !e.is_over(Instant::now()));
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn listen_to_the_desktop(&mut self) {
        for heard in std::mem::take(&mut self.screen.heard) {
            let effects = match heard {
                Heard::Size(size) => self.hub.screen(size),
                Heard::Finger(id, finger) => self.hub.finger(&id, finger, Instant::now()),
            };
            self.carry_out(effects);
        }
    }

    fn look_for_controllers(&mut self) {
        for (number, said) in self.controllers.look() {
            let Some(line) = self.controllers.line(number) else { continue };
            let source = Generic::new(line, Interest::READ, Mode::Level);
            let heard = self.handle.insert_source(source, move |_, _, host| Ok(host.listen_to_controller(number)));
            match heard {
                Ok(token) => drop(self.controller_lines.insert(number, token)),
                Err(e) => log(&format!("a controller cannot be heard: {}", e.error)),
            }
            self.heard(said);
        }
    }

    fn listen_to_controller(&mut self, number: u32) -> PostAction {
        let (all, gone) = self.controllers.read(number);
        if gone {
            self.controller_lines.remove(&number);
        }
        all.into_iter().for_each(|said| self.heard(said));
        if gone { PostAction::Remove } else { PostAction::Continue }
    }

    fn heard(&mut self, said: Said) {
        let effects = self.hub.controller(said, Instant::now());
        self.carry_out(effects);
    }

    fn carry_out(&mut self, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::Show(id, controls) => self.screen.show(&id, controls),
                Effect::Key(code, down) => self.screen.key(code, down),
                Effect::Button(code, down) => self.screen.button(code, down),
                Effect::Move(by) => self.screen.move_pointer(by),
                Effect::Scroll(by) => self.screen.scroll(by),
                Effect::Controllers(wants) => {
                    self.controllers.want(wants);
                    if wants.is_some() {
                        // from the loop and not from here: whoever asked hears the answer first
                        self.handle.insert_idle(Self::look_for_controllers);
                    } else {
                        for token in std::mem::take(&mut self.controller_lines).into_values() {
                            self.handle.remove(token);
                        }
                    }
                }
                Effect::Tell(id, message) => {
                    let told = self.processes.get_mut(&id).map(|p| p.runner.tell(&message));
                    self.unless_fault(&id, told);
                }
            }
        }
    }

    fn unless_fault(&mut self, id: &str, result: Option<Result<(), String>>) {
        if let Some(Err(fault)) = result {
            self.leave(id, fault);
            self.end(id);
        }
    }

    fn often(&mut self) -> TimeoutAction {
        for id in self.processes.keys().cloned().collect::<Vec<_>>() {
            let sent = self.processes.get_mut(&id).map(|p| p.runner.send());
            self.unless_fault(&id, sent);
        }
        let now = Instant::now();
        self.ending.retain_mut(|e| !e.is_over(now));
        TimeoutAction::ToDuration(OFTEN)
    }

    /// For Settings to show. Written beside and moved, so that nobody reads half of it.
    fn write_status(&self) {
        let extensions: BTreeMap<&String, Value> =
            (self.stopped.iter().map(|(id, why)| (id, json!({"running": false, "why": why}))))
                .chain(self.processes.keys().map(|id| (id, json!({"running": true}))))
                .collect();
        let apis: BTreeMap<String, &Option<String>> =
            self.answered.iter().map(|((api, version), by)| (format!("{api}/{version}"), by)).collect();
        let status = json!({"format": 1, "extensions": extensions, "apis": apis});
        let written = runtime_folder().and_then(|folder| {
            let new = folder.join("status.new");
            std::fs::write(&new, status.to_string())
                .and_then(|()| std::fs::rename(&new, folder.join("status.json")))
                .map_err(|e| e.to_string())
        });
        if let Err(e) = written {
            log(&format!("could not write the status: {e}"));
        }
    }
}
