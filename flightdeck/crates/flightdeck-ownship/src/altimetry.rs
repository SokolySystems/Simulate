//! Earth altimeter. Only the pilot changes the pressure reference. The tape,
//! cross-check, local offer and preview belong to one observation.
mod check;

use crate::flight_phase::FlightPhase;
use serde::Serialize;

const HPA_PER_INCH: f64 = 33.863_89;
const STANDARD: f64 = 1013.25;
const SCALE_FT: f64 = 145_366.45;
const EXPONENT: f64 = 0.190_284;
const LOSS_MS: u64 = 4000;

/// Maximum age of a live height before the tape blanks.
pub const FRESH_MS: u64 = 2500;

/// Standard tropospheric pressure altitude, in feet.
#[must_use]
pub fn pressure_altitude_ft(hpa: f64) -> f64 {
    SCALE_FT * (1. - libm::pow(hpa / STANDARD, EXPONENT))
}

/// Inverse standard atmosphere for field settings and cabin pressure differential.
#[must_use]
pub fn pressure_hpa(feet: f64) -> f64 {
    STANDARD * libm::pow(1. - feet / SCALE_FT, 1. / EXPONENT)
}

/// Pilot input in the dial's native detents.
#[derive(Clone, Copy, Debug)]
pub enum Dial {
    /// Hundredths of an inch of mercury.
    InHg(u16),
    /// Whole hectopascals.
    Hpa(u16),
    /// Signed inHg detents relative to the current knob.
    StepInHg(i32),
    /// Signed hPa detents relative to the current knob.
    StepHpa(i32),
    /// Select standard pressure explicitly.
    Std,
    /// Remove the pilot selection and resume automatic MSL or STD.
    Clear,
}

/// One pressure reference expressed in both units without successive rounding.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Setting {
    /// Inches of mercury.
    pub in_hg: f64,
    /// Hectopascals.
    pub hpa: f64,
    /// Explicit STD selection, distinct from dialing 29.92.
    pub standard: bool,
}

impl Setting {
    fn preview(station: Option<&Station>) -> Self {
        let in_hg = station.map_or(29.92, |s| s.in_hg);
        Self {
            in_hg,
            hpa: in_hg * HPA_PER_INCH,
            standard: false,
        }
    }

    fn new(dial: Dial, current: Self) -> Option<Self> {
        let adjust = |start: f64, delta: i32| {
            let v = (start.round() as i32).checked_add(delta)?;
            u16::try_from(v).ok()
        };
        let dial = match dial {
            Dial::StepInHg(delta) => Dial::InHg(adjust(current.in_hg * 100., delta)?),
            Dial::StepHpa(delta) => Dial::Hpa(adjust(current.hpa, delta)?),
            other => other,
        };
        let (in_hg, hpa) = match dial {
            Dial::StepInHg(_) | Dial::StepHpa(_) | Dial::Clear => return None,
            Dial::Std => (STANDARD / HPA_PER_INCH, STANDARD),
            Dial::Hpa(v) => (f64::from(v) / HPA_PER_INCH, f64::from(v)),
            Dial::InHg(v) => {
                let inches = f64::from(v) / 100.;
                (inches, inches * HPA_PER_INCH)
            }
        };
        (850.0..=1100.).contains(&hpa).then_some(Self {
            in_hg,
            hpa,
            standard: matches!(dial, Dial::Std),
        })
    }
}

/// Valid, geographically located altimeter report.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Station {
    /// Reporting station identifier.
    pub id: String,
    /// Known station elevation above MSL.
    pub elevation_ft: Option<f64>,
    /// Altimeter setting, rounded to an inHg detent.
    pub in_hg: f64,
    /// Observation time, Unix seconds.
    pub observed: i64,
    /// Great circle distance from the current fix.
    pub distance_nm: f64,
}

