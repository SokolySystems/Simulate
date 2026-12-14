//! FIS-B UAT 978 weather ingress into [`super::super::WeatherAggregator`].

use flightdeck_link::fisb::FisBDecodedEvent;
use flightdeck_link::fisb::dlac::FisBTextReport;
use flightdeck_link::fisb::twgo::{FisBAltitudeDatum, FisBGraphicalAdvisory, TwgoDecodedItem};
use world::airmass::{
    AdvisoryAltitudeReference, Cancellation, CancellationReason, SourceProductRevision,
    SourceTimeKind, TimedField, WeatherAdvisoryType, WeatherIngress, WeatherOrigin,
    WeatherProductId, WeatherReportTime, WeatherReportType,
};

use super::{
    AdvisoryProductInput, DEFAULT_ADV_VALID_MS, METAR_MAX_AGE_MS, TAF_MAX_AGE_MS, TextProductInput,
    absent_unknown, infer_flight_category, make_provenance, make_time_evidence,
};
use crate::weather::WeatherAggregator;

impl WeatherAggregator {
    /// Ingests decoded FIS-B events from GDL-90 `0x07` UAT uplinks into Airmass.
    pub fn ingest_fisb_events(
        &mut self,
        events: &[FisBDecodedEvent],
        now_utc_ms: i64,
        now_mono_ms: u64,
    ) -> u32 {
        let mut accepted = 0_u32;
        for ev in events {
            match ev {
                FisBDecodedEvent::TextReports {
                    product_id,
                    reports,
                    ..
                } => {
                    for rep in reports {
                        if self.accept_fisb_text_report(*product_id, rep, now_utc_ms, now_mono_ms) {
                            accepted = accepted.wrapping_add(1);
                            self.fisb_reports_accepted = self.fisb_reports_accepted.wrapping_add(1);
                        }
                    }
                }
                FisBDecodedEvent::Twgo {
                    product_id, items, ..
                } => {
                    for item in items {
                        if let TwgoDecodedItem::Graphical(gfx) = item
                            && self.accept_fisb_graphical(*product_id, gfx, now_utc_ms, now_mono_ms)
                        {
                            accepted = accepted.wrapping_add(1);
                            self.fisb_reports_accepted = self.fisb_reports_accepted.wrapping_add(1);
                        }
                    }
                }
                FisBDecodedEvent::RadarBlock { .. } => {
                    self.radar_blocks_seen = self.radar_blocks_seen.wrapping_add(1);
                }
            }
        }
        accepted
    }

    fn accept_fisb_text_report(
        &mut self,
        product_id: u16,
        rep: &FisBTextReport,
        now_utc_ms: i64,
        now_mono_ms: u64,
    ) -> bool {
        let Some(station) = rep.location.as_deref() else {
            return false;
        };
        let station_upper = station.trim().to_ascii_uppercase();
        if station_upper.is_empty() {
            return false;
        }
        let rtype = match rep.report_type.as_deref() {
            Some("METAR") => WeatherReportType::Metar,
            Some("SPECI") => WeatherReportType::Speci,
            Some("TAF") => WeatherReportType::Taf,
            Some("TAF AMD") => WeatherReportType::AmendedTaf,
            Some("PIREP") => WeatherReportType::Pirep,
            _ => return false,
        };
        let raw_text = rep.text.clone();
        let flt_cat = matches!(rtype, WeatherReportType::Metar | WeatherReportType::Speci)
            .then(|| infer_flight_category(&raw_text))
            .flatten();
        let rtime = rep.issue_time.as_deref().and_then(parse_ddhhmm_time);
        let max_age = if matches!(
            rtype,
            WeatherReportType::Taf | WeatherReportType::AmendedTaf
        ) {
            TAF_MAX_AGE_MS
        } else {
            METAR_MAX_AGE_MS
        };
        self.submit_text_product(TextProductInput {
            source_id: "fisb_uat978",
            origin: WeatherOrigin::LocalReceiver,
            delivery_path: "gdl90-0x07",
            raw_id: &format!("fisb:{product_id}"),
            report_type: rtype,
            station: &station_upper,
            raw_text,
            flight_category: flt_cat,
            report_time: rtime,
            source_obs_ms: now_utc_ms,
            now_utc_ms,
            max_age_ms: max_age,
            now_mono_ms,
        })
    }

    fn accept_fisb_graphical(
        &mut self,
        product_id: u16,
        gfx: &FisBGraphicalAdvisory,
        now_utc_ms: i64,
        now_mono_ms: u64,
    ) -> bool {
        let eval = self.clamp_eval_time(now_utc_ms, now_mono_ms);
        let rev = self.next_source_rev("fisb_uat978");
        let prov = make_provenance(
            "fisb_uat978",
            WeatherOrigin::LocalReceiver,
            "gdl90-0x07",
            Some(("fisb-twgo", &gfx.advisory_id)),
        );
        let tev = make_time_evidence(eval.monotonic, now_utc_ms, SourceTimeKind::Issue);
        let pid = WeatherProductId::new(format!("wx-adv-{}", gfx.advisory_id));
        if gfx.cancelled {
            let cancel = Cancellation::new(
                TimedField::new(
                    CancellationReason::Withdrawn,
                    tev,
                    world::airmass::QualityEvidence::Unavailable,
                    prov,
                ),
                absent_unknown(),
            );
            return self.store.as_mut().is_some_and(|store| {
                store
                    .accept(
                        WeatherIngress::cancellation(pid, SourceProductRevision::new(rev), cancel),
                        eval,
                    )
                    .is_ok()
            });
        }
        let adv_type = match product_id {
            11 => WeatherAdvisoryType::Airmet,
            12 => WeatherAdvisoryType::Sigmet,
            14 => WeatherAdvisoryType::GAirmet,
            15 => WeatherAdvisoryType::CenterWeatherAdvisory,
            _ => return false,
        };
        let alt_ref = match gfx.datum {
            FisBAltitudeDatum::MeanSeaLevel => AdvisoryAltitudeReference::MeanSeaLevel,
            FisBAltitudeDatum::AboveGroundLevel => AdvisoryAltitudeReference::AboveGroundLevel,
        };
        let end_ms = now_utc_ms.saturating_add(DEFAULT_ADV_VALID_MS);
        self.submit_advisory_product(AdvisoryProductInput {
            pid,
            rev,
            adv_id: &gfx.advisory_id,
            adv_type,
            coords: &gfx.positions,
            is_polygon: gfx.is_polygon,
            band: Some((gfx.base_ft, gfx.top_ft, alt_ref)),
            start_ms: now_utc_ms,
            end_ms,
            prov,
            tev,
            eval,
        })
    }
}

fn parse_ddhhmm_time(token: &str) -> Option<WeatherReportTime> {
    let clean = token.trim().trim_end_matches('Z');
    if clean.len() != 6 {
        return None;
    }
    let day = clean.get(0..2)?.parse::<u8>().ok()?;
    let hr = clean.get(2..4)?.parse::<u8>().ok()?;
    let min = clean.get(4..6)?.parse::<u8>().ok()?;
    WeatherReportTime::new(day, hr, min)
}
