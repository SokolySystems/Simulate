//! Place-Bearing-Distance (`FRD`) and crossing-radial (`XRAD`) geodesic resolvers.

use flightbag::AirportDatabase;
use flightdeck_ownship::planet::earth_mag_var_east_deg;
use great_circle::{LatLon, METRES_PER_NM, Sphere, courses_meet};

use super::super::simwpt::{NavPointKind, NavPointRecord, SimWptIndex};
use super::super::symbology::is_legacy_vot_record;

const MAX_XRAD_SEPARATION_DEG: f64 = 45.0;

/// Parsed FRD or crossing-radial solution ready to wrap as a synthetic search feature.
pub(super) struct RadialResolution {
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub ident: String,
    pub display_name: String,
    pub region: &'static str,
}

/// Parses a Fix-Radial-Distance token (`JFK180020`, `KEWR090010`) with NAVAID preference
/// and WMM2025 magnetic variation fallback.
pub(super) fn parse_frd(
    token: &str,
    index: Option<&SimWptIndex>,
    db: &AirportDatabase,
    sphere: Sphere,
    near: Option<(f64, f64)>,
) -> Option<RadialResolution> {
    let (anchor_ident, radial_dist, bearing_u32, dist_u32) = split_frd(token)?;

    let (lat0, lon0, magvar) = resolve_anchor(anchor_ident, index, db, near)?;
    let true_brg_deg = (f64::from(bearing_u32) + magvar).rem_euclid(360.0);
    let LatLon {
        lat_deg: lat1,
        lon_deg: lon1,
    } = sphere.destination(
        LatLon::new(lat0, lon0),
        true_brg_deg,
        f64::from(dist_u32) * METRES_PER_NM,
    );
    let display_radial = if bearing_u32 == 0 { 360 } else { bearing_u32 };
    let ident = format!("{anchor_ident}{radial_dist}");
    let display_name = format!(
        "{anchor_ident} R-{display_radial:03}\u{00b0} \u{00b7} {dist_u32} NM ({lat1:.4}, {lon1:.4})"
    );
    Some(RadialResolution {
        lat_deg: lat1,
        lon_deg: lon1,
        ident,
        display_name,
        region: "FRD",
    })
}

/// Splits a Fix-Radial-Distance token into its station, the text after it, and the radial and
/// distance that text gives.
pub(super) fn split_frd(token: &str) -> Option<(&str, &str, u32, u32)> {
    if !(8..=12).contains(&token.len()) {
        return None;
    }
    let (anchor_ident, radial_dist) = token.split_at_checked(token.len().checked_sub(6)?)?;
    if !is_valid_anchor_ident(anchor_ident, 6) || !radial_dist.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let bearing: u32 = radial_dist.get(0..3)?.parse().ok()?;
    let distance: u32 = radial_dist.get(3..6)?.parse().ok()?;
    (bearing <= 360 && distance > 0).then_some((anchor_ident, radial_dist, bearing, distance))
}

/// Parses crossing-radial tokens (`JFK180/DPK270` or `JFK180*DPK270`) using exact
/// unit-sphere great-circle ray-ray intersection.
pub(super) fn parse_crossing_radials(
    token: &str,
    index: Option<&SimWptIndex>,
    db: &AirportDatabase,
    near: Option<(f64, f64)>,
) -> Option<RadialResolution> {
    let (sep, lhs, rhs) = split_crossing_radial_pair(token)?;
    let (fix1, rad1_str, rad1_u32) = parse_fix_radial_half(lhs)?;
    let (fix2, rad2_str, rad2_u32) = parse_fix_radial_half(rhs)?;

    let (lat1, lon1, mv1) = resolve_anchor(fix1, index, db, near)?;
    let (lat2, lon2, mv2) = resolve_anchor(fix2, index, db, Some((lat1, lon1)))?;

    let true_brg1 = (f64::from(rad1_u32) + mv1).rem_euclid(360.0);
    let true_brg2 = (f64::from(rad2_u32) + mv2).rem_euclid(360.0);
    let LatLon {
        lat_deg: lat_x,
        lon_deg: lon_x,
    } = courses_meet(
        LatLon::new(lat1, lon1),
        true_brg1,
        LatLon::new(lat2, lon2),
        true_brg2,
        MAX_XRAD_SEPARATION_DEG.to_radians(),
    )?;

    let disp1 = if rad1_u32 == 0 { 360 } else { rad1_u32 };
    let disp2 = if rad2_u32 == 0 { 360 } else { rad2_u32 };
    let ident = format!("{fix1}{rad1_str}{sep}{fix2}{rad2_str}");
    let display_name = format!(
        "{fix1} R-{disp1:03}\u{00b0} \u{00d7} {fix2} R-{disp2:03}\u{00b0} ({lat_x:.4}, {lon_x:.4})"
    );
    Some(RadialResolution {
        lat_deg: lat_x,
        lon_deg: lon_x,
        ident,
        display_name,
        region: "XRAD",
    })
}

