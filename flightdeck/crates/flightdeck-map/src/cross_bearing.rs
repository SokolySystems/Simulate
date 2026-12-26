//! Crosses a point on a chosen bearing by placing an inbound point on the reciprocal bearing, so
//! the leg between the two passes over the point on exactly that course (a virtual OBS).

use great_circle::{LatLon, METRES_PER_NM, Sphere};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::flight_plan::{
    LegDivision, approx_magnetic_variation_deg, divide_leg, magnetic_to_true_deg,
    true_to_magnetic_deg,
};

/// Leg lengths offered as one tap, in nautical miles.
pub const LEG_LENGTH_PRESETS_NM: [f64; 4] = [1.0, 2.0, 5.0, 10.0];
/// Shortest inbound leg, in nautical miles.
pub const MIN_LEG_LENGTH_NM: f64 = 0.5;
/// Longest inbound leg, in nautical miles.
pub const MAX_LEG_LENGTH_NM: f64 = 500.0;

/// Longest identifier used as it is in the label of an inbound point; the names of coordinate
/// points are longer than this and would not leave room for the bearing.
const MAX_BASE_IDENT_CHARS: usize = 5;
const GENERIC_BASE_IDENT: &str = "PT";
const INBOUND_MARK: &str = "-IN";

/// The north a bearing is measured from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BearingReference {
    /// Magnetic north at the point that is crossed. Defined on the Earth only.
    Magnetic,
    /// True north.
    True,
}

impl BearingReference {
    /// The reference a bearing entry starts with.
    #[must_use]
    pub const fn default_for(is_earth: bool) -> Self {
        if is_earth { Self::Magnetic } else { Self::True }
    }

    const fn unit(self) -> &'static str {
        match self {
            Self::Magnetic => "°M",
            Self::True => "°T",
        }
    }
}

/// The point to cross and how to cross it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CrossBearingRequest {
    /// Identifier of the point to cross.
    pub ident: String,
    /// Latitude of the point in degrees.
    pub latitude_deg: f64,
    /// East-positive longitude of the point in degrees.
    pub longitude_deg: f64,
    /// Course over the point, `0..=360` degrees from `reference`.
    pub bearing_deg: f64,
    /// The north `bearing_deg` is measured from.
    pub reference: BearingReference,
    /// Length of the inbound leg in nautical miles.
    pub leg_length_nm: f64,
    /// Whether the point is on the Earth, the only body with a magnetic model.
    pub is_earth: bool,
    /// Radius of the body in metres.
    pub body_radius_meters: f64,
}

/// Why a point cannot be crossed as asked. The text is what the pilot reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum CrossBearingError {
    /// The point has no usable position.
    #[error("This point has no position.")]
    Position,
    /// The bearing is not a compass bearing.
    #[error("Enter a bearing from 001° to 360°.")]
    Bearing,
    /// The leg length is out of range for the body.
    #[error("Enter a leg length from 0.5 to 500 NM.")]
    LegLength,
    /// A magnetic bearing was asked for away from the Earth.
    #[error("Magnetic bearings are available on the Earth only. Use a true bearing.")]
    MagneticOffEarth,
}

/// The inbound leg to a point crossed on a bearing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CrossBearingLeg {
    /// Identifier of the inbound point, the same for the same request.
    pub ident: String,
    /// What the inbound point is for, in words.
    pub name: String,
    /// Latitude of the inbound point in degrees.
    pub latitude_deg: f64,
    /// East-positive longitude of the inbound point in degrees.
    pub longitude_deg: f64,
    /// Course over the point from true north, `0.0..360.0`.
    pub bearing_true_deg: f64,
    /// Course over the point from magnetic north, on the Earth.
    pub bearing_magnetic_deg: Option<f64>,
    /// Magnetic variation at the point, east positive, on the Earth.
    pub variation_east_deg: Option<f64>,
    /// Length of the leg in nautical miles.
    pub leg_length_nm: f64,
    /// `[latitude, longitude]` along the leg, from the inbound point to the point crossed.
    pub samples: Vec<[f64; 2]>,
}

