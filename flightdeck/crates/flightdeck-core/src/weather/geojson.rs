//! Stage- and altitude-aware GeoJSON serializer over `world::weather` (`Airmass` snapshot).

use std::collections::BTreeSet;

use flightdeck_map::navdata::NavdataStore;
use serde_json::{Value, json};
use world::airmass::{
    AdvisoryAltitudeReference, AdvisoryGeometry, FlightCategory, SourceTime, WeatherAdvisory,
    WeatherAdvisoryType, WeatherReportType,
};
use world::weather::{PublishedAdvisory, advisories, text_reports};

use super::{FlightStage, WeatherAggregator, WeatherRenderParams};

impl WeatherAggregator {
    /// Emits an RFC 7946 GeoJSON `FeatureCollection` for active `Airmass` weather advisories,
    /// filtered/styled for `params.stage`, `params.ownship_*`, `params.zoom`, and `params.has_pinned_plate`.
    #[must_use]
    pub fn advisories_geojson(&self, params: WeatherRenderParams) -> String {
        let Some(handle) = self
            .store
            .as_ref()
            .map(world::airmass::WeatherStore::capture)
        else {
            return "{\"type\":\"FeatureCollection\",\"features\":[]}".to_owned();
        };
        let snap = handle.snapshot();
        let features: Vec<Value> = advisories(snap)
            .filter_map(|pub_adv| build_advisory_feature(pub_adv, params))
            .collect();
        json!({ "type": "FeatureCollection", "features": features }).to_string()
    }

    /// Emits an RFC 7946 GeoJSON `FeatureCollection` for active `Airmass` station weather
    /// (`METAR` / `SPECI` rings and `PIREP` markers) with source provenance and freshness.
    #[must_use]
    pub fn stations_geojson(&self, navdata: &NavdataStore, params: WeatherRenderParams) -> String {
        let Some(handle) = self
            .store
            .as_ref()
            .map(world::airmass::WeatherStore::capture)
        else {
            return "{\"type\":\"FeatureCollection\",\"features\":[]}".to_owned();
        };
        let snap = handle.snapshot();
        let mut features: Vec<Value> = Vec::new();
        let mut seen = BTreeSet::new();
        for rep in text_reports(snap) {
            let Some(station) = rep.station().map(|s| s.as_str()) else {
                continue;
            };
            let rtype = rep
                .report
                .report_type()
                .as_present()
                .map_or(WeatherReportType::Metar, |t| t.value);
            if !matches!(
                rtype,
                WeatherReportType::Metar | WeatherReportType::Speci | WeatherReportType::Pirep
            ) || !seen.insert((station.to_owned(), format!("{rtype:?}")))
            {
                continue;
            }
            let Some((lat, lon)) = navdata
                .station_position(station)
                .or_else(|| self.station_coords.get(station).copied())
            else {
                continue;
            };
            let flt_cat = rep
                .flight_category()
                .map_or("VFR", |fc| flight_cat_str(fc.value));
            let source_id = rep.product.selection().selected_source.id.as_str();
            let age_s = age_seconds(Some(rep.report.text().time.source), params.now_utc_ms);
            let kind = if rtype == WeatherReportType::Pirep {
                "pirep_diamond"
            } else {
                "metar_ring"
            };
            features.push(json!({
                "type": "Feature",
                "geometry": { "type": "Point", "coordinates": [lon, lat] },
                "properties": {
                    "id": format!("wx-stn-{station}-{kind}"),
                    "station": station,
                    "kind": kind,
                    "flight_cat": flt_cat,
                    "source_id": source_id,
                    "age_s": age_s,
                    "stale": age_s > 5_400,
                    "label": format!("{station} {flt_cat}"),
                    "raw_text": rep.report.text().value.as_str(),
                }
            }));
        }
        json!({ "type": "FeatureCollection", "features": features }).to_string()
    }
}

