//! Virtual avionics panel Connext (`Device`-role) state machine for simulator EFB bridging.

use super::auth::{
    CONTROLLER_COUNTER_BODY, CONTROLLER_START_BODY, FPL_CAPABILITY_BODY, GREETING_BODY,
    encode_capability_record, encode_device_handshake, md5,
};
use super::plan::decode_fpn_waypoints;
use super::plan::{encode_fpn_rp_active_leg_record, encode_fpn_rp_route_record, poll_tuples};
use super::telemetry_encode::encode_device_info_record;
use super::{CONTROL_HEADER, CONTROL_KIND, DATA_HEADER, DATA_KIND, MARKER, TRAFFIC_KIND};
use super::{encode_control_record, encode_data_record};
use crate::telemetry::RouteWaypoint;

const DEFAULT_DEVICE_INFO: (&str, &str, &str, &str) =
    ("1.00", "SIMPANEL01", "Simulate Panel", "006-SIM00-01");

/// Authentication policy used by [`ConnextDeviceSession`].
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum DeviceAuthMode {
    /// Open simulator mode: skips cryptographic key verification so local EFBs can connect
    /// without proprietary hardware blobs, while still speaking the full Connext record protocol.
    #[default]
    OpenSimulator,
    /// Shared-seed CXP challenge-response verification (`MD5(digest_seed || nonce)`).
    SharedSeed {
        /// Expected key slot (e.g. `9`).
        key_slot: u32,
        /// 48-byte MD5 digest prefix shared with the controller.
        digest_seed: [u8; 48],
        /// Deterministic 16-byte panel challenge.
        challenge: [u8; 16],
    },
}

/// Lifecycle phase of [`ConnextDeviceSession`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum DevicePhase {
    /// Waiting for [`ConnextDeviceSession::start`] to emit the initial greeting.
    #[default]
    Idle,
    /// Waiting for the controller's greeting / channel open.
    AwaitGreeting,
    /// Waiting for the controller's `src=0x03` challenge response.
    Challenging,
    /// Handshake complete; panel is serving telemetry, route polls, and `FPN/RI` writes.
    Active,
}

/// Output produced by feeding inbound bytes into [`ConnextDeviceSession::ingest`].
#[derive(Clone, Debug, Default)]
pub struct DeviceBatch {
    /// Outbound wire records to write back to the connected EFB controller.
    pub writes: Vec<Vec<u8>>,
    /// New flight plan adopted from an inbound `FPN/RI` write, when one arrived.
    pub adopted_route: Option<Vec<RouteWaypoint>>,
}

/// Stateful Connext virtual avionics panel (`Device` role).
#[derive(Clone, Debug)]
pub struct ConnextDeviceSession {
    auth_mode: DeviceAuthMode,
    phase: DevicePhase,
    buffer: Vec<u8>,
    route: Vec<RouteWaypoint>,
    active_leg_index: usize,
    device_info_sent: bool,
}

impl ConnextDeviceSession {
    /// Creates a new [`ConnextDeviceSession`] with `auth_mode`.
    #[must_use]
    pub const fn new(auth_mode: DeviceAuthMode) -> Self {
        Self {
            auth_mode,
            phase: DevicePhase::Idle,
            buffer: Vec::new(),
            route: Vec::new(),
            active_leg_index: 0,
            device_info_sent: false,
        }
    }

    /// Current panel session phase.
    #[must_use]
    pub const fn phase(&self) -> DevicePhase {
        self.phase
    }

    /// Whether the link has completed negotiation and is ready for telemetry and `FPN/RI`.
    #[must_use]
    pub const fn is_active(&self) -> bool {
        matches!(self.phase, DevicePhase::Active)
    }

    /// Currently active panel flight-plan waypoints.
    #[must_use]
    pub fn route(&self) -> &[RouteWaypoint] {
        &self.route
    }

    /// Transitions `Idle -> AwaitGreeting` and returns the initial greeting record.
    pub fn start(&mut self) -> Vec<u8> {
        self.phase = DevicePhase::AwaitGreeting;
        encode_control_record(GREETING_BODY)
    }

