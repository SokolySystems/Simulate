//! Ownship telemetry state, per-group arrival clock, and explicit body heading derivation.
//!
//! Mirrors `avionics-link`'s `TelemetryClock` and `PanelInstrumentInput` discipline:
//! each sensor group records its monotonic arrival timestamp (`ms`) so stale or missing
//! channels age out cleanly on display refresh, and void GNSS fixes never feed live
//! flight instruments while remaining inspectable for link diagnostics. Coordinates and
//! heights are interpreted strictly against the caller's declared [`PlanetaryReference`].

pub use crate::guidance::PanelGuidance;
use crate::planet::{Geodetic, PlanetaryReference};
use world_core::{DecimalYear, GeodeticPosition};
use world_geomag::wmm2025;

/// Feet-to-metres exact international conversion factor.
pub const FEET_TO_METRES: f64 = 0.3048;
/// Knots-to-metres-per-second exact nautical conversion factor.
pub const KNOTS_TO_MPS: f64 = 1852.0 / 3600.0;
/// Feet-per-minute to metres-per-second conversion factor.
pub const FPM_TO_MPS: f64 = 0.3048 / 60.0;

/// Sensor group tracked independently for freshness aging.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TelemetryGroup {
    /// Horizontal GNSS position.
    Position,
    /// Height in the body's vertical datum, which can arrive separately from position.
    GeometricAltitude,
    /// GNSS ground track and ground speed vector.
    GroundVector,
    /// Barometric / pressure altitude.
    PressureAltitude,
    /// AHRS pitch, roll, and heading.
    Attitude,
    /// Vertical speed (when supplied by GDL-90 or simulation; absent on Connext).
    VerticalSpeed,
    /// Indicated airspeed (when supplied by air-data computer or simulation; absent on Connext).
    Airspeed,
}

/// Monotonic arrival timestamps (`ms`) per telemetry group.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TelemetryClock {
    position_ms: Option<u64>,
    geometric_altitude_ms: Option<u64>,
    ground_vector_ms: Option<u64>,
    pressure_altitude_ms: Option<u64>,
    attitude_ms: Option<u64>,
    vertical_speed_ms: Option<u64>,
    airspeed_ms: Option<u64>,
}

impl TelemetryClock {
    /// Records arrival of `group` at monotonic `now_ms`.
    pub fn mark(&mut self, group: TelemetryGroup, now_ms: u64) {
        let slot = self.slot_mut(group);
        *slot = Some(slot.map_or(now_ms, |prev| prev.max(now_ms)));
    }

    /// Replace a group's timestamp when switching sources, clearing it for missing data.
    pub fn set(&mut self, group: TelemetryGroup, timestamp_ms: Option<u64>) {
        *self.slot_mut(group) = timestamp_ms;
    }

    /// Monotonic arrival timestamp (`ms`) for `group`, or `None` if never received.
    #[must_use]
    pub const fn timestamp_ms(&self, group: TelemetryGroup) -> Option<u64> {
        *self.slot(group)
    }

    /// Age of `group` in milliseconds at monotonic `now_ms`, or `None` if never received.
    #[must_use]
    pub fn age_ms(&self, group: TelemetryGroup, now_ms: u64) -> Option<f64> {
        let arrived = (*self.slot(group))?;
        Some(now_ms.saturating_sub(arrived) as f64)
    }

    /// Stalest (maximum) age across `groups` that have arrived, matching `AvionicsLinkKit`.
    #[must_use]
    pub fn stalest_age_ms(&self, groups: &[TelemetryGroup], now_ms: u64) -> Option<f64> {
        let mut worst: Option<f64> = None;
        for &group in groups {
            if let Some(age) = self.age_ms(group, now_ms) {
                worst = Some(worst.map_or(age, |cur| cur.max(age)));
            }
        }
        worst
    }

    const fn slot(&self, group: TelemetryGroup) -> &Option<u64> {
        match group {
            TelemetryGroup::Position => &self.position_ms,
            TelemetryGroup::GeometricAltitude => &self.geometric_altitude_ms,
            TelemetryGroup::GroundVector => &self.ground_vector_ms,
            TelemetryGroup::PressureAltitude => &self.pressure_altitude_ms,
            TelemetryGroup::Attitude => &self.attitude_ms,
            TelemetryGroup::VerticalSpeed => &self.vertical_speed_ms,
            TelemetryGroup::Airspeed => &self.airspeed_ms,
        }
    }

