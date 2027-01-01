//! Earth altimeter. Only the pilot changes the pressure reference. The tape,
//! cross-check, local offer and preview belong to one observation.
mod check;
mod display;
pub mod limits;
mod pressure;
pub use display::{Class, Indication, LocalReport, Notice, Source, WeatherArea};
pub use limits::FRESH_MS;
use limits::{DIAL_HPA, FIELD_NM, HOLD_MS, LOSS_MS, OFFER_IN_HG, STD_DOWN_FT, STD_UP_FT};

use crate::flight_phase::FlightPhase;
use serde::Serialize;

/// Hectopascals per inch of mercury for both report and dial detents.
pub const HPA_PER_INCH: f64 = 33.863_89;
const STANDARD: f64 = 1013.25;
const SCALE_FT: f64 = 145_366.45;
const EXPONENT: f64 = 0.190_284;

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
        DIAL_HPA.contains(&hpa).then_some(Self {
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

/// Independently timestamped inputs for display only.
#[derive(Default)]
pub struct Inputs {
    /// Monotonic decision time in milliseconds.
    pub now: u64,
    /// Installed static system observation time and pressure altitude in feet.
    pub panel: Option<(u64, f64)>,
    /// Device pressure altitude in feet and its own monotonic observation time.
    pub device: Option<(u64, f64)>,
    /// GPS source identity, for separating change histories.
    pub device_gps: bool,
    /// Independent cabin monitor has classified a full climb as pressurized.
    pub pressurized: bool,
    /// Fresh stationary ground-speed evidence.
    pub parked: bool,
    /// Fresh ground speed above taxi speed.
    pub moving: bool,
    /// GPS observation time and MSL height in feet.
    pub gps: Option<(u64, f64)>,
    /// Confirmed flight phase.
    pub phase: FlightPhase,
    /// Nearest eligible observation.
    pub station: Option<Station>,
    /// Known airport under the aircraft and elevation in feet.
    pub airport: Option<(String, f64)>,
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
    last_pressure: Option<(u64, Source)>,
    panel_seen: bool,
    panel_ack: bool,
    presented: Option<Notice>,
    cabin_ack: bool,
    cabin_no_gps_ack: bool,
    guard: pressure::Guard,
    comparison: pressure::Comparison,
    report_token: Option<i32>,
    checking_source: Option<Source>,
}

fn fresh(sample: Option<(u64, f64)>, now: u64) -> Option<(u64, f64)> {
    sample.filter(|&(t, v)| v.is_finite() && now.checked_sub(t).is_some_and(|age| age <= FRESH_MS))
}

impl Altimeter {
    /// Current selection, including before the first frame after a command.
    pub fn selection(&self) -> Option<Setting> {
        self.selected
    }

    /// Dismiss only the advisory that was presented to the pilot.
    pub fn acknowledge(&mut self, notice: Notice) -> bool {
        if self.presented != Some(notice) {
            return false;
        }
        match notice {
            Notice::Cabin => self.cabin_ack = true,
            Notice::CabinNoGps => self.cabin_no_gps_ack = true,
            Notice::PanelLost => self.panel_ack = true,
            Notice::Difference => self.comparison.acknowledge(),
            _ => return false,
        }
        true
    }

    /// Associate a successful tap with the exact observation, even for tied settings.
    pub fn use_report(&mut self, token: i32, dial: Dial) -> bool {
        if !self.dial(dial) {
            return false;
        }
        self.report_token = Some(token);
        true
    }

    /// Whether the selected report is still among the current observations.
    pub fn selected_report(&self) -> Option<i32> {
        self.report_token
    }

    /// Apply a pilot command. Reject an out-of-range setting without changing anything.
    pub fn dial(&mut self, dial: Dial) -> bool {
        if matches!(dial, Dial::Clear) {
            self.selected = None;
            self.report_token = None;
            self.last_pressure = None;
            self.panel_seen = false;
            self.panel_ack = false;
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
        self.report_token = None;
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
        let gps = display_gps(i, held_ms);
        let device = fresh(i.device, i.now);
        let live = fresh(i.gps, i.now);
        let blocked = self.guard.update(i, device, live);
        let difference = self.comparison.update(i, pa, device, live, blocked);
        if let Some((_, ft)) = pa {
            self.above = ft >= if self.above { STD_DOWN_FT } else { STD_UP_FT };
            self.panel_seen = true;
            self.panel_ack = false;
        }
        self.last_report.clone_from(&i.station);
        let dial = self.knob();
        let pressure = pa.map(|p| (Source::Panel, p)).or_else(|| {
            device
                .filter(|_| !blocked && self.selected.is_some())
                .map(|d| (Source::Device, d))
        });
        let (class, source, reading, mut notice) = self.resolve(i, pressure, gps, blocked);
        let correction = pressure_altitude_ft(dial.hpa);
        let preview = pressure.map(|(_, (t, ft))| (t, ft - correction));
        if self.checking_source != Some(source) {
            self.check = check::Check::default();
            self.checking_source = Some(source);
        }
        let local = class == Class::Baro;
        let checking = self.check.update(preview.filter(|_| local), live, i);
        if checking && notice.is_none() {
            notice = Some(Notice::Check);
        }
        if difference.is_some() && notice.is_none() {
            notice = Some(Notice::Difference);
        }
        self.presented = notice;
        let feet = reading.map(|(_, f)| f);
        let mut out = Indication {
            class,
            source,
            feet,
            blocked,
            observed_ms: reading.map(|v| v.0),
            gps_ms: gps.map(|v| v.0),
            panel_ms: pa.map(|v| v.0),
            device_ms: device.map(|v| v.0),
            panel_ft: pa.map(|v| v.1 - correction),
            device_ft: device.map(|v| v.1 - correction),
            cabin_ft: device.filter(|_| blocked).map(|v| v.1),
            difference_ft: difference,
            offset_change: difference.is_some() && i.phase == FlightPhase::Airborne,
            panel_supported: self.comparison.panel_supported,
            device_difference_ft: None,
            panel_difference_ft: None,
            gps_difference_ft: None,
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
            reports: Vec::new(),
            weather_area: None,
            weather_reason: None,
            offer_token: None,
        };
        out.differences();
        out
    }

    fn resolve(
        &mut self,
        i: &Inputs,
        pressure: Option<(Source, (u64, f64))>,
        gps: Option<(u64, f64)>,
        blocked: bool,
    ) -> (Class, Source, Option<(u64, f64)>, Option<Notice>) {
        if !blocked {
            self.cabin_ack = false;
            self.cabin_no_gps_ack = false;
        }
        let class = match self.selected {
            Some(s) if !s.standard => Class::Baro,
            Some(_) => Class::Std,
            None if self.above => Class::Std,
            None => return (Class::Msl, Source::Gps, gps, None),
        };
        if let Some((source, (time, pa))) = pressure {
            self.last_pressure = Some((time, source));
            let note = (source == Source::Device && self.panel_seen && !self.panel_ack)
                .then_some(Notice::PanelLost);
            let height = if class == Class::Std {
                pa
            } else {
                pa - pressure_altitude_ft(self.knob().hpa)
            };
            return (class, source, Some((time, height)), note);
        }
        if blocked && self.selected.is_some() {
            let note = if gps.is_some() {
                (!self.cabin_ack).then_some(Notice::Cabin)
            } else {
                (!self.cabin_no_gps_ack).then_some(Notice::CabinNoGps)
            };
            return (Class::Msl, Source::Gps, gps, note);
        }
        let Some((time, source)) = self.last_pressure else {
            return (Class::Msl, Source::Gps, gps, None);
        };
        if i.now.saturating_sub(time) < LOSS_MS {
            return (class, source, None, None);
        }
        let lost = if gps.is_some() {
            Notice::Lost
        } else {
            Notice::Missing
        };
        (Class::Msl, Source::Gps, gps, Some(lost))
    }

    /// A dock action is only useful for a different report and an unobstructed line.
    pub fn dock_offer(&self, tape: &Indication) -> bool {
        tape.notice.is_none() && tape.offer.as_ref().is_some_and(|s| self.changed(s))
    }

    fn changed(&self, station: &Station) -> bool {
        self.at_selection
            .as_ref()
            .is_none_or(|(id, t)| *id != station.id || *t != station.observed)
    }

    fn offer(&self, station: &Station, checking: bool) -> bool {
        if self.above && !checking {
            return false;
        }
        let Some(local) = self.selected.filter(|s| !s.standard) else {
            return true;
        };
        (checking || self.changed(station))
            && (station.in_hg - local.in_hg).abs() >= OFFER_IN_HG - 1e-10
    }
}

fn field(i: &Inputs, pa: f64) -> Option<Field> {
    if i.phase != FlightPhase::OnGround {
        return None;
    }
    let (id, elevation_ft) = i.airport.clone().or_else(|| {
        let s = i.station.as_ref().filter(|s| s.distance_nm <= FIELD_NM)?;
        Some((s.id.clone(), s.elevation_ft?))
    })?;
    let hpa = pressure_hpa(pa - elevation_ft);
    DIAL_HPA.contains(&hpa).then_some(Field {
        id,
        elevation_ft,
        hpa,
        in_hg: hpa / HPA_PER_INCH,
    })
}

fn display_gps(i: &Inputs, held_ms: Option<u64>) -> Option<(u64, f64)> {
    fresh(i.gps, i.now).or_else(|| {
        i.gps.filter(|(t, v)| {
            Some(*t) == held_ms
                && v.is_finite()
                && i.now.checked_sub(*t).is_some_and(|age| age <= HOLD_MS)
        })
    })
}
