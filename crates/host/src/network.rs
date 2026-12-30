//! The connections of `network/1`. The host makes them and does the encryption, so an extension reaches the servers it named and nothing
//! else: the certificate has to be made out to that name, and the address has to be on the internet and not in the house.
//!
//! Each connection has a thread of its own. What an extension sends goes to it through a pair of sockets, and closing that is what ends it.

use std::collections::BTreeMap;
use std::io::{ErrorKind, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, ToSocketAddrs};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use calloop::channel::{Channel, Sender, channel};
use rustix::event::{PollFd, PollFlags, poll};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, ServerName};
use rustls::{ClientConfig, ClientConnection, RootCertStore};
use zohara_extension_protocol::network::host;

/// Whom the system trusts, as every other program here uses it.
const TRUSTED: &str = "/etc/ssl/certs/ca-certificates.crt";
const PATIENCE: Duration = Duration::from_secs(10);
const BLOCK: usize = 8 * 1024;
/// A pause after each block, so that no server can send faster than an extension reads: about 400 KB a second.
const PAUSE: Duration = Duration::from_millis(20);

/// For tests: every connection goes to this address, and this certificate is trusted.
#[derive(Debug, Clone)]
pub struct StandIn {
    pub address: SocketAddr,
    pub certificate: PathBuf,
}