    fn slot_mut(&mut self, group: TelemetryGroup) -> &mut Option<u64> {
        match group {
            TelemetryGroup::Position => &mut self.position_ms,
            TelemetryGroup::GeometricAltitude => &mut self.geometric_altitude_ms,
            TelemetryGroup::GroundVector => &mut self.ground_vector_ms,
            TelemetryGroup::PressureAltitude => &mut self.pressure_altitude_ms,
            TelemetryGroup::Attitude => &mut self.attitude_ms,
            TelemetryGroup::VerticalSpeed => &mut self.vertical_speed_ms,
            TelemetryGroup::Airspeed => &mut self.airspeed_ms,
        }
    }
}

/// Ownship Mode-S 24-bit address and flight ID / tail number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnshipIdentity {
    /// 24-bit ICAO Mode-S address (`0x000000..=0xFFFFFF`).
    pub mode_s_code: u32,
    /// Optional trimmed ASCII callsign (e.g. `"N19880"` or `"N9758H"`).
    pub callsign: Option<String>,
}

/// One waypoint decoded from an active flight plan (`FPN/RP:` or scenario route).
#[derive(Clone, Debug, PartialEq)]
pub struct RouteWaypoint {
    /// Waypoint identifier (e.g. `"47N"`, `"SBJ"`, `"KEWR"`).
    pub ident: String,
    /// Planetographic latitude in degrees on the declared body (`0.0` when `has_coords == false`).
    pub latitude_deg: f64,
    /// Planetographic east-positive longitude in degrees on the declared body (`0.0` when `has_coords == false`).
    pub longitude_deg: f64,
    /// Whether wire coordinates are present (`false` for bare GFP database tokens like `:DA:KPDX`).
    pub has_coords: bool,
    /// Optional wire-decoded or imported crossing altitude constraint (`"@2000"`, `">=4000"`, `"<=3000"`, `"2000-4000"`).
    pub altitude_constraint: Option<String>,
}

/// Published full route and active leg endpoints.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ActiveRoute {
    /// Navigation overlay received independently of the flight plan.
    pub panel_guidance: PanelGuidance,
    /// Last OBS direction outside the passage dead band.
    pub obs_from: bool,
    /// Ordered route waypoints.
    pub waypoints: Vec<RouteWaypoint>,
    /// Active leg origin and destination (`from`, `to`).
    pub active_leg: Option<(RouteWaypoint, RouteWaypoint)>,
    /// Standalone active Direct-To destination when `svc 0x50, src 0x10` carries `:OF:<dest>`.
    pub direct_to: Option<RouteWaypoint>,
    /// Decoded Garmin GFP departure procedure and/or runway tag (`:D:` / `:R:`).
    pub departure_tag: Option<String>,
    /// Decoded Garmin GFP arrival procedure tag (`:A:`).
    pub arrival_tag: Option<String>,
    /// Decoded Garmin GFP instrument approach tag (`:AP:`).
    pub approach_tag: Option<String>,
}

impl ActiveRoute {
    /// Updates `active_leg` and `direct_to` from a decoded `svc 0x50, src 0x10` waypoint list.
    pub fn apply_active_leg_waypoints(&mut self, wps: &[RouteWaypoint]) {
        self.set_guidance(match wps {
            [from, to, ..] => PanelGuidance::Leg {
                from: from.clone(),
                to: to.clone(),
            },
            [to] => PanelGuidance::DirectTo {
                origin: None,
                to: to.clone(),
            },
            [] => PanelGuidance::None,
        });
    }
}

/// Paired motion readings from a continuous panel attitude stream.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PanelDynamics {
    /// Arrival time of the second heading, on the session clock.
    pub received_ms: u64,
    /// Clockwise heading rate, in radians per second.
    pub heading_rate_rps: f64,
    /// Optional lateral specific force along body +Y, metres per second squared.
    pub lateral_mps2: Option<f32>,
}

/// Usability of an individual displayed value. A hold never changes its clock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Freshness {
    /// Absent or expired.
    #[default]
    Lost = 0,
    /// Within the normal age limit.
    Fresh = 1,
    /// Stationary device with continuous inertial evidence.
    Held = 2,
}

