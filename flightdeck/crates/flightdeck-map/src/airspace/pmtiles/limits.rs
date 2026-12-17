//! A slab, a sector ceiling, and a chart transition can have three different heights.

use flightbag_core::{AltitudeDatum, VerticalLimit};

use super::MvtVal;

/// Interpretation of the nominal sector ceiling in a Flightbag tile.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum CeilingSource {
    /// Numeric altitude or an explicitly unlimited ceiling.
    #[default]
    Defined,
    /// FAA `AA` (and above) with a nominal chart step.
    AndAbove,
    /// No published numeric ceiling or explicit unlimited designation.
    Unspecified,
}

impl CeilingSource {
    pub(in crate::airspace) fn tag(self, datum: AltitudeDatum) -> &'static str {
        match self {
            Self::Defined => datum.tag(),
            Self::AndAbove => "aa",
            Self::Unspecified => "unspecified",
        }
    }
}

/// Terrain clearances applied in addition to the published MSL plane.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct TerrainLimits {
    /// Raise the floor where the local ground plus this clearance exceeds its MSL value.
    pub lower_min_agl_ft: Option<i32>,
    /// Raise the ceiling where the local ground plus this clearance exceeds its MSL value.
    pub upper_min_agl_ft: Option<i32>,
}

#[derive(Default)]
pub(super) struct LimitTags {
    pub(super) terrain_limits: TerrainLimits,
    lower_ft: Option<i32>,
    upper_ft: Option<i32>,
    lower_m: Option<i32>,
    upper_m: Option<i32>,
    lower_datum: Option<AltitudeDatum>,
    upper_datum: Option<AltitudeDatum>,
    source_lower: Option<AltitudeDatum>,
    source_upper: Option<AltitudeDatum>,
    invalid_source: bool,
    lower_exclusive: bool,
    upper_exclusive: bool,
    pub(super) ceiling_source: CeilingSource,
    pub(super) sector_upper_ft: Option<i32>,
    pub(super) sector_upper_datum: Option<AltitudeDatum>,
    pub(super) display_upper_ft: Option<i32>,
    pub(super) display_upper_datum: Option<AltitudeDatum>,
}

impl LimitTags {
    pub(super) fn read(&mut self, key: &str, val: &MvtVal) {
        match (key, val) {
            ("lower_ft", MvtVal::Num(ft)) => self.lower_ft = feet(*ft),
            ("upper_ft", MvtVal::Num(ft)) => self.upper_ft = feet(*ft),
            ("lower_min_agl_ft", MvtVal::Num(ft)) => {
                self.terrain_limits.lower_min_agl_ft = feet(*ft).filter(|v| *v >= 0);
                self.invalid_source |= self.terrain_limits.lower_min_agl_ft.is_none();
            }
            ("upper_min_agl_ft", MvtVal::Num(ft)) => {
                self.terrain_limits.upper_min_agl_ft = feet(*ft).filter(|v| *v >= 0);
                self.invalid_source |= self.terrain_limits.upper_min_agl_ft.is_none();
            }
            ("lower_m", MvtVal::Num(m)) => self.lower_m = feet(*m / 0.3048),
            ("upper_m", MvtVal::Num(m)) => self.upper_m = feet(*m / 0.3048),
            ("sector_upper_ft", MvtVal::Num(ft)) => self.sector_upper_ft = feet(*ft),
            ("display_upper_m", MvtVal::Num(m)) => self.display_upper_ft = feet(*m / 0.3048),
            ("lower_exclusive", MvtVal::Bool(b)) => self.lower_exclusive = *b,
            ("upper_exclusive", MvtVal::Bool(b)) => self.upper_exclusive = *b,
            ("lower_datum", MvtVal::Str(s)) => self.lower_datum = datum(s),
            ("upper_datum", MvtVal::Str(s)) => self.upper_datum = datum(s),
            ("source_lower_datum", MvtVal::Str(s)) => {
                self.source_lower = datum(s);
                self.invalid_source |= self.source_lower.is_none();
            }
            ("source_upper_datum", MvtVal::Str(s)) => {
                self.source_upper = datum(s);
                self.invalid_source |= self.source_upper.is_none();
            }
            ("sector_upper_descriptor", MvtVal::Str(s)) => {
                self.ceiling_source = if s == "AA" {
                    CeilingSource::AndAbove
                } else {
                    CeilingSource::Unspecified
                };
            }
            ("sector_upper_datum", MvtVal::Str(s)) => {
                self.sector_upper_datum = datum(s);
                self.invalid_source |= self.sector_upper_datum.is_none();
            }
            ("display_upper_datum", MvtVal::Str(s)) => self.display_upper_datum = datum(s),
            _ => {}
        }
    }

    pub(super) fn limits(&self) -> Option<(VerticalLimit, VerticalLimit)> {
        if self.invalid_source {
            return None;
        }
        let base = self.source_lower.or(self.lower_datum)?;
        let top = self
            .source_upper
            .or(self.upper_datum)
            .or(self.sector_upper_datum)?;
        if base == AltitudeDatum::Unlimited
            || top == AltitudeDatum::Surface
            || (self.terrain_limits.lower_min_agl_ft.is_some() && base != AltitudeDatum::Msl)
            || (self.terrain_limits.upper_min_agl_ft.is_some() && top != AltitudeDatum::Msl)
        {
            return None;
        }
        // Only SFC and UNL have meaning without a numeric placement. Never
        // invent zero MSL for a missing or malformed altitude.
        let lower = VerticalLimit {
            value_ft: if base == AltitudeDatum::Surface {
                0
            } else {
                self.lower_ft.or(self.lower_m)?
            },
            datum: base,
            exclusive: self.lower_exclusive,
        };
        let upper = VerticalLimit {
            value_ft: self
                .upper_ft
                .or(self.upper_m)
                .or(self.sector_upper_ft)
                .or_else(|| (top == AltitudeDatum::Unlimited).then_some(0))?,
            datum: top,
            exclusive: self.upper_exclusive,
        };
        Some((lower, upper))
    }
}

fn feet(ft: f64) -> Option<i32> {
    (f64::from(i32::MIN)..=f64::from(i32::MAX))
        .contains(&ft)
        .then(|| ft.round() as i32)
}

fn datum(s: &str) -> Option<AltitudeDatum> {
    match s.trim().to_ascii_lowercase().as_str() {
        "sfc" | "gnd" => Some(AltitudeDatum::Surface),
        "agl" => Some(AltitudeDatum::Agl),
        "msl" => Some(AltitudeDatum::Msl),
        "fl" | "std" => Some(AltitudeDatum::FlightLevel),
        "unl" | "unltd" | "unlimited" => Some(AltitudeDatum::Unlimited),
        _ => None,
    }
}
