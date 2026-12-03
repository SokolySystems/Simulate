//! Connext (`avionics-link` / `PanelConnect`) inner-record stream decoder, CXP challenge-response
//! authenticator, virtual panel device session, bidirectional `FPN/RP` / `FPN/RI` flight-plan
//! coordinator, and capture replay engine.

pub mod auth;
pub mod codec;
pub mod device;
pub mod nmea;
pub mod plan;
pub mod telemetry_encode;

pub use codec::{
    ConnextDiagnostics, apply_connext_event, decode_hex, encode_ahrs_record, encode_control_record,
    encode_data_record, parse_capture_tsv,
};
use plan::{encode_fpn_poll_pair, encode_fpn_ri_raw_record, encode_fpn_ri_record};

use crate::error::FlightDeckError;
use crate::telemetry::{OwnshipIdentity, RouteWaypoint};
use auth::{
    CONTROLLER_COUNTER_BODY, ConnextAuthConfig, ConnextHandshakePhase, DEVICE_COUNTER_BODY,
    DEVICE_START_BODY, GREETING_BODY, encode_authorization_material, encode_controller_open,
    encode_service_registration,
};
use codec::{handle_fpl_service_payload, parse_device_fields};
use nmea::{
    ConnextAttitude, ConnextGroundVector, ConnextPositionFix, ConnextTrafficTarget, decode_ahrs,
    decode_nmea_ground_vector, decode_nmea_position, decode_traffic_payload,
};
pub(crate) const MARKER: u8 = 0x01;
pub(crate) const CONTROL_KIND: u8 = 0x02;
pub(crate) const TRAFFIC_KIND: u8 = 0x04;
pub(crate) const DATA_KIND: u8 = 0x0c;
pub(crate) const CONTROL_HEADER: usize = 4;
pub(crate) const DATA_HEADER: usize = 8;

/// Sanitized real-hardware Connext session fixture from `~/avionics-link/captures/real-session.tsv`.
pub const REAL_SESSION_TSV: &str = "\
# Capture-derived record stream. Outer accessory framing removed.
0\tdevice_to_controller\t010f00020000000000000000000114
2002\tdevice_to_controller\t012f000c00100000f00a332e3232003547483030323735360047505320313735003030362d42323830302d31390000
2158\tdevice_to_controller\t010c000c00220000000040430159000c002000002447504747412c3035353731392e38302c343033312e3630323733372c4e2c30373433352e3736373737352c572c322c31342c30302e382c30303032342e382c4d2c303033332e372c4d2c2c2a34390d0a0118000c0021000000000000000000000000000000000109000c102100000001a4000c02300000006c89a1a9d11c30f4ca2f000000008000004e3139383830202000fbffffff0400a8fcaa41b01c09cbca3fd1001c61fe13034a42553139393000008d05ffff00aa430c43c71c3835cb39d10020510271034457493233363300005d05ffff00ea60a35f361da495cabfd300a7e1ff510541544e3333343500007e12ffff00214b3c33661c6febc99fd500ebf1ff2905444c48343939000000381cffff010e000c0250001046504e2f5250010e000c1050001046504e2f5250
5000\tdevice_to_controller\t015f000c0250001046504e2f52503a463a34374e2c4e3430333135573037343335393a463a53424a2c4e3430333530573037343434353a463a4a464b2c4e3430333830573037333436333a463a4b4d54502c4e3431303436573037313535320138000c1050001046504e2f52503a4f4e3a34374e2c4e3430333135573037343335393a4f463a53424a2c4e343033353057303734343435
";

/// Timed capture row parsed from `.tsv` (`time_ms\tdirection\trecords_hex`).
#[derive(Clone, Debug)]
pub struct ReplayRow {
    /// Relative timestamp in milliseconds.
    pub time_ms: u64,
    /// Raw inner-record bytes emitted from device to controller.
    pub bytes: Vec<u8>,
}

/// Typed event decoded from a Connext record stream.
#[derive(Clone, Debug, PartialEq)]
pub enum ConnextEvent {
    /// Device identification strings (`service 0x10`: `[firmware, serial, model, part]`).
    DeviceInfo(Vec<String>),
    /// GNSS position fix (`service 0x20` `GGA`/`RMC`).
    Position(ConnextPositionFix),
    /// GNSS ground track, ground speed, and variation (`service 0x20` `RMC`).
    GroundVector(ConnextGroundVector),
    /// AHRS attitude sample (`service 0x21`, `source 0`).
    Attitude(ConnextAttitude),
    /// Barometric pressure altitude in feet (`service 0x22`, `subtype 0`).
    PressureAltitudeFeet(f64),
    /// ADS-B ownship identity and position-valid traffic targets (`service 0x30`).
    Traffic {
        /// Optional slot-0 ownship identity (`mode_s_code` + `callsign`).
        ownship: Option<OwnshipIdentity>,
        /// Decoded traffic targets.
        targets: Vec<ConnextTrafficTarget>,
    },
    /// Full flight plan route (`service 0x50`, `source 0x02`).
    Route(Vec<RouteWaypoint>),
    /// Optional Garmin GFP procedure tags (`:D:`/`:R:`, `:A:`, `:AP:`) from `service 0x50, source 0x02`.
    RouteProcedures {
        /// Departure procedure and/or runway tag.
        departure_tag: Option<String>,
        /// Arrival (STAR) procedure tag.
        arrival_tag: Option<String>,
        /// Instrument approach procedure tag.
        approach_tag: Option<String>,
    },
    /// Active flight-plan leg (`service 0x50`, `source 0x10`).
    ActiveLeg(Vec<RouteWaypoint>),
    /// Session control record (`kind 0x02`).
    Control(Vec<u8>),
}

