//! The line on which Zohara's own desktop says that a key went down or up, for the sounds of keys. It says no more than that and whether it
//! was Space, Enter or another key; which one is known only to the desktop. It says nothing while a password is typed or the screen is
//! locked, and nothing at all unless it was asked to.
//!
//! The desktop makes this line when it starts the host itself, and puts it on standard output: there is no name by which another program
//! could find it. Other desktops have nothing like it. They tell a program either nothing of the keys or every single one, and the second is
//! what this project does not do.

use std::os::fd::AsFd;
use std::os::unix::net::UnixDatagram;

use zohara_extension_protocol::key_sounds::Beat;

/// What `api.json` calls it.
pub const PART: &str = "zohara-key-line";

pub struct KeyLine {
    socket: UnixDatagram,
    listening: bool,
}

impl KeyLine {
    /// The one this program was started with.
    pub fn given() -> Option<Self> {
        if std::env::var_os("ZOHARA_KEY_LINE")? != "stdout" {
            return None;
        }
        let socket = UnixDatagram::from(std::io::stdout().as_fd().try_clone_to_owned().ok()?);
        // fails for anything that is no such line
        socket.peer_addr().ok()?;
        socket.set_nonblocking(true).ok()?;
        Some(Self { socket, listening: false })
    }

    /// For the event loop, to wait on.
    pub fn socket(&self) -> std::io::Result<UnixDatagram> {
        self.socket.try_clone()
    }

    pub fn listen(&mut self, yes: bool) {
        if self.listening != yes && self.socket.send(if yes { b"listen" } else { b"stop" }).is_ok() {
            self.listening = yes;
        }
    }

    /// What was said since the last time; `None` once nobody is at the other end.
    pub fn hear(&self) -> Option<Vec<Beat>> {
        let (mut heard, mut line) = (Vec::new(), [0; 16]);
        loop {
            match self.socket.recv(&mut line) {
                Ok(0) => return None,
                Ok(n) => heard.extend(Beat::read(&line[..n])),
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return Some(heard),
                Err(_) => return None,
            }
        }
    }
}
