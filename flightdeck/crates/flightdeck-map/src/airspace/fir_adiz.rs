//! Official FAA NASR ARTCC/FIR (`ARB_BASE`/`ARB_SEG`), U.S. ADIZ (`14 CFR Part 99`),
//! Washington DC SFRA/FRZ (`14 CFR Part 93 Subpart V`), and ICAO/FAA hemispheric cruise tables.

use std::sync::OnceLock;

use flightbag_core::{AirspacePolygon, CommIndex, VerticalLimit};
use great_circle::{LatLon, Sphere};
use serde::Deserialize;
use world_core::GeodeticPosition;

mod zones;

use super::query::geom::{
    OutlineGeoJsonProps, point_in_polygons, polygons_to_outline_geojson, regional_outline,
};
use super::query::limit_words::limits_in_words;
use super::query::types::{
    CruiseTableBandJson, CruiseTableJson, InspectedAirspaceHit, resolve_freqs,
};

const US_FIR_UIR_JSON: &str = include_str!("data/us_fir_uir.json");

#[derive(Deserialize)]
struct RawFirRecord {
    id: String,
    icao: String,
    name: String,
    altitude: String,
    ring: Vec<[f64; 2]>,
}

struct FirAdizVolume {
    airspace_key: String,
    ident: String,
    name: String,
    class_code: String,
    local_type: String,
    extent: Extent,
    agency: String,
    hours: String,
    remarks: String,
    center_lat: f64,
    center_lon: f64,
    min_lat: f64,
    max_lat: f64,
    min_lon: f64,
    max_lon: f64,
    polygons: Vec<AirspacePolygon>,
}

#[derive(Clone, Copy)]
enum Extent {
    Structure(Structure),
    Limits {
        lower: VerticalLimit,
        upper: VerticalLimit,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Structure {
    Low,
    High,
    Unlimited,
}

impl Extent {
    fn structure(self) -> Option<Structure> {
        match self {
            Self::Structure(s) => Some(s),
            Self::Limits { .. } => None,
        }
    }
}

impl Structure {
    fn in_words(self) -> &'static str {
        match self {
            Self::Low => "Low altitude sectors",
            Self::High => "High altitude sectors",
            Self::Unlimited => "Unlimited",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Low => "LOW",
            Self::High => "HIGH",
            Self::Unlimited => "UNLIMITED",
        }
    }

    fn frequency_band(self) -> (i32, i32) {
        // CommIndex selects LOW and HIGH radios by testing either side of 18,000 ft.
        // These sample points are solely for the frequency filter.
        match self {
            Self::Low => (0, 0),
            Self::High => (18_000, 18_000),
            Self::Unlimited => (0, 18_000),
        }
    }
}

static VOLUMES: OnceLock<Vec<FirAdizVolume>> = OnceLock::new();

fn volumes() -> &'static [FirAdizVolume] {
    VOLUMES.get_or_init(build_all_volumes).as_slice()
}

/// Outline of the Washington, DC Flight Restricted Zone.
pub(super) fn frz_polygons() -> &'static [AirspacePolygon] {
    volumes()
        .iter()
        .find(|volume| volume.class_code == "FRZ")
        .map_or(&[], |volume| volume.polygons.as_slice())
}

/// Returns all ARTCC, FIR, ADIZ, and DC SFRA/FRZ airspaces containing `(lat_deg, lon_deg)`.
pub(super) fn query_fir_uir_adiz(
    lat_deg: f64,
    lon_deg: f64,
    comms: Option<&CommIndex>,
) -> Vec<InspectedAirspaceHit> {
    if !lat_deg.is_finite() || !lon_deg.is_finite() {
        return Vec::new();
    }
    volumes()
        .iter()
        .filter(|v| {
            lat_deg >= v.min_lat
                && lat_deg <= v.max_lat
                && lon_deg >= v.min_lon
                && lon_deg <= v.max_lon
                && point_in_polygons(&v.polygons, lat_deg, lon_deg)
        })
        .map(|v| hit_from_volume(v, Some((lat_deg, lon_deg)), comms))
        .collect()
}

