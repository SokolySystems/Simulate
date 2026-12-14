//! External simulator & portable receiver telemetry ingress (`GDL-90 :4000` and
//! `X-Plane / MSFS ForeFlight UDP :49002`) for [`FlightDeckSession`].

use super::{FlightDeckSession, TelemetrySourceMode};
use flightdeck_link::gdl90::{Gdl90Message, apply_gdl90_message};
use flightdeck_link::telemetry::{OwnshipIdentity, OwnshipState, TelemetryGroup};
use flightdeck_link::xplane_udp::{
    XPlaneUdpMessage, apply_xplane_message, parse_xplane_udp_datagram,
};

impl FlightDeckSession {
    /// Active external simulator label reported by incoming `XGPS`/`XATT`/`XTRA` UDP `:49002` packets.
    #[must_use]
    pub fn external_sim_name(&self) -> Option<&str> {
        self.external_sim_name.as_deref()
    }

    /// Count of decoded messages received from external simulator `UDP :49002` datagrams.
    #[must_use]
    pub const fn external_sim_packets(&self) -> u64 {
        self.external_sim_packets
    }

    /// Ingests raw GDL-90 UDP datagram bytes (`:4000`) at `now_ms`, always feeding `0x14` traffic
    /// and `0x0A` ownship identity into `world-surveillance`.
    pub fn ingest_gdl90_bytes(&mut self, bytes: &[u8], now_ms: u64) {
        let msgs = self.gdl90.ingest(bytes);
        let drive_ownship = self.external_udp_drives_ownship(now_ms);
        let mut scratch = OwnshipState::default();
        for msg in &msgs {
            if let Gdl90Message::UatUplink(uplink) = msg
                && self.planet.is_earth_wgs84()
            {
                let events = self.fisb.ingest_uplink(uplink);
                if !events.is_empty() {
                    let utc_ms = self.effective_weather_utc_ms();
                    self.weather.ingest_fisb_events(&events, utc_ms, now_ms);
                }
            }
            if let Gdl90Message::Ownship(rep) = msg {
                self.gdl90_ownship = Some(OwnshipIdentity {
                    mode_s_code: rep.address,
                    callsign: rep.callsign.clone(),
                });
                if !drive_ownship
                    && self.source_mode == TelemetrySourceMode::ConnextLive
                    && let Some(vs) = rep.vertical_speed_fpm
                {
                    self.ownship.vertical_speed_fpm = Some(vs);
                    self.ownship
                        .clock
                        .mark(TelemetryGroup::VerticalSpeed, now_ms);
                }
            }
            if !drive_ownship
                && self.source_mode == TelemetrySourceMode::ConnextLive
                && let Gdl90Message::Ahrs(ahrs) = msg
                && let Some(ias) = ahrs.indicated_airspeed_kt
            {
                self.ownship.indicated_airspeed_kt = Some(ias);
                self.ownship.clock.mark(TelemetryGroup::Airspeed, now_ms);
            }
            let target_own = if drive_ownship {
                &mut self.ownship
            } else {
                &mut scratch
            };
            if let Some(target) = apply_gdl90_message(target_own, msg, now_ms)
                && self.planet.is_earth_wgs84()
            {
                self.traffic.ingest_gdl90_target(&target, now_ms).ok();
            }
        }
        if drive_ownship {
            self.ownship.refresh_geomag_on(self.epoch, &self.planet);
            self.fusion
                .observe_external_kinematics(&self.ownship, &self.planet, now_ms);
        }
    }

    /// Ingests one X-Plane / MSFS bridge ForeFlight-protocol UDP (`:49002`) datagram (`XGPS`,
    /// `XATT`, `XTRA`) at `now_ms`, returning the count of valid messages applied.
    pub fn ingest_xplane_udp_bytes(&mut self, bytes: &[u8], now_ms: u64) -> u32 {
        let msgs = parse_xplane_udp_datagram(bytes);
        if msgs.is_empty() {
            return 0;
        }
        let drive_ownship = self.external_udp_drives_ownship(now_ms);
        let mut scratch = OwnshipState::default();
        let mut accepted = 0u32;
        for msg in &msgs {
            let sim_name = match msg {
                XPlaneUdpMessage::Gps(gps) => &gps.sim_name,
                XPlaneUdpMessage::Attitude(att) => &att.sim_name,
                XPlaneUdpMessage::Traffic(tr) => &tr.sim_name,
            };
            if self.external_sim_name.as_deref() != Some(sim_name.as_str()) {
                self.external_sim_name = Some(sim_name.clone());
            }
            self.external_sim_packets = self.external_sim_packets.wrapping_add(1);
            accepted = accepted.wrapping_add(1);
            let target_own = if drive_ownship {
                &mut self.ownship
            } else {
                &mut scratch
            };
            if let Some(target) = apply_xplane_message(target_own, msg, now_ms)
                && self.planet.is_earth_wgs84()
            {
                self.traffic
                    .ingest_external_sim_target(&target, now_ms)
                    .ok();
            }
        }
        if drive_ownship {
            self.ownship.refresh_geomag_on(self.epoch, &self.planet);
            self.fusion
                .observe_external_kinematics(&self.ownship, &self.planet, now_ms);
        }
        accepted
    }

    fn external_udp_drives_ownship(&self, now_ms: u64) -> bool {
        let connext_fresh = self
            .ownship
            .clock
            .age_ms(TelemetryGroup::Position, now_ms)
            .is_some_and(|a| a <= 4_500.0);
        self.source_mode == TelemetrySourceMode::Gdl90Live
            || (self.source_mode == TelemetrySourceMode::ConnextLive && !connext_fresh)
    }
}