/// Output of one Connext stream ingestion or timer tick.
#[derive(Clone, Debug, Default)]
pub struct ConnextBatch {
    /// Outbound wire records to write to the transport in order.
    pub writes: Vec<Vec<u8>>,
    /// Decoded telemetry and session events.
    pub events: Vec<ConnextEvent>,
}

/// Streaming Connext inner-record decoder, CXP authenticator, and route-poll/write coordinator.
#[derive(Clone, Debug, Default)]
pub struct ConnextIngestor {
    buffer: Vec<u8>,
    phase: ConnextHandshakePhase,
    auth_config: Option<ConnextAuthConfig>,
    last_nonce: Option<[u8; 16]>,
    nonce_counter: u64,
    accepted: bool,
    registration_sent: bool,
    fpl_negotiation_sent: bool,
    last_keepalive_ms: Option<u64>,
    next_poll_ms: Option<u64>,
    device_fields: Vec<String>,
    stats: ConnextDiagnostics,
}

impl ConnextIngestor {
    /// Creates an empty [`ConnextIngestor`].
    #[must_use]
    pub const fn new() -> Self {
        Self {
            buffer: Vec::new(),
            phase: ConnextHandshakePhase::AwaitGreeting,
            auth_config: None,
            last_nonce: None,
            nonce_counter: 1,
            accepted: false,
            registration_sent: false,
            fpl_negotiation_sent: false,
            last_keepalive_ms: None,
            next_poll_ms: None,
            device_fields: Vec::new(),
            stats: ConnextDiagnostics::new(),
        }
    }

    /// Configures or clears Garmin CXP challenge-response authorization material.
    pub fn set_auth_config(&mut self, config: Option<ConnextAuthConfig>) {
        self.auth_config = config;
    }

    /// Current handshake and authentication phase.
    #[must_use]
    pub const fn phase(&self) -> ConnextHandshakePhase {
        self.phase
    }

    /// Whether the link has completed authentication and is ready for `FPN/RI` writes.
    #[must_use]
    pub const fn authenticated(&self) -> bool {
        matches!(self.phase, ConnextHandshakePhase::Authenticated)
    }

    /// Whether post-auth service registration & subscription records have been sent.
    #[must_use]
    pub const fn registration_sent(&self) -> bool {
        self.registration_sent
    }

    /// Latest decoded `svc 0x10` identification strings (`[firmware, serial, model, part]`).
    #[must_use]
    pub fn device_fields(&self) -> &[String] {
        &self.device_fields
    }

    /// Live packet and FPL diagnostic counters.
    #[must_use]
    pub const fn stats(&self) -> &ConnextDiagnostics {
        &self.stats
    }

    /// Count of `FPN/RP` full-route messages received from the panel (`svc 0x50, src 0x02`).
    #[must_use]
    pub const fn route_rx_count(&self) -> u64 {
        self.stats.route_rx_count
    }

    /// Count of `FPN/RI` route writes encoded toward the panel.
    #[must_use]
    pub const fn route_tx_count(&self) -> u64 {
        self.stats.route_tx_count
    }

    /// Total records successfully decoded since creation or last reset.
    #[must_use]
    pub const fn decoded_records(&self) -> u64 {
        self.stats.decoded_records
    }

    /// Resets per-connection framing and handshake state while retaining configured `auth_config`.
    pub fn reset(&mut self) {
        self.buffer.clear();
        self.phase = ConnextHandshakePhase::AwaitGreeting;
        self.last_nonce = None;
        self.accepted = false;
        self.registration_sent = false;
        self.fpl_negotiation_sent = false;
        self.last_keepalive_ms = None;
        self.next_poll_ms = None;
        self.device_fields.clear();
        self.stats.reset();
    }

    /// Immediately builds the 26-byte `(0x5002, 0x1000)` + `(0x5010, 0x1000)` route/active-leg poll pair.
    #[must_use]
    pub fn request_flight_plan(&self) -> Vec<u8> {
        encode_fpn_poll_pair()
    }

