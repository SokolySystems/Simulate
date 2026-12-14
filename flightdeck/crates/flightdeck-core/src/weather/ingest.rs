//! Weather ingress adapters (`FIS-B` UAT 978, Internet `AviationWeather.gov`, and Leidos NGB)
//! feeding [`super::WeatherAggregator`].

mod awc_leidos;
mod fisb;

use world::airmass::{
    AbsenceEvidence, AbsenceReason, AbsentField, AdvisoryAltitude, AdvisoryAltitudeBand,
    AdvisoryAltitudeReference, AdvisoryGeometry, AdvisoryLine, AdvisoryPolygon, AdvisoryPosition,
    AdvisoryRing, AdvisoryValidity, DeliveryPath, DurationMillis, EvaluationTime, FieldState,
    FlightCategory, IngressTimeBasis, MonotonicTime, ProductProvenance, QualityEvidence,
    RawProductIdentity, SourceEpoch, SourceId, SourceProductRevision, SourceRef, SourceTime,
    SourceTimeKind, TextWeatherReport, TimeBasis, TimeEvidence, TimeQuality, TimeUncertainty,
    TimedField, UtcInterval, UtcTime, WeatherAdvisory, WeatherAdvisoryId, WeatherAdvisoryType,
    WeatherIngress, WeatherOrigin, WeatherPayload, WeatherProduct, WeatherProductId,
    WeatherReportTime, WeatherReportType, WeatherStationId, WeatherValue,
};

use super::WeatherAggregator;

pub(super) const METAR_MAX_AGE_MS: u64 = 90 * 60 * 1_000;
pub(super) const TAF_MAX_AGE_MS: u64 = 12 * 60 * 60 * 1_000;
pub(super) const DEFAULT_ADV_VALID_MS: i64 = 4 * 60 * 60 * 1_000;

pub(super) struct TextProductInput<'a> {
    pub(super) source_id: &'a str,
    pub(super) origin: WeatherOrigin,
    pub(super) delivery_path: &'a str,
    pub(super) raw_id: &'a str,
    pub(super) report_type: WeatherReportType,
    pub(super) station: &'a str,
    pub(super) raw_text: String,
    pub(super) flight_category: Option<FlightCategory>,
    pub(super) report_time: Option<WeatherReportTime>,
    pub(super) source_obs_ms: i64,
    pub(super) now_utc_ms: i64,
    pub(super) max_age_ms: u64,
    pub(super) now_mono_ms: u64,
}

pub(super) struct AdvisoryProductInput<'a> {
    pub(super) pid: WeatherProductId,
    pub(super) rev: u64,
    pub(super) adv_id: &'a str,
    pub(super) adv_type: WeatherAdvisoryType,
    pub(super) coords: &'a [(f64, f64)],
    pub(super) is_polygon: bool,
    pub(super) band: Option<(u32, u32, AdvisoryAltitudeReference)>,
    pub(super) start_ms: i64,
    pub(super) end_ms: i64,
    pub(super) prov: ProductProvenance,
    pub(super) tev: TimeEvidence,
    pub(super) eval: EvaluationTime,
}

impl WeatherAggregator {
    pub(super) fn submit_text_product(&mut self, inp: TextProductInput<'_>) -> bool {
        let eval = self.clamp_eval_time(inp.now_utc_ms, inp.now_mono_ms);
        let rev = self.next_source_rev(inp.source_id);
        let prov = make_provenance(
            inp.source_id,
            inp.origin.clone(),
            inp.delivery_path,
            Some(("wx", inp.raw_id)),
        );
        let tev = make_time_evidence(
            eval.monotonic,
            inp.source_obs_ms,
            SourceTimeKind::Observation,
        );
        let type_slug = report_type_slug(inp.report_type);
        let pid = WeatherProductId::new(format!("wx-{type_slug}-{}", inp.station));
        let report = build_text_report(&inp, &prov, tev);
        let payload = TimedField::new(
            WeatherPayload::new("text/plain", inp.raw_text.into_bytes()),
            tev,
            QualityEvidence::Unavailable,
            prov.clone(),
        );
        let valid_end = inp.source_obs_ms.saturating_add(inp.max_age_ms as i64);
        let valid_interval = UtcInterval::new(
            UtcTime::from_unix_millis(inp.source_obs_ms),
            UtcTime::from_unix_millis(valid_end.max(inp.source_obs_ms.saturating_add(1_000))),
        );
        let product = WeatherProduct::new(
            payload,
            present_field(WeatherValue::TextReports(vec![report]), tev, &prov),
            present_field(UtcTime::from_unix_millis(inp.source_obs_ms), tev, &prov),
            absent_unknown(),
            present_field(valid_interval, tev, &prov),
            present_field(DurationMillis::new(inp.max_age_ms), tev, &prov),
        );
        self.store.as_mut().is_some_and(|store| {
            store
                .accept(
                    WeatherIngress::product(pid, SourceProductRevision::new(rev), product),
                    eval,
                )
                .is_ok()
        })
    }

