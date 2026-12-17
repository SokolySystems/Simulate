//! Washington DC SFRA/FRZ (`14 CFR Part 93 Subpart V`) and U.S. ADIZ (`14 CFR Part 99`) geometry.

use flightbag_core::{AirspacePolygon, AltitudeDatum};
use serde::Deserialize;
use world_core::GeodeticPosition;

use super::super::query::geom::polygons_centroid;
use super::{CruiseKind, FirAdizVolume};

const US_ADIZ_SFRA_JSON: &str = include_str!("../data/us_adiz_sfra.json");

#[derive(Deserialize)]
struct RawZonePolygon {
    exterior: Vec<[f64; 2]>,
    #[serde(default)]
    interiors: Vec<Vec<[f64; 2]>>,
}

#[derive(Deserialize)]
struct RawSpecialZoneRecord {
    key: String,
    ident: String,
    name: String,
    class_code: String,
    local_type: String,
    lower_ft: i32,
    upper_ft: i32,
    #[serde(default)]
    upper_unlimited: bool,
    agency: String,
    hours: String,
    remarks: String,
    polygons: Vec<RawZonePolygon>,
}

pub(super) fn append_special_security_zones(out: &mut Vec<FirAdizVolume>) {
    let records: Vec<RawSpecialZoneRecord> =
        serde_json::from_str(US_ADIZ_SFRA_JSON).unwrap_or_default();
    for rec in records {
        let polys: Vec<AirspacePolygon> = rec
            .polygons
            .iter()
            .filter_map(to_airspace_polygon)
            .collect();
        if polys.is_empty() {
            continue;
        }
        let upper_datum = if rec.upper_unlimited {
            AltitudeDatum::Unlimited
        } else {
            AltitudeDatum::Msl
        };
        if let Some(vol) = make_volume(
            VolumeSpec {
                airspace_key: rec.key,
                ident: rec.ident,
                name: rec.name,
                class_code: rec.class_code,
                local_type: rec.local_type,
                lower_ft: rec.lower_ft,
                upper_ft: rec.upper_ft,
                lower_datum: AltitudeDatum::Surface,
                upper_datum,
                agency: rec.agency,
                hours: rec.hours,
                remarks: rec.remarks,
                cruise_kind: CruiseKind::None,
            },
            polys,
        ) {
            out.push(vol);
        }
    }
}

fn to_airspace_polygon(raw: &RawZonePolygon) -> Option<AirspacePolygon> {
    if raw.exterior.len() < 3 {
        return None;
    }
    let exterior = to_positions(&raw.exterior);
    let interiors = raw
        .interiors
        .iter()
        .filter(|ring| ring.len() >= 3)
        .map(|ring| to_positions(ring))
        .collect();
    Some(AirspacePolygon {
        exterior,
        interiors,
    })
}

fn to_positions(ring: &[[f64; 2]]) -> Vec<GeodeticPosition> {
    ring.iter()
        .map(|&[lon, lat]| GeodeticPosition::wgs84(lat, lon, 0.0))
        .collect()
}

pub(super) struct VolumeSpec {
    pub(super) airspace_key: String,
    pub(super) ident: String,
    pub(super) name: String,
    pub(super) class_code: String,
    pub(super) local_type: String,
    pub(super) lower_ft: i32,
    pub(super) upper_ft: i32,
    pub(super) lower_datum: AltitudeDatum,
    pub(super) upper_datum: AltitudeDatum,
    pub(super) agency: String,
    pub(super) hours: String,
    pub(super) remarks: String,
    pub(super) cruise_kind: CruiseKind,
}

pub(super) fn make_volume(
    spec: VolumeSpec,
    polygons: Vec<AirspacePolygon>,
) -> Option<FirAdizVolume> {
    let mut min_lat = f64::INFINITY;
    let mut max_lat = f64::NEG_INFINITY;
    let mut min_lon = f64::INFINITY;
    let mut max_lon = f64::NEG_INFINITY;
    for poly in &polygons {
        for pt in &poly.exterior {
            min_lat = min_lat.min(pt.latitude_deg);
            max_lat = max_lat.max(pt.latitude_deg);
            min_lon = min_lon.min(pt.longitude_deg);
            max_lon = max_lon.max(pt.longitude_deg);
        }
    }
    if !min_lat.is_finite() || !min_lon.is_finite() {
        return None;
    }
    let (center_lat, center_lon) = polygons_centroid(&polygons)
        .unwrap_or(((min_lat + max_lat) * 0.5, (min_lon + max_lon) * 0.5));
    Some(FirAdizVolume {
        airspace_key: spec.airspace_key,
        ident: spec.ident,
        name: spec.name,
        class_code: spec.class_code,
        local_type: spec.local_type,
        lower_ft: spec.lower_ft,
        upper_ft: spec.upper_ft,
        lower_datum: spec.lower_datum,
        upper_datum: spec.upper_datum,
        agency: spec.agency,
        hours: spec.hours,
        remarks: spec.remarks,
        cruise_kind: spec.cruise_kind,
        center_lat,
        center_lon,
        min_lat,
        max_lat,
        min_lon,
        max_lon,
        polygons,
    })
}