/// Computes the inbound leg that crosses a point on a bearing.
///
/// # Errors
///
/// Returns why the request cannot be flown; see [`CrossBearingError`].
pub fn cross_bearing_leg(
    request: &CrossBearingRequest,
) -> Result<CrossBearingLeg, CrossBearingError> {
    let (lat, lon) = (request.latitude_deg, request.longitude_deg);
    if !(-90.0..=90.0).contains(&lat) || !lon.is_finite() {
        return Err(CrossBearingError::Position);
    }
    if !(0.0..=360.0).contains(&request.bearing_deg) {
        return Err(CrossBearingError::Bearing);
    }
    if !(MIN_LEG_LENGTH_NM..=max_leg_length_nm(request.body_radius_meters))
        .contains(&request.leg_length_nm)
    {
        return Err(CrossBearingError::LegLength);
    }
    let variation = request
        .is_earth
        .then(|| approx_magnetic_variation_deg(lat, lon));
    let bearing_true_deg = match (request.reference, variation) {
        (BearingReference::True, _) => request.bearing_deg.rem_euclid(360.0),
        (BearingReference::Magnetic, Some(east)) => magnetic_to_true_deg(request.bearing_deg, east),
        (BearingReference::Magnetic, None) => return Err(CrossBearingError::MagneticOffEarth),
    };
    let sphere = Sphere::new(request.body_radius_meters);
    let crossed = LatLon::new(lat, lon);
    let inbound = sphere.destination(
        crossed,
        bearing_true_deg + 180.0,
        request.leg_length_nm * METRES_PER_NM,
    );
    let division = LegDivision {
        longest_nm: 25.0,
        min_parts: 1,
        max_parts: 24,
    };
    let course = whole_degrees(request.bearing_deg);
    let length = trimmed_length(request.leg_length_nm);
    let suffix = match request.reference {
        BearingReference::Magnetic => "",
        BearingReference::True => "T",
    };
    Ok(CrossBearingLeg {
        ident: format!(
            "{}{course:03}{suffix}-{length}",
            inbound_ident_prefix(&request.ident)
        ),
        name: format!(
            "{length} NM inbound leg to cross {} on {course:03}{}",
            request.ident.trim(),
            request.reference.unit()
        ),
        latitude_deg: inbound.lat_deg,
        longitude_deg: inbound.lon_deg,
        bearing_true_deg,
        bearing_magnetic_deg: variation.map(|east| true_to_magnetic_deg(bearing_true_deg, east)),
        variation_east_deg: variation,
        leg_length_nm: request.leg_length_nm,
        samples: divide_leg(sphere, inbound, crossed, division)
            .into_iter()
            .map(|place| [place.lat_deg, place.lon_deg])
            .collect(),
    })
}

/// What every inbound point to `ident` starts with, whatever its bearing and length.
///
/// The mark keeps the label apart from fix/radial/distance, which would name a point on the
/// opposite side.
pub(crate) fn inbound_ident_prefix(ident: &str) -> String {
    let ident = ident.trim();
    let is_short = (1..=MAX_BASE_IDENT_CHARS).contains(&ident.chars().count())
        && ident.chars().all(|c| c.is_ascii_alphanumeric());
    let base = if is_short { ident } else { GENERIC_BASE_IDENT };
    format!("{}{INBOUND_MARK}", base.to_ascii_uppercase())
}

/// A quarter of the way round a small body the reciprocal bearing loses its meaning.
fn max_leg_length_nm(body_radius_meters: f64) -> f64 {
    let quarter_nm = body_radius_meters.max(0.0) * core::f64::consts::FRAC_PI_2 / METRES_PER_NM;
    MAX_LEG_LENGTH_NM.min(quarter_nm)
}

fn whole_degrees(bearing_deg: f64) -> u16 {
    match bearing_deg.round() as u16 {
        0 => 360,
        whole => whole,
    }
}

/// `5` for 5.0 and `12.5` for 12.5, to a tenth of a mile unless the length needs more.
fn trimmed_length(leg_length_nm: f64) -> String {
    let text = format!("{leg_length_nm:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

#[cfg(test)]
mod tests;
