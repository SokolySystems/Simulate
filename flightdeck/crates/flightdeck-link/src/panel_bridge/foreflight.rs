//! Zero-setup ForeFlight UDP `:63093` presence listener for [`super::PanelBridgeServer`].
//!
//! ForeFlight (and compatible EFBs) broadcast `{"App":"ForeFlight","GDL90":{"port":4000}}` to
//! `255.255.255.255:63093` every ~5 seconds while foregrounded on Wi-Fi. Binding a non-blocking
//! `:63093` UDP listener lets `PanelBridgeServer` discover the EFB's IP and stream full-rate
//! GDL-90 telemetry back without manual `--gdl90-target` setup.

use std::io::ErrorKind;
use std::net::{SocketAddr, UdpSocket};

use serde_json::Value;

use super::DEFAULT_GDL90_PORT;

/// Time-to-live (ms) before a silent ForeFlight `:63093` peer expires.
pub const FOREFLIGHT_PEER_TTL_MS: u64 = 20_000;

const MAX_FOREFLIGHT_PEERS: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ForeFlightPeer {
    addr: SocketAddr,
    last_seen_ms: u64,
}

/// Parses an EFB `:63093` presence beacon JSON datagram and returns the requested GDL-90 port.
///
/// Rejects self-echoes (`"App": "Simulate"`) and non-EFB payloads without a valid GDL-90 port.
#[must_use]
pub fn parse_foreflight_presence_beacon(bytes: &[u8]) -> Option<u16> {
    let text = core::str::from_utf8(bytes).ok()?.trim();
    if text.is_empty() || !text.starts_with('{') {
        return None;
    }
    let root: Value = serde_json::from_str(text).ok()?;
    let app = root.get("App")?.as_str()?.trim();
    if app.is_empty() || app.eq_ignore_ascii_case("Simulate") {
        return None;
    }
    let explicit_port = root
        .get("GDL90")
        .and_then(|g| g.get("port"))
        .and_then(Value::as_u64)
        .and_then(|p| u16::try_from(p).ok())
        .filter(|&p| p != 0);
    if explicit_port.is_some() {
        return explicit_port;
    }
    app.eq_ignore_ascii_case("ForeFlight")
        .then_some(DEFAULT_GDL90_PORT)
}

/// Tracks LAN EFBs advertising their GDL-90 receive port over UDP `:63093`.
pub struct ForeFlightPeerDiscovery {
    socket: Option<UdpSocket>,
    peers: Vec<ForeFlightPeer>,
}

impl ForeFlightPeerDiscovery {
    /// Attempts to bind a non-blocking UDP listener on `bind_addr`, degrading gracefully to
    /// inactive (`socket: None`) if another local process already holds the port.
    #[must_use]
    pub fn bind(bind_addr: Option<SocketAddr>) -> Self {
        let socket = bind_addr.and_then(|addr| {
            let sock = UdpSocket::bind(addr).ok()?;
            sock.set_nonblocking(true).ok()?;
            Some(sock)
        });
        Self {
            socket,
            peers: Vec::new(),
        }
    }

    /// Actual bound UDP discovery socket address, when active.
    #[must_use]
    pub fn local_addr(&self) -> Option<SocketAddr> {
        self.socket.as_ref().and_then(|s| s.local_addr().ok())
    }

    /// Drains pending presence beacons, updates peer timestamps, and evicts stale peers.
    pub fn poll(&mut self, now_ms: u64) {
        if let Some(ref sock) = self.socket {
            let mut buf = [0u8; 1_024];
            loop {
                match sock.recv_from(&mut buf) {
                    Ok((len, src)) => {
                        let payload = buf.get(..len).unwrap_or(&[]);
                        if let Some(gdl90_port) = parse_foreflight_presence_beacon(payload) {
                            let peer_addr = SocketAddr::new(src.ip(), gdl90_port);
                            upsert_peer(&mut self.peers, peer_addr, now_ms);
                        }
                    }
                    Err(err) if err.kind() == ErrorKind::WouldBlock => break,
                    Err(_) => break,
                }
            }
        }
        self.peers
            .retain(|peer| now_ms.saturating_sub(peer.last_seen_ms) <= FOREFLIGHT_PEER_TTL_MS);
    }

    /// Iterator over live discovered `(peer_ip, gdl90_port)` unicast destinations.
    pub fn peers(&self) -> impl Iterator<Item = SocketAddr> + '_ {
        self.peers.iter().map(|peer| peer.addr)
    }

    /// Count of live discovered ForeFlight / EFB `:63093` peers.
    #[must_use]
    pub fn peer_count(&self) -> usize {
        self.peers.len()
    }

    /// Whether at least one live ForeFlight / EFB `:63093` peer is present.
    #[must_use]
    pub fn has_peers(&self) -> bool {
        !self.peers.is_empty()
    }
}

fn upsert_peer(peers: &mut Vec<ForeFlightPeer>, addr: SocketAddr, now_ms: u64) {
    if let Some(existing) = peers.iter_mut().find(|peer| peer.addr == addr) {
        existing.last_seen_ms = now_ms;
        return;
    }
    if peers.len() >= MAX_FOREFLIGHT_PEERS
        && let Some((oldest_idx, _)) = peers
            .iter()
            .enumerate()
            .min_by_key(|(_, peer)| peer.last_seen_ms)
    {
        peers.swap_remove(oldest_idx);
    }
    peers.push(ForeFlightPeer {
        addr,
        last_seen_ms: now_ms,
    });
}
