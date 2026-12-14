//! Phase-of-flight awareness, tactical display tiering, smart clutter suppression, and
//! distance-aware altitude tagging for fused `world-surveillance` traffic targets.

use super::{METRES_PER_NM, TrafficDisplayTarget, TrafficThreat};
use crate::telemetry::{FEET_TO_METRES, OwnshipState};
use world_core::{GeodeticPosition, LocalTangentPlane};

/// Lightweight landing-runway bounding box passed from `flightdeck-core` without coupling
/// `flightdeck-link` directly to `flightbag-airports`.
#[derive(Clone, Debug, PartialEq)]
pub struct RunwayEnvelope {
    /// Runway identifier (e.g. `"KEWR RWY 22L"`).
    pub ident: String,
    /// Landing threshold latitude in degrees.
    pub threshold_lat_deg: f64,
    /// Landing threshold longitude in degrees.
    pub threshold_lon_deg: f64,
    /// Opposite runway end latitude in degrees.
    pub opposite_lat_deg: f64,
    /// Opposite runway end longitude in degrees.
    pub opposite_lon_deg: f64,
    /// Published runway pavement width in metres.
    pub width_m: f64,
    /// Runway threshold elevation MSL in metres.
    pub elevation_msl_m: f64,
}

/// Ownship operational flight phase used to tier surrounding traffic without hiding safety threats.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OwnshipFlightPhase {
    /// No valid live ownship GNSS fix (viewing remote/map viewport traffic).
    #[default]
    NoOwnshipFix = 0,
    /// Ownship on or immediately adjacent to airport surface (`GS < 30 kt` & `AGL < 120 ft`).
    OnGround = 1,
    /// Low-altitude departure climb (`AGL < 3,000 ft`, `VS >= +250 fpm`).
    TakeoffClimb = 2,
    /// Enroute / maneuvering flight.
    Enroute = 3,
    /// Terminal descent (`AGL < 3,000 ft`, `VS <= -150 fpm`).
    TerminalApproach = 4,
    /// Aligned inside `3.5 NM` short final to a known destination runway threshold.
    ShortFinal = 5,
}

impl OwnshipFlightPhase {
    /// Stable integer wire code for `FDKF` v4 serialization.
    #[must_use]
    pub const fn code(self) -> u8 {
        self as u8
    }

    /// Reconstructs an [`OwnshipFlightPhase`] from a wire code (`0..=5`).
    #[must_use]
    pub const fn from_code(code: u8) -> Self {
        match code {
            1 => Self::OnGround,
            2 => Self::TakeoffClimb,
            3 => Self::Enroute,
            4 => Self::TerminalApproach,
            5 => Self::ShortFinal,
            _ => Self::NoOwnshipFix,
        }
    }

    /// Concise cockpit telemetry badge (`"NO FIX"`, `"GND"`, `"CLIMB"`, `"ENRT"`, `"APCH"`, `"FINAL"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NoOwnshipFix => "NO FIX",
            Self::OnGround => "GND",
            Self::TakeoffClimb => "CLIMB",
            Self::Enroute => "ENRT",
            Self::TerminalApproach => "APCH",
            Self::ShortFinal => "FINAL",
        }
    }
}

/// Priority tier assigned to each displayed traffic target.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum TrafficDisplayTier {
    /// Active TCAS/CPA `TA` or `RA` collision threat (never filtered out).
    CollisionThreat = 0,
    /// Surface or low-altitude target inside the active runway safety box on short final (never filtered).
    RunwayOccupancyCandidate = 1,
    /// Proximate airborne traffic within `6 NM` and `±1,200 ft` (never filtered).
    ProximateAirborne = 2,
    /// Traffic within tactical band (`±3,500 ft` airborne, or nearby ramp surface when on ground).
    RelevantBand = 3,
    /// High-altitude / distant background traffic suppressed in `Smart` / `VerticalBand` modes.
    #[default]
    BackgroundTraffic = 4,
}