    pub(super) fn submit_advisory_product(&mut self, inp: AdvisoryProductInput<'_>) -> bool {
        let Some(geometry) = build_advisory_geometry(inp.coords, inp.is_polygon) else {
            return false;
        };
        let valid_interval = UtcInterval::new(
            UtcTime::from_unix_millis(inp.start_ms),
            UtcTime::from_unix_millis(inp.end_ms.max(inp.start_ms.saturating_add(1_000))),
        );
        let band_field = inp
            .band
            .and_then(|(b, t, r)| {
                AdvisoryAltitudeBand::new(AdvisoryAltitude::new(b, r), AdvisoryAltitude::new(t, r))
                    .ok()
            })
            .map_or_else(absent_unknown, |ab| present_field(ab, inp.tev, &inp.prov));
        let advisory = WeatherAdvisory::new(
            present_field(WeatherAdvisoryId::new(inp.adv_id), inp.tev, &inp.prov),
            present_field(inp.adv_type, inp.tev, &inp.prov),
            present_field(AdvisoryValidity::Period(valid_interval), inp.tev, &inp.prov),
            present_field(geometry, inp.tev, &inp.prov),
            absent_unknown(),
            band_field,
        );
        let payload = TimedField::new(
            WeatherPayload::new(
                "application/vnd.airmass+advisory",
                inp.adv_id.as_bytes().to_vec(),
            ),
            inp.tev,
            QualityEvidence::Unavailable,
            inp.prov.clone(),
        );
        let product = WeatherProduct::new(
            payload,
            present_field(WeatherValue::Advisories(vec![advisory]), inp.tev, &inp.prov),
            present_field(UtcTime::from_unix_millis(inp.start_ms), inp.tev, &inp.prov),
            absent_unknown(),
            present_field(valid_interval, inp.tev, &inp.prov),
            absent_unknown(),
        );
        self.store.as_mut().is_some_and(|store| {
            store
                .accept(
                    WeatherIngress::product(inp.pid, SourceProductRevision::new(inp.rev), product),
                    inp.eval,
                )
                .is_ok()
        })
    }
}

fn build_text_report(
    inp: &TextProductInput<'_>,
    prov: &ProductProvenance,
    tev: TimeEvidence,
) -> TextWeatherReport {
    let rtime_field = inp
        .report_time
        .map_or_else(absent_unknown, |t| present_field(t, tev, prov));
    let fcat_field = inp
        .flight_category
        .map_or_else(absent_unknown, |fc| present_field(fc, tev, prov));
    TextWeatherReport::new(
        present_field(inp.report_type, tev, prov),
        present_field(WeatherStationId::new(inp.station), tev, prov),
        rtime_field,
        TimedField::new(
            inp.raw_text.clone(),
            tev,
            QualityEvidence::Unavailable,
            prov.clone(),
        ),
        fcat_field,
    )
}

const fn report_type_slug(report_type: WeatherReportType) -> &'static str {
    match report_type {
        WeatherReportType::Metar | WeatherReportType::Speci => "metar",
        WeatherReportType::Taf | WeatherReportType::AmendedTaf => "taf",
        WeatherReportType::Pirep => "pirep",
        _ => "other",
    }
}

pub(super) fn present_field<T>(
    val: T,
    tev: TimeEvidence,
    prov: &ProductProvenance,
) -> FieldState<T> {
    FieldState::present(TimedField::new(
        val,
        tev,
        QualityEvidence::Unavailable,
        prov.clone(),
    ))
}

pub(super) fn absent_unknown<T>() -> FieldState<T> {
    FieldState::absent(AbsentField::new(
        AbsenceReason::NotObserved,
        AbsenceEvidence::Unknown,
    ))
}

