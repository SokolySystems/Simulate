//! Airport terminal procedure lookup (`SID`/`STAR`/`IAP`), transition leg decoding,
//! and human-readable / short-badge approach title formatting.

use super::models::{
    CifpAltitudeConstraint, CifpLegSummary, CifpProcedureSummary, CifpTransitionSummary,
};
use super::parser::{
    CifpDatabase, compare_ident8, map_cifp_waypoint_kind, pad_ident8, read_ascii_trimmed,
    read_i32_le, read_ident8, read_u8, read_u16_le, read_u32_le,
};

impl CifpDatabase {
    /// Binary-searches `Table 3` for all terminal procedures at `raw_airport_code`
    /// (falling back between 3-char US FAA codes and `"K"` + code).
    #[must_use]
    pub fn procedures_for_airport(
        &self,
        raw_airport_code: &str,
        filter_kind: Option<u8>,
    ) -> Vec<CifpProcedureSummary> {
        let trimmed = raw_airport_code.trim().to_ascii_uppercase();
        if trimmed.is_empty() {
            return Vec::new();
        }
        let direct = self.procedures_exact_airport(&trimmed, filter_kind);
        if !direct.is_empty() {
            return direct;
        }
        if trimmed.len() == 3 {
            return self.procedures_exact_airport(&format!("K{trimmed}"), filter_kind);
        }
        if let Some(rest) = trimmed.strip_prefix('K')
            && rest.len() == 3
        {
            return self.procedures_exact_airport(rest, filter_kind);
        }
        Vec::new()
    }

    fn procedures_exact_airport(
        &self,
        airport_ident: &str,
        filter_kind: Option<u8>,
    ) -> Vec<CifpProcedureSummary> {
        if self.procedure_count == 0 || airport_ident.len() > 8 {
            return Vec::new();
        }
        let target_apt = pad_ident8(airport_ident);
        let mut lo = 0_usize;
        let mut hi = self.procedure_count;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let row_off = self.procedures_offset.wrapping_add(mid.wrapping_mul(24));
            if compare_ident8(&self.data, row_off, &target_apt) < 0 {
                lo = mid.wrapping_add(1);
            } else {
                hi = mid;
            }
        }

        let mut results = Vec::new();
        let mut idx = lo;
        while idx < self.procedure_count {
            let row_off = self.procedures_offset.wrapping_add(idx.wrapping_mul(24));
            if compare_ident8(&self.data, row_off, &target_apt) != 0 {
                break;
            }
            if let Some(proc_item) = self.decode_procedure_row(airport_ident, row_off, filter_kind)
            {
                results.push(proc_item);
            }
            idx = idx.wrapping_add(1);
        }
        results
    }

    fn decode_procedure_row(
        &self,
        airport_ident: &str,
        row_off: usize,
        filter_kind: Option<u8>,
    ) -> Option<CifpProcedureSummary> {
        let proc_ident = read_ident8(&self.data, row_off.wrapping_add(8));
        let kind_raw = read_u8(&self.data, row_off.wrapping_add(16))?;
        if kind_raw > 2 || filter_kind.is_some_and(|fk| fk != kind_raw) {
            return None;
        }
        let route_type = read_u8(&self.data, row_off.wrapping_add(17))?;
        let tr_cnt = usize::from(read_u16_le(&self.data, row_off.wrapping_add(18))?);
        let first_tr = read_u32_le(&self.data, row_off.wrapping_add(20))? as usize;
        if first_tr.saturating_add(tr_cnt) > self.transition_count {
            return None;
        }

        let mut transitions = Vec::with_capacity(tr_cnt);
        for t in 0..tr_cnt {
            let tr_off = self
                .transitions_offset
                .wrapping_add(first_tr.wrapping_add(t).wrapping_mul(16));
            transitions.push(CifpTransitionSummary {
                ident: read_ident8(&self.data, tr_off),
                phase: read_u8(&self.data, tr_off.wrapping_add(8))?,
                route_type: read_u8(&self.data, tr_off.wrapping_add(9))?,
                leg_count: usize::from(read_u16_le(&self.data, tr_off.wrapping_add(10))?),
                first_leg_index: read_u32_le(&self.data, tr_off.wrapping_add(12))? as usize,
            });
        }
        let (human_title, short_badge, associated_runway_designator) =
            format_procedure_titles(kind_raw, &proc_ident);

        Some(CifpProcedureSummary {
            airport_ident: airport_ident.to_owned(),
            procedure_ident: proc_ident,
            kind: kind_raw,
            route_type,
            human_title,
            short_badge,
            associated_runway_designator,
            transitions,
        })
    }

    /// Reads all decoded legs for a single transition span from `Table 5`.
    #[must_use]
    pub fn legs_for_transition(
        &self,
        first_leg_index: usize,
        leg_count: usize,
    ) -> Vec<CifpLegSummary> {
        if first_leg_index.saturating_add(leg_count) > self.leg_count {
            return Vec::new();
        }
        let mut out = Vec::with_capacity(leg_count);
        for i in 0..leg_count {
            let off = self
                .legs_offset
                .wrapping_add(first_leg_index.wrapping_add(i).wrapping_mul(32));
            if let Some(leg) = self.decode_leg_row(off) {
                out.push(leg);
            }
        }
        out
    }

    fn decode_leg_row(&self, off: usize) -> Option<CifpLegSummary> {
        let fix_ident = read_ident8(&self.data, off);
        let path_terminator = read_ascii_trimmed(&self.data, off.wrapping_add(8), 2);
        let kind_byte = read_u8(&self.data, off.wrapping_add(10))?;
        let alt_code = read_u8(&self.data, off.wrapping_add(11))?;
        let flags = read_u8(&self.data, off.wrapping_add(12))?;
        let speed_limit_kt = usize::from(read_u16_le(&self.data, off.wrapping_add(14))?);
        let latitude_deg = f64::from(read_i32_le(&self.data, off.wrapping_add(16))?) / 1_000_000.0;
        let longitude_deg = f64::from(read_i32_le(&self.data, off.wrapping_add(20))?) / 1_000_000.0;
        let alt1 = read_u32_le(&self.data, off.wrapping_add(24))? as i32;
        let alt2 = read_u32_le(&self.data, off.wrapping_add(28))? as i32;

        let altitude_constraint = match alt_code {
            1 => CifpAltitudeConstraint::At { feet: alt1 },
            2 => CifpAltitudeConstraint::AtOrAbove { feet: alt1 },
            3 => CifpAltitudeConstraint::AtOrBelow { feet: alt1 },
            4 => CifpAltitudeConstraint::Between {
                upper_feet: alt1,
                lower_feet: alt2,
            },
            _ => CifpAltitudeConstraint::None,
        };

        Some(CifpLegSummary {
            fix_ident,
            path_terminator,
            waypoint_kind: map_cifp_waypoint_kind(kind_byte),
            has_coordinates: (flags & (1 << 0)) != 0,
            latitude_deg,
            longitude_deg,
            altitude_constraint,
            speed_limit_kt,
            is_missed_approach: (flags & (1 << 1)) != 0,
            is_iaf: (flags & (1 << 2)) != 0,
            is_faf: (flags & (1 << 3)) != 0,
            is_mapt: (flags & (1 << 4)) != 0,
        })
    }
}