fn split_crossing_radial_pair(token: &str) -> Option<(char, &str, &str)> {
    let sep = if token.contains('/') {
        '/'
    } else if token.contains('*') {
        '*'
    } else {
        return None;
    };
    let (lhs, rhs) = token.split_once(sep)?;
    if rhs.contains(sep) || lhs.contains('*') && sep == '/' || rhs.contains('*') && sep == '/' {
        return None;
    }
    Some((sep, lhs.trim(), rhs.trim()))
}

fn parse_fix_radial_half(half: &str) -> Option<(&str, &str, u32)> {
    let len = half.len();
    if !(5..=8).contains(&len) {
        return None;
    }
    let split = len.wrapping_sub(3);
    let fix = half.get(..split)?;
    let rad_str = half.get(split..)?;
    if !is_valid_anchor_ident(fix, 5) || !rad_str.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let rad_u32: u32 = rad_str.parse().ok()?;
    (rad_u32 <= 360).then_some((fix, rad_str, rad_u32))
}

fn is_valid_anchor_ident(ident: &str, max_len: usize) -> bool {
    let len = ident.len();
    (2..=max_len).contains(&len)
        && ident.bytes().all(|b| b.is_ascii_alphanumeric())
        && ident.bytes().any(|b| b.is_ascii_alphabetic())
}

fn frd_anchor_rank(kind: NavPointKind) -> u8 {
    match kind {
        NavPointKind::Vortac => 0,
        NavPointKind::VorDme => 1,
        NavPointKind::Vor => 2,
        NavPointKind::Tacan => 3,
        NavPointKind::Dme => 4,
        NavPointKind::Ndb => 5,
        NavPointKind::NdbDme => 6,
        NavPointKind::Fix => 7,
        NavPointKind::Airport => 8,
        NavPointKind::SeaplaneBase | NavPointKind::Heliport => 9,
        NavPointKind::VfrWaypoint => 10,
        NavPointKind::PlanetarySite => 11,
    }
}

fn resolve_anchor(
    ident: &str,
    index: Option<&SimWptIndex>,
    db: &AirportDatabase,
    near: Option<(f64, f64)>,
) -> Option<(f64, f64, f64)> {
    if let Some(idx) = index {
        let mut best: Option<(&NavPointRecord, u8, f64)> = None;
        for rec in idx.search_prefix(ident, 64) {
            if rec.ident != ident || is_legacy_vot_record(rec) {
                continue;
            }
            let rank = frd_anchor_rank(rec.kind);
            let dist = near.map_or(0.0, |(lat, lon)| {
                LatLon::new(lat, lon).central_angle_rad(LatLon::new(rec.lat_deg, rec.lon_deg))
            });
            let is_better = best.is_none_or(|(_, best_rank, best_dist)| {
                rank < best_rank || (rank == best_rank && dist < best_dist)
            });
            if is_better {
                best = Some((rec, rank, dist));
            }
        }
        if let Some((rec, _, _)) = best {
            let magvar = rec
                .navaid_mag_var_deg()
                .unwrap_or_else(|| earth_mag_var_east_deg(rec.lat_deg, rec.lon_deg, 0.0));
            return Some((rec.lat_deg, rec.lon_deg, magvar));
        }
    }
    db.by_code(ident)
        .or_else(|| {
            (ident.len() == 3)
                .then(|| format!("K{ident}"))
                .and_then(|k| db.by_code(&k))
        })
        .map(|(_, apt)| {
            let magvar = earth_mag_var_east_deg(apt.lat_deg, apt.lon_deg, 0.0);
            (apt.lat_deg, apt.lon_deg, magvar)
        })
}