// Preserve the station input as a single pressure. Publish the equivalent
// whole-hPa detent alongside the hundredths of inHg on both UI paths.
fn station_reading<S: serde::Serializer>(
    station: &Option<Station>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    #[derive(Serialize)]
    struct Reading<'a> {
        #[serde(flatten)]
        report: &'a Station,
        hpa: f64,
    }
    station
        .as_ref()
        .map(|report| Reading {
            report,
            hpa: (report.in_hg * HPA_PER_INCH).round(),
        })
        .serialize(serializer)
}

/// Surveyed airport and the reference that would indicate its elevation.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Field {
    /// Airport identifier.
    pub id: String,
    /// Elevation in feet MSL.
    pub elevation_ft: f64,
    /// Computed setting in hectopascals.
    pub hpa: f64,
    /// Computed setting in inches of mercury.
    pub in_hg: f64,
}

/// Independently timestamped inputs. No portable pressure input.
#[derive(Default)]
pub struct Inputs {
    /// Monotonic decision time in milliseconds.
    pub now: u64,
    /// Installed static system observation time and pressure altitude in feet.
    pub panel: Option<(u64, f64)>,
    /// GPS observation time and MSL height in feet.
    pub gps: Option<(u64, f64)>,
    /// Confirmed flight phase.
    pub phase: FlightPhase,
    /// Nearest eligible observation.
    pub station: Option<Station>,
    /// Known airport under the aircraft and elevation in feet.
    pub airport: Option<(String, f64)>,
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

/// Pilot-facing advisories only. Cabin analysis cannot issue these.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Notice {
    /// Difference exceeds the allowance for non-standard temperature.
    #[serde(rename = "Check altimeter setting")]
    Check,
    /// Fresh GPS has replaced lost panel pressure.
    #[serde(rename = "Baro lost, showing GPS")]
    Lost,
    /// No current fallback height.
    #[serde(rename = "Baro lost")]
    Missing,
}

/// Immutable output shared by the HUD, dial and recorder.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Indication {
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
    /// Withdraw a station that expired between frames, including its unselected
    /// preview. Only a new frame may compute a replacement height.
    pub fn withdraw_station(&mut self) {
        if self.station.take().is_some() && self.setting.is_none() {
            self.dial = Setting::preview(None);
            self.preview_ft = None;
        }
        self.offer = None;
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
            out.notice = None;
        }
        if out.gps_ms.is_some_and(stale) && out.gps_ms != held_ms {
            out.gps_ms = None;
            out.gps_ft = None;
            out.notice = None;
        }
        if out.panel_ms.is_some_and(stale) {
            out.panel_ms = None;
            out.preview_ft = None;
            out.field = None;
            out.offer_std = false;
        }
        out
    }
}

/// Per-flight memory. Deliberately not serializable.
#[derive(Default)]
pub struct Altimeter {
    selected: Option<Setting>,
    last_report: Option<Station>,
    at_selection: Option<(String, i64)>,
    check: check::Check,
    above: bool,
    airborne: bool,
    last_pressure: Option<u64>,
}

fn fresh(sample: Option<(u64, f64)>, now: u64) -> Option<(u64, f64)> {
    sample.filter(|&(t, v)| v.is_finite() && now.checked_sub(t).is_some_and(|age| age <= FRESH_MS))
}

impl Altimeter {
    /// Apply a pilot command. Reject an out-of-range setting without changing anything.
    pub fn dial(&mut self, dial: Dial) -> bool {
        if matches!(dial, Dial::Clear) {
            self.selected = None;
            self.at_selection = None;
            self.check = check::Check::default();
            return true;
        }
        let Some(setting) = Setting::new(dial, self.knob()) else {
            return false;
        };
        if setting.standard {
            self.check = check::Check::default();
        }
        self.selected = Some(setting);
        self.at_selection = self
            .last_report
            .as_ref()
            .map(|s| (s.id.clone(), s.observed));
        true
    }

    // The preview and the first relative command share the same starting value.
    fn knob(&self) -> Setting {
        self.selected
            .unwrap_or_else(|| Setting::preview(self.last_report.as_ref()))
    }

