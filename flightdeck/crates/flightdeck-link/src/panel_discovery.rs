//! Cross-platform LAN Wi-Fi discovery (`UDP :63093`) for external simulator EFB panels.
//!
//! Works identically across native (iPadOS, visionOS, macOS, Android, Linux, Windows) and `wasm32`
//! targets: JSON beacon encoding/parsing, sender IP normalization, deduplication, deterministic
//! sorting, and stale-TTL pruning all live in one Rust module, with an optional non-blocking
//! [`PanelDiscoveryListener`] UDP receiver on native targets.

use crate::connext::plan::json_escape;
use std::collections::BTreeMap;

/// Default Connext virtual panel TCP port advertised on the local subnet.
pub const DEFAULT_CONNEXT_TCP_PORT: u16 = 4_500;
/// Default GDL-90 UDP receiver port on connected EFB clients.
pub const DEFAULT_GDL90_PORT: u16 = 4_000;
/// ForeFlight-compatible UDP discovery beacon port.
pub const DISCOVERY_BEACON_PORT: u16 = 63_093;
/// Protocol identifier advertised in discovery beacons.
pub const PANEL_DISCOVERY_PROTOCOL: &str = "simulate-panel-v1";
/// Default stale timeout (milliseconds) before an inactive simulator beacon is pruned.
pub const DEFAULT_STALE_TIMEOUT_MS: u64 = 12_000;

/// Decoded LAN discovery announcement emitted by a simulator virtual panel bridge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscoveredPanelBeacon {
    /// Application identifier (`"Simulate"`).
    pub app: String,
    /// Protocol identifier (`"simulate-panel-v1"`).
    pub protocol: String,
    /// Host display name advertised by the simulator machine.
    pub host: String,
    /// Currently selected simulator aircraft label.
    pub vehicle: String,
    /// Bound Connext virtual panel TCP port.
    pub connext_port: u16,
    /// Expected GDL-90 UDP target port.
    pub gdl90_port: u16,
    /// TCP port where a device gives the pairing code, or 0 where no code is asked for.
    pub pairing_port: u16,
    /// Number of currently attached EFB TCP clients.
    pub clients: usize,
}

/// Discovered simulator endpoint tracked in [`PanelDiscoveryRegistry`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscoveredPanelEndpoint {
    /// Stable deduplication key (`"<address>:<connext_port>"`).
    pub id: String,
    /// Normalized reachable IPv4/IPv6 host string (brackets, `%iface`, and `::ffff:` stripped).
    pub address: String,
    /// Application identifier (`"Simulate"`).
    pub app: String,
    /// Protocol identifier (`"simulate-panel-v1"`).
    pub protocol: String,
    /// Host display name advertised by the simulator machine.
    pub host: String,
    /// Currently selected simulator aircraft label.
    pub vehicle: String,
    /// Bound Connext virtual panel TCP port.
    pub connext_port: u16,
    /// Expected GDL-90 UDP target port.
    pub gdl90_port: u16,
    /// TCP port where a device gives the pairing code, or 0 where no code is asked for.
    pub pairing_port: u16,
    /// Number of currently attached EFB TCP clients.
    pub clients: usize,
    /// Monotonic last-seen timestamp in milliseconds.
    pub last_seen_ms: u64,
}

/// Encodes a compact JSON UDP `:63093` discovery beacon for external EFB auto-discovery.
#[must_use]
pub fn encode_discovery_beacon(
    host: &str,
    vehicle: &str,
    connext_port: u16,
    gdl90_port: u16,
    pairing_port: u16,
    clients: usize,
) -> Vec<u8> {
    let clean_host = sanitize_json_field(host, "Simulate");
    let clean_vehicle = sanitize_json_field(vehicle, "Aircraft");
    format!(
        "{{\"App\":\"Simulate\",\"Protocol\":\"{PANEL_DISCOVERY_PROTOCOL}\",\"Host\":\"{clean_host}\",\"Vehicle\":\"{clean_vehicle}\",\"Connext\":{{\"port\":{connext_port}}},\"GDL90\":{{\"port\":{gdl90_port}}},\"Pairing\":{{\"port\":{pairing_port}}},\"Clients\":{clients}}}"
    )
    .into_bytes()
}

/// External ForeFlight-protocol protocol string assigned to non-Connext simulator beacons.
pub const EXTERNAL_SIM_DISCOVERY_PROTOCOL: &str = "foreflight-sim-v1";

const KNOWN_EXTERNAL_SIM_APPS: [&str; 11] = [
    "X-Plane",
    "X-Plane 11",
    "X-Plane 12",
    "MSFS",
    "FlightEvents",
    "FS2FF",
    "SimBridge",
    "Prepar3D",
    "FSX",
    "DCS",
    "Condor",
];

