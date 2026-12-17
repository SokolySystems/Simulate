//! Preserve the distinction between a field's stated reference and the range-wide default.

use serde::{Deserialize, Serialize};

/// Altitude datum (`AGL` vs `MSL`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BriefingAltitudeDatum {
    /// Above ground level.
    Agl,
    /// Mean sea level.
    Msl,
}

/// Vertical reference for one end of a briefing range.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BriefingAltitudeReference {
    /// Surface.
    Sfc,
    /// Height above ground.
    Agl,
    /// Height above mean sea level.
    Msl,
    /// Standard pressure level, in hundreds of feet.
    Fl,
    /// Explicitly unlimited.
    Unl,
}

/// Vertical extent of a briefing item in feet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BriefingAltitudeRange {
    /// Lower bound, including zero for surface or zero MSL.
    pub lower_ft: Option<i32>,
    /// Numeric upper bound when known and finite.
    pub upper_ft: Option<i32>,
    /// Default datum for numeric fields.
    pub datum: BriefingAltitudeDatum,
    /// Top of a freezing-level base range (e.g. '050-090').
    pub lower_upper_ft: Option<i32>,
    /// Explicit floor reference, overriding the range datum.
    pub lower_reference: Option<BriefingAltitudeReference>,
    /// Explicit ceiling reference, including UNL when no numeric maximum is supplied.
    pub upper_reference: Option<BriefingAltitudeReference>,
}

impl BriefingAltitudeRange {
    pub(crate) fn reference(&self, upper: bool) -> BriefingAltitudeReference {
        use BriefingAltitudeReference as Ref;
        let (source, feet) = if upper {
            (self.upper_reference, self.upper_ft)
        } else {
            (self.lower_reference, self.lower_ft)
        };
        match (source, feet, self.datum) {
            (Some(reference), _, _) => reference,
            (None, Some(0), _) => Ref::Sfc,
            (None, _, BriefingAltitudeDatum::Agl) => Ref::Agl,
            (None, Some(ft), _) if ft >= 18_000 && ft % 100 == 0 => Ref::Fl,
            _ => Ref::Msl,
        }
    }

    /// Formats a label without inferring a flight level from explicitly reported MSL feet.
    #[must_use]
    pub fn label(&self) -> String {
        use BriefingAltitudeReference as Ref;
        let low = self.reference(false);
        let high = self.reference(true);
        let ft = |v: i32, reference: Ref, explicit: bool| match reference {
            Ref::Sfc => "SFC".to_owned(),
            Ref::Fl if v % 100 == 0 => format!("FL{:03}", v / 100),
            Ref::Msl if explicit => format!("{} ft MSL", format_grouped_int(v)),
            _ => format!("{} ft", format_grouped_int(v)),
        };
        let floor = |v| ft(v, low, self.lower_reference.is_some());
        let mut lower = self.lower_ft.map_or_else(|| "?".to_owned(), floor);
        if let (Some(hi), Some(lo)) = (self.lower_upper_ft, self.lower_ft)
            && hi > lo
        {
            lower = format!("{lower}…{}", floor(hi));
        }
        if low == Ref::Agl && high != Ref::Agl && self.lower_ft.is_some() {
            lower.push_str(" AGL");
        }
        let mut upper = match (high, self.upper_ft) {
            (Ref::Unl, None) => "UNL".to_owned(),
            (_, Some(v)) => ft(v, high, self.upper_reference.is_some()),
            (_, None) => "?".to_owned(),
        };
        if high == Ref::Agl {
            upper.push_str(" AGL");
        }
        format!("{lower}–{upper}")
    }
}

fn format_grouped_int(value: i32) -> String {
    let neg = value < 0;
    let digits = value.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + 4);
    let len = digits.len();
    for (idx, ch) in digits.chars().enumerate() {
        if idx > 0 && (len - idx).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    if neg { format!("-{out}") } else { out }
}
