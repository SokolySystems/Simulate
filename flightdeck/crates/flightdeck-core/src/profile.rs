//! Vertical route-corridor weather slice contract (`ProfileSlice`) wired directly to
//! `world_weather::advisories_along_route` over an immutable `airmass_core::WeatherSnapshotHandle`.

use airmass_core::{AdvisoryAltitudeReference, FieldState, WeatherAdvisory, WeatherSnapshotHandle};
use serde::{Deserialize, Serialize};
use world_core::{GeodeticPosition, RoutePoint, RouteSampling, WorldInstant};
use world_weather::advisories_along_route;

const EARTH_RADIUS_M: f64 = 6_371_000.0;
const METRES_PER_NM: f64 = 1_852.0;
const FEET_TO_METRES: f64 = 0.3048;

/// Along-track meteorological hazard interval for vertical Profile rendering.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProfileHazardSpan {
    /// Hazard classification string (e.g. `"icing"`, `"turbulence"`, `"ifr"`, `"convective"`).
    pub kind: String,
    /// Human-readable advisory label or identifier.
    pub summary: String,
    /// Route start distance in nautical miles from departure.
    pub start_nm: f64,
    /// Route end distance in nautical miles from departure.
    pub end_nm: f64,
    /// Optional base altitude in feet MSL.
    pub floor_ft: Option<i32>,
    /// Optional top altitude in feet MSL.
    pub ceiling_ft: Option<i32>,
}

/// Along-track terrain elevation sample reserved for vertical Profile terrain cutaways.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProfileTerrainSample {
    /// Route distance in nautical miles from departure.
    pub distance_nm: f64,
    /// Terrain elevation in feet MSL.
    pub elevation_ft: f32,
}

/// Along-track airspace intersection span reserved for vertical Profile airspace bands.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProfileAirspaceSpan {
    /// Airspace name (`"NEW YORK CLASS B"`, `"WALKER LO* MOA"`).
    pub name: String,
    /// Single-token class (`"B"`, `"C"`, `"D"`, `"E"`, `"R"`, `"MOA"`, etc.).
    pub class_code: String,
    /// Route entry distance in nautical miles from departure.
    pub start_nm: f64,
    /// Route exit distance in nautical miles from departure.
    pub end_nm: f64,
    /// Floor altitude in feet.
    pub floor_ft: i32,
    /// Ceiling altitude in feet.
    pub ceiling_ft: i32,
}

/// Multi-altitude wind/temperature/fuel-optimization grid sample (`world-aloft` integration hook).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProfileWindLayerSample {
    /// Route distance in nautical miles from departure.
    pub distance_nm: f64,
    /// Pressure altitude in feet.
    pub altitude_ft: i32,
    /// True wind direction in degrees.
    pub wind_dir_deg: f32,
    /// Wind speed in knots.
    pub wind_speed_kt: f32,
    /// Headwind component in knots (`> 0` headwind, `< 0` tailwind).
    pub headwind_kt: f32,
    /// Optional outside air temperature in degrees Celsius.
    pub oat_c: Option<f32>,
    /// Optional relative fuel burn change vs. filed altitude (`%`, negative saves fuel).
    pub fuel_burn_delta_pct: Option<f32>,
}

/// Complete vertical Profile along-track weather slice response.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ProfileSlice {
    /// Total planned great-circle route length in nautical miles.
    pub total_distance_nm: f64,
    /// Ordered hazard intervals intersected along the planned route corridor.
    pub hazards: Vec<ProfileHazardSpan>,
    /// Reserved along-track DEM terrain elevation profile samples.
    #[serde(default)]
    pub terrain_samples: Vec<ProfileTerrainSample>,
    /// Reserved along-track airspace corridor spans.
    #[serde(default)]
    pub airspaces: Vec<ProfileAirspaceSpan>,
    /// Reserved multi-altitude winds aloft / FAA fuel-optimization grid samples.
    #[serde(default)]
    pub wind_grid: Vec<ProfileWindLayerSample>,
}

/// Evaluates `airmass` advisories along a planned horizontal & vertical corridor using `world_weather`.
#[must_use]
pub fn evaluate_profile_slice(
    route_waypoints: &[(f64, f64)],
    cruise_alt_ft: i32,
    now_utc_s: i64,
    airmass: Option<&WeatherSnapshotHandle>,
) -> ProfileSlice {
    if route_waypoints.len() < 2 {
        return ProfileSlice::default();
    }
    let total_distance_nm = total_route_nm(route_waypoints);
    let Some(handle) = airmass else {
        return ProfileSlice {
            total_distance_nm,
            ..ProfileSlice::default()
        };
    };

    let cruise_m = f64::from(cruise_alt_ft) * FEET_TO_METRES;
    let total_secs = (total_distance_nm / 120.0 * 3_600.0).clamp(60.0, 43_200.0);
    let route_points = build_route_points(route_waypoints, cruise_m, now_utc_s, total_secs);
    let sampling = RouteSampling {
        interval_micros: 120_000_000,
        max_samples: 256,
    };
    let Ok(samples) = advisories_along_route(
        handle.envelope().snapshot(),
        &route_points,
        sampling,
        5.0 * METRES_PER_NM,
    ) else {
        return ProfileSlice {
            total_distance_nm,
            ..ProfileSlice::default()
        };
    };

    let hazards = collect_hazard_spans(
        &samples,
        route_waypoints,
        now_utc_s,
        total_secs,
        total_distance_nm,
    );
    ProfileSlice {
        total_distance_nm,
        hazards,
        ..ProfileSlice::default()
    }
}