/// Searches static ARTCC, FIR, ADIZ, and DC SFRA/FRZ airspaces by identifier or name.
pub(super) fn search_fir_uir_adiz(
    raw_query: &str,
    near: Option<(f64, f64)>,
    comms: Option<&CommIndex>,
    limit: usize,
) -> Vec<InspectedAirspaceHit> {
    let query = raw_query.trim().to_ascii_uppercase();
    if query.len() < 2 || limit == 0 {
        return Vec::new();
    }
    let mut ranked: Vec<(u8, f64, &FirAdizVolume)> = Vec::new();
    for vol in volumes() {
        let id_up = vol.ident.to_ascii_uppercase();
        let name_up = vol.name.to_ascii_uppercase();
        let tier = if id_up == query || name_up == query {
            0
        } else if id_up.starts_with(&query) || name_up.starts_with(&query) {
            1
        } else if id_up.contains(&query) || name_up.contains(&query) {
            2
        } else {
            continue;
        };
        let dist_nm = near.map_or(0.0, |(la, lo)| {
            let centre = LatLon::new(vol.center_lat, vol.center_lon);
            Sphere::EARTH.distance_nm(LatLon::new(la, lo), centre)
        });
        ranked.push((tier, dist_nm, vol));
    }
    ranked.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.total_cmp(&b.1))
            .then_with(|| a.2.extent.structure().cmp(&b.2.extent.structure()))
    });
    ranked.truncate(limit);
    ranked
        .into_iter()
        .map(|(_, _, v)| hit_from_volume(v, near, comms))
        .collect()
}

fn hit_from_volume(
    vol: &FirAdizVolume,
    query_pt: Option<(f64, f64)>,
    comms: Option<&CommIndex>,
) -> InspectedAirspaceHit {
    let (q_lat, q_lon) = query_pt.unwrap_or((vol.center_lat, vol.center_lon));
    let refs: Vec<&AirspacePolygon> = vol.polygons.iter().collect();
    let freqs = vol.extent.structure().map_or_else(Vec::new, |s| {
        let (low, high) = s.frequency_band();
        resolve_freqs("", &vol.agency, &vol.ident, q_lat, q_lon, low, high, comms)
    });
    let (lower_ft, upper_ft, lower_datum, upper_datum, altitude_summary, outline_geojson) =
        match vol.extent {
            Extent::Limits { lower, upper } => (
                lower.value_ft,
                upper.value_ft,
                lower.datum.tag(),
                upper.datum.tag(),
                limits_in_words(lower, upper),
                polygons_to_outline_geojson(
                    &refs,
                    OutlineGeoJsonProps {
                        class_code: &vol.class_code,
                        lower,
                        upper,
                        terrain_limits: Default::default(),
                        ceiling_source: super::pmtiles::CeilingSource::Defined,
                        transition: None,
                    },
                ),
            ),
            Extent::Structure(s) => {
                let label = s.label();
                (
                    0,
                    0,
                    "unspecified",
                    "unspecified",
                    s.in_words().to_owned(),
                    regional_outline(&refs, &vol.class_code, label),
                )
            }
        };
    InspectedAirspaceHit {
        airspace_key: vol.airspace_key.clone(),
        ident: vol.ident.clone(),
        name: vol.name.clone(),
        class_code: vol.class_code.clone(),
        local_type: vol.local_type.clone(),
        lower_ft,
        upper_ft,
        lower_datum: lower_datum.to_owned(),
        upper_datum: upper_datum.to_owned(),
        lower_exclusive: false,
        upper_exclusive: false,
        lower_min_agl_ft: None,
        upper_min_agl_ft: None,
        altitude_summary,
        agency: vol.agency.clone(),
        hours: vol.hours.clone(),
        is_enroute_blanket: false,
        center_lat: vol.center_lat,
        center_lon: vol.center_lon,
        frequencies: freqs,
        remarks: vol.remarks.clone(),
        cruise_table: vol.extent.structure().map(build_cruise_table),
        outline_geojson,
    }
}