impl TrafficDisplayTier {
    /// Reconstructs a [`TrafficDisplayTier`] from a wire byte (`0..=4`).
    #[must_use]
    pub const fn from_code(code: u8) -> Self {
        match code {
            0 => Self::CollisionThreat,
            1 => Self::RunwayOccupancyCandidate,
            2 => Self::ProximateAirborne,
            3 => Self::RelevantBand,
            _ => Self::BackgroundTraffic,
        }
    }
}

/// User-selectable traffic clutter policy (`Smart` is default).
#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TrafficFilterMode {
    /// Phase-aware filtering preserving safety threats while suppressing irrelevant surface/FL clutter.
    #[default]
    Smart = 0,
    /// Strict airborne vertical band (`±vertical_band_ft`) plus safety threats.
    VerticalBand = 1,
    /// Unfiltered display of all non-ownship tracks.
    All = 2,
}

impl TrafficFilterMode {
    /// Reconstructs a [`TrafficFilterMode`] from a wire/JSON code (`0..=2`).
    #[must_use]
    pub const fn from_code(code: u8) -> Self {
        match code {
            1 => Self::VerticalBand,
            2 => Self::All,
            _ => Self::Smart,
        }
    }
}

/// Snapshot evaluation context controlling phase-aware traffic tiering and clutter suppression.
#[derive(Clone, Debug, PartialEq)]
pub struct TrafficContext {
    /// Active user filter mode (`Smart`, `VerticalBand`, `All`).
    pub filter_mode: TrafficFilterMode,
    /// Current 2D map zoom level (gates ground traffic visibility on airport diagrams).
    pub viewport_zoom: f32,
    /// Vertical filter half-band in feet (default `3,500 ft`).
    pub vertical_band_ft: i32,
    /// Optional destination landing runway envelope used for [`OwnshipFlightPhase::ShortFinal`].
    pub destination_runway: Option<RunwayEnvelope>,
}

impl Default for TrafficContext {
    fn default() -> Self {
        Self {
            filter_mode: TrafficFilterMode::Smart,
            viewport_zoom: 10.0,
            vertical_band_ft: 3_500,
            destination_runway: None,
        }
    }
}

/// Classifies ownship operational phase from GNSS validity, AGL height, vertical speed, and runway alignment.
#[must_use]
pub fn classify_ownship_phase(
    ownship: &OwnshipState,
    agl_ft: Option<f64>,
    runway: Option<&RunwayEnvelope>,
) -> OwnshipFlightPhase {
    if !ownship.gnss_valid {
        return OwnshipFlightPhase::NoOwnshipFix;
    }
    let gs_kt = ownship.ground_speed_kt.unwrap_or(0.0);
    let agl = agl_ft.unwrap_or(1_000.0);
    if gs_kt < 30.0 && agl < 120.0 {
        return OwnshipFlightPhase::OnGround;
    }
    if let (Some(rwy), Some(lat), Some(lon)) =
        (runway, ownship.latitude_deg, ownship.longitude_deg)
        && agl < 1_500.0
        && is_aligned_short_final(lat, lon, ownship.ground_track_true_deg, rwy)
    {
        return OwnshipFlightPhase::ShortFinal;
    }
    let vs_fpm = ownship.vertical_speed_fpm.unwrap_or(0.0);
    if agl < 3_000.0 && vs_fpm <= -150.0 {
        return OwnshipFlightPhase::TerminalApproach;
    }
    if agl < 3_000.0 && vs_fpm >= 250.0 {
        return OwnshipFlightPhase::TakeoffClimb;
    }
    OwnshipFlightPhase::Enroute
}