    /// Encodes an `FPN/RI:F:...` flight-plan write record (`svc 0x50, src 0x01, sub 0x1000`) for `waypoints`.
    ///
    /// # Errors
    ///
    /// Returns [`FlightDeckError::ConnextRecord`] if `waypoints` is empty or contains invalid coordinates.
    pub fn write_flight_plan(
        &mut self,
        waypoints: &[RouteWaypoint],
    ) -> Result<Vec<u8>, FlightDeckError> {
        let bytes = encode_fpn_ri_record(waypoints)?;
        if let Some(body) = bytes.get(DATA_HEADER..)
            && let Ok(text) = core::str::from_utf8(body)
        {
            self.stats.last_tx_fpn_raw = text.chars().take(180).collect();
        }
        self.stats.route_tx_count = self.stats.route_tx_count.wrapping_add(1);
        Ok(bytes)
    }

    /// Encodes a preformatted Garmin `190-01007` GFP `FPN/RI:...` string (`svc 0x50, src 0x01, sub 0x1000`).
    ///
    /// # Errors
    ///
    /// Returns [`FlightDeckError::ConnextRecord`] if `fpn_body` is invalid.
    pub fn write_raw_fpn_body(&mut self, fpn_body: &str) -> Result<Vec<u8>, FlightDeckError> {
        let bytes = encode_fpn_ri_raw_record(fpn_body)?;
        self.stats.last_tx_fpn_raw = fpn_body.trim().chars().take(180).collect();
        self.stats.route_tx_count = self.stats.route_tx_count.wrapping_add(1);
        Ok(bytes)
    }