fn format_procedure_titles(kind: u8, proc_ident: &str) -> (String, String, Option<String>) {
    match kind {
        0 => (
            format!("{proc_ident} SID"),
            format!("SID {proc_ident}"),
            None,
        ),
        1 => (
            format!("{proc_ident} STAR"),
            format!("STAR {proc_ident}"),
            None,
        ),
        _ => decode_approach_title(proc_ident),
    }
}

fn decode_approach_title(code: &str) -> (String, String, Option<String>) {
    let mut chars = code.chars();
    let Some(first) = chars.next() else {
        return (code.to_owned(), code.to_owned(), None);
    };
    let (long_prefix, short_prefix) = match first {
        'I' => ("ILS", "ILS"),
        'L' => ("LOC", "LOC"),
        'B' => ("LOC BC", "LOC BC"),
        'R' => ("RNAV (GPS)", "RNAV"),
        'H' => ("RNAV (RNP)", "RNP"),
        'P' => ("GPS", "GPS"),
        'V' | 'S' => ("VOR", "VOR"),
        'D' => ("VOR/DME", "VOR/DME"),
        'N' => ("NDB", "NDB"),
        'Q' => ("NDB/DME", "NDB"),
        'X' => ("LDA", "LDA"),
        'U' => ("SDF", "SDF"),
        _ => return (code.to_owned(), format!("APP {code}"), None),
    };
    let rest: Vec<char> = chars.collect();
    if let (Some(&d0), Some(&d1)) = (rest.first(), rest.get(1))
        && d0.is_ascii_digit()
        && d1.is_ascii_digit()
    {
        let mut rwy = String::from_iter([d0, d1]);
        let mut cursor = 2_usize;
        if let Some(&side) = rest.get(cursor)
            && matches!(side, 'L' | 'R' | 'C')
        {
            rwy.push(side);
            cursor = cursor.wrapping_add(1);
        }
        let mut suffix: String = rest.get(cursor..).unwrap_or(&[]).iter().collect();
        if let Some(stripped) = suffix.strip_prefix('-') {
            suffix = stripped.to_owned();
        }
        return if suffix.is_empty() {
            (
                format!("{long_prefix} RWY {rwy}"),
                format!("{short_prefix} {rwy}"),
                Some(rwy),
            )
        } else {
            (
                format!("{long_prefix} {suffix} RWY {rwy}"),
                format!("{short_prefix} {suffix} {rwy}"),
                Some(rwy),
            )
        };
    }
    let circling: String = rest.into_iter().collect();
    if !circling.is_empty() {
        return (
            format!("{long_prefix}-{circling}"),
            format!("{short_prefix}-{circling}"),
            None,
        );
    }
    (code.to_owned(), format!("APP {code}"), None)
}