/// Assigns a tactical [`TrafficDisplayTier`] to a single candidate traffic target.
#[must_use]
pub fn classify_target_tier(
    target: &TrafficDisplayTarget,
    phase: OwnshipFlightPhase,
    runway: Option<&RunwayEnvelope>,
) -> TrafficDisplayTier {
    if target.threat >= TrafficThreat::TrafficAdvisory {
        return TrafficDisplayTier::CollisionThreat;
    }
    if phase == OwnshipFlightPhase::ShortFinal
        && let Some(rwy) = runway
        && is_within_runway_safety_box(target, rwy)
    {
        return TrafficDisplayTier::RunwayOccupancyCandidate;
    }
    if !target.on_ground
        && (target.threat >= TrafficThreat::Proximate
            || (target.slant_range_nm <= 6.0 && target.rel_altitude_hundreds_ft.abs() <= 12))
    {
        return TrafficDisplayTier::ProximateAirborne;
    }
    if !target.on_ground && target.slant_range_nm <= 25.0 && target.rel_altitude_hundreds_ft.abs() <= 35 {
        return TrafficDisplayTier::RelevantBand;
    }
    if target.on_ground && phase == OwnshipFlightPhase::OnGround && target.slant_range_nm <= 5.0 {
        return TrafficDisplayTier::RelevantBand;
    }
    TrafficDisplayTier::BackgroundTraffic
}

/// Evaluates whether `target` should be shown under `ctx` while preserving all safety-critical tiers.
#[must_use]
pub fn evaluate_visibility(
    tier: TrafficDisplayTier,
    target: &TrafficDisplayTarget,
    phase: OwnshipFlightPhase,
    ctx: &TrafficContext,
) -> bool {
    if matches!(
        tier,
        TrafficDisplayTier::CollisionThreat
            | TrafficDisplayTier::RunwayOccupancyCandidate
            | TrafficDisplayTier::ProximateAirborne
    ) {
        return true;
    }
    match ctx.filter_mode {
        TrafficFilterMode::All => true,
        TrafficFilterMode::VerticalBand => {
            if phase == OwnshipFlightPhase::NoOwnshipFix {
                return !target.on_ground || ctx.viewport_zoom >= 13.0;
            }
            !target.on_ground
                && target.rel_altitude_hundreds_ft.saturating_mul(100).abs() <= ctx.vertical_band_ft
        }
        TrafficFilterMode::Smart => smart_visibility(target, phase, ctx),
    }
}

fn smart_visibility(
    target: &TrafficDisplayTarget,
    phase: OwnshipFlightPhase,
    ctx: &TrafficContext,
) -> bool {
    let band_hundreds = (ctx.vertical_band_ft / 100).max(5);
    match phase {
        OwnshipFlightPhase::NoOwnshipFix => !target.on_ground || ctx.viewport_zoom >= 13.0,
        OwnshipFlightPhase::OnGround => {
            if target.on_ground {
                target.slant_range_nm <= 2.0
                    || (target.slant_range_nm <= 5.0 && ctx.viewport_zoom >= 12.0)
            } else {
                target.slant_range_nm <= 25.0 && target.rel_altitude_hundreds_ft.abs() <= band_hundreds
            }
        }
        OwnshipFlightPhase::TakeoffClimb
        | OwnshipFlightPhase::TerminalApproach
        | OwnshipFlightPhase::ShortFinal => {
            !target.on_ground
                && target.slant_range_nm <= 30.0
                && target.rel_altitude_hundreds_ft.abs() <= band_hundreds
        }
        OwnshipFlightPhase::Enroute => {
            if target.on_ground {
                ctx.viewport_zoom >= 13.5 && target.slant_range_nm <= 10.0
            } else {
                target.slant_range_nm <= 40.0 && target.rel_altitude_hundreds_ft.abs() <= band_hundreds
            }
        }
    }
}

