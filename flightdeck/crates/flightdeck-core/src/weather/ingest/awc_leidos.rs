//! Internet AviationWeather.gov (`AWC`) and preflight Leidos NGB weather ingress.

use serde_json::Value;
use world::airmass::{
    AdvisoryAltitudeReference, SourceTimeKind, WeatherAdvisoryType, WeatherOrigin,
    WeatherProductId, WeatherReportType,
};

use super::{
    AdvisoryProductInput, DEFAULT_ADV_VALID_MS, METAR_MAX_AGE_MS, TextProductInput,
    infer_flight_category, make_provenance, make_time_evidence, parse_flight_category_str,
};
use crate::weather::WeatherAggregator;

impl WeatherAggregator {
    /// Ingests Internet AviationWeather.gov METAR/TAF/AIRSIGMET JSON (`[{...}]` or `{"metars":[...],"advisories":[...]}`).
    pub fn ingest_internet_awc_json(
        &mut self,
        json_str: &str,
        now_utc_ms: i64,
        now_mono_ms: u64,
    ) -> u32 {
        let Ok(root) = serde_json::from_str::<Value>(json_str) else {
            return 0;
        };
        let mut accepted = 0_u32;
        if let Some(arr) = root.as_array() {
            for item in arr {
                if self.accept_awc_metar_entry(item, now_utc_ms, now_mono_ms) {
                    accepted = accepted.wrapping_add(1);
                    self.awc_reports_accepted = self.awc_reports_accepted.wrapping_add(1);
                }
            }
            return accepted;
        }
        if let Some(metars) = root.get("metars").and_then(Value::as_array) {
            for item in metars {
                if self.accept_awc_metar_entry(item, now_utc_ms, now_mono_ms) {
                    accepted = accepted.wrapping_add(1);
                    self.awc_reports_accepted = self.awc_reports_accepted.wrapping_add(1);
                }
            }
        }
        if let Some(advs) = root.get("advisories").and_then(Value::as_array) {
            for item in advs {
                if self.accept_awc_advisory_entry(item, now_utc_ms, now_mono_ms) {
                    accepted = accepted.wrapping_add(1);
                    self.awc_reports_accepted = self.awc_reports_accepted.wrapping_add(1);
                }
            }
        }
        accepted
    }

    /// Seeds Airmass with preflight Leidos NGB weather items (`{"metars":[...],"advisories":[...]}`)
    /// at lower priority than live AWC / FIS-B.
    pub fn ingest_leidos_weather_json(
        &mut self,
        json_str: &str,
        now_utc_ms: i64,
        now_mono_ms: u64,
    ) -> u32 {
        let Ok(root) = serde_json::from_str::<Value>(json_str) else {
            return 0;
        };
        let mut accepted = 0_u32;
        if let Some(metars) = root.get("metars").and_then(Value::as_array) {
            for item in metars {
                if self.accept_leidos_metar_entry(item, now_utc_ms, now_mono_ms) {
                    accepted = accepted.wrapping_add(1);
                    self.leidos_reports_accepted = self.leidos_reports_accepted.wrapping_add(1);
                }
            }
        }
        if let Some(advs) = root.get("advisories").and_then(Value::as_array) {
            for item in advs {
                if self.accept_leidos_advisory_entry(item, now_utc_ms, now_mono_ms) {
                    accepted = accepted.wrapping_add(1);
                    self.leidos_reports_accepted = self.leidos_reports_accepted.wrapping_add(1);
                }
            }
        }
        accepted
    }