/// Parses a JSON discovery beacon produced by [`encode_discovery_beacon`] or a compatible external
/// flight simulator advertising GDL-90 (`:4000`).
#[must_use]
pub fn parse_discovery_beacon(bytes: &[u8]) -> Option<DiscoveredPanelBeacon> {
    let text = core::str::from_utf8(bytes).ok()?.trim();
    if !text.starts_with('{') || !text.ends_with('}') {
        return None;
    }
    let app = extract_json_str(text, "\"App\":\"")?;
    let is_simulate = app == "Simulate";
    let is_known_sim = KNOWN_EXTERNAL_SIM_APPS
        .iter()
        .any(|known| app.eq_ignore_ascii_case(known));
    if !is_simulate && !is_known_sim {
        return None;
    }
    let gdl90_port_opt = extract_section_port(text, "\"GDL90\":");
    let connext_port = if is_simulate {
        extract_section_port(text, "\"Connext\":")?
    } else {
        extract_section_port(text, "\"Connext\":").unwrap_or(0)
    };
    if !is_simulate && connext_port == 0 && gdl90_port_opt.is_none() {
        return None;
    }
    let default_proto = if is_simulate {
        PANEL_DISCOVERY_PROTOCOL
    } else {
        EXTERNAL_SIM_DISCOVERY_PROTOCOL
    };
    let protocol =
        extract_json_str(text, "\"Protocol\":\"").unwrap_or_else(|| default_proto.to_owned());
    let host = extract_json_str(text, "\"Host\":\"").unwrap_or_else(|| app.clone());
    let default_vehicle = if is_simulate {
        "Aircraft"
    } else {
        "External Sim"
    };
    let vehicle =
        extract_json_str(text, "\"Vehicle\":\"").unwrap_or_else(|| default_vehicle.to_owned());
    let gdl90_port = gdl90_port_opt.unwrap_or(DEFAULT_GDL90_PORT);
    let pairing_port = extract_section_port(text, "\"Pairing\":").unwrap_or(0);
    let clients = extract_uint(text, "\"Clients\":").unwrap_or(0) as usize;
    Some(DiscoveredPanelBeacon {
        app,
        protocol,
        host,
        vehicle,
        connext_port,
        gdl90_port,
        pairing_port,
        clients,
    })
}

/// Normalizes a raw UDP peer address (`"::ffff:192.168.1.24%en0"` -> `"192.168.1.24"`).
#[must_use]
pub fn normalize_sender_address(raw: &str) -> Option<String> {
    let mut cleaned = raw.trim();
    if cleaned.starts_with('[')
        && cleaned.ends_with(']')
        && let Some(inner) = cleaned.strip_prefix('[').and_then(|s| s.strip_suffix(']'))
    {
        cleaned = inner;
    }
    if let Some((addr, _zone)) = cleaned.split_once('%') {
        cleaned = addr;
    }
    if let Some(ipv4) = cleaned
        .strip_prefix("::ffff:")
        .or_else(|| cleaned.strip_prefix("::FFFF:"))
    {
        cleaned = ipv4;
    }
    if cleaned.is_empty() || cleaned == "0.0.0.0" || cleaned == "::" {
        return None;
    }
    Some(cleaned.to_owned())
}

/// Cross-platform registry of discovered simulator virtual panels with TTL aging.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PanelDiscoveryRegistry {
    entries: BTreeMap<String, DiscoveredPanelEndpoint>,
    stale_timeout_ms: u64,
}

impl Default for PanelDiscoveryRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl PanelDiscoveryRegistry {
    /// Creates an empty registry using [`DEFAULT_STALE_TIMEOUT_MS`].
    #[must_use]
    pub const fn new() -> Self {
        Self::with_stale_timeout_ms(DEFAULT_STALE_TIMEOUT_MS)
    }

    /// Creates an empty registry with an explicit stale timeout in milliseconds.
    #[must_use]
    pub const fn with_stale_timeout_ms(stale_timeout_ms: u64) -> Self {
        Self {
            entries: BTreeMap::new(),
            stale_timeout_ms,
        }
    }

    /// Parses a discovery datagram and upserts the sender into the registry.
    pub fn ingest_beacon(
        &mut self,
        datagram: &[u8],
        sender_addr: &str,
        now_ms: u64,
    ) -> Option<DiscoveredPanelEndpoint> {
        let beacon = parse_discovery_beacon(datagram)?;
        let address = normalize_sender_address(sender_addr)?;
        let id = format!("{address}:{}", beacon.connext_port);
        let endpoint = DiscoveredPanelEndpoint {
            id: id.clone(),
            address,
            app: beacon.app,
            protocol: beacon.protocol,
            host: beacon.host,
            vehicle: beacon.vehicle,
            connext_port: beacon.connext_port,
            gdl90_port: beacon.gdl90_port,
            pairing_port: beacon.pairing_port,
            clients: beacon.clients,
            last_seen_ms: now_ms,
        };
        self.entries.insert(id, endpoint.clone());
        Some(endpoint)
    }

    /// Removes entries older than `stale_timeout_ms`, returning whether any entry was removed.
    pub fn prune(&mut self, now_ms: u64) -> bool {
        let timeout = self.stale_timeout_ms;
        let before = self.entries.len();
        self.entries
            .retain(|_, entry| now_ms.saturating_sub(entry.last_seen_ms) <= timeout);
        self.entries.len() != before
    }