/// Formats relative altitude (`+12↑`) near ownship or absolute altitude/FL (`FL340`, `045`, `GND`)
/// when ownship has no live GNSS fix or the target is remote (`> 40 NM`).
#[must_use]
pub fn format_altitude_tag(target: &TrafficDisplayTarget, phase: OwnshipFlightPhase) -> String {
    if target.on_ground {
        return "GND".to_owned();
    }
    let arrow = super::projection::vertical_trend_arrow(target.vertical_trend);
    if phase == OwnshipFlightPhase::NoOwnshipFix || target.slant_range_nm > 40.0 {
        let alt_ft = (f64::from(target.altitude_msl_m) / FEET_TO_METRES).round() as i32;
        let hundreds = (alt_ft / 100).max(0);
        if alt_ft >= 18_000 {
            return format!("FL{hundreds:03}{arrow}");
        }
        return format!("{hundreds:03}{arrow}");
    }
    if target.rel_altitude_hundreds_ft == 0 {
        format!("00{arrow}")
    } else {
        format!("{:+03}{arrow}", target.rel_altitude_hundreds_ft)
    }
}

fn is_aligned_short_final(
    lat_deg: f64,
    lon_deg: f64,
    track_deg: Option<f64>,
    rwy: &RunwayEnvelope,
) -> bool {
    let origin = GeodeticPosition::wgs84(rwy.threshold_lat_deg, rwy.threshold_lon_deg, 0.0);
    let Ok(plane) = LocalTangentPlane::new(origin) else {
        return false;
    };
    let Ok(opp) = plane.to_ned(GeodeticPosition::wgs84(
        rwy.opposite_lat_deg,
        rwy.opposite_lon_deg,
        0.0,
    )) else {
        return false;
    };
    let Ok(own) = plane.to_ned(GeodeticPosition::wgs84(lat_deg, lon_deg, 0.0)) else {
        return false;
    };
    let rwy_len = libm::hypot(opp.north_m, opp.east_m).max(1.0);
    let rwy_hdg_deg = libm::atan2(opp.east_m, opp.north_m).to_degrees().rem_euclid(360.0);
    let dist_nm = libm::hypot(own.north_m, own.east_m) / METRES_PER_NM;
    let along_m = (own.north_m * opp.north_m + own.east_m * opp.east_m) / rwy_len;
    if dist_nm > 3.5 || along_m > 300.0 {
        return false;
    }
    match track_deg {
        Some(trk) => angular_diff_deg(trk, rwy_hdg_deg) <= 35.0,
        None => true,
    }
}

fn is_within_runway_safety_box(target: &TrafficDisplayTarget, rwy: &RunwayEnvelope) -> bool {
    let origin = GeodeticPosition::wgs84(rwy.threshold_lat_deg, rwy.threshold_lon_deg, 0.0);
    let Ok(plane) = LocalTangentPlane::new(origin) else {
        return false;
    };
    let Ok(opp) = plane.to_ned(GeodeticPosition::wgs84(
        rwy.opposite_lat_deg,
        rwy.opposite_lon_deg,
        0.0,
    )) else {
        return false;
    };
    let Ok(tgt) = plane.to_ned(GeodeticPosition::wgs84(
        target.latitude_deg,
        target.longitude_deg,
        0.0,
    )) else {
        return false;
    };
    let len_m = libm::hypot(opp.north_m, opp.east_m);
    if len_m < 100.0 {
        return false;
    }
    let ux = opp.east_m / len_m;
    let uy = opp.north_m / len_m;
    let along = tgt.east_m * ux + tgt.north_m * uy;
    let lateral = (tgt.east_m * uy - tgt.north_m * ux).abs();
    let alt_diff_ft = ((f64::from(target.altitude_msl_m) - rwy.elevation_msl_m) / FEET_TO_METRES).abs();
    (-200.0..=(len_m + 200.0)).contains(&along)
        && lateral <= (rwy.width_m * 0.5 + 60.0)
        && alt_diff_ft <= 300.0
}