fn total_route_nm(waypoints: &[(f64, f64)]) -> f64 {
    let mut sum_m = 0.0_f64;
    for pair in waypoints.windows(2) {
        if let [a, b] = pair {
            sum_m += great_circle_distance_m(a.0, a.1, b.0, b.1);
        }
    }
    sum_m / METRES_PER_NM
}

fn great_circle_distance_m(lat1_deg: f64, lon1_deg: f64, lat2_deg: f64, lon2_deg: f64) -> f64 {
    let (lat1, lat2) = (lat1_deg.to_radians(), lat2_deg.to_radians());
    let dlat = (lat2_deg - lat1_deg).to_radians();
    let dlon = (lon2_deg - lon1_deg).to_radians();
    let sin_dlat = (dlat * 0.5).sin();
    let sin_dlon = (dlon * 0.5).sin();
    let a = sin_dlat * sin_dlat + lat1.cos() * lat2.cos() * sin_dlon * sin_dlon;
    let c = 2.0 * a.clamp(0.0, 1.0).sqrt().atan2((1.0 - a).max(0.0).sqrt());
    EARTH_RADIUS_M * c
}

fn build_route_points(
    waypoints: &[(f64, f64)],
    cruise_m: f64,
    now_utc_s: i64,
    total_secs: f64,
) -> Vec<RoutePoint> {
    let denom = (waypoints.len().saturating_sub(1)).max(1) as f64;
    let mut out = Vec::with_capacity(waypoints.len());
    for (idx, &(lat, lon)) in waypoints.iter().enumerate() {
        let frac = (idx as f64) / denom;
        let t_s = now_utc_s + (frac * total_secs).round() as i64;
        let utc_micros = t_s.saturating_mul(1_000_000);
        let mono_micros = u64::try_from(utc_micros.max(0)).unwrap_or(0);
        out.push(RoutePoint {
            position: GeodeticPosition::wgs84(lat, lon, cruise_m),
            at: WorldInstant::new(mono_micros, utc_micros),
        });
    }
    out
}

fn collect_hazard_spans(
    samples: &[world_weather::RouteAdvisorySample<'_>],
    route_waypoints: &[(f64, f64)],
    now_utc_s: i64,
    total_secs: f64,
    total_nm: f64,
) -> Vec<ProfileHazardSpan> {
    let _ = route_waypoints;
    let mut spans: Vec<ProfileHazardSpan> = Vec::new();
    for sample in samples {
        let elapsed_s = (sample.point.at.utc_unix_micros / 1_000_000 - now_utc_s) as f64;
        let dist_nm = (elapsed_s / total_secs.max(1.0) * total_nm).clamp(0.0, total_nm);
        for hit in &sample.hits {
            let adv: &WeatherAdvisory = hit.published.advisory;
            let summary = match adv.identity() {
                FieldState::Present(id) => id.value.as_str().to_owned(),
                _ => "advisory".to_owned(),
            };
            let (floor_ft, ceiling_ft) = extract_band_ft(adv);
            if let Some(last) = spans.iter_mut().find(|s| s.summary == summary) {
                last.end_nm = last.end_nm.max(dist_nm);
            } else {
                let kind = match adv.advisory_type() {
                    FieldState::Present(t) => format!("{:?}", t.value).to_ascii_lowercase(),
                    _ => "advisory".to_owned(),
                };
                spans.push(ProfileHazardSpan {
                    kind,
                    summary,
                    start_nm: dist_nm,
                    end_nm: dist_nm,
                    floor_ft,
                    ceiling_ft,
                });
            }
        }
    }
    spans
}

fn extract_band_ft(adv: &WeatherAdvisory) -> (Option<i32>, Option<i32>) {
    match adv.altitude_band() {
        FieldState::Present(band) => {
            let b = band.value;
            let to_ft = |lim: airmass_core::AdvisoryAltitude| match lim.reference() {
                AdvisoryAltitudeReference::Surface => Some(0),
                _ => i32::try_from(lim.feet()).ok(),
            };
            (to_ft(b.base()), to_ft(b.top()))
        }
        _ => (None, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_airmass_returns_route_distance_and_no_hazards() {
        let slice = evaluate_profile_slice(
            &[(40.6925, -74.1687), (41.0, -74.0)],
            5_000,
            1_765_000_000,
            None,
        );
        assert!(slice.total_distance_nm > 15.0 && slice.total_distance_nm < 25.0);
        assert!(slice.hazards.is_empty());
    }
}