fn build_advisory_feature(
    published: PublishedAdvisory<'_>,
    params: WeatherRenderParams,
) -> Option<Value> {
    let adv = published.advisory;
    let geom_val = adv.geometry().as_present().map(|g| &g.value)?;
    let adv_type = adv
        .advisory_type()
        .as_present()
        .map_or(WeatherAdvisoryType::GAirmet, |t| t.value);
    let adv_id = adv
        .identity()
        .as_present()
        .map_or("adv", |id| id.value.as_str());
    let in_band = is_advisory_in_band(adv, params);
    if should_skip_out_of_band(adv_type, in_band, params) {
        return None;
    }
    let outline_only = is_outline_only(in_band, params);
    let fill_opacity = advisory_fill_opacity(adv_type, outline_only);
    let severity = advisory_severity(adv_type);
    let geometry = encode_advisory_geometry(geom_val)?;
    let source_id = published.product.selection().selected_source.id.as_str();
    let age_s = age_seconds(
        published
            .product
            .state()
            .available()
            .map(|p| p.payload().time.source),
        params.now_utc_ms,
    );
    let (base_ft, top_ft, datum_str) = altitude_summary(adv);
    Some(json!({
        "type": "Feature",
        "geometry": geometry,
        "properties": {
            "id": adv_id,
            "kind": "weather_advisory",
            "advisory_type": advisory_type_slug(adv_type),
            "severity": severity,
            "label": format!("{} {}", advisory_short_label(adv_type), adv_id),
            "source_id": source_id,
            "age_s": age_s,
            "in_band": in_band,
            "outline_only": outline_only,
            "fill_opacity": fill_opacity,
            "base_ft": base_ft,
            "top_ft": top_ft,
            "datum": datum_str,
        }
    }))
}

fn should_skip_out_of_band(
    adv_type: WeatherAdvisoryType,
    in_band: bool,
    params: WeatherRenderParams,
) -> bool {
    !in_band
        && !params.all_altitudes
        && matches!(
            params.stage,
            FlightStage::EnrouteInflight | FlightStage::TerminalApproach
        )
        && !matches!(
            adv_type,
            WeatherAdvisoryType::ConvectiveSigmet | WeatherAdvisoryType::Sigmet
        )
}

fn is_outline_only(in_band: bool, params: WeatherRenderParams) -> bool {
    params.has_pinned_plate
        || !in_band
        || (matches!(
            params.stage,
            FlightStage::TaxiDeparture | FlightStage::TerminalApproach
        ) && params.zoom >= 10.5)
        || params.zoom >= 12.0
}

const fn advisory_fill_opacity(adv_type: WeatherAdvisoryType, outline_only: bool) -> f64 {
    if outline_only {
        0.0
    } else if matches!(
        adv_type,
        WeatherAdvisoryType::ConvectiveSigmet | WeatherAdvisoryType::Sigmet
    ) {
        0.24
    } else {
        0.15
    }
}

const fn advisory_severity(adv_type: WeatherAdvisoryType) -> &'static str {
    match adv_type {
        WeatherAdvisoryType::ConvectiveSigmet
        | WeatherAdvisoryType::Sigmet
        | WeatherAdvisoryType::AviationWeatherWarning => "warning",
        _ => "caution",
    }
}

fn encode_advisory_geometry(geom: &AdvisoryGeometry) -> Option<Value> {
    match geom {
        AdvisoryGeometry::Polygon(poly) => {
            let rings: Vec<Vec<[f64; 2]>> = poly
                .rings()
                .iter()
                .map(|ring| {
                    ring.positions()
                        .iter()
                        .map(|p| {
                            [
                                f64::from(p.longitude_e6()) / 1_000_000.0,
                                f64::from(p.latitude_e6()) / 1_000_000.0,
                            ]
                        })
                        .collect()
                })
                .collect();
            (!rings.is_empty()).then(|| json!({ "type": "Polygon", "coordinates": rings }))
        }
        AdvisoryGeometry::Polyline(line) => {
            let coords: Vec<[f64; 2]> = line
                .positions()
                .iter()
                .map(|p| {
                    [
                        f64::from(p.longitude_e6()) / 1_000_000.0,
                        f64::from(p.latitude_e6()) / 1_000_000.0,
                    ]
                })
                .collect();
            (coords.len() >= 2).then(|| json!({ "type": "LineString", "coordinates": coords }))
        }
        _ => None,
    }
}

