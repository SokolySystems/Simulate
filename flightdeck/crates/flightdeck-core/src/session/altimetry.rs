//! Collect observations upstream of dead reckoning and portable pressure fusion.
mod cabin;
mod stations;
use super::{FlightDeckSession, TelemetrySourceMode};
use flightdeck_ownship::{
    FEET_TO_METRES, OwnshipState, TelemetryGroup,
    altimetry::{Altimeter, Dial, FRESH_MS, Indication, Inputs},
    flight_phase::FlightPhase,
    planet::VerticalDatumKind,
    telemetry::Freshness,
};
use great_circle::LatLon;
use std::sync::Arc;

#[derive(Default)]
pub(super) struct Barometer {
    dial: Altimeter,
    revision: u64,
    landed_since_frame: bool,
    position_ms: Option<u64>,
    device_position: bool,
    device_height: bool,
    pub(super) cabin: cabin::Cabin,
    pub(super) reports: stations::Reports,
    pub(super) panel: Option<(u64, f64)>,
}

fn height(own: &OwnshipState, now: u64) -> Option<(u64, f64)> {
    let time = own.clock.timestamp_ms(TelemetryGroup::GeometricAltitude)?;
    if now.checked_sub(time)? > FRESH_MS {
        return None;
    }
    Some((time, own.navigation_height_m()? / FEET_TO_METRES))
}

fn position(own: &OwnshipState, now: u64) -> Option<(u64, LatLon)> {
    let time = own.clock.timestamp_ms(TelemetryGroup::Position)?;
    if !own.gnss_valid || now.checked_sub(time)? > FRESH_MS {
        return None;
    }
    Some((time, LatLon::new(own.latitude_deg?, own.longitude_deg?)))
}

impl FlightDeckSession {
    /// Pilot input only. Takes effect with the next rendered frame.
    pub fn dial_altimeter(&mut self, dial: Dial) -> bool {
        self.barometer.dial.dial(dial)
    }

    /// Same immutable tape decision as the last rendered HUD.
    pub fn altimetry(&self) -> Option<&Indication> {
        self.last_fused_ownship.as_ref()?.altimetry.as_deref()
    }

    /// Change counter for the tape only, independent of the slower receiver poll.
    pub fn altimetry_revision(&self) -> u64 {
        self.barometer.revision
    }

    pub(super) fn publish_ownship(&mut self, own: &OwnshipState) {
        if self.last_fused_ownship.is_none() || self.altimetry() != own.altimetry.as_deref() {
            self.barometer.revision = self.barometer.revision.wrapping_add(1);
        }
        self.barometer.landed_since_frame = false;
        self.last_fused_ownship = Some(own.clone());
    }

    pub(super) fn barometer_phase(&mut self) {
        if self.barometer.dial.observe_phase(self.flight.phase()) {
            self.panel_sync.landed();
            self.barometer.landed_since_frame = true;
            self.barometer.cabin = Default::default();
        }
    }

    // A poll can arrive between two render passes. Withdraw invalid evidence
    // without publishing a different class or setting ahead of its frame.
    pub(super) fn status_altimetry(&self, now: u64) -> Option<Indication> {
        if self.barometer.landed_since_frame {
            return None;
        }
        let held = self.held_device_time(now);
        let mut out = self
            .altimetry()?
            .status_with_hold(now, held.filter(|_| self.barometer.device_height));
        let located = self
            .barometer
            .position_ms
            .and_then(|t| now.checked_sub(t))
            .is_some_and(|age| age <= FRESH_MS)
            || (self.barometer.device_position
                && held.is_some()
                && held == self.barometer.position_ms);
        if !located
            || out
                .station
                .as_ref()
                .is_some_and(|s| !self.barometer.reports.current(s, now))
        {
            out.withdraw_station();
        }
        if !located || !self.flight.speed_fresh(now) {
            out.field = None;
        }
        Some(out)
    }

    pub(super) fn local_ownship(&mut self, now_ms: u64) -> OwnshipState {
        self.sync_device_phase();
        let mut fused_own = self.fusion.resolve_ownship(
            &self.ownship,
            self.source_mode,
            self.epoch,
            &self.planet,
            now_ms,
        );

        self.prepare_altimetry(&mut fused_own, now_ms);
        self.select_motion(&mut fused_own, now_ms);
        fused_own
    }

    fn held_device_time(&self, now: u64) -> Option<u64> {
        if self.fusion.device_age(now) != Freshness::Held {
            return None;
        }
        self.fusion
            .device_gnss_snapshot(now)?
            .clock
            .timestamp_ms(TelemetryGroup::Position)
    }

    fn prepare_altimetry(&mut self, own: &mut OwnshipState, now: u64) {
        self.observe_flight(own, now);
        if self.source_mode == TelemetrySourceMode::KmlReplay
            || !self.planet.is_earth_wgs84()
            || self.planet.vertical_datum != VerticalDatumKind::OrthometricMslEgm96
        {
            return;
        }
        let device = self.fusion.device_gnss_snapshot(now);
        let primary = height(&self.ownship, now);
        let held = self.held_device_time(now);
        let gps = primary.or_else(|| height(device?, held.unwrap_or(now)));
        let external = position(&self.ownship, now);
        let pos = external.or_else(|| position(device?, held.unwrap_or(now)));
        self.barometer.device_position = external.is_none() && pos.is_some();
        self.barometer.device_height = primary.is_none() && gps.is_some();
        self.barometer.position_ms = pos.map(|(ms, _)| ms);
        let pos = pos.map(|(_, p)| p);
        let phase = if self.flight.phase() == FlightPhase::OnGround && !self.flight.speed_fresh(now)
        {
            FlightPhase::Unknown
        } else {
            self.flight.phase()
        };
        let ground = phase == FlightPhase::OnGround;
        let nearby = pos
            .map(|p| self.barometer.reports.nearby(p, now, ground))
            .unwrap_or_default();
        let inputs = Inputs {
            now,
            panel: self.barometer.panel,
            gps,
            phase,
            station: nearby.station,
            airport: nearby.airport,
        };
        let tape = self
            .barometer
            .dial
            .frame_with_hold(&inputs, held.filter(|_| primary.is_none()));
        own.readings.expired_device_height = tape.feet.is_none()
            && tape.class == flightdeck_ownship::altimetry::Class::Msl
            && self.fusion.expired_phone_height(now);
        if tape.class == flightdeck_ownship::altimetry::Class::Msl && self.barometer.device_height {
            own.readings.height = self.fusion.device_age(now);
            own.readings.uncertain_height = self.fusion.height_approximate();
        }
        self.barometer
            .cabin
            .observe(&inputs, &tape, self.fusion.cabin(), primary.is_none());
        own.altimetry = Some(Arc::new(tape));
    }
}