    /// Updates the panel's active route and leg; returns `FPN/RP` broadcast records if active.
    pub fn set_route(&mut self, waypoints: Vec<RouteWaypoint>, active_leg_index: usize) -> Vec<u8> {
        let clamped_leg = if waypoints.len() >= 2 {
            active_leg_index.min(waypoints.len().saturating_sub(2))
        } else {
            0
        };
        if self.route == waypoints && self.active_leg_index == clamped_leg {
            return Vec::new();
        }
        self.route = waypoints;
        self.active_leg_index = clamped_leg;
        if self.is_active() {
            self.encode_full_route_and_leg()
        } else {
            Vec::new()
        }
    }

    /// Feeds incoming bytes from the controller and returns outbound replies and adopted routes.
    pub fn ingest(&mut self, bytes: &[u8]) -> DeviceBatch {
        self.buffer.extend_from_slice(bytes);
        let mut batch = DeviceBatch::default();
        while self.buffer.len() >= CONTROL_HEADER {
            if self.buffer.first() != Some(&MARKER) {
                self.buffer.remove(0);
                continue;
            }
            let (Some(len_lo), Some(len_hi), Some(kind)) = (
                self.buffer.get(1).copied(),
                self.buffer.get(2).copied(),
                self.buffer.get(3).copied(),
            ) else {
                break;
            };
            let total_len = usize::from(u16::from_le_bytes([len_lo, len_hi]));
            let req_header = match kind {
                CONTROL_KIND => CONTROL_HEADER,
                DATA_KIND | TRAFFIC_KIND => DATA_HEADER,
                _ => {
                    self.buffer.remove(0);
                    continue;
                }
            };
            if total_len < req_header {
                self.buffer.remove(0);
                continue;
            }
            if self.buffer.len() < total_len {
                break;
            }
            let frame: Vec<u8> = self.buffer.drain(..total_len).collect();
            self.handle_frame(&frame, &mut batch);
        }
        batch
    }

    fn handle_frame(&mut self, frame: &[u8], batch: &mut DeviceBatch) {
        let Some(&kind) = frame.get(3) else {
            return;
        };
        if kind == CONTROL_KIND {
            let body = frame.get(CONTROL_HEADER..).unwrap_or(&[]);
            self.handle_control_frame(body, batch);
            return;
        }
        let (Some(&source), Some(&service), Some(&sub_lo), Some(&sub_hi)) =
            (frame.get(4), frame.get(5), frame.get(6), frame.get(7))
        else {
            return;
        };
        let subtype = u16::from_le_bytes([sub_lo, sub_hi]);
        let body = frame.get(DATA_HEADER..).unwrap_or(&[]);
        self.handle_data_frame(source, service, subtype, body, batch);
    }

