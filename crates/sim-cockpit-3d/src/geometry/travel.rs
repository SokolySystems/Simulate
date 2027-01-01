//! Validated oriented bounding boxes, motion axes, and travel interpolation maps.

use glam::DVec3;
use sim_aircraft_systems::{Control, Place, Travel};

use crate::error::Cockpit3dError;
use crate::schema::{MotionSpec, TouchBoxSpec};

/// Maximum permitted non-zero travel at a control's rest position.
const REST_TRAVEL_EPS: f64 = 1e-6;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Obb {
    pub(crate) centre: DVec3,
    pub(crate) axes: [DVec3; 3],
    pub(crate) half: DVec3,
    pub(crate) volume: f64,
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum MotionAxis {
    Turn { origin: DVec3, axis: DVec3 },
    Slide { origin: DVec3, axis: DVec3 },
}

impl MotionAxis {
    pub(crate) fn origin(self) -> DVec3 {
        match self {
            Self::Turn { origin, .. } | Self::Slide { origin, .. } => origin,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) enum TravelMap {
    Fixed,
    Detents(Vec<f64>),
    RangeLinear {
        least: f64,
        rest: f64,
        most: f64,
        travel_least: f64,
        travel_most: f64,
    },
    RangeMarks(Vec<(f64, f64)>),
    /// The travel of one step of a knob without ends.
    Endless(f64),
}

impl TravelMap {
    pub(crate) fn eval(&self, at: Place) -> f64 {
        match (self, at) {
            (Self::Detents(values), Place::Detent(idx)) => {
                values.get(usize::from(idx)).copied().unwrap_or(0.0)
            }
            (
                Self::RangeLinear {
                    least,
                    rest,
                    most,
                    travel_least,
                    travel_most,
                },
                Place::At(val),
            ) => {
                if val <= *rest {
                    let span = rest - least;
                    if span.abs() <= f64::EPSILON {
                        0.0
                    } else {
                        let t = ((val - least) / span).clamp(0.0, 1.0);
                        travel_least * (1.0 - t)
                    }
                } else {
                    let span = most - rest;
                    if span.abs() <= f64::EPSILON {
                        0.0
                    } else {
                        let t = ((val - rest) / span).clamp(0.0, 1.0);
                        travel_most * t
                    }
                }
            }
            (Self::RangeMarks(points), Place::At(val)) => lerp_points(points, val),
            (Self::Endless(step), Place::Turned(steps)) => step * f64::from(steps),
            _ => 0.0,
        }
    }
}

fn lerp_points(points: &[(f64, f64)], x: f64) -> f64 {
    let Some(&(x0, y0)) = points.first() else {
        return 0.0;
    };
    if x <= x0 {
        return y0;
    }
    let mut prev = (x0, y0);
    for &(px, py) in points.iter().skip(1) {
        if x <= px {
            let span = px - prev.0;
            if span.abs() <= f64::EPSILON {
                return py;
            }
            let t = (x - prev.0) / span;
            return prev.1 + t * (py - prev.1);
        }
        prev = (px, py);
    }
    prev.1
}

pub(crate) fn validate_obb(ctrl_id: &str, ts: &TouchBoxSpec) -> Result<Obb, Cockpit3dError> {
    let bad = |detail| Cockpit3dError::InvalidGeometry {
        control: ctrl_id.to_owned(),
        detail,
    };
    let centre = DVec3::from_array(ts.centre);
    let half = DVec3::from_array(ts.half);
    if !centre.is_finite() || !half.is_finite() || half.min_element() <= 0.0 {
        return Err(bad(
            "touch box requires finite centre and positive half extents",
        ));
    }
    let [a0, a1, a2] = ts.axes.map(DVec3::from_array);
    let axes = [a0, a1, a2];
    let mut norm = [DVec3::X, DVec3::Y, DVec3::Z];
    for (out, v) in norm.iter_mut().zip(axes) {
        if !v.is_finite() || v.length_squared() <= 1e-12 {
            return Err(bad("touch box axis must be finite and non-zero"));
        }
        *out = v.normalize();
    }
    let volume = 8.0 * half.x * half.y * half.z;
    Ok(Obb {
        centre,
        axes: norm,
        half,
        volume,
    })
}

pub(crate) fn parse_motion_axis(
    ctrl_id: &str,
    ms: &MotionSpec,
) -> Result<MotionAxis, Cockpit3dError> {
    let bad = |detail| Cockpit3dError::InvalidGeometry {
        control: ctrl_id.to_owned(),
        detail,
    };
    let origin = DVec3::from_array(ms.origin);
    let raw_axis = DVec3::from_array(ms.axis);
    if !origin.is_finite() || !raw_axis.is_finite() || raw_axis.length_squared() <= 1e-12 {
        return Err(bad(
            "motion origin and axis must be finite with non-zero axis",
        ));
    }
    let axis = raw_axis.normalize();
    match ms.kind.as_str() {
        "turn" => Ok(MotionAxis::Turn { origin, axis }),
        "slide" => Ok(MotionAxis::Slide { origin, axis }),
        _ => Err(bad("motion type must be `turn` or `slide`")),
    }
}

fn check_rest_zero(ctrl_id: &str, travel: f64) -> Result<(), Cockpit3dError> {
    if travel.abs() > REST_TRAVEL_EPS {
        return Err(Cockpit3dError::NonZeroRestTravel {
            control: ctrl_id.to_owned(),
            travel,
        });
    }
    Ok(())
}

/// The travel over a range from its `least` past its `rest` to its `most` value, where `ms`
/// gives that at both ends.
pub(crate) fn range_travel(
    ctrl_id: &str,
    ms: &MotionSpec,
    [least, rest, most]: [f64; 3],
) -> Result<Option<TravelMap>, Cockpit3dError> {
    let (Some(&tl), Some(&tm)) = (ms.travel.get("least"), ms.travel.get("most")) else {
        return Ok(None);
    };
    if !tl.is_finite() || !tm.is_finite() {
        return Err(Cockpit3dError::MissingTravel {
            control: ctrl_id.to_owned(),
            expected: "least/most (non-finite)".to_owned(),
        });
    }
    if (rest - least).abs() <= f64::EPSILON {
        check_rest_zero(ctrl_id, tl)?;
    }
    if (rest - most).abs() <= f64::EPSILON {
        check_rest_zero(ctrl_id, tm)?;
    }
    Ok(Some(TravelMap::RangeLinear {
        least,
        rest,
        most,
        travel_least: tl,
        travel_most: tm,
    }))
}

pub(crate) fn compile_travel(
    ctrl_id: &str,
    inv: &Control,
    ms: &MotionSpec,
) -> Result<TravelMap, Cockpit3dError> {
    let miss = |expected: String| Cockpit3dError::MissingTravel {
        control: ctrl_id.to_owned(),
        expected,
    };
    if ms.drawn_at.is_some() && !matches!(inv.travel, Travel::Detents { .. }) {
        return Err(miss("drawn_at requires a named detent".to_owned()));
    }
    match &inv.travel {
        Travel::Fixed => Ok(TravelMap::Fixed),
        Travel::Detents { places, rest } => {
            let mut values = Vec::with_capacity(places.len());
            for place in places {
                let v = ms
                    .travel
                    .get(&place.name)
                    .copied()
                    .filter(|v| v.is_finite())
                    .ok_or_else(|| miss(place.name.clone()))?;
                values.push(v);
            }
            let drawn = match &ms.drawn_at {
                Some(name) => places
                    .iter()
                    .position(|place| place.name == *name)
                    .ok_or_else(|| miss(name.clone()))?,
                None => usize::from(*rest),
            };
            let value = values
                .get(drawn)
                .copied()
                .ok_or_else(|| miss("rest".to_owned()))?;
            check_rest_zero(ctrl_id, value)?;
            Ok(TravelMap::Detents(values))
        }
        Travel::Range {
            least, most, marks, ..
        } => {
            let rest = match inv.at_rest().at {
                Place::At(v) => v,
                _ => *least,
            };
            if let Some(travel) = range_travel(ctrl_id, ms, [*least, rest, *most])? {
                return Ok(travel);
            }
            if !marks.is_empty() {
                let mut pts = Vec::with_capacity(marks.len());
                for mark in marks {
                    let v = ms
                        .travel
                        .get(&mark.name)
                        .copied()
                        .filter(|v| v.is_finite())
                        .ok_or_else(|| miss(mark.name.clone()))?;
                    pts.push((mark.at, v));
                }
                pts.sort_by(|a, b| a.0.total_cmp(&b.0));
                check_rest_zero(ctrl_id, lerp_points(&pts, rest))?;
                return Ok(TravelMap::RangeMarks(pts));
            }
            Err(miss("least/most".to_owned()))
        }
        Travel::Endless => ms
            .travel
            .get("step")
            .copied()
            .filter(|v| v.is_finite() && *v != 0.0)
            .map(TravelMap::Endless)
            .ok_or_else(|| miss("step".to_owned())),
    }
}
