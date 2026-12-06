//! Non-blocking native LAN virtual avionics panel bridge (`Connext TCP` + `GDL-90 UDP` +
//! zero-setup UDP `:63093` discovery beacon).

pub mod discovery;
mod foreflight;

pub use discovery::{
    DEFAULT_CONNEXT_TCP_PORT, DEFAULT_GDL90_PORT, DISCOVERY_BEACON_PORT, DiscoveredPanelBeacon,
    PanelBridgeConfig, PanelTelemetryFrame, decode_hex_seed_48, earth_mag_var_east_deg,
    encode_discovery_beacon, parse_discovery_beacon, participant_reports_from_surveillance,
};
pub use foreflight::{FOREFLIGHT_PEER_TTL_MS, parse_foreflight_presence_beacon};

use discovery::{bind_panel_udp_socket, is_broadcast_addr};
use foreflight::ForeFlightPeerDiscovery;
use std::io::{self, ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream, UdpSocket};

use crate::connext::device::ConnextDeviceSession;
use crate::connext::encode_ahrs_record;
use crate::connext::telemetry_encode::{
    encode_nmea_gga_record, encode_nmea_rmc_record, encode_pressure_altitude_record,
    encode_traffic_record,
};
use crate::gdl90::{
    Gdl90AhrsReport, encode_ahrs_frame, encode_foreflight_id_frame, encode_geo_altitude_frame,
    encode_heartbeat_frame, encode_participant_frame,
};
use crate::telemetry::RouteWaypoint;

const AHRS_INTERVAL_MS: u64 = 16;
const GNSS_INTERVAL_MS: u64 = 33;
const TRAFFIC_INTERVAL_MS: u64 = 100;
const HEARTBEAT_INTERVAL_MS: u64 = 1_000;
const BROADCAST_GDL90_INTERVAL_MS: u64 = 1_000;
const DISCOVERY_INTERVAL_MS: u64 = 1_000;
const TELEMETRY_BACKLOG_LIMIT: usize = 4_096;
const GDL90_DATAGRAM_MTU: usize = 1_200;

struct ConnectedClient {
    stream: TcpStream,
    peer_gdl90_addr: Option<SocketAddr>,
    session: ConnextDeviceSession,
    pending_tx: Vec<u8>,
}

impl ConnectedClient {
    fn queue(&mut self, bytes: &[u8]) {
        if !bytes.is_empty() && self.pending_tx.len() < 256 * 1024 {
            self.pending_tx.extend_from_slice(bytes);
        }
    }

    fn queue_telemetry(&mut self, bytes: &[u8]) {
        if !bytes.is_empty() && self.pending_tx.len() < TELEMETRY_BACKLOG_LIMIT {
            self.pending_tx.extend_from_slice(bytes);
        }
    }

    fn flush_tx(&mut self) -> bool {
        while !self.pending_tx.is_empty() {
            match self.stream.write(&self.pending_tx) {
                Ok(0) => return false,
                Ok(written) => {
                    let _ = self.pending_tx.drain(..written);
                }
                Err(err) if err.kind() == ErrorKind::WouldBlock => break,
                Err(_) => return false,
            }
        }
        true
    }
}

/// Non-blocking TCP + UDP bridge impersonating an avionics panel for external EFB clients.
pub struct PanelBridgeServer {
    config: PanelBridgeConfig,
    listener: Option<TcpListener>,
    udp_socket: Option<UdpSocket>,
    foreflight: ForeFlightPeerDiscovery,
    clients: Vec<ConnectedClient>,
    last_ahrs_ms: Option<u64>,
    last_gnss_ms: Option<u64>,
    last_traffic_ms: Option<u64>,
    last_heartbeat_ms: Option<u64>,
    last_broadcast_gdl90_ms: Option<u64>,
    last_discovery_ms: Option<u64>,
    last_route: Vec<RouteWaypoint>,
    last_leg_index: usize,
}