/// Immutable decisions for the current instrument and dock frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Readings {
    /// Track requires a usable vector in addition to scalar speed.
    pub track: Freshness,
    /// Position driving the navigation view.
    pub position: Freshness,
    /// Scalar ground speed, independent of course availability.
    pub speed: Freshness,
    /// Altitude selected for the tape.
    pub height: Freshness,
    /// Selected GPS height has a reported error greater than 30 metres.
    pub uncertain_height: bool,
    /// A lost height is solely an expired, stationary phone or tablet observation.
    pub expired_device_height: bool,
    /// Speed came from this device.
    pub device: bool,
    /// No air data source has supplied indicated airspeed.
    pub no_ias: bool,
    /// Pilot calibration was invalidated by a screen change.
    pub mount_dropped: bool,
    /// Manual level action is available.
    pub offer_level: bool,
    /// Unconfirmed mount on the ground, unsuitable for extreme-attitude warnings.
    pub ground_auto: bool,
}

/// Complete ownship navigation and attitude snapshot with explicit validity flags.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OwnshipState {
    /// Presentation state, independent of sensor timestamps.
    pub readings: Readings,
    /// Resolved display only. Never used as a navigation or traffic height.
    pub altimetry: Option<std::sync::Arc<crate::altimetry::Indication>>,
    /// Latest GNSS latitude in degrees (retained even if `gnss_valid == false` for diagnosis).
    pub latitude_deg: Option<f64>,
    /// Latest GNSS longitude in degrees.
    pub longitude_deg: Option<f64>,
    /// Geometric / GNSS altitude above MSL in metres.
    pub gnss_altitude_m: Option<f64>,
    /// Tracked GNSS satellite count when reported.
    pub satellites: Option<u8>,
    /// Whether the GNSS position fix is valid for flight instruments.
    pub gnss_valid: bool,
    /// Host barometer reading in feet. Cabin-only diagnostics, never aircraft air data.
    pub cabin_pressure_altitude_ft: Option<f64>,
    /// Retain STD on descent through the 200-foot transition band.
    pub standard_pressure: bool,
    /// Aircraft pressure altitude in feet (`service 0x22` or GDL-90 `0x0A`).
    pub pressure_altitude_ft: Option<f64>,
    /// True ground track in degrees `[0, 360)`.
    pub ground_track_true_deg: Option<f64>,
    /// Ground speed in knots.
    pub ground_speed_kt: Option<f64>,
    /// Whether the ground track/speed vector is valid for flight instruments.
    pub ground_vector_valid: bool,
    /// Vertical speed in feet per minute (`None` on Connext-only links so VSI honestly flags).
    pub vertical_speed_fpm: Option<f64>,
    /// Indicated airspeed in knots (`None` on Connext-only links so IAS honestly flags).
    pub indicated_airspeed_kt: Option<f64>,
    /// Confirmed magnetic heading in degrees `[0, 360)`.
    pub magnetic_heading_deg: Option<f64>,
    /// True heading in degrees `[0, 360)` when directly sensed or resolved via WMM2025.
    pub true_heading_deg: Option<f64>,
    /// Pitch angle in degrees, positive nose-up.
    pub pitch_deg: Option<f64>,
    /// Roll angle in degrees, positive right-wing-down.
    pub roll_deg: Option<f64>,
    /// Dynamics only for the selected panel attitude.
    pub panel_dynamics: Option<PanelDynamics>,
    /// Slip/skid lateral acceleration in Gs when reported.
    pub slip_skid_g: Option<f64>,
    /// Raw Connext AHRS dynamic counts (`axes[3..6]`) kept for link diagnostics.
    pub raw_ahrs_axes_456: Option<[i16; 3]>,
    /// RMC variation retained separately from the ownship magnetic model.
    pub panel_variation_deg_east: Option<f64>,
    /// Magnetic variation in degrees (east positive) from NMEA RMC or WMM2025.
    pub magnetic_variation_deg_east: Option<f64>,
    /// Ownship Mode-S and callsign identity.
    pub identity: Option<OwnshipIdentity>,
    /// Published panel route and active leg.
    pub route: ActiveRoute,
    /// Monotonic arrival clock per telemetry group.
    pub clock: TelemetryClock,
}

impl OwnshipState {
    /// Geometric height for position and flight-path calculations.
    #[must_use]
    pub fn best_altitude_m(&self) -> Option<f64> {
        self.navigation_height_m()
    }

    /// Aircraft pressure altitude for the STD tape at transition or without GPS height.
    #[must_use]
    pub fn tape_pressure_ft(&self) -> Option<f64> {
        self.pressure_altitude_ft.filter(|ft| {
            ft.is_finite()
                && (self.navigation_height_m().is_none()
                    || *ft >= 18_000.
                    || (self.standard_pressure && *ft >= 17_800.))
        })
    }

