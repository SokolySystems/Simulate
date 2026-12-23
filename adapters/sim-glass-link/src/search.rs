//! Looking for hosts nearby.

use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tracing::warn;

use crate::protocol::Protocol;
use crate::station::greet;
use crate::wire::Hello;

/// How many addresses are tried at a time.
const AT_A_TIME: usize = 32;
/// How long an address has to answer, which on one network takes milliseconds.
const PATIENCE: Duration = Duration::from_millis(400);
/// Reserved for documentation: nothing is there, and nothing is sent to it.
const NOWHERE: SocketAddr = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(192, 0, 2, 1)), 9);

/// A host that answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Where it is.
    pub address: SocketAddr,
    /// What it calls itself.
    pub name: String,
    /// The name of the panel it has.
    pub panel: String,
    /// The form of that panel's states and actions.
    pub version: u32,
}

impl Found {
    /// Whether a station of `protocol` can show its panel.
    #[must_use]
    pub fn speaks(&self, protocol: Protocol) -> bool {
        self.panel == protocol.panel() && self.version == protocol.version()
    }
}

/// Asks the devices of the private network this one is on, and this one itself, whether
/// they are hosts, of any panel, and sends those that are as they answer. The other end hangs up when all
/// have been asked.
#[must_use]
pub fn search(port: u16) -> Receiver<Found> {
    let mut candidates = vec![Ipv4Addr::LOCALHOST];
    candidates.extend(own_address().map(neighbours).unwrap_or_default());
    // The nearest ones are taken from the end.
    candidates.reverse();
    let candidates = Arc::new(Mutex::new(candidates));
    let (tell, found) = channel();
    for _ in 0..AT_A_TIME {
        let (candidates, tell) = (Arc::clone(&candidates), tell.clone());
        let asking = std::thread::Builder::new()
            .name("glass link search".to_owned())
            .spawn(move || ask(&candidates, port, &tell));
        if let Err(error) = asking {
            warn!(%error, "looking for simulators with fewer threads");
            break;
        }
    }
    found
}

fn ask(candidates: &Mutex<Vec<Ipv4Addr>>, port: u16, tell: &Sender<Found>) {
    let next = || {
        candidates
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop()
    };
    while let Some(ip) = next() {
        let address = SocketAddr::new(ip.into(), port);
        let Ok((_, welcome)) = greet(address, PATIENCE, &Hello::new(None)) else {
            continue;
        };
        let found = Found {
            address,
            name: welcome.name,
            panel: welcome.has.panel,
            version: welcome.has.version,
        };
        if tell.send(found).is_err() {
            return;
        }
    }
}

/// The address this device has on its network, which choosing a way to anywhere tells.
fn own_address() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect(NOWHERE).ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(own) => Some(own),
        IpAddr::V6(_) => None,
    }
}

/// The other addresses that differ from `own` in the last number, on a private network;
/// nobody else's devices are asked.
pub(crate) fn neighbours(own: Ipv4Addr) -> Vec<Ipv4Addr> {
    if !own.is_private() && !own.is_link_local() {
        return Vec::new();
    }
    let [a, b, c, d] = own.octets();
    let mut last: Vec<u8> = (1..=254).filter(|last| *last != d).collect();
    last.sort_by_key(|last| last.abs_diff(d));
    last.into_iter()
        .map(|last| Ipv4Addr::new(a, b, c, last))
        .collect()
}