impl PanelBridgeServer {
    /// Binds configured TCP listener and/or UDP broadcaster sockets in non-blocking mode.
    ///
    /// # Errors
    ///
    /// Returns [`std::io::Error`] if binding or configuring non-blocking sockets fails.
    pub fn bind(config: PanelBridgeConfig) -> io::Result<Self> {
        let listener = match config.tcp_bind {
            Some(addr) => {
                let bound = match TcpListener::bind(addr) {
                    Ok(l) => l,
                    Err(err)
                        if err.kind() == ErrorKind::AddrInUse && config.fallback_ephemeral_tcp =>
                    {
                        TcpListener::bind(SocketAddr::new(addr.ip(), 0))?
                    }
                    Err(err) => return Err(err),
                };
                bound.set_nonblocking(true)?;
                Some(bound)
            }
            None => None,
        };
        let udp_socket = bind_panel_udp_socket(&config)?;
        let foreflight = ForeFlightPeerDiscovery::bind(config.foreflight_discovery_bind);
        Ok(Self {
            config,
            listener,
            udp_socket,
            foreflight,
            clients: Vec::new(),
            last_ahrs_ms: None,
            last_gnss_ms: None,
            last_traffic_ms: None,
            last_heartbeat_ms: None,
            last_broadcast_gdl90_ms: None,
            last_discovery_ms: None,
            last_route: Vec::new(),
            last_leg_index: 0,
        })
    }

    /// Updates the aircraft/vehicle label advertised in UDP discovery beacons.
    pub fn set_vehicle_label(&mut self, label: &str) {
        let trimmed = label.trim();
        if !trimmed.is_empty() && self.config.vehicle_label != trimmed {
            self.config.vehicle_label = trimmed.to_owned();
        }
    }

    /// Actual bound TCP socket address (useful when binding `:0` or after conflict fallback).
    #[must_use]
    pub fn local_tcp_addr(&self) -> Option<SocketAddr> {
        self.listener.as_ref().and_then(|l| l.local_addr().ok())
    }

    /// Actual bound ForeFlight UDP discovery address, when active.
    #[must_use]
    pub fn local_foreflight_discovery_addr(&self) -> Option<SocketAddr> {
        self.foreflight.local_addr()
    }

    /// Number of currently connected Connext TCP EFB clients.
    #[must_use]
    pub fn client_count(&self) -> usize {
        self.clients.len()
    }

    /// Count of live ForeFlight / EFB `:63093` unicast GDL-90 peers.
    #[must_use]
    pub fn foreflight_peer_count(&self) -> usize {
        self.foreflight.peer_count()
    }

    /// Whether at least one Connext TCP EFB client or discovered ForeFlight peer is active.
    #[must_use]
    pub fn has_clients(&self) -> bool {
        !self.clients.is_empty() || self.foreflight.has_peers()
    }

    /// Accepts new connections, processes inbound `FPN/RI` writes, and emits telemetry & discovery.
    ///
    /// Returns `Some(waypoints)` if an external EFB sent a valid `FPN/RI` route write on this step.
    pub fn step(&mut self, now_ms: u64, frame: &PanelTelemetryFrame) -> Option<Vec<RouteWaypoint>> {
        self.foreflight.poll(now_ms);
        self.accept_pending_clients(frame);
        let mut adopted = self.poll_clients_inbound();
        if let Some(ref wps) = adopted {
            self.last_route.clone_from(wps);
            self.last_leg_index = 0;
            self.sync_route_to_clients(wps, 0);
        } else if self.last_route != frame.route || self.last_leg_index != frame.active_leg_index {
            self.last_route.clone_from(&frame.route);
            self.last_leg_index = frame.active_leg_index;
            self.sync_route_to_clients(&frame.route, frame.active_leg_index);
        }
        self.emit_periodic_telemetry(now_ms, frame);
        self.emit_discovery_beacon(now_ms);
        self.clients.retain_mut(ConnectedClient::flush_tx);
        adopted.take()
    }

    fn accept_pending_clients(&mut self, frame: &PanelTelemetryFrame) {
        let Some(ref listener) = self.listener else {
            return;
        };
        loop {
            match listener.accept() {
                Ok((stream, peer)) => {
                    if stream.set_nonblocking(true).is_err() {
                        continue;
                    }
                    drop(stream.set_nodelay(true));
                    let mut session = ConnextDeviceSession::new(self.config.auth_mode.clone());
                    let _ = session.set_route(frame.route.clone(), frame.active_leg_index);
                    let greeting = session.start();
                    let peer_gdl90_addr = self
                        .config
                        .auto_gdl90_port
                        .map(|port| SocketAddr::new(peer.ip(), port));
                    let mut client = ConnectedClient {
                        stream,
                        peer_gdl90_addr,
                        session,
                        pending_tx: Vec::new(),
                    };
                    client.queue(&greeting);
                    self.clients.push(client);
                }
                Err(err) if err.kind() == ErrorKind::WouldBlock => break,
                Err(_) => break,
            }
        }
    }

