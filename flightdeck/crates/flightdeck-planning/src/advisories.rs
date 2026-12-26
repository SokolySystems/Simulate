//! SIGMETs, G-AIRMETs and pilot reports, placed along a planned path.

mod hazards;
mod limits;
mod schedule;
mod wire;

#[cfg(test)]
mod tests;

use great_circle::{LatLon, Sphere};
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub use hazards::{HazardSpan, hazards_along};
pub use limits::{AdvisoryBase, AdvisoryTop};
pub(crate) use schedule::SNAPSHOT_HALF_S;
pub use schedule::{AdvisoryCoverage, snapshot_hours};

use crate::error::TerminalError;
use crate::navlog::TrackPoint;

/// Distance from the path within which a pilot report is offered.
const PIREP_RANGE_NM: f64 = 50.0;
/// Pilot reports offered, nearest first.
const MAX_PIREPS: usize = 12;

/// Hazard an advisory warns of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Hazard {
    /// Thunderstorms.
    Convection,
    /// Airframe icing.
    Icing,
    /// Turbulence.
    Turbulence,
    /// Ceiling below 1,000 ft AGL or visibility below 3 SM.
    InstrumentConditions,
    /// Mountains obscured.
    MountainObscuration,
    /// Wind shear below 2,000 ft AGL.
    LowLevelWindShear,
    /// Sustained surface wind above 30 kt.
    StrongSurfaceWind,
    /// Volcanic ash.
    VolcanicAsh,
    /// Anything the reader does not know by name.
    Other,
}

impl Hazard {
    /// Name shown to the pilot.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Convection => "Thunderstorms",
            Self::Icing => "Icing",
            Self::Turbulence => "Turbulence",
            Self::InstrumentConditions => "IFR conditions",
            Self::MountainObscuration => "Mountain obscuration",
            Self::LowLevelWindShear => "Low-level wind shear",
            Self::StrongSurfaceWind => "Strong surface wind",
            Self::VolcanicAsh => "Volcanic ash",
            Self::Other => "Advisory",
        }
    }
}

/// One advisory area.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Advisory {
    /// Issued name, such as `Convective SIGMET 14E` or `G-AIRMET Tango 3W`.
    pub name: String,
    /// Hazard.
    pub hazard: Hazard,
    /// True for a SIGMET, which is significant to every aircraft.
    pub is_sigmet: bool,
    /// Start of validity in Unix seconds.
    pub from_unix: i64,
    /// End of validity in Unix seconds.
    pub to_unix: i64,
    /// Base.
    pub base: AdvisoryBase,
    /// Top.
    pub top: AdvisoryTop,
    /// Reason or full text, as issued.
    pub text: Option<String>,
    /// Outline as latitude and longitude in degrees.
    pub outline: Vec<(f64, f64)>,
}

/// A pilot report.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PilotReport {
    /// Report time in Unix seconds.
    pub observed_unix: i64,
    /// Latitude in degrees.
    pub latitude_deg: f64,
    /// Longitude in degrees.
    pub longitude_deg: f64,
    /// Altitude in feet, when reported.
    pub altitude_ft: Option<f64>,
    /// Aircraft type.
    pub aircraft: String,
    /// Reported turbulence in words, such as "light to moderate".
    pub turbulence: Option<String>,
    /// Reported icing in words.
    pub icing: Option<String>,
    /// Report text.
    pub raw: String,
}

/// A pilot report near the planned path.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NearbyPilotReport {
    /// The report.
    pub report: PilotReport,
    /// Distance from the path in nautical miles.
    pub offset_nm: f64,
    /// Distance from departure of the nearest point of the path in nautical miles.
    pub along_nm: f64,
}

/// Reads SIGMETs from an AWC `airsigmet` response.
///
/// # Errors
///
/// Returns [`TerminalError`] when the bytes are not the expected JSON.
pub fn parse_sigmets(bytes: &[u8]) -> Result<Vec<Advisory>, TerminalError> {
    wire::sigmets(bytes)
}

/// One or more G-AIRMET snapshots.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GairmetSnapshots {
    /// When each snapshot was issued by the time it is valid at, both in Unix seconds, also for
    /// those without a hazard.
    pub issued_unix: BTreeMap<i64, i64>,
    /// Hazard areas. Freezing-level contours are not hazards and are left out.
    pub advisories: Vec<Advisory>,
}

/// Reads an AWC `gairmet` response.
///
/// # Errors
///
/// Returns [`TerminalError`] when the bytes are not the expected JSON.
pub fn parse_gairmets(bytes: &[u8]) -> Result<GairmetSnapshots, TerminalError> {
    wire::gairmets(bytes)
}

/// Reads pilot reports from an AWC `pirep` response.
///
/// # Errors
///
/// Returns [`TerminalError`] when the bytes are not the expected JSON.
pub fn parse_pilot_reports(bytes: &[u8]) -> Result<Vec<PilotReport>, TerminalError> {
    wire::pilot_reports(bytes)
}

/// Pilot reports near the path, nearest first.
#[must_use]
pub fn reports_near(track: &[TrackPoint], reports: &[PilotReport]) -> Vec<NearbyPilotReport> {
    let mut near: Vec<NearbyPilotReport> = reports
        .iter()
        .filter_map(|report| {
            let (offset_nm, along_nm) = track
                .iter()
                .map(|point| {
                    let place = LatLon::new(report.latitude_deg, report.longitude_deg);
                    let offset_nm = Sphere::EARTH.distance_nm(place, point.position());
                    (offset_nm, point.distance_nm)
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))?;
            (offset_nm <= PIREP_RANGE_NM).then(|| NearbyPilotReport {
                report: report.clone(),
                offset_nm,
                along_nm,
            })
        })
        .collect();
    near.sort_by(|a, b| a.offset_nm.total_cmp(&b.offset_nm));
    near.truncate(MAX_PIREPS);
    near
}

/// Ray casting in latitude and longitude. Advisory outlines never reach the antimeridian.
fn contains(outline: &[(f64, f64)], lat_deg: f64, lon_deg: f64) -> bool {
    let Some(mut previous) = outline.last() else {
        return false;
    };
    let mut inside = false;
    for current in outline {
        let ((lat_a, lon_a), (lat_b, lon_b)) = (*current, *previous);
        if (lon_a > lon_deg) != (lon_b > lon_deg)
            && lat_deg < (lat_b - lat_a) * (lon_deg - lon_a) / (lon_b - lon_a) + lat_a
        {
            inside = !inside;
        }
        previous = current;
    }
    inside
}