fn angular_diff_deg(a: f64, b: f64) -> f64 {
    let diff = (a - b).rem_euclid(360.0);
    if diff > 180.0 { 360.0 - diff } else { diff }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_target(alt_msl_ft: f64, rel_hundreds: i32, range_nm: f32, on_ground: bool) -> TrafficDisplayTarget {
        TrafficDisplayTarget {
            track_id: 1,
            address_hex: "A00001".to_owned(),
            callsign: "N12345".to_owned(),
            placard: String::new(),
            latitude_deg: 40.6925,
            longitude_deg: -74.1687,
            altitude_msl_m: (alt_msl_ft * FEET_TO_METRES) as f32,
            ground_speed_kt: 250.0,
            offset_enu_m: [0.0, 0.0, 0.0],
            velocity_enu_mps: [0.0, 0.0, 0.0],
            track_true_deg: Some(220.0),
            slant_range_nm: range_nm,
            rel_altitude_hundreds_ft: rel_hundreds,
            vertical_trend: 1,
            time_to_cpa_s: 0.0,
            cpa_horizontal_m: 10_000.0,
            threat: TrafficThreat::Other,
            on_ground,
            active: true,
            delivery_code: 3,
            source_mask: 4,
            ownship_shadow: false,
            display_tier: TrafficDisplayTier::BackgroundTraffic,
            visible_in_filter: true,
            altitude_tag: String::new(),
        }
    }

    #[test]
    fn high_altitude_cruise_clutter_hidden_when_on_ground_in_smart_mode() {
        let target = sample_target(34_000.0, 339, 12.0, false);
        let tier = classify_target_tier(&target, OwnshipFlightPhase::OnGround, None);
        assert_eq!(tier, TrafficDisplayTier::BackgroundTraffic);
        let visible = evaluate_visibility(tier, &target, OwnshipFlightPhase::OnGround, &TrafficContext::default());
        assert!(!visible);
    }

    #[test]
    fn safety_tiers_never_hidden_even_in_vertical_band_mode() {
        let mut ta = sample_target(8_000.0, 75, 1.0, false);
        ta.threat = TrafficThreat::TrafficAdvisory;
        let tier = classify_target_tier(&ta, OwnshipFlightPhase::OnGround, None);
        assert_eq!(tier, TrafficDisplayTier::CollisionThreat);
        let ctx = TrafficContext {
            filter_mode: TrafficFilterMode::VerticalBand,
            ..TrafficContext::default()
        };
        assert!(evaluate_visibility(tier, &ta, OwnshipFlightPhase::OnGround, &ctx));
    }

    #[test]
    fn remote_and_no_fix_use_absolute_flight_level_tags() {
        let remote = sample_target(34_000.0, 339, 55.0, false);
        assert_eq!(format_altitude_tag(&remote, OwnshipFlightPhase::Enroute), "FL340↑");
        assert_eq!(format_altitude_tag(&remote, OwnshipFlightPhase::NoOwnshipFix), "FL340↑");

        let nearby = sample_target(4_500.0, 12, 5.0, false);
        assert_eq!(format_altitude_tag(&nearby, OwnshipFlightPhase::Enroute), "+12↑");
    }

    #[test]
    fn short_final_runway_occupancy_is_promoted() {
        let rwy = RunwayEnvelope {
            ident: "KEWR RWY 22L".to_owned(),
            threshold_lat_deg: 40.7016,
            threshold_lon_deg: -74.1605,
            opposite_lat_deg: 40.6776,
            opposite_lon_deg: -74.1782,
            width_m: 45.0,
            elevation_msl_m: 5.0,
        };
        let mut on_rwy = sample_target(20.0, -5, 1.8, true);
        on_rwy.latitude_deg = 40.6896;
        on_rwy.longitude_deg = -74.16935;
        let tier = classify_target_tier(&on_rwy, OwnshipFlightPhase::ShortFinal, Some(&rwy));
        assert_eq!(tier, TrafficDisplayTier::RunwayOccupancyCandidate);
        assert!(evaluate_visibility(
            tier,
            &on_rwy,
            OwnshipFlightPhase::ShortFinal,
            &TrafficContext::default()
        ));
    }
}