    fn poll_clients_inbound(&mut self) -> Option<Vec<RouteWaypoint>> {
        let mut adopted: Option<Vec<RouteWaypoint>> = None;
        let mut buf = [0u8; 4096];
        let mut keep = Vec::with_capacity(self.clients.len());
        for mut client in self.clients.drain(..) {
            let mut alive = true;
            loop {
                match client.stream.read(&mut buf) {
                    Ok(0) => {
                        alive = false;
                        break;
                    }
                    Ok(n) => {
                        let batch = client.session.ingest(buf.get(..n).unwrap_or(&[]));
                        for write in batch.writes {
                            client.queue(&write);
                        }
                        if let Some(wps) = batch.adopted_route {
                            adopted = Some(wps);
                        }
                    }
                    Err(err) if err.kind() == ErrorKind::WouldBlock => break,
                    Err(_) => {
                        alive = false;
                        break;
                    }
                }
            }
            if alive {
                keep.push(client);
            }
        }
        self.clients = keep;
        adopted
    }

    fn sync_route_to_clients(&mut self, waypoints: &[RouteWaypoint], active_leg_index: usize) {
        for client in &mut self.clients {
            let broadcast = client
                .session
                .set_route(waypoints.to_vec(), active_leg_index);
            client.queue(&broadcast);
        }
    }

    fn emit_periodic_telemetry(&mut self, now_ms: u64, frame: &PanelTelemetryFrame) {
        let send_ahrs = self
            .last_ahrs_ms
            .is_none_or(|t| now_ms.saturating_sub(t) >= AHRS_INTERVAL_MS);
        let send_gnss = self
            .last_gnss_ms
            .is_none_or(|t| now_ms.saturating_sub(t) >= GNSS_INTERVAL_MS);
        let send_traffic = self
            .last_traffic_ms
            .is_none_or(|t| now_ms.saturating_sub(t) >= TRAFFIC_INTERVAL_MS);
        let send_heartbeat = self
            .last_heartbeat_ms
            .is_none_or(|t| now_ms.saturating_sub(t) >= HEARTBEAT_INTERVAL_MS);

        if send_ahrs {
            self.last_ahrs_ms = Some(now_ms);
        }
        if send_gnss {
            self.last_gnss_ms = Some(now_ms);
        }
        if send_traffic {
            self.last_traffic_ms = Some(now_ms);
        }
        if send_heartbeat {
            self.last_heartbeat_ms = Some(now_ms);
        }
        if !send_ahrs && !send_gnss && !send_traffic && !send_heartbeat {
            return;
        }

        self.emit_connext_coalesced(frame, send_ahrs, send_gnss, send_traffic);
        self.emit_gdl90_coalesced(now_ms, frame, send_ahrs, send_gnss, send_traffic, send_heartbeat);
    }

    fn emit_discovery_beacon(&mut self, now_ms: u64) {
        let Some(ref sock) = self.udp_socket else {
            return;
        };
        if self.config.discovery_targets.is_empty() {
            return;
        }
        let Some(connext_port) = self.local_tcp_addr().map(|a| a.port()) else {
            return;
        };
        if self
            .last_discovery_ms
            .is_some_and(|t| now_ms.saturating_sub(t) < DISCOVERY_INTERVAL_MS)
        {
            return;
        }
        self.last_discovery_ms = Some(now_ms);
        let gdl90_port = self
            .config
            .auto_gdl90_port
            .or_else(|| self.config.gdl90_targets.first().map(SocketAddr::port))
            .unwrap_or(DEFAULT_GDL90_PORT);
        let beacon = encode_discovery_beacon(
            &self.config.host_name,
            &self.config.vehicle_label,
            connext_port,
            gdl90_port,
            self.clients.len(),
        );
        for target in &self.config.discovery_targets {
            drop(sock.send_to(&beacon, target));
        }
    }

    fn emit_connext_coalesced(
        &mut self,
        frame: &PanelTelemetryFrame,
        send_ahrs: bool,
        send_gnss: bool,
        send_traffic: bool,
    ) {
        if !self.clients.iter().any(|c| c.session.is_active()) {
            return;
        }
        let mut pkt = Vec::with_capacity(512);
        if send_ahrs {
            pkt.extend_from_slice(&encode_ahrs_record(
                frame.heading_mag_deg,
                frame.pitch_deg,
                frame.roll_deg,
            ));
        }
        if send_gnss {
            pkt.extend_from_slice(&encode_nmea_gga_record(
                frame.latitude_deg,
                frame.longitude_deg,
                frame.altitude_msl_m,
                12,
                frame.utc_seconds,
            ));
            pkt.extend_from_slice(&encode_nmea_rmc_record(
                frame.latitude_deg,
                frame.longitude_deg,
                frame.ground_speed_kt,
                frame.ground_track_true_deg,
                frame.mag_var_east_deg,
                frame.utc_seconds,
            ));
            pkt.extend_from_slice(&encode_pressure_altitude_record(
                frame.pressure_altitude_ft as f32,
            ));
        }
        if send_traffic {
            pkt.extend_from_slice(&encode_traffic_record(
                self.config.mode_s_address,
                Some(&self.config.callsign),
                frame.latitude_deg,
                frame.longitude_deg,
                frame.pressure_altitude_ft.round() as i32,
                &frame.traffic,
            ));
        }
        for client in &mut self.clients {
            if client.session.is_active() {
                client.queue_telemetry(&pkt);
            }
        }
    }