    /// Ingests raw bytes from an `ExternalAccessory` stream, TCP bridge, or capture replay at `now_ms`.
    pub fn ingest(&mut self, bytes: &[u8], now_ms: u64) -> ConnextBatch {
        self.buffer.extend_from_slice(bytes);
        let mut batch = ConnextBatch::default();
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
            self.stats.decoded_records = self.stats.decoded_records.wrapping_add(1);
            self.decode_frame(&frame, now_ms, &mut batch);
        }
        batch
    }

    /// Emits periodic `5 s` route/active-leg poll control pairs **only** after full CXP activation.
    pub fn tick(&mut self, now_ms: u64) -> ConnextBatch {
        let mut batch = ConnextBatch::default();
        if self.phase != ConnextHandshakePhase::Authenticated {
            return batch;
        }
        let Some(due) = self.next_poll_ms else {
            return batch;
        };
        if now_ms >= due {
            self.next_poll_ms = Some(now_ms.saturating_add(5_000));
            batch.writes.push(encode_fpn_poll_pair());
        }
        batch
    }

    fn decode_frame(&mut self, frame: &[u8], now_ms: u64, batch: &mut ConnextBatch) {
        let Some(&kind) = frame.get(3) else {
            return;
        };
        if kind == CONTROL_KIND {
            let body = frame.get(CONTROL_HEADER..).unwrap_or(&[]).to_vec();
            if self.phase == ConnextHandshakePhase::AwaitGreeting
                && body.as_slice() == GREETING_BODY
            {
                self.phase = ConnextHandshakePhase::AwaitHandshake;
                self.last_keepalive_ms = Some(now_ms);
                batch.writes.push(encode_controller_open());
            } else if self.phase == ConnextHandshakePhase::AwaitHandshake
                && body.as_slice() == DEVICE_COUNTER_BODY
            {
                self.phase = ConnextHandshakePhase::AwaitAuthorization;
                batch
                    .writes
                    .push(encode_control_record(CONTROLLER_COUNTER_BODY));
            }
            batch.events.push(ConnextEvent::Control(body));
            return;
        }
        let (Some(&source), Some(&service), Some(&sub_lo), Some(&sub_hi)) =
            (frame.get(4), frame.get(5), frame.get(6), frame.get(7))
        else {
            return;
        };
        let subtype = u16::from_le_bytes([sub_lo, sub_hi]);
        let body = frame.get(DATA_HEADER..).unwrap_or(&[]);
        if self.handle_auth_and_session(source, service, subtype, body, now_ms, batch) {
            return;
        }
        self.decode_service_payload(
            source,
            service,
            subtype,
            body,
            &mut batch.events,
            &mut batch.writes,
        );
    }

    fn handle_auth_and_session(
        &mut self,
        source: u8,
        service: u8,
        subtype: u16,
        body: &[u8],
        now_ms: u64,
        batch: &mut ConnextBatch,
    ) -> bool {
        if service != 0x00 {
            return false;
        }
        if source == 0x02
            && body.len() == 16
            && matches!(
                self.phase,
                ConnextHandshakePhase::AwaitHandshake
                    | ConnextHandshakePhase::AwaitAuthorization
                    | ConnextHandshakePhase::AwaitAcceptance
            )
        {
            let nonce = self.next_nonce(now_ms);
            if let (Some(cfg), Ok(challenge)) = (&self.auth_config, <[u8; 16]>::try_from(body)) {
                self.last_nonce = Some(nonce);
                self.phase = ConnextHandshakePhase::AwaitAcceptance;
                batch
                    .writes
                    .push(cfg.build_challenge_response(&challenge, &nonce));
            }
            return true;
        }
        if source == 0x04
            && body.len() == 16
            && self.phase == ConnextHandshakePhase::AwaitAcceptance
        {
            if let (Some(cfg), Some(nonce)) = (&self.auth_config, &self.last_nonce)
                && body == cfg.digest(nonce)
            {
                self.accepted = true;
                self.phase = ConnextHandshakePhase::AwaitCapabilities;
            }
            return true;
        }
        if source == 0x00
            && subtype == 0x0000
            && body.len() >= 32
            && body != DEVICE_START_BODY
            && body.len().is_multiple_of(4)
            && matches!(
                self.phase,
                ConnextHandshakePhase::AwaitCapabilities
                    | ConnextHandshakePhase::AwaitAuthorization
                    | ConnextHandshakePhase::Authenticated
            )
        {
            let unchallenged_open_panel = self.phase == ConnextHandshakePhase::AwaitAuthorization
                && self.last_nonce.is_none();
            if self.phase != ConnextHandshakePhase::Authenticated
                && (self.accepted || unchallenged_open_panel)
            {
                let blob = if self.accepted {
                    self.auth_config
                        .as_ref()
                        .map_or(&[][..], |c| c.authorization_blob.as_slice())
                } else {
                    &[][..]
                };
                batch.writes.push(encode_authorization_material(blob));
                self.phase = ConnextHandshakePhase::Authenticated;
                self.next_poll_ms = Some(now_ms.saturating_add(5_000));
            }
            return true;
        }
        false
    }

    fn next_nonce(&mut self, now_ms: u64) -> [u8; 16] {
        self.nonce_counter = self.nonce_counter.wrapping_add(1);
        let mut seed = [0u8; 16];
        if let Some(lo) = seed.get_mut(..8) {
            lo.copy_from_slice(&now_ms.to_le_bytes());
        }
        if let Some(hi) = seed.get_mut(8..16) {
            hi.copy_from_slice(&self.nonce_counter.to_le_bytes());
        }
        auth::md5(&seed)
    }

    fn decode_service_payload(
        &mut self,
        source: u8,
        service: u8,
        subtype: u16,
        body: &[u8],
        events: &mut Vec<ConnextEvent>,
        writes: &mut Vec<Vec<u8>>,
    ) {
        match (service, subtype) {
            (0x10, _) => {
                if self.authenticated() && !self.registration_sent {
                    for reg_pkt in encode_service_registration() {
                        writes.push(reg_pkt);
                    }
                    self.registration_sent = true;
                }
                let fields = parse_device_fields(body);
                if fields.len() >= 3 {
                    self.device_fields.clone_from(&fields);
                }
                events.push(ConnextEvent::DeviceInfo(fields));
            }
            (0x20, _) => {
                self.stats.nmea_rx_count = self.stats.nmea_rx_count.wrapping_add(1);
                if let Some(pos) = decode_nmea_position(body) {
                    events.push(ConnextEvent::Position(pos));
                }
                if let Some(vec) = decode_nmea_ground_vector(body) {
                    events.push(ConnextEvent::GroundVector(vec));
                }
            }
            (0x21, _) => {
                self.stats.ahrs_rx_count = self.stats.ahrs_rx_count.wrapping_add(1);
                if let Some(att) = decode_ahrs(source, body) {
                    self.stats.last_ahrs_format = att.format;
                    events.push(ConnextEvent::Attitude(att));
                }
            }
            (0x22, 0) => {
                if let Some(bytes) = body.get(0..4)
                    && let Ok(arr) = <[u8; 4]>::try_from(bytes)
                {
                    events.push(ConnextEvent::PressureAltitudeFeet(f64::from(
                        f32::from_le_bytes(arr),
                    )));
                }
            }
            (0x30, _) => {
                self.stats.traffic_rx_count = self.stats.traffic_rx_count.wrapping_add(1);
                let (ownship, targets) = decode_traffic_payload(source, body);
                events.push(ConnextEvent::Traffic { ownship, targets });
            }
            (0x50, 0x1000) => {
                let auth_ok = self.authenticated();
                handle_fpl_service_payload(
                    &mut self.stats,
                    auth_ok,
                    &mut self.fpl_negotiation_sent,
                    source,
                    body,
                    events,
                    writes,
                );
            }
            _ => {}
        }
    }
}