    fn accept_awc_metar_entry(&mut self, item: &Value, now_utc_ms: i64, now_mono_ms: u64) -> bool {
        let Some(station) = item
            .get("icaoId")
            .or_else(|| item.get("stationId"))
            .and_then(Value::as_str)
            .map(|s| s.trim().to_ascii_uppercase())
            .filter(|s| !s.is_empty())
        else {
            return false;
        };
        self.record_station_coord(&station, item);
        let raw_ob = item
            .get("rawOb")
            .or_else(|| item.get("rawText"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_owned();
        if raw_ob.is_empty() {
            return false;
        }
        let flt_cat = item
            .get("fltCat")
            .and_then(Value::as_str)
            .and_then(parse_flight_category_str)
            .or_else(|| infer_flight_category(&raw_ob));
        let obs_ms = item
            .get("obsTime")
            .and_then(Value::as_i64)
            .map_or(now_utc_ms, |sec| sec.saturating_mul(1_000));
        self.submit_text_product(TextProductInput {
            source_id: "internet_awc",
            origin: WeatherOrigin::NetworkProvider,
            delivery_path: "awc-json",
            raw_id: &format!("awc:metar:{station}"),
            report_type: WeatherReportType::Metar,
            station: &station,
            raw_text: raw_ob,
            flight_category: flt_cat,
            report_time: None,
            source_obs_ms: obs_ms,
            now_utc_ms,
            max_age_ms: METAR_MAX_AGE_MS,
            now_mono_ms,
        })
    }

    fn accept_awc_advisory_entry(
        &mut self,
        item: &Value,
        now_utc_ms: i64,
        now_mono_ms: u64,
    ) -> bool {
        let adv_id = extract_advisory_id(item, "awc-adv");
        let adv_type = classify_awc_advisory_type(item);
        let coords = extract_awc_coords(item);
        if coords.len() < 3 {
            return false;
        }
        let low_ft = item
            .get("altitudeLow1")
            .and_then(Value::as_u64)
            .unwrap_or(0) as u32;
        let hi_ft = item
            .get("altitudeHi1")
            .and_then(Value::as_u64)
            .unwrap_or(45_000) as u32;
        let start_ms = item
            .get("validTimeFrom")
            .and_then(Value::as_i64)
            .map_or(now_utc_ms, |s| s.saturating_mul(1_000));
        let end_ms = item.get("validTimeTo").and_then(Value::as_i64).map_or_else(
            || start_ms.saturating_add(DEFAULT_ADV_VALID_MS),
            |s| s.saturating_mul(1_000),
        );
        let eval = self.clamp_eval_time(now_utc_ms, now_mono_ms);
        let rev = self.next_source_rev("internet_awc");
        let prov = make_provenance(
            "internet_awc",
            WeatherOrigin::NetworkProvider,
            "awc-json",
            Some(("awc", &adv_id)),
        );
        let tev = make_time_evidence(eval.monotonic, start_ms, SourceTimeKind::Issue);
        let pid = WeatherProductId::new(format!("wx-adv-{adv_id}"));
        self.submit_advisory_product(AdvisoryProductInput {
            pid,
            rev,
            adv_id: &adv_id,
            adv_type,
            coords: &coords,
            is_polygon: true,
            band: Some((
                low_ft.min(hi_ft),
                hi_ft.max(low_ft),
                AdvisoryAltitudeReference::MeanSeaLevel,
            )),
            start_ms,
            end_ms: end_ms.max(start_ms.saturating_add(60_000)),
            prov,
            tev,
            eval,
        })
    }

    fn accept_leidos_metar_entry(
        &mut self,
        item: &Value,
        now_utc_ms: i64,
        now_mono_ms: u64,
    ) -> bool {
        let Some(station) = item
            .get("station")
            .and_then(Value::as_str)
            .map(|s| s.trim().to_ascii_uppercase())
            .filter(|s| !s.is_empty())
        else {
            return false;
        };
        self.record_station_coord(&station, item);
        let raw_text = item
            .get("rawText")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_owned();
        let flt_cat = item
            .get("flightCategory")
            .and_then(Value::as_str)
            .and_then(parse_flight_category_str)
            .or_else(|| infer_flight_category(&raw_text));
        let obs_ms = item
            .get("obsMs")
            .and_then(Value::as_i64)
            .unwrap_or(now_utc_ms);
        self.submit_text_product(TextProductInput {
            source_id: "leidos_briefing",
            origin: WeatherOrigin::NetworkProvider,
            delivery_path: "leidos-ngb",
            raw_id: &format!("leidos:metar:{station}"),
            report_type: WeatherReportType::Metar,
            station: &station,
            raw_text,
            flight_category: flt_cat,
            report_time: None,
            source_obs_ms: obs_ms,
            now_utc_ms,
            max_age_ms: METAR_MAX_AGE_MS,
            now_mono_ms,
        })
    }

    fn accept_leidos_advisory_entry(
        &mut self,
        item: &Value,
        now_utc_ms: i64,
        now_mono_ms: u64,
    ) -> bool {
        let adv_id = item
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("leidos-adv")
            .to_owned();
        let adv_type = match item.get("kind").and_then(Value::as_str).unwrap_or("") {
            "convective_sigmet" => WeatherAdvisoryType::ConvectiveSigmet,
            "sigmet" => WeatherAdvisoryType::Sigmet,
            "airmet" => WeatherAdvisoryType::Airmet,
            "cwa" => WeatherAdvisoryType::CenterWeatherAdvisory,
            _ => WeatherAdvisoryType::GAirmet,
        };
        let coords = extract_ring_lon_lat(item);
        if coords.len() < 3 {
            return false;
        }
        let low_ft = item.get("lowerFt").and_then(Value::as_u64).unwrap_or(0) as u32;
        let hi_ft = item
            .get("upperFt")
            .and_then(Value::as_u64)
            .unwrap_or(45_000) as u32;
        let datum = match item.get("datum").and_then(Value::as_str) {
            Some("agl") => AdvisoryAltitudeReference::AboveGroundLevel,
            _ => AdvisoryAltitudeReference::MeanSeaLevel,
        };
        let start_ms = item
            .get("startMs")
            .and_then(Value::as_i64)
            .unwrap_or(now_utc_ms);
        let end_ms = item
            .get("endMs")
            .and_then(Value::as_i64)
            .unwrap_or_else(|| start_ms.saturating_add(DEFAULT_ADV_VALID_MS));
        let eval = self.clamp_eval_time(now_utc_ms, now_mono_ms);
        let rev = self.next_source_rev("leidos_briefing");
        let prov = make_provenance(
            "leidos_briefing",
            WeatherOrigin::NetworkProvider,
            "leidos-ngb",
            Some(("leidos", &adv_id)),
        );
        let tev = make_time_evidence(eval.monotonic, start_ms, SourceTimeKind::Issue);
        let pid = WeatherProductId::new(format!("wx-adv-{adv_id}"));
        self.submit_advisory_product(AdvisoryProductInput {
            pid,
            rev,
            adv_id: &adv_id,
            adv_type,
            coords: &coords,
            is_polygon: true,
            band: Some((low_ft.min(hi_ft), hi_ft.max(low_ft), datum)),
            start_ms,
            end_ms: end_ms.max(start_ms.saturating_add(60_000)),
            prov,
            tev,
            eval,
        })
    }

    fn record_station_coord(&mut self, station: &str, item: &Value) {
        if let (Some(lat), Some(lon)) = (
            item.get("lat").and_then(Value::as_f64),
            item.get("lon").and_then(Value::as_f64),
        ) && lat.is_finite()
            && lon.is_finite()
        {
            self.station_coords.insert(station.to_owned(), (lat, lon));
        }
    }
}

fn extract_advisory_id(item: &Value, default: &str) -> String {
    item.get("airSigmetId")
        .or_else(|| item.get("id"))
        .and_then(|v| {
            v.as_str()
                .map(str::to_owned)
                .or_else(|| v.as_i64().map(|n| n.to_string()))
        })
        .unwrap_or_else(|| default.to_owned())
}

fn classify_awc_advisory_type(item: &Value) -> WeatherAdvisoryType {
    let hazard = item
        .get("hazard")
        .or_else(|| item.get("airSigmetType"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_ascii_uppercase();
    if hazard.contains("CONV") {
        WeatherAdvisoryType::ConvectiveSigmet
    } else if hazard.contains("SIGMET") {
        WeatherAdvisoryType::Sigmet
    } else if hazard.contains("CWA") {
        WeatherAdvisoryType::CenterWeatherAdvisory
    } else {
        WeatherAdvisoryType::GAirmet
    }
}

fn extract_awc_coords(item: &Value) -> Vec<(f64, f64)> {
    item.get("coords")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|pt| {
                    let lat = pt.get("lat").and_then(Value::as_f64)?;
                    let lon = pt.get("lon").and_then(Value::as_f64)?;
                    (lat.is_finite() && lon.is_finite()).then_some((lat, lon))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn extract_ring_lon_lat(item: &Value) -> Vec<(f64, f64)> {
    item.get("ringLonLat")
        .and_then(Value::as_array)
        .map(|ring| {
            ring.iter()
                .filter_map(|pair| {
                    let arr = pair.as_array()?;
                    let lon = arr.first().and_then(Value::as_f64)?;
                    let lat = arr.get(1).and_then(Value::as_f64)?;
                    (lat.is_finite() && lon.is_finite()).then_some((lat, lon))
                })
                .collect()
        })
        .unwrap_or_default()
}