/// What became of a connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum What {
    Opened,
    Data(Vec<u8>),
    /// With the reason, unless the server simply ended it.
    Closed(Option<String>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct News {
    pub extension: String,
    pub link: String,
    pub what: What,
    number: u64,
}

struct Link {
    number: u64,
    /// None when it could not even be tried; the news of that is still on its way.
    line: Option<UnixStream>,
}

pub struct Network {
    links: BTreeMap<(String, String), Link>,
    /// Counts connections, so that the last words of one are not taken for those of the next with the same name.
    number: u64,
    to: Sender<News>,
    stand_in: Option<StandIn>,
    /// Read when the first connection is made; most people have no extension that needs it.
    config: Option<Arc<ClientConfig>>,
}

impl Network {
    pub fn new(stand_in: Option<StandIn>) -> (Self, Channel<News>) {
        let (to, from) = channel();
        (Self { links: BTreeMap::new(), number: 0, to, stand_in, config: None }, from)
    }

    fn config(&mut self) -> Result<Arc<ClientConfig>, String> {
        if let Some(config) = &self.config {
            return Ok(config.clone());
        }
        let file = self.stand_in.as_ref().map_or(Path::new(TRUSTED), |s| &s.certificate);
        let failed = |e: &dyn std::fmt::Display| format!("{}: {e}", file.display());
        let mut trusted = RootCertStore::empty();
        trusted.add_parsable_certificates(
            CertificateDer::pem_file_iter(file).map_err(|e| failed(&e))?.filter_map(Result::ok),
        );
        if trusted.is_empty() {
            return Err(failed(&"there are no certificates in it"));
        }
        let config = ClientConfig::builder_with_provider(Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
            .with_safe_default_protocol_versions()
            .map_err(|e| e.to_string())?
            .with_root_certificates(trusted)
            .with_no_client_auth();
        Ok(self.config.insert(Arc::new(config)).clone())
    }

    /// Begins to connect. How it went is told later.
    pub fn open(&mut self, extension: &str, link: &str, to: &str) {
        self.number += 1;
        let number = self.number;
        let line = match self.start(extension, link, to, number) {
            Ok(line) => Some(line),
            Err(why) => {
                self.tell(extension, link, number, What::Closed(Some(why)));
                None
            }
        };
        self.links.insert((extension.into(), link.into()), Link { number, line });
    }

    fn start(&mut self, extension: &str, link: &str, to: &str, number: u64) -> Result<UnixStream, String> {
        let config = self.config()?;
        let (name, port) = host(to).ok_or("this is not the name of a server")?;
        let (line, theirs) = UnixStream::pair().map_err(|e| e.to_string())?;
        line.set_nonblocking(true).map_err(|e| e.to_string())?;
        theirs.set_nonblocking(true).map_err(|e| e.to_string())?;
        let (name, tell, stand_in) = (name.to_owned(), self.to.clone(), self.stand_in.as_ref().map(|s| s.address));
        let (extension, link) = (extension.to_owned(), link.to_owned());
        let news =
            move |what| tell.send(News { extension: extension.clone(), link: link.clone(), what, number }).is_ok();
        std::thread::Builder::new()
            .name("network".into())
            .spawn(move || {
                let result = connect(&name, port, stand_in, config).and_then(|(tcp, tls)| {
                    news(What::Opened);
                    carry(tcp, tls, theirs, &news)
                });
                news(What::Closed(result.err()));
            })
            .map_err(|e| e.to_string())?;
        Ok(line)
    }

    fn tell(&self, extension: &str, link: &str, number: u64, what: What) {
        let _ = self.to.send(News { extension: extension.into(), link: link.into(), what, number });
    }

    /// Whether this is about a connection that is still wanted. The last news of one ends it.
    pub fn is_wanted(&mut self, news: &News) -> bool {
        let key = (news.extension.clone(), news.link.clone());
        let wanted = self.links.get(&key).is_some_and(|l| l.number == news.number);
        if wanted && matches!(news.what, What::Closed(_)) {
            self.links.remove(&key);
        }
        wanted
    }

    pub fn send(&mut self, extension: &str, link: &str, data: &[u8]) {
        let key = (extension.to_owned(), link.to_owned());
        let Some(Link { number, line: Some(line) }) = self.links.get_mut(&key) else { return };
        // what does not fit into the line would be lost in the middle of a sentence: better to end it and say so
        if !matches!(line.write(data), Ok(n) if n == data.len()) {
            let number = *number;
            let _ = line.shutdown(std::net::Shutdown::Both);
            self.tell(extension, link, number, What::Closed(Some("the server does not take what is sent".into())));
        }
    }

    pub fn close(&mut self, extension: &str, link: &str) {
        self.links.remove(&(extension.to_owned(), link.to_owned()));
    }
}

/// Whether an address is on the internet, and not this computer or something else in the house: a name can point anywhere.
fn is_public(address: IpAddr) -> bool {
    let v4 = |a: Ipv4Addr| {
        let [first, second, ..] = a.octets();
        !(a.is_private()
            || a.is_loopback()
            || a.is_link_local()
            || a.is_multicast()
            || a.is_broadcast()
            || a.is_documentation()
            || first == 0
            || first >= 240
            || (first == 100 && (64..128).contains(&second)))
    };
    match address {
        IpAddr::V4(a) => v4(a),
        IpAddr::V6(a) => match a.to_ipv4() {
            // also the ones that are an older address in a newer form
            Some(older) => v4(older),
            None => !(a.is_loopback() || a.is_multicast() || a.is_unique_local() || a.is_unicast_link_local()),
        },
    }
}

fn connect(
    name: &str,
    port: u16,
    stand_in: Option<SocketAddr>,
    config: Arc<ClientConfig>,
) -> Result<(TcpStream, ClientConnection), String> {
    let addresses: Vec<SocketAddr> = match stand_in {
        Some(address) => vec![address],
        None => {
            let found = (name, port).to_socket_addrs().map_err(|_| format!("{name} was not found"))?;
            found.filter(|a| is_public(a.ip())).take(4).collect()
        }
    };
    if addresses.is_empty() {
        return Err(format!("{name} is not on the internet"));
    }
    let tcp = addresses.iter().find_map(|a| TcpStream::connect_timeout(a, PATIENCE).ok());
    let mut tcp = tcp.ok_or_else(|| format!("{name} does not answer"))?;
    let failed = |e: std::io::Error| format!("no safe connection to {name}: {e}");
    tcp.set_read_timeout(Some(PATIENCE)).map_err(failed)?;
    tcp.set_write_timeout(Some(PATIENCE)).map_err(failed)?;
    let server = ServerName::try_from(name.to_owned()).map_err(|e| e.to_string())?;
    let mut tls = ClientConnection::new(config, server).map_err(|e| e.to_string())?;
    while tls.is_handshaking() {
        tls.complete_io(&mut tcp).map_err(failed)?;
    }
    tcp.set_nonblocking(true).map_err(failed)?;
    Ok((tcp, tls))
}

/// Carries what comes and goes until either side ends it.
fn carry(
    mut tcp: TcpStream,
    mut tls: ClientConnection,
    mut line: UnixStream,
    news: &impl Fn(What) -> bool,
) -> Result<(), String> {
    let lost = |e: std::io::Error| format!("the connection was lost: {e}");
    let mut block = [0; BLOCK];
    loop {
        // everything that has arrived is passed on before waiting for more
        loop {
            match tls.reader().read(&mut block) {
                Ok(0) => return Ok(()),
                Ok(n) => {
                    if !news(What::Data(block[..n].to_vec())) {
                        return Ok(());
                    }
                    std::thread::sleep(PAUSE);
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                // many servers just hang up
                Err(e) if e.kind() == ErrorKind::UnexpectedEof => return Ok(()),
                Err(e) => return Err(lost(e)),
            }
        }
        while tls.wants_write() {
            match tls.write_tls(&mut tcp) {
                Ok(_) => {}
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Err(lost(e)),
            }
        }
        let full = tls.wants_write();
        let from_server = if full { PollFlags::IN | PollFlags::OUT } else { PollFlags::IN };
        // while the server takes nothing, nothing more is taken from the extension; that it closed the line shows all the same
        let from_line = if full { PollFlags::empty() } else { PollFlags::IN };
        let (server, extension) = {
            let mut both = [PollFd::new(&tcp, from_server), PollFd::new(&line, from_line)];
            match poll(&mut both, None) {
                Ok(_) | Err(rustix::io::Errno::INTR) => (both[0].revents(), both[1].revents()),
                Err(e) => return Err(lost(e.into())),
            }
        };
        if full && extension.contains(PollFlags::HUP) {
            return Ok(());
        }
        if !full && !extension.is_empty() {
            match line.read(&mut block) {
                Ok(0) => {
                    tls.send_close_notify();
                    let _ = tls.write_tls(&mut tcp);
                    return Ok(());
                }
                Ok(n) => tls.writer().write_all(&block[..n]).map_err(lost)?,
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {}
                Err(_) => return Ok(()),
            }
        }
        if server.intersects(PollFlags::IN | PollFlags::HUP | PollFlags::ERR) {
            match tls.read_tls(&mut tcp) {
                Ok(_) => {
                    tls.process_new_packets().map_err(|e| format!("the server does not make sense: {e}"))?;
                }
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {}
                Err(e) => return Err(lost(e)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_internet() {
        for house in [
            "127.0.0.1",
            "0.0.0.0",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "224.0.0.1",
            "255.255.255.255",
            "::",
            "::1",
            "fe80::1",
            "fd00::1",
            "ff02::1",
            "::ffff:192.168.1.1",
            "::ffff:127.0.0.1",
        ] {
            assert!(!is_public(house.parse().unwrap()), "{house}");
        }
        for internet in ["1.1.1.1", "93.184.215.14", "100.128.0.1", "2606:4700:4700::1111"] {
            assert!(is_public(internet.parse().unwrap()), "{internet}");
        }
    }

    #[test]
    fn a_connection_that_cannot_be_made_says_so_once() {
        let nowhere = StandIn { address: "127.0.0.1:1".parse().unwrap(), certificate: "/nowhere".into() };
        let (mut network, from) = Network::new(Some(nowhere));
        network.open("a.b", "one", "example.org");
        let news = from.try_recv().unwrap();
        assert!(matches!(&news.what, What::Closed(Some(why)) if why.contains("/nowhere")), "{news:?}");
        assert!(network.is_wanted(&news) && !network.is_wanted(&news));
    }

    #[test]
    fn news_of_a_closed_connection_are_not_of_the_next() {
        let nowhere = StandIn { address: "127.0.0.1:1".parse().unwrap(), certificate: "/nowhere".into() };
        let (mut network, from) = Network::new(Some(nowhere));
        network.open("a.b", "one", "example.org");
        network.close("a.b", "one");
        network.open("a.b", "one", "example.org");
        let (first, second) = (from.try_recv().unwrap(), from.try_recv().unwrap());
        assert!(!network.is_wanted(&first) && network.is_wanted(&second));
    }
}
