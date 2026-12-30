//! One extension's process: starting it, the lines both ways, what it prints, and its end.

use std::io::{ErrorKind, Read, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use zohara_extension_protocol::{Call, LONGEST_LINE, Message};

use crate::sandbox;

/// What may wait for an extension that does not listen.
const MOST_WAITING: usize = 256 * 1024;
const MOST_CALLS_A_SECOND: u32 = 2000;
const MOST_PRINTED: usize = 256 * 1024;
/// How long it has to end by itself.
const GRACE: Duration = Duration::from_millis(500);

pub struct Runner {
    child: Child,
    line: UnixStream,
    unread: Vec<u8>,
    unsent: Vec<u8>,
    calls: (Instant, u32),
}

/// Something an extension did that it is stopped for.
pub type Fault = String;

impl Runner {
    /// `folder` is the extension's own, `keeps` the one it may write to.
    pub fn start(folder: &Path, keeps: &Path, run: &str, log: &Path) -> Result<Self, String> {
        let bwrap = sandbox::program().ok_or("bubblewrap is not installed, and nothing is started without it")?;
        for made in [Some(keeps), log.parent()].into_iter().flatten() {
            std::fs::create_dir_all(made).map_err(|e| format!("{}: {e}", made.display()))?;
        }
        let (line, theirs) = UnixStream::pair().map_err(|e| e.to_string())?;
        line.set_nonblocking(true).map_err(|e| e.to_string())?;
        let theirs = OwnedFd::from(theirs);
        let mut command = Command::new(bwrap);
        command.args(sandbox::arguments(Path::new("/"), folder, keeps, run, std::env::var_os("LANG")));
        command.env_clear().stdin(theirs.try_clone().map_err(|e| e.to_string())?).stdout(theirs).stderr(Stdio::piped());
        let mut child = command.spawn().map_err(|e| format!("bubblewrap did not start: {e}"))?;
        if let (Some(printed), Ok(log)) = (child.stderr.take(), std::fs::File::create(log)) {
            std::thread::spawn(move || keep_what_it_prints(printed, log));
        }
        let calls = (Instant::now(), 0);
        Ok(Self { child, line, unread: Vec::new(), unsent: Vec::new(), calls })
    }

    /// For the event loop, to wait on.
    pub fn line(&self) -> std::io::Result<UnixStream> {
        self.line.try_clone()
    }

    pub fn tell(&mut self, message: &Message) -> Result<(), Fault> {
        serde_json::to_writer(&mut self.unsent, message).map_err(|e| e.to_string())?;
        self.unsent.push(b'\n');
        self.send()
    }

    /// Sends what waits, as far as the extension takes it.
    pub fn send(&mut self) -> Result<(), Fault> {
        while !self.unsent.is_empty() {
            match self.line.write(&self.unsent) {
                Ok(n) => drop(self.unsent.drain(..n)),
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) if e.kind() == ErrorKind::WouldBlock && self.unsent.len() > MOST_WAITING => {
                    return Err("It stopped answering".into());
                }
                // a closed line shows when it is read
                Err(_) => break,
            }
        }
        Ok(())
    }

    /// The calls that have arrived; the second value is whether the line was closed.
    pub fn hear(&mut self, now: Instant) -> Result<(Vec<Result<Call, String>>, bool), Fault> {
        let mut block = [0; 16 * 1024];
        let closed = match self.line.read(&mut block) {
            Ok(0) => true,
            Ok(n) => {
                self.unread.extend_from_slice(&block[..n]);
                false
            }
            Err(e) => !matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted),
        };
        let mut calls = Vec::new();
        while let Some(end) = self.unread.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.unread.drain(..=end).collect();
            if !line.trim_ascii().is_empty() {
                calls.push(serde_json::from_slice(&line).map_err(|e| format!("this line is not a call: {e}")));
            }
        }
        if self.unread.len() > LONGEST_LINE {
            return Err("It sent a line without an end".into());
        }
        if now.duration_since(self.calls.0) >= Duration::from_secs(1) {
            self.calls = (now, 0);
        }
        self.calls.1 += calls.len() as u32;
        if self.calls.1 > MOST_CALLS_A_SECOND {
            return Err(format!("It made more than {MOST_CALLS_A_SECOND} calls in a second"));
        }
        Ok((calls, closed))
    }

    pub fn has_ended(&mut self) -> Option<ExitStatus> {
        self.child.try_wait().ok().flatten()
    }

    /// Closes the line, which tells it to end.
    pub fn end(self) -> Ending {
        let _ = self.line.shutdown(std::net::Shutdown::Both);
        Ending { child: self.child, until: Instant::now() + GRACE }
    }
}

/// A process that was told to end.
pub struct Ending {
    child: Child,
    until: Instant,
}

impl Ending {
    /// Whether it is gone. Once its time is over it is made to.
    pub fn is_over(&mut self, now: Instant) -> bool {
        if !matches!(self.child.try_wait(), Ok(None)) {
            return true;
        }
        if now >= self.until {
            // the sandbox goes, and everything in it with it
            let _ = self.child.kill();
            let _ = self.child.wait();
            return true;
        }
        false
    }
}

fn keep_what_it_prints(mut printed: impl Read, mut log: std::fs::File) {
    let (mut block, mut left) = ([0; 4096], MOST_PRINTED);
    while let Ok(n @ 1..) = printed.read(&mut block) {
        // read on when the log is full: a full pipe would stop the extension
        let kept = n.min(left);
        let _ = log.write_all(&block[..kept]);
        left -= kept;
    }
}