fn build_cruise_table(kind: Structure) -> CruiseTableJson {
    let vfr_band = CruiseTableBandJson {
        stratum: "VFR (> 3,000' AGL – 17,999' MSL)".to_owned(),
        eastbound: "Odd + 500' (3,500' – 17,500')".to_owned(),
        westbound: "Even + 500' (4,500' – 16,500')".to_owned(),
    };
    let ifr_low_band = CruiseTableBandJson {
        stratum: "IFR (< FL180)".to_owned(),
        eastbound: "Odd Thousands (3,000' – 17,000')".to_owned(),
        westbound: "Even Thousands (4,000' – 16,000')".to_owned(),
    };
    let ifr_rvsm_band = CruiseTableBandJson {
        stratum: "IFR RVSM (FL180 – FL410)".to_owned(),
        eastbound: "Odd FLs (FL190 – FL410)".to_owned(),
        westbound: "Even FLs (FL180 – FL400)".to_owned(),
    };
    let ifr_non_rvsm_band = CruiseTableBandJson {
        stratum: "IFR Non-RVSM (> FL410)".to_owned(),
        eastbound: "FL450, FL490, FL530, FL570".to_owned(),
        westbound: "FL430, FL470, FL510, FL550, FL590".to_owned(),
    };

    let (basis, bands) = match kind {
        Structure::Low => (
            "Magnetic Course (14 CFR § 91.159 / § 91.179)".to_owned(),
            vec![vfr_band, ifr_low_band],
        ),
        Structure::High => (
            "Magnetic Course (14 CFR § 91.179)".to_owned(),
            vec![ifr_rvsm_band, ifr_non_rvsm_band],
        ),
        Structure::Unlimited => (
            "Magnetic Course (14 CFR § 91.159 / § 91.179)".to_owned(),
            vec![vfr_band, ifr_low_band, ifr_rvsm_band, ifr_non_rvsm_band],
        ),
    };
    CruiseTableJson {
        course_basis: basis,
        bands,
    }
}

fn build_all_volumes() -> Vec<FirAdizVolume> {
    let mut out = Vec::new();
    let raw_items: Vec<RawFirRecord> = serde_json::from_str(US_FIR_UIR_JSON).unwrap_or_default();
    for item in raw_items {
        if let Some(vol) = volume_from_fir_record(item) {
            out.push(vol);
        }
    }
    zones::append_special_security_zones(&mut out);
    out
}

fn volume_from_fir_record(rec: RawFirRecord) -> Option<FirAdizVolume> {
    let coords: Vec<GeodeticPosition> = rec
        .ring
        .into_iter()
        .map(|[lon, lat]| GeodeticPosition::wgs84(lat, lon, 0.0))
        .collect();
    if coords.len() < 3 {
        return None;
    }
    let clean_name = rec.name.trim().trim_end_matches(" ARTCC").to_owned();
    let (class_code, extent) = match rec.altitude.as_str() {
        "HIGH" => ("ARTCC", Structure::High),
        "LOW" => ("ARTCC", Structure::Low),
        "UNLIMITED" => ("FIR", Structure::Unlimited),
        _ => return None,
    };
    let display_name = if clean_name.ends_with(class_code) {
        clean_name
    } else {
        format!("{clean_name} {class_code}")
    };
    let ident = if rec.icao.is_empty() {
        rec.id.clone()
    } else {
        rec.icao.clone()
    };
    zones::make_volume(
        zones::VolumeSpec {
            airspace_key: format!("{} {class_code} {}", rec.id, rec.altitude),
            ident,
            name: display_name,
            class_code: class_code.to_owned(),
            local_type: format!("{class_code}_{}", rec.altitude),
            extent: Extent::Structure(extent),
            agency: format!("{} ARTCC", rec.id),
            hours: String::new(),
            remarks: String::new(),
        },
        vec![AirspacePolygon {
            exterior: coords,
            interiors: Vec::new(),
        }],
    )
}

#[cfg(test)]
mod tests;