pub(super) fn make_provenance(
    source_id: &str,
    origin: WeatherOrigin,
    delivery_path: &str,
    raw: Option<(&str, &str)>,
) -> ProductProvenance {
    ProductProvenance::new(
        SourceRef::new(SourceId::new(source_id), SourceEpoch::new(1)),
        origin,
        DeliveryPath::new(delivery_path),
        raw.map(|(ns, val)| RawProductIdentity::new(ns, val)),
    )
}

pub(super) fn make_time_evidence(
    ingress_monotonic: MonotonicTime,
    source_utc_ms: i64,
    kind: SourceTimeKind,
) -> TimeEvidence {
    TimeEvidence::with_ingress_evidence(
        ingress_monotonic,
        IngressTimeBasis::LocalIngress,
        TimeUncertainty::Unknown,
        SourceTime::Known {
            value: UtcTime::from_unix_millis(source_utc_ms),
            kind,
            basis: TimeBasis::SourceUtc,
            quality: TimeQuality::Exact,
            uncertainty: TimeUncertainty::Unknown,
        },
    )
}

fn build_advisory_geometry(coords: &[(f64, f64)], is_polygon: bool) -> Option<AdvisoryGeometry> {
    let mut pts: Vec<AdvisoryPosition> = coords
        .iter()
        .filter_map(|&(lat, lon)| {
            let lat_e6 = (lat * 1_000_000.0).round() as i32;
            let lon_e6 = (lon * 1_000_000.0).round() as i32;
            AdvisoryPosition::new(lat_e6, lon_e6).ok()
        })
        .collect();
    if is_polygon {
        if pts.len() < 3 {
            return None;
        }
        if pts.first() != pts.last()
            && let Some(first) = pts.first().copied()
        {
            pts.push(first);
        }
        let ring = AdvisoryRing::new(pts).ok()?;
        let poly = AdvisoryPolygon::new(vec![ring]).ok()?;
        Some(AdvisoryGeometry::Polygon(poly))
    } else {
        let line = AdvisoryLine::new(pts).ok()?;
        Some(AdvisoryGeometry::Polyline(line))
    }
}

pub(super) fn parse_flight_category_str(raw: &str) -> Option<FlightCategory> {
    match raw.trim().to_ascii_uppercase().as_str() {
        "VFR" => Some(FlightCategory::Vfr),
        "MVFR" => Some(FlightCategory::Mvfr),
        "IFR" => Some(FlightCategory::Ifr),
        "LIFR" => Some(FlightCategory::Lifr),
        _ => None,
    }
}

pub(super) fn infer_flight_category(metar_text: &str) -> Option<FlightCategory> {
    use world::airmass::{Ceiling, StatuteMiles};
    let mut lowest_ceiling_ft: Option<u32> = None;
    let mut vis_miles: Option<StatuteMiles> = None;
    for tok in metar_text.split_ascii_whitespace() {
        if (tok.starts_with("BKN") || tok.starts_with("OVC") || tok.starts_with("VV"))
            && tok.len() >= 5
        {
            let digits = if tok.starts_with("VV") {
                tok.get(2..5)
            } else {
                tok.get(3..6)
            };
            if let Some(h) = digits.and_then(|s| s.parse::<u32>().ok()) {
                let ft = h.saturating_mul(100);
                lowest_ceiling_ft = Some(lowest_ceiling_ft.map_or(ft, |cur| cur.min(ft)));
            }
        } else if let Some(sm) = tok.strip_suffix("SM") {
            vis_miles = parse_statute_miles(sm);
        }
    }
    let ceiling = lowest_ceiling_ft.map_or(Ceiling::NoCeiling, Ceiling::Height);
    let vis = vis_miles.or_else(|| StatuteMiles::new(10, 1))?;
    Some(FlightCategory::from_conditions(ceiling, vis))
}

fn parse_statute_miles(sm: &str) -> Option<world::airmass::StatuteMiles> {
    let clean = sm.trim_start_matches('P').trim_start_matches('M');
    if let Some((num, den)) = clean.split_once('/') {
        let n = num.parse::<u32>().ok()?;
        let d = den.parse::<u32>().ok()?;
        return world::airmass::StatuteMiles::new(n, d);
    }
    let whole = clean.parse::<u32>().ok()?;
    world::airmass::StatuteMiles::new(whole, 1)
}