    /// Returns all currently active endpoints sorted deterministically by host, IP, and port.
    #[must_use]
    pub fn endpoints(&self) -> Vec<DiscoveredPanelEndpoint> {
        let mut list: Vec<DiscoveredPanelEndpoint> = self.entries.values().cloned().collect();
        list.sort_by(|a, b| {
            (a.host.to_ascii_lowercase(), &a.address, a.connext_port).cmp(&(
                b.host.to_ascii_lowercase(),
                &b.address,
                b.connext_port,
            ))
        });
        list
    }

    /// Serializes currently active endpoints into a compact JSON array for FFI/WASM callers.
    #[must_use]
    pub fn to_json(&self) -> String {
        let endpoints = self.endpoints();
        let mut out = String::from("[");
        for (idx, ep) in endpoints.iter().enumerate() {
            if idx > 0 {
                out.push(',');
            }
            out.push_str(&format!(
                "{{\"id\":\"{}\",\"address\":\"{}\",\"app\":\"{}\",\"protocol\":\"{}\",\"host\":\"{}\",\"vehicle\":\"{}\",\"connext_port\":{},\"gdl90_port\":{},\"pairing_port\":{},\"clients\":{},\"last_seen_ms\":{}}}",
                json_escape(&ep.id),
                json_escape(&ep.address),
                json_escape(&ep.app),
                json_escape(&ep.protocol),
                json_escape(&ep.host),
                json_escape(&ep.vehicle),
                ep.connext_port,
                ep.gdl90_port,
                ep.pairing_port,
                ep.clients,
                ep.last_seen_ms,
            ));
        }
        out.push(']');
        out
    }

    /// Clears all discovered simulator endpoints.
    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

/// Non-blocking native UDP receiver for simulator discovery beacons (`:63093`).
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug)]
pub struct PanelDiscoveryListener {
    socket: std::net::UdpSocket,
}

#[cfg(not(target_arch = "wasm32"))]
impl PanelDiscoveryListener {
    /// Binds on `0.0.0.0:63093` with broadcast reception and non-blocking mode enabled.
    ///
    /// # Errors
    ///
    /// Returns [`std::io::Error`] if the UDP socket cannot be bound or configured.
    pub fn bind_default() -> std::io::Result<Self> {
        let addr = std::net::SocketAddr::new(
            std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED),
            DISCOVERY_BEACON_PORT,
        );
        Self::bind(addr)
    }

    /// Binds to an explicit UDP socket address with non-blocking mode enabled.
    ///
    /// # Errors
    ///
    /// Returns [`std::io::Error`] if the UDP socket cannot be bound or configured.
    pub fn bind(addr: std::net::SocketAddr) -> std::io::Result<Self> {
        let socket = std::net::UdpSocket::bind(addr)?;
        socket.set_nonblocking(true)?;
        socket.set_broadcast(true)?;
        Ok(Self { socket })
    }

    /// Returns the local UDP socket address bound by this listener.
    ///
    /// # Errors
    ///
    /// Returns [`std::io::Error`] if the OS cannot query the socket address.
    pub fn local_addr(&self) -> std::io::Result<std::net::SocketAddr> {
        self.socket.local_addr()
    }

    /// Drains queued UDP datagrams into `registry`, prunes stale entries, and returns accepted count.
    pub fn poll_into(&self, registry: &mut PanelDiscoveryRegistry, now_ms: u64) -> usize {
        let mut accepted = 0usize;
        let mut buf = [0u8; 2048];
        while let Ok((len, peer)) = self.socket.recv_from(&mut buf) {
            let Some(datagram) = buf.get(..len) else {
                continue;
            };
            if registry
                .ingest_beacon(datagram, &peer.ip().to_string(), now_ms)
                .is_some()
            {
                accepted = accepted.wrapping_add(1);
            }
        }
        registry.prune(now_ms);
        accepted
    }
}

fn sanitize_json_field(raw: &str, fallback: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|&c| !c.is_control() && c != '"' && c != '\\')
        .take(48)
        .collect();
    if cleaned.is_empty() {
        fallback.to_owned()
    } else {
        cleaned
    }
}

fn extract_json_str(text: &str, marker: &str) -> Option<String> {
    let start = text.find(marker)?.saturating_add(marker.len());
    let rest = text.get(start..)?;
    let end = rest.find('"')?;
    Some(rest.get(..end)?.to_owned())
}

fn extract_section_port(text: &str, section: &str) -> Option<u16> {
    let start = text.find(section)?.saturating_add(section.len());
    let rest = text.get(start..)?;
    let end = rest.find('}')?;
    let sub = rest.get(..end)?;
    let raw = extract_uint(sub, "\"port\":")?;
    u16::try_from(raw).ok()
}

fn extract_uint(text: &str, marker: &str) -> Option<u64> {
    let start = text.find(marker)?.saturating_add(marker.len());
    let rest = text.get(start..)?.trim_start();
    let digits_len = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits_len == 0 {
        return None;
    }
    rest.get(..digits_len)?.parse::<u64>().ok()
}
