//! `FBCIFP01` v1 binary header validator and bounds-checked little-endian table readers.

use std::fs;
use std::path::Path;

use crate::flight_plan::WaypointKind;

use super::models::CifpMetadata;

const HEADER_BYTES: usize = 48;
const AIRWAY_STRIDE: usize = 16;
const AIRWAY_FIX_STRIDE: usize = 24;
const PROCEDURE_STRIDE: usize = 24;
const TRANSITION_STRIDE: usize = 16;
const LEG_STRIDE: usize = 32;

/// Parsed, immutable `FBCIFP01` (`cifp_procedures.bin`) binary archive.
#[derive(Clone, Debug)]
pub struct CifpDatabase {
    pub(super) data: Vec<u8>,
    pub(super) airac_code: String,
    pub(super) airway_count: usize,
    pub(super) airway_fix_count: usize,
    pub(super) procedure_count: usize,
    pub(super) transition_count: usize,
    pub(super) leg_count: usize,
    pub(super) airways_offset: usize,
    pub(super) airway_fixes_offset: usize,
    pub(super) procedures_offset: usize,
    pub(super) transitions_offset: usize,
    pub(super) legs_offset: usize,
}

impl CifpDatabase {
    /// Opens and validates a `cifp_procedures.bin` file from disk.
    #[must_use]
    pub fn from_file(path: &Path) -> Option<Self> {
        let bytes = fs::read(path).ok()?;
        Self::from_bytes(bytes)
    }

    /// Validates an in-memory `FBCIFP01` v1 binary buffer.
    #[must_use]
    pub fn from_bytes(data: Vec<u8>) -> Option<Self> {
        if data.get(0..8) != Some(b"FBCIFP01") {
            return None;
        }
        if read_u32_le(&data, 8)? != 1 {
            return None;
        }
        let airac_bytes = data.get(12..16)?;
        let airac_code = core::str::from_utf8(airac_bytes).ok()?.to_owned();
        let airway_count = read_u32_le(&data, 16)? as usize;
        let airway_fix_count = read_u32_le(&data, 20)? as usize;
        let procedure_count = read_u32_le(&data, 24)? as usize;
        let transition_count = read_u32_le(&data, 28)? as usize;
        let leg_count = read_u32_le(&data, 32)? as usize;

        let airways_offset = HEADER_BYTES;
        let airway_fixes_offset =
            airways_offset.checked_add(airway_count.checked_mul(AIRWAY_STRIDE)?)?;
        let procedures_offset =
            airway_fixes_offset.checked_add(airway_fix_count.checked_mul(AIRWAY_FIX_STRIDE)?)?;
        let transitions_offset =
            procedures_offset.checked_add(procedure_count.checked_mul(PROCEDURE_STRIDE)?)?;
        let legs_offset =
            transitions_offset.checked_add(transition_count.checked_mul(TRANSITION_STRIDE)?)?;
        let total_bytes = legs_offset.checked_add(leg_count.checked_mul(LEG_STRIDE)?)?;
        if total_bytes > data.len() {
            return None;
        }

        Some(Self {
            data,
            airac_code,
            airway_count,
            airway_fix_count,
            procedure_count,
            transition_count,
            leg_count,
            airways_offset,
            airway_fixes_offset,
            procedures_offset,
            transitions_offset,
            legs_offset,
        })
    }

    /// True when the archive contains at least one airway or procedure.
    #[must_use]
    pub fn is_loaded(&self) -> bool {
        self.airway_count > 0 || self.procedure_count > 0
    }

    /// Returns archive header summary metadata.
    #[must_use]
    pub fn metadata(&self) -> CifpMetadata {
        CifpMetadata {
            airac_code: self.airac_code.clone(),
            airway_count: self.airway_count,
            airway_fix_count: self.airway_fix_count,
            procedure_count: self.procedure_count,
            transition_count: self.transition_count,
            leg_count: self.leg_count,
        }
    }
}

pub(super) fn pad_ident8(ident: &str) -> [u8; 8] {
    let mut out = [0_u8; 8];
    for (dst, src) in out.iter_mut().zip(ident.as_bytes().iter().copied()) {
        *dst = src;
    }
    out
}

pub(super) fn compare_ident8(data: &[u8], offset: usize, target: &[u8; 8]) -> i8 {
    let Some(slice) = data.get(offset..offset.wrapping_add(8)) else {
        return -1;
    };
    match slice.cmp(target.as_slice()) {
        core::cmp::Ordering::Less => -1,
        core::cmp::Ordering::Equal => 0,
        core::cmp::Ordering::Greater => 1,
    }
}

pub(super) fn read_ident8(data: &[u8], offset: usize) -> String {
    let Some(slice) = data.get(offset..offset.wrapping_add(8)) else {
        return String::new();
    };
    let end = slice
        .iter()
        .position(|&b| b == 0 || b == b' ')
        .unwrap_or(slice.len());
    let valid = slice.get(..end).unwrap_or(&[]);
    String::from_utf8_lossy(valid).into_owned()
}

pub(super) fn read_ascii_trimmed(data: &[u8], offset: usize, len: usize) -> String {
    let Some(slice) = data.get(offset..offset.wrapping_add(len)) else {
        return String::new();
    };
    let mut out = String::with_capacity(len);
    for &b in slice {
        if b != 0 && b != b' ' {
            out.push(b as char);
        }
    }
    out
}

pub(super) fn read_u8(data: &[u8], offset: usize) -> Option<u8> {
    data.get(offset).copied()
}

pub(super) fn read_u16_le(data: &[u8], offset: usize) -> Option<u16> {
    let bytes: [u8; 2] = data.get(offset..offset.wrapping_add(2))?.try_into().ok()?;
    Some(u16::from_le_bytes(bytes))
}

pub(super) fn read_u32_le(data: &[u8], offset: usize) -> Option<u32> {
    let bytes: [u8; 4] = data.get(offset..offset.wrapping_add(4))?.try_into().ok()?;
    Some(u32::from_le_bytes(bytes))
}

pub(super) fn read_i32_le(data: &[u8], offset: usize) -> Option<i32> {
    let bytes: [u8; 4] = data.get(offset..offset.wrapping_add(4))?.try_into().ok()?;
    Some(i32::from_le_bytes(bytes))
}

pub(super) const fn map_cifp_waypoint_kind(code: u8) -> WaypointKind {
    match code {
        0 => WaypointKind::Airport,
        1 => WaypointKind::Vortac,
        2 => WaypointKind::Ndb,
        _ => WaypointKind::Fix,
    }
}