fn is_advisory_in_band(adv: &WeatherAdvisory, params: WeatherRenderParams) -> bool {
    if params.all_altitudes {
        return true;
    }
    let Some(band) = adv.altitude_band().as_present().map(|b| b.value) else {
        return true;
    };
    let own_for_ref = |r: AdvisoryAltitudeReference| -> Option<f64> {
        match r {
            AdvisoryAltitudeReference::MeanSeaLevel => params.ownship_msl_ft,
            AdvisoryAltitudeReference::FlightLevel => {
                params.ownship_pressure_ft.or(params.ownship_msl_ft)
            }
            AdvisoryAltitudeReference::AboveGroundLevel | AdvisoryAltitudeReference::Surface => {
                params.ownship_agl_ft
            }
            _ => None,
        }
    };
    let buf = params.altitude_buffer_ft.max(0.0);
    let above_base = match band.base().reference() {
        AdvisoryAltitudeReference::Surface => true,
        r => own_for_ref(r).is_none_or(|alt| alt + buf >= f64::from(band.base().feet())),
    };
    let below_top = own_for_ref(band.top().reference())
        .is_none_or(|alt| alt - buf <= f64::from(band.top().feet()));
    above_base && below_top
}

fn altitude_summary(adv: &WeatherAdvisory) -> (Option<u32>, Option<u32>, &'static str) {
    if let Some(band) = adv.altitude_band().as_present().map(|b| b.value) {
        let datum = match band.top().reference() {
            AdvisoryAltitudeReference::AboveGroundLevel => "agl",
            AdvisoryAltitudeReference::FlightLevel => "fl",
            _ => "msl",
        };
        return (Some(band.base().feet()), Some(band.top().feet()), datum);
    }
    if let Some(alt) = adv.altitude().as_present().map(|a| a.value) {
        let datum = match alt.reference() {
            AdvisoryAltitudeReference::AboveGroundLevel => "agl",
            AdvisoryAltitudeReference::FlightLevel => "fl",
            _ => "msl",
        };
        return (Some(alt.feet()), Some(alt.feet()), datum);
    }
    (None, None, "msl")
}

fn age_seconds(source_time: Option<SourceTime>, now_utc_ms: i64) -> i64 {
    match source_time {
        Some(SourceTime::Known { value, .. }) if now_utc_ms > 0 => {
            now_utc_ms.saturating_sub(value.as_unix_millis()).max(0) / 1_000
        }
        _ => 0,
    }
}

const fn advisory_type_slug(t: WeatherAdvisoryType) -> &'static str {
    match t {
        WeatherAdvisoryType::ConvectiveSigmet => "convective_sigmet",
        WeatherAdvisoryType::Sigmet => "sigmet",
        WeatherAdvisoryType::Airmet => "airmet",
        WeatherAdvisoryType::GAirmet => "g_airmet",
        WeatherAdvisoryType::CenterWeatherAdvisory => "cwa",
        WeatherAdvisoryType::AviationWeatherWarning => "warning",
        _ => "advisory",
    }
}

const fn advisory_short_label(t: WeatherAdvisoryType) -> &'static str {
    match t {
        WeatherAdvisoryType::ConvectiveSigmet => "CONV SIGMET",
        WeatherAdvisoryType::Sigmet => "SIGMET",
        WeatherAdvisoryType::Airmet => "AIRMET",
        WeatherAdvisoryType::GAirmet => "G-AIRMET",
        WeatherAdvisoryType::CenterWeatherAdvisory => "CWA",
        WeatherAdvisoryType::AviationWeatherWarning => "WX WARN",
        _ => "WX ADV",
    }
}

const fn flight_cat_str(fc: FlightCategory) -> &'static str {
    match fc {
        FlightCategory::Vfr => "VFR",
        FlightCategory::Mvfr => "MVFR",
        FlightCategory::Ifr => "IFR",
        FlightCategory::Lifr => "LIFR",
        _ => "VFR",
    }
}