    fn handle_control_frame(&mut self, body: &[u8], batch: &mut DeviceBatch) {
        if body == GREETING_BODY
            && matches!(self.phase, DevicePhase::Idle | DevicePhase::AwaitGreeting)
        {
            match &self.auth_mode {
                DeviceAuthMode::OpenSimulator => {
                    self.phase = DevicePhase::Active;
                    let mut reply = encode_device_handshake();
                    reply.extend_from_slice(&encode_capability_record());
                    self.push_initial_panel_announcements(&mut reply);
                    batch.writes.push(reply);
                }
                DeviceAuthMode::SharedSeed { challenge, .. } => {
                    let chal = *challenge;
                    self.phase = DevicePhase::Challenging;
                    let mut reply = encode_device_handshake();
                    reply.extend_from_slice(&encode_data_record(
                        DATA_KIND, 0x02, 0x00, 0x0000, &chal,
                    ));
                    batch.writes.push(reply);
                }
            }
            return;
        }
        if body == CONTROLLER_COUNTER_BODY {
            return;
        }
        if self.is_active() {
            for (identifier, subtype) in poll_tuples(body) {
                match (identifier, subtype) {
                    (0x5002, 0x1000) => {
                        if let Ok(rec) = encode_fpn_rp_route_record(&self.route) {
                            batch.writes.push(rec);
                        }
                    }
                    (0x5010, 0x1000) => {
                        if let Some(rec) = self.encode_active_leg_record() {
                            batch.writes.push(rec);
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    fn handle_data_frame(
        &mut self,
        source: u8,
        service: u8,
        subtype: u16,
        body: &[u8],
        batch: &mut DeviceBatch,
    ) {
        if service == 0x00 && source == 0x00 && body == CONTROLLER_START_BODY {
            if self.phase == DevicePhase::AwaitGreeting {
                self.handle_control_frame(GREETING_BODY, batch);
            }
            return;
        }
        if service == 0x00 && source == 0x03 {
            self.handle_challenge_response(body, batch);
            return;
        }
        if service == 0x00 && source == 0x01 {
            self.phase = DevicePhase::Active;
            let mut msg = Vec::new();
            self.push_initial_panel_announcements(&mut msg);
            if !msg.is_empty() {
                batch.writes.push(msg);
            }
            return;
        }
        if service == 0x50 && subtype == 0x1000 && matches!(source, 0x01 | 0x02) {
            let wps = decode_fpn_waypoints(body);
            if !wps.is_empty() {
                self.route = wps.clone();
                self.active_leg_index = 0;
                batch.adopted_route = Some(wps);
                let confirm = self.encode_full_route_and_leg();
                if !confirm.is_empty() {
                    batch.writes.push(confirm);
                }
            }
        }
    }

    fn handle_challenge_response(&mut self, body: &[u8], batch: &mut DeviceBatch) {
        let (Some(slot_bytes), Some(digest_bytes), Some(nonce_bytes)) =
            (body.get(0..4), body.get(4..20), body.get(20..36))
        else {
            return;
        };
        let (Ok(slot_arr), Ok(digest_arr), Ok(nonce_arr)) = (
            <[u8; 4]>::try_from(slot_bytes),
            <[u8; 16]>::try_from(digest_bytes),
            <[u8; 16]>::try_from(nonce_bytes),
        ) else {
            return;
        };
        let supplied_slot = u32::from_le_bytes(slot_arr);
        match &self.auth_mode {
            DeviceAuthMode::SharedSeed {
                key_slot,
                digest_seed,
                challenge,
            } => {
                if supplied_slot != *key_slot || digest_arr != keyed_md5(digest_seed, challenge) {
                    return;
                }
                let accept = keyed_md5(digest_seed, &nonce_arr);
                self.phase = DevicePhase::Active;
                let mut reply = encode_data_record(DATA_KIND, 0x04, 0x00, 0x0000, &accept);
                reply.extend_from_slice(&encode_capability_record());
                self.push_initial_panel_announcements(&mut reply);
                batch.writes.push(reply);
            }
            DeviceAuthMode::OpenSimulator => {
                self.phase = DevicePhase::Active;
            }
        }
    }

    fn push_initial_panel_announcements(&mut self, out: &mut Vec<u8>) {
        if !self.device_info_sent {
            self.device_info_sent = true;
            let (fw, serial, model, part) = DEFAULT_DEVICE_INFO;
            out.extend_from_slice(&encode_device_info_record(fw, serial, model, part));
            out.extend_from_slice(&encode_data_record(
                DATA_KIND,
                0x00,
                0x50,
                0x1000,
                FPL_CAPABILITY_BODY,
            ));
        }
    }

    fn encode_active_leg_record(&self) -> Option<Vec<u8>> {
        let from = self.route.get(self.active_leg_index)?;
        let to = self.route.get(self.active_leg_index.saturating_add(1))?;
        encode_fpn_rp_active_leg_record(from, to).ok()
    }

    fn encode_full_route_and_leg(&self) -> Vec<u8> {
        let mut out = Vec::new();
        if let Ok(rec) = encode_fpn_rp_route_record(&self.route) {
            out.extend_from_slice(&rec);
        }
        if let Some(leg_rec) = self.encode_active_leg_record() {
            out.extend_from_slice(&leg_rec);
        }
        out
    }
}

fn keyed_md5(seed: &[u8; 48], nonce: &[u8; 16]) -> [u8; 16] {
    let mut msg = [0u8; 64];
    if let Some(head) = msg.get_mut(..48) {
        head.copy_from_slice(seed);
    }
    if let Some(tail) = msg.get_mut(48..64) {
        tail.copy_from_slice(nonce);
    }
    md5(&msg)
}
