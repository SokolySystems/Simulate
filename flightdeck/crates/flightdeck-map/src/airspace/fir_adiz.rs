//! Official FAA NASR ARTCC/FIR/UIR (`ARB_BASE`/`ARB_SEG`), U.S. ADIZ (`14 CFR Part 99`),
//! Washington DC SFRA/FRZ (`14 CFR Part 93 Subpart V`), and ICAO/FAA hemispheric cruise tables.

use std::sync::OnceLock;

use flightbag_core::{AirspacePolygon, AltitudeDatum, CommIndex};
use serde::Deserialize;
use world_core::GeodeticPosition;

mod zones;

use super::query::geom::{
    METRES_PER_NM, OutlineGeoJsonProps, format_alt_summary_exclusive, great_circle_m,
    point_in_polygons, polygons_to_outline_geojson,
};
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
    lower_ft: i32,
    upper_ft: i32,
    lower_datum: AltitudeDatum,
    upper_datum: AltitudeDatum,
    agency: String,
    hours: String,
    remarks: String,
    cruise_kind: CruiseKind,
    center_lat: f64,
    center_lon: f64,
    min_lat: f64,
    max_lat: f64,
    min_lon: f64,
    max_lon: f64,
    polygons: Vec<AirspacePolygon>,
}

#[derive(Clone, Copy)]
enum CruiseKind {
    None,
    FirLow,
    UirHigh,
    OceanicAll,
}

static VOLUMES: OnceLock<Vec<FirAdizVolume>> = OnceLock::new();

fn volumes() -> &'static [FirAdizVolume] {
    VOLUMES.get_or_init(build_all_volumes).as_slice()
}

/// Returns all FIR, UIR, ADIZ, and DC SFRA/FRZ airspaces containing `(lat_deg, lon_deg)`.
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

/// Searches static FIR, UIR, ADIZ, and DC SFRA/FRZ airspaces by identifier or name.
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
            great_circle_m(la, lo, vol.center_lat, vol.center_lon) / METRES_PER_NM
        });
        ranked.push((tier, dist_nm, vol));
    }
    ranked.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.total_cmp(&b.1))
            .then_with(|| a.2.lower_ft.cmp(&b.2.lower_ft))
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
    let freqs = if matches!(vol.class_code.as_str(), "FIR" | "UIR") {
        resolve_freqs(
            "",
            &vol.agency,
            &vol.ident,
            q_lat,
            q_lon,
            vol.lower_ft,
            vol.upper_ft,
            comms,
        )
    } else {
        Vec::new()
    };
    InspectedAirspaceHit {
        airspace_key: vol.airspace_key.clone(),
        ident: vol.ident.clone(),
        name: vol.name.clone(),
        class_code: vol.class_code.clone(),
        local_type: vol.local_type.clone(),
        lower_ft: vol.lower_ft,
        upper_ft: vol.upper_ft,
        lower_datum: vol.lower_datum.tag().to_owned(),
        upper_datum: vol.upper_datum.tag().to_owned(),
        altitude_summary: format_alt_summary_exclusive(
            vol.lower_ft,
            vol.lower_datum,
            false,
            vol.upper_ft,
            vol.upper_datum,
            false,
            super::pmtiles::CeilingSource::Defined,
        ),
        agency: vol.agency.clone(),
        hours: vol.hours.clone(),
        is_enroute_blanket: false,
        center_lat: vol.center_lat,
        center_lon: vol.center_lon,
        frequencies: freqs,
        remarks: vol.remarks.clone(),
        cruise_table: build_cruise_table(vol.cruise_kind),
        outline_geojson: polygons_to_outline_geojson(
            &refs,
            OutlineGeoJsonProps {
                class_code: &vol.class_code,
                lower_ft: vol.lower_ft,
                upper_ft: vol.upper_ft,
                lower_datum: vol.lower_datum,
                upper_datum: vol.upper_datum,
                ceiling_source: super::pmtiles::CeilingSource::Defined,
                transition: None,
            },
        ),
    }
}

fn build_cruise_table(kind: CruiseKind) -> Option<CruiseTableJson> {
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
        CruiseKind::None => return None,
        CruiseKind::FirLow => (
            "Magnetic Course (14 CFR § 91.159 / § 91.179)".to_owned(),
            vec![vfr_band, ifr_low_band],
        ),
        CruiseKind::UirHigh => (
            "Magnetic Course (14 CFR § 91.179)".to_owned(),
            vec![ifr_rvsm_band, ifr_non_rvsm_band],
        ),
        CruiseKind::OceanicAll => (
            "Magnetic Course (14 CFR § 91.159 / § 91.179)".to_owned(),
            vec![vfr_band, ifr_low_band, ifr_rvsm_band, ifr_non_rvsm_band],
        ),
    };
    Some(CruiseTableJson {
        course_basis: basis,
        bands,
    })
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
    let (class_code, suffix, lower_ft, lower_datum, upper_ft, upper_datum, cruise_kind) =
        match rec.altitude.as_str() {
            "HIGH" => (
                "UIR",
                "UIR",
                18_000,
                AltitudeDatum::Msl,
                60_000,
                AltitudeDatum::FlightLevel,
                CruiseKind::UirHigh,
            ),
            "UNLIMITED" => (
                "FIR",
                "FIR",
                0,
                AltitudeDatum::Surface,
                60_000,
                AltitudeDatum::Unlimited,
                CruiseKind::OceanicAll,
            ),
            _ => (
                "FIR",
                "FIR",
                0,
                AltitudeDatum::Surface,
                17_999,
                AltitudeDatum::Msl,
                CruiseKind::FirLow,
            ),
        };
    let display_name = if clean_name.ends_with("FIR") || clean_name.ends_with("UIR") {
        clean_name
    } else {
        format!("{clean_name} {suffix}")
    };
    let ident = if rec.icao.is_empty() {
        rec.id.clone()
    } else {
        rec.icao.clone()
    };
    zones::make_volume(
        zones::VolumeSpec {
            airspace_key: format!("{} {}", rec.id, suffix),
            ident,
            name: display_name,
            class_code: class_code.to_owned(),
            local_type: format!("ARTCC_{suffix}"),
            lower_ft,
            upper_ft,
            lower_datum,
            upper_datum,
            agency: format!("{} ARTCC", rec.id),
            hours: String::from("H24"),
            remarks: String::new(),
            cruise_kind,
        },
        vec![AirspacePolygon {
            exterior: coords,
            interiors: Vec::new(),
        }],
    )
}

#[cfg(test)]
mod tests;
