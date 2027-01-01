//! The local tape and its independently expiring evidence.
use super::{FRESH_MS, Field, Setting, Station, station_reading};
use serde::Serialize;

/// Physical origin of the tape reading, distinct from the pressure reference.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// Installed static system.
    Panel,
    /// This device's pressure sensor.
    Device,
    /// Geometric height.
    Gps,
}

/// Outward-rounded station request, in whole degrees.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct WeatherArea {
    /// Southern edge.
    pub south: i32,
    /// Western edge.
    pub west: i32,
    /// Northern edge.
    pub north: i32,
    /// Eastern edge.
    pub east: i32,
}

/// One of the nearest reports with a session-local tap identity.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LocalReport {
    /// Located weather observation.
    #[serde(flatten)]
    pub station: Station,
    /// Whole hectopascal detent.
    pub hpa: f64,
    /// Minutes since observation, including age on receipt.
    pub age_minutes: u64,
    /// Exact report selected by a tap.
    pub in_use: bool,
    /// Opaque handle that changes when the report is replaced.
    pub token: i32,
}

/// Reference for the indicated number, even while awaiting a sample.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Class {
    /// Pressure altitude corrected by the pilot's dial.
    Baro,
    /// Geometric height above mean sea level.
    Msl,
    /// Standard pressure altitude.
    Std,
}

/// Only these advisories can appear in the dock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Notice {
    /// Difference exceeds the allowance for non-standard temperature.
    #[serde(rename = "Check altimeter setting")]
    Check,
    /// Fresh GPS has replaced lost panel pressure.
    #[serde(rename = "Baro lost, showing GPS")]
    Lost,
    /// Device substitution. The app supplies its localized device name.
    #[serde(rename = "panelLost")]
    PanelLost,
    /// Sustained disagreement, with the magnitude carried separately.
    #[serde(rename = "pressureDifference")]
    Difference,
    /// Outside altitude is no longer represented by cabin pressure.
    #[serde(rename = "Cabin pressure differs from outside, showing GPS")]
    Cabin,
    /// Cabin pressure was rejected and there is no usable geometric height.
    #[serde(rename = "Cabin pressure differs from outside, GPS unavailable")]
    CabinNoGps,
    /// No current fallback height.
    #[serde(rename = "Baro lost")]
    Missing,
}

/// Immutable output shared by the HUD, dial and recorder.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Indication {
    /// Origin of the indicated height.
    pub source: Source,
    /// Device pressure time on its own clock.
    pub device_ms: Option<u64>,
    /// Both pressures use the displayed dial for comparison.
    pub panel_ft: Option<f64>,
    /// Device indication for comparison only when blocked.
    pub device_ft: Option<f64>,
    /// Raw standard cabin altitude when isolated from outside air.
    pub cabin_ft: Option<f64>,
    /// A full following climb is required before using device pressure.
    pub blocked: bool,
    /// GPS supports the panel. Diagnostic only.
    pub panel_supported: bool,
    /// The discrepancy is a change since parking, not an absolute difference.
    pub offset_change: bool,
    /// Magnitude of the qualifying discrepancy or shift.
    pub difference_ft: Option<f64>,
    /// Panel indication minus displayed height.
    pub panel_difference_ft: Option<f64>,
    /// Device indication minus displayed height.
    pub device_difference_ft: Option<f64>,
    /// GPS minus displayed height.
    pub gps_difference_ft: Option<f64>,
    /// Eligible reports in increasing distance order.
    pub reports: Vec<LocalReport>,
    /// Coarse request area, absent without a position.
    pub weather_area: Option<WeatherArea>,
    /// Why there is no eligible report.
    pub weather_reason: Option<String>,
    /// Tap identity for the one-line offer.
    pub offer_token: Option<i32>,
    /// Tape reference.
    pub class: Class,
    /// Tape value. Absent during dwell and whenever unavailable.
    pub feet: Option<f64>,
    /// Original receive time of that value.
    pub observed_ms: Option<u64>,
    /// Time of the GPS cross-check, independent of pressure.
    pub gps_ms: Option<u64>,
    /// Time of the panel observation behind the preview.
    pub panel_ms: Option<u64>,
    /// Pilot selection retained across sensor outages.
    pub setting: Option<Setting>,
    /// Geometric cross-check.
    pub gps_ft: Option<f64>,
    /// Active station even if no update is being offered.
    #[serde(serialize_with = "station_reading")]
    pub station: Option<Station>,
    /// One-tap METAR offer.
    #[serde(serialize_with = "station_reading")]
    pub offer: Option<Station>,
    /// Show a one-tap STD offer.
    pub offer_std: bool,
    /// Ground-only setting for a known field.
    pub field: Option<Field>,
    /// Active pilot advisory.
    pub notice: Option<Notice>,
    /// Starting detents for the dial. No implied selection.
    pub dial: Setting,
    /// Altitude the displayed dial would indicate.
    pub preview_ft: Option<f64>,
}

impl Indication {
    pub(super) fn differences(&mut self) {
        let delta = |ft: Option<f64>| ft.zip(self.feet).map(|(a, b)| a - b);
        self.device_difference_ft = delta(self.device_ft);
        self.panel_difference_ft = delta(self.panel_ft);
        self.gps_difference_ft = delta(self.gps_ft);
    }

    /// Withdraw a station that expired between frames, including its unselected
    /// preview. Only a new frame may compute a replacement height.
    pub fn withdraw_station(&mut self) {
        if self.station.take().is_some() && self.setting.is_none() {
            self.dial = Setting::preview(None);
            self.preview_ft = None;
            self.panel_ft = None;
            self.device_ft = None;
            self.differences();
        }
        self.offer = None;
        self.offer_token = None;
    }

    /// A delayed receiver poll can withdraw expired observations, never change
    /// the tape reference or manufacture a transition between HUD frames.
    pub fn status_at(&self, now: u64) -> Self {
        self.status_with_hold(now, None)
    }

    /// Retain only the exact GPS observation still supported by motion evidence.
    pub fn status_with_hold(&self, now: u64, held_ms: Option<u64>) -> Self {
        let mut out = self.clone();
        let stale = |t: u64| now.checked_sub(t).is_none_or(|age| age > FRESH_MS);
        if out.observed_ms.is_some_and(stale)
            && !(out.class == Class::Msl && out.observed_ms == held_ms)
        {
            out.observed_ms = None;
            out.feet = None;
            if out.notice != Some(Notice::Difference) {
                out.notice = None;
            }
        }
        if out.gps_ms.is_some_and(stale) && out.gps_ms != held_ms {
            out.gps_ms = None;
            out.gps_ft = None;
            if matches!(
                out.notice,
                Some(Notice::Check | Notice::Lost | Notice::Cabin)
            ) {
                out.notice = None;
            }
        }
        if out.device_ms.is_some_and(stale) {
            out.device_ms = None;
            out.device_ft = None;
            out.cabin_ft = None;
            if out.source == Source::Device {
                out.preview_ft = None;
            }
        }
        if out.panel_ms.is_some_and(stale) {
            out.panel_ms = None;
            out.panel_ft = None;
            out.preview_ft = None;
            out.field = None;
            out.offer_std = false;
        }
        if out.gps_ms.is_none() {
            out.panel_supported = false;
        }
        if out.panel_ms.is_none()
            || out.device_ms.is_none()
            || (out.offset_change && out.gps_ms.is_none())
        {
            out.offset_change = false;
            out.difference_ft = None;
            out.panel_supported = false;
            if out.notice == Some(Notice::Difference) {
                out.notice = None;
            }
        }
        out.differences();
        out
    }
}