    /// Clear once on confirmed landing, never on a short dropout.
    pub fn observe_phase(&mut self, phase: FlightPhase) -> bool {
        if phase == FlightPhase::Airborne {
            self.airborne = true;
        } else if phase == FlightPhase::OnGround && self.airborne {
            *self = Self::default();
            return true;
        }
        false
    }

    /// Resolve one frame. Hysteresis changes the suggestion, never a pilot's choice.
    pub fn frame(&mut self, i: &Inputs) -> Indication {
        self.frame_with_hold(i, None)
    }

    /// Permit a stationary GPS observation for display and pressure loss fallback only.
    pub fn frame_with_hold(&mut self, i: &Inputs, held_ms: Option<u64>) -> Indication {
        self.observe_phase(i.phase);
        let pa = fresh(i.panel, i.now);
        let gps = fresh(i.gps, i.now).or_else(|| {
            i.gps.filter(|(t, v)| {
                Some(*t) == held_ms
                    && v.is_finite()
                    && i.now.checked_sub(*t).is_some_and(|age| age <= 30_000)
            })
        });
        if let Some((time, ft)) = pa {
            self.above = ft >= if self.above { 17_800. } else { 18_000. };
            self.last_pressure = Some(time);
        }
        self.last_report.clone_from(&i.station);
        let dial = self.knob();
        let preview = pa.map(|(t, feet)| (t, feet - pressure_altitude_ft(dial.hpa)));
        let mut class = match self.selected {
            Some(s) if !s.standard => Class::Baro,
            Some(_) => Class::Std,
            None if self.above => Class::Std,
            None => Class::Msl,
        };
        let local = class == Class::Baro;
        let checking = self
            .check
            .update(preview.filter(|_| local), fresh(i.gps, i.now), i);
        let mut notice = None;
        let mut reading = match class {
            Class::Baro => preview,
            Class::Std => pa,
            Class::Msl => gps,
        };
        if class != Class::Msl
            && reading.is_none()
            && self
                .last_pressure
                .is_none_or(|t| i.now.saturating_sub(t) >= LOSS_MS)
        {
            reading = gps;
            class = Class::Msl;
            notice = Some(if gps.is_some() {
                Notice::Lost
            } else {
                Notice::Missing
            });
        } else if checking {
            notice = Some(Notice::Check);
        }
        Indication {
            class,
            feet: reading.map(|v| v.1),
            observed_ms: reading.map(|v| v.0),
            gps_ms: gps.map(|v| v.0),
            panel_ms: pa.map(|v| v.0),
            setting: self.selected,
            gps_ft: gps.map(|v| v.1),
            station: i.station.clone(),
            offer: i
                .station
                .as_ref()
                .filter(|s| self.offer(s, checking))
                .cloned(),
            offer_std: self.above && local && pa.is_some(),
            field: pa.and_then(|(_, feet)| field(i, feet)),
            notice,
            dial,
            preview_ft: preview.map(|v| v.1),
        }
    }

    fn offer(&self, station: &Station, checking: bool) -> bool {
        if self.above && !checking {
            return false;
        }
        let Some(local) = self.selected.filter(|s| !s.standard) else {
            return true;
        };
        let same = self
            .at_selection
            .as_ref()
            .is_some_and(|(id, issued)| id == &station.id && *issued == station.observed);
        (checking || !same) && (station.in_hg - local.in_hg).abs() >= 0.02 - 1e-10
    }
}

fn field(i: &Inputs, pa: f64) -> Option<Field> {
    if i.phase != FlightPhase::OnGround {
        return None;
    }
    let (id, elevation_ft) = i.airport.clone().or_else(|| {
        let s = i.station.as_ref().filter(|s| s.distance_nm <= 2.)?;
        Some((s.id.clone(), s.elevation_ft?))
    })?;
    let hpa = pressure_hpa(pa - elevation_ft);
    (850.0..=1100.).contains(&hpa).then_some(Field {
        id,
        elevation_ft,
        hpa,
        in_hg: hpa / HPA_PER_INCH,
    })
}