    fn emit_gdl90_coalesced(
        &mut self,
        now_ms: u64,
        frame: &PanelTelemetryFrame,
        send_ahrs: bool,
        send_gnss: bool,
        send_traffic: bool,
        send_heartbeat: bool,
    ) {
        if self.udp_socket.is_none() {
            return;
        }
        let send_broadcast = self.config.gdl90_targets.iter().any(is_broadcast_addr)
            && (!self.has_clients()
                || self.last_broadcast_gdl90_ms.is_none_or(|t| now_ms.saturating_sub(t) >= BROADCAST_GDL90_INTERVAL_MS));
        if send_broadcast {
            self.last_broadcast_gdl90_ms = Some(now_ms);
        }
        let has_unicast = self.clients.iter().any(|c| c.peer_gdl90_addr.is_some())
            || self.foreflight.has_peers()
            || self.config.gdl90_targets.iter().any(|a| !is_broadcast_addr(a));
        if !send_broadcast && !has_unicast {
            return;
        }
        let mut batch = Vec::with_capacity(512);
        if send_heartbeat {
            self.append_gdl90_frame(&mut batch, &encode_heartbeat_frame(true, frame.utc_seconds), send_broadcast);
            self.append_gdl90_frame(&mut batch, &encode_foreflight_id_frame("Simulate", "Simulate Panel"), send_broadcast);
        }
        if send_ahrs {
            let ahrs = encode_ahrs_frame(&Gdl90AhrsReport {
                roll_deg: Some(frame.roll_deg),
                pitch_deg: Some(frame.pitch_deg),
                heading_deg: Some(frame.heading_mag_deg),
                heading_is_magnetic: true,
                indicated_airspeed_kt: frame.indicated_airspeed_kt,
                true_airspeed_kt: frame.true_airspeed_kt,
            });
            self.append_gdl90_frame(&mut batch, &ahrs, send_broadcast);
        }
        if send_gnss {
            let ownship = frame.gdl90_ownship_report(self.config.mode_s_address, &self.config.callsign);
            self.append_gdl90_frame(&mut batch, &encode_participant_frame(0x0A, &ownship), send_broadcast);
            self.append_gdl90_frame(&mut batch, &encode_geo_altitude_frame(frame.altitude_msl_m), send_broadcast);
        }
        if send_traffic {
            for target in &frame.traffic {
                self.append_gdl90_frame(
                    &mut batch,
                    &encode_participant_frame(0x14, target),
                    send_broadcast,
                );
            }
        }
        if !batch.is_empty() {
            self.send_gdl90_datagram(&batch, send_broadcast);
        }
    }

    fn append_gdl90_frame(&self, batch: &mut Vec<u8>, frame_bytes: &[u8], include_broadcast: bool) {
        if !batch.is_empty() && batch.len().saturating_add(frame_bytes.len()) > GDL90_DATAGRAM_MTU {
            self.send_gdl90_datagram(batch, include_broadcast);
            batch.clear();
        }
        batch.extend_from_slice(frame_bytes);
    }

    fn send_gdl90_datagram(&self, datagram: &[u8], include_broadcast: bool) {
        let Some(ref sock) = self.udp_socket else {
            return;
        };
        for target in &self.config.gdl90_targets {
            if include_broadcast || !is_broadcast_addr(target) {
                drop(sock.send_to(datagram, target));
            }
        }
        for client in &self.clients {
            if let Some(peer_addr) = client.peer_gdl90_addr
                && (!include_broadcast || !self.config.gdl90_targets.contains(&peer_addr))
            {
                drop(sock.send_to(datagram, peer_addr));
            }
        }
        for peer_addr in self.foreflight.peers() {
            let sent_via_config = self.config.gdl90_targets.contains(&peer_addr)
                && (include_broadcast || !is_broadcast_addr(&peer_addr));
            let sent_via_client = self.clients.iter().any(|c| c.peer_gdl90_addr == Some(peer_addr));
            if !sent_via_config && !sent_via_client {
                drop(sock.send_to(datagram, peer_addr));
            }
        }
    }
}