    /// Records a vertical solution independently of the horizontal position clock.
    pub fn set_geometric_altitude(&mut self, height_m: Option<f64>, now_ms: u64) {
        self.gnss_altitude_m = height_m.filter(|m| m.is_finite());
        if self.gnss_altitude_m.is_some() {
            self.clock.mark(TelemetryGroup::GeometricAltitude, now_ms);
        }
    }

    /// Geometric navigation height for map filters, in metres above the declared datum.
    #[must_use]
    pub fn navigation_height_m(&self) -> Option<f64> {
        self.gnss_altitude_m
            .filter(|m| self.gnss_valid && m.is_finite())
    }

    /// Geometric height for the synthetic vision camera in the declared datum.
    #[must_use]
    pub fn camera_height_m(&self) -> Option<f64> {
        self.navigation_height_m()
    }

    /// Flight-valid [`Geodetic`] on the explicitly declared [`PlanetaryReference`].
    #[must_use]
    pub fn valid_body_geodetic(&self, planet: &PlanetaryReference) -> Option<Geodetic> {
        if !self.gnss_valid {
            return None;
        }
        let lat = self.latitude_deg?;
        let lon = self.longitude_deg?;
        if !lat.is_finite()
            || !lon.is_finite()
            || !(-90.0..=90.0).contains(&lat)
            || !(-180.0..=180.0).contains(&lon)
        {
            return None;
        }
        let alt_datum_m = self.camera_height_m().unwrap_or(0.0);
        Some(planet.geodetic_from_datum(lat, lon, alt_datum_m))
    }

    /// Flight-valid `world_core::GeodeticPosition` **only** when `planet.is_earth_wgs84()` holds.
    /// Returns `None` on non-Earth bodies (`Moon`, `Mars`) so Earth-specific crates (`WMM2025`,
    /// `FAA NASR`, `ADS-B`) never receive lunar or Martian coordinates.
    #[must_use]
    pub fn valid_earth_wgs84_position(
        &self,
        planet: &PlanetaryReference,
    ) -> Option<GeodeticPosition> {
        let geo = self.valid_body_geodetic(planet)?;
        let lat = self.latitude_deg?;
        let lon = self.longitude_deg?;
        planet.earth_wgs84_position(lat, lon, geo.height_m)
    }

    /// Resolves geomagnetic declination and true heading on `planet`:
    /// - On `WGS-84` Earth, evaluates `WMM2025` at `epoch` (falling back to reported ramp coordinates
    ///   when a valid fix is not yet locked, so AHRS headings still resolve cleanly to true north).
    /// - On non-Earth bodies without a global dipole model, clears geomagnetic variation so
    ///   instruments present true planetographic heading honestly.
    pub fn refresh_geomag_on(&mut self, epoch: DecimalYear, planet: &PlanetaryReference) {
        if !planet.is_earth_wgs84() {
            self.magnetic_variation_deg_east = None;
            self.magnetic_heading_deg = None;
            return;
        }
        let geomag_pos = self.valid_earth_wgs84_position(planet).or_else(|| {
            let lat = self.latitude_deg?;
            let lon = self.longitude_deg?;
            (lat.is_finite()
                && lon.is_finite()
                && (-90.0..=90.0).contains(&lat)
                && (-180.0..=180.0).contains(&lon)
                && (lat.abs() > 1e-4 || lon.abs() > 1e-4))
                .then(|| planet.earth_wgs84_position(lat, lon, self.gnss_altitude_m.unwrap_or(0.0)))
                .flatten()
        });
        if let Some(pos) = geomag_pos
            && let Ok(field) = wmm2025(pos, epoch)
        {
            self.magnetic_variation_deg_east = Some(field.declination_rad().to_degrees());
        }
        self.refresh_panel_guidance();
        if let Some(mag_deg) = self.magnetic_heading_deg {
            if let Some(var_east) = self.magnetic_variation_deg_east {
                self.true_heading_deg = Some((mag_deg + var_east).rem_euclid(360.0));
            } else {
                self.true_heading_deg = Some(mag_deg.rem_euclid(360.0));
            }
        } else if let Some(true_deg) = self.true_heading_deg {
            if let Some(var_east) = self.magnetic_variation_deg_east {
                self.magnetic_heading_deg = Some((true_deg - var_east).rem_euclid(360.0));
            } else {
                self.magnetic_heading_deg = Some(true_deg.rem_euclid(360.0));
            }
        }
    }
}
