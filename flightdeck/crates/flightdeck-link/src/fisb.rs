//! FAA DO-282B / GDL-90 `0x07` UAT Ground Uplink and FIS-B APDU/product decoder.

pub mod dlac;
pub mod twgo;

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use dlac::{FisBTextReport, decode_product_413_reports};
use twgo::{TwgoDecodedItem, decode_twgo_product};

const MAX_INCOMPLETE_FILES: usize = 64;
const MAX_SEGMENTS_PER_FILE: usize = 511;
const MAX_FILE_BYTES: usize = 212_065;

/// FIS-B product time extracted from an APDU header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FisBProductTime {
    /// Month (`1..=12`) when carried by time format 2.
    pub month: Option<u8>,
    /// Day (`1..=31`) when carried by time format 2.
    pub day: Option<u8>,
    /// UTC hour (`0..=23`).
    pub hour: u8,
    /// UTC minute (`0..=59`).
    pub minute: u8,
    /// UTC second (`0..=59`) when carried by time format 1.
    pub second: Option<u8>,
}

/// Complete FIS-B event decoded from one UAT ground uplink (or completed segmented file).
#[derive(Clone, Debug, PartialEq)]
pub enum FisBDecodedEvent {
    /// Product 413 DLAC text weather reports (`METAR`, `SPECI`, `TAF`, `PIREP`, `WINDS`).
    TextReports {
        /// FIS-B product ID (`413`).
        product_id: u16,
        /// Ground station position `(lat_deg, lon_deg)` if valid.
        station_pos: Option<(f64, f64)>,
        /// Product header timestamp.
        time: FisBProductTime,
        /// Decoded reports.
        reports: Vec<FisBTextReport>,
    },
    /// TWGO weather advisory or aeronautical notice item (`8, 11, 12, 14, 15`).
    Twgo {
        /// FIS-B product ID.
        product_id: u16,
        /// Ground station position `(lat_deg, lon_deg)` if valid.
        station_pos: Option<(f64, f64)>,
        /// Product header timestamp.
        time: FisBProductTime,
        /// Decoded TWGO items.
        items: Vec<TwgoDecodedItem>,
    },
    /// Gridded NEXRAD / radar block product (`63` regional, `64` CONUS) metadata.
    RadarBlock {
        /// FIS-B product ID (`63` or `64`).
        product_id: u16,
        /// Product header timestamp.
        time: FisBProductTime,
        /// Raw payload length in bytes.
        payload_len: usize,
    },
}

#[derive(Clone, Debug)]
struct IncompleteFile {
    file_len: u16,
    time: FisBProductTime,
    segments: BTreeMap<u16, Vec<u8>>,
    total_bytes: usize,
}

/// Stateful UAT ground uplink & FIS-B segment assembler for GDL-90 `0x07` frames.
#[derive(Clone, Debug, Default)]
pub struct FisBUplinkDecoder {
    incomplete: BTreeMap<(u16, u16), IncompleteFile>,
    completed_products: u64,
    ignored_radar_blocks: u64,
}

impl FisBUplinkDecoder {
    /// Creates an empty [`FisBUplinkDecoder`].
    #[must_use]
    pub const fn new() -> Self {
        Self {
            incomplete: BTreeMap::new(),
            completed_products: 0,
            ignored_radar_blocks: 0,
        }
    }

    /// Number of complete FIS-B products emitted.
    #[must_use]
    pub const fn completed_products(&self) -> u64 {
        self.completed_products
    }

    /// Number of gridded radar block products (`63` / `64`) observed.
    #[must_use]
    pub const fn ignored_radar_blocks(&self) -> u64 {
        self.ignored_radar_blocks
    }

    /// Consumes a 432-byte UAT ground uplink payload and returns any completed FIS-B events.
    pub fn ingest_uplink(&mut self, uplink_432: &[u8]) -> Vec<FisBDecodedEvent> {
        let Some(hdr) = uplink_432.get(..8) else {
            return Vec::new();
        };
        let app_data_valid = (hdr.get(6).copied().unwrap_or(0) & 0x20) != 0;
        if !app_data_valid {
            return Vec::new();
        }
        let pos_valid = (hdr.get(5).copied().unwrap_or(0) & 0x01) != 0;
        let station_pos = pos_valid.then(|| decode_station_position(hdr));
        let Some(app_bytes) = uplink_432.get(8..432) else {
            return Vec::new();
        };
        self.decode_information_frames(app_bytes, station_pos)
    }

    fn decode_information_frames(
        &mut self,
        data: &[u8],
        station_pos: Option<(f64, f64)>,
    ) -> Vec<FisBDecodedEvent> {
        let mut out = Vec::new();
        let mut offset = 0_usize;
        while let Some(pair) = data.get(offset..offset.saturating_add(2)) {
            let b0 = pair.first().copied().unwrap_or(0);
            let b1 = pair.get(1).copied().unwrap_or(0);
            let length = (usize::from(b0) << 1) | (usize::from(b1) >> 7);
            let frame_type = b1 & 0x0f;
            if length == 0 && frame_type == 0 {
                break;
            }
            let start = offset.saturating_add(2);
            let end = start.saturating_add(length);
            let Some(payload) = data.get(start..end) else {
                break;
            };
            offset = end;
            if frame_type == 0
                && let Some(ev) = self.ingest_apdu(payload, station_pos)
            {
                out.push(ev);
            }
        }
        out
    }

    fn ingest_apdu(
        &mut self,
        apdu: &[u8],
        station_pos: Option<(f64, f64)>,
    ) -> Option<FisBDecodedEvent> {
        let parsed = parse_apdu_header(apdu)?;
        let seg_payload = apdu.get(parsed.payload_offset..)?;
        if let Some((file_id, file_len, apdu_num)) = parsed.segmentation {
            let complete = self.assemble_segment(
                parsed.product_id,
                file_id,
                file_len,
                apdu_num,
                parsed.time,
                seg_payload,
            )?;
            self.completed_products = self.completed_products.wrapping_add(1);
            return self.interpret_product(parsed.product_id, parsed.time, station_pos, &complete);
        }
        self.completed_products = self.completed_products.wrapping_add(1);
        self.interpret_product(parsed.product_id, parsed.time, station_pos, seg_payload)
    }

    fn assemble_segment(
        &mut self,
        product_id: u16,
        file_id: u16,
        file_len: u16,
        apdu_num: u16,
        time: FisBProductTime,
        payload: &[u8],
    ) -> Option<Vec<u8>> {
        if file_len == 0
            || usize::from(file_len) > MAX_SEGMENTS_PER_FILE
            || apdu_num == 0
            || apdu_num > file_len
        {
            return None;
        }
        let key = (product_id, file_id);
        if let Some(existing) = self.incomplete.get(&key)
            && (existing.file_len != file_len
                || existing.time.hour != time.hour
                || existing.time.minute != time.minute)
        {
            self.incomplete.remove(&key);
        }
        if !self.incomplete.contains_key(&key) {
            if self.incomplete.len() >= MAX_INCOMPLETE_FILES
                && let Some(oldest_key) = self.incomplete.keys().next().copied()
            {
                self.incomplete.remove(&oldest_key);
            }
            self.incomplete.insert(
                key,
                IncompleteFile {
                    file_len,
                    time,
                    segments: BTreeMap::new(),
                    total_bytes: 0,
                },
            );
        }
        let entry = self.incomplete.get_mut(&key)?;
        if !entry.segments.contains_key(&apdu_num) {
            let next_total = entry.total_bytes.saturating_add(payload.len());
            if next_total > MAX_FILE_BYTES {
                self.incomplete.remove(&key);
                return None;
            }
            entry.total_bytes = next_total;
            entry.segments.insert(apdu_num, payload.to_vec());
        }
        if entry.segments.len() == usize::from(file_len) {
            let done = self.incomplete.remove(&key)?;
            let mut merged = Vec::with_capacity(done.total_bytes);
            for idx in 1..=file_len {
                let seg = done.segments.get(&idx)?;
                merged.extend_from_slice(seg);
            }
            return Some(merged);
        }
        None
    }

    fn interpret_product(
        &mut self,
        product_id: u16,
        time: FisBProductTime,
        station_pos: Option<(f64, f64)>,
        payload: &[u8],
    ) -> Option<FisBDecodedEvent> {
        match product_id {
            413 => {
                let reports = decode_product_413_reports(payload);
                (!reports.is_empty()).then_some(FisBDecodedEvent::TextReports {
                    product_id,
                    station_pos,
                    time,
                    reports,
                })
            }
            8 | 11 | 12 | 14 | 15 => {
                let items = decode_twgo_product(product_id, payload);
                (!items.is_empty()).then_some(FisBDecodedEvent::Twgo {
                    product_id,
                    station_pos,
                    time,
                    items,
                })
            }
            63 | 64 => {
                self.ignored_radar_blocks = self.ignored_radar_blocks.wrapping_add(1);
                Some(FisBDecodedEvent::RadarBlock {
                    product_id,
                    time,
                    payload_len: payload.len(),
                })
            }
            _ => None,
        }
    }
}

struct ParsedApduHeader {
    product_id: u16,
    time: FisBProductTime,
    segmentation: Option<(u16, u16, u16)>,
    payload_offset: usize,
}

fn parse_apdu_header(data: &[u8]) -> Option<ParsedApduHeader> {
    if data.len() < 4 {
        return None;
    }
    let b0 = data.first().copied()?;
    let b1 = data.get(1).copied()?;
    let b2 = data.get(2).copied()?;
    let product_id = (u16::from(b0 & 0x1f) << 6) | (u16::from(b1) >> 2);
    let segmented = (b1 & 0x02) != 0;
    let time_fmt = ((b1 & 1) << 1) | (b2 >> 7);
    let (time, time_end_bit) = decode_time(data, time_fmt)?;
    let (segmentation, header_end_bit) = if segmented {
        let end = time_end_bit.saturating_add(28);
        if data.len() < end.div_ceil(8) {
            return None;
        }
        let file_id = read_bits(data, time_end_bit, 10) as u16;
        let file_len = read_bits(data, time_end_bit.saturating_add(10), 9) as u16;
        let apdu_num = read_bits(data, time_end_bit.saturating_add(19), 9) as u16;
        (Some((file_id, file_len, apdu_num)), end)
    } else {
        (None, time_end_bit)
    };
    Some(ParsedApduHeader {
        product_id,
        time,
        segmentation,
        payload_offset: header_end_bit.div_ceil(8),
    })
}

fn decode_time(data: &[u8], fmt: u8) -> Option<(FisBProductTime, usize)> {
    let end_bit = match fmt {
        0 => 28_usize,
        1 => 34_usize,
        2 => 37_usize,
        _ => return None,
    };
    if data.len() < end_bit.div_ceil(8) {
        return None;
    }
    let time = match fmt {
        0 => FisBProductTime {
            month: None,
            day: None,
            hour: read_bits(data, 17, 5) as u8,
            minute: read_bits(data, 22, 6) as u8,
            second: None,
        },
        1 => FisBProductTime {
            month: None,
            day: None,
            hour: read_bits(data, 17, 5) as u8,
            minute: read_bits(data, 22, 6) as u8,
            second: Some(read_bits(data, 28, 6) as u8),
        },
        2 => FisBProductTime {
            month: Some(read_bits(data, 17, 4) as u8),
            day: Some(read_bits(data, 21, 5) as u8),
            hour: read_bits(data, 26, 5) as u8,
            minute: read_bits(data, 31, 6) as u8,
            second: None,
        },
        _ => return None,
    };
    Some((time, end_bit))
}

fn read_bits(bytes: &[u8], start: usize, length: usize) -> u32 {
    (start..start.saturating_add(length)).fold(0_u32, |acc, bit| {
        let byte = bytes.get(bit / 8).copied().unwrap_or(0);
        let shift = 7 - (bit % 8);
        (acc << 1) | u32::from((byte >> shift) & 1)
    })
}

fn decode_station_position(hdr: &[u8]) -> (f64, f64) {
    let b0 = u32::from(hdr.first().copied().unwrap_or(0));
    let b1 = u32::from(hdr.get(1).copied().unwrap_or(0));
    let b2 = u32::from(hdr.get(2).copied().unwrap_or(0));
    let b3 = u32::from(hdr.get(3).copied().unwrap_or(0));
    let b4 = u32::from(hdr.get(4).copied().unwrap_or(0));
    let b5 = u32::from(hdr.get(5).copied().unwrap_or(0));
    let raw_lat = (b0 << 15) | (b1 << 7) | (b2 >> 1);
    let raw_lon = ((b2 & 1) << 23) | (b3 << 15) | (b4 << 7) | (b5 >> 1);
    let mut lat = f64::from(raw_lat) * 360.0 / 16_777_216.0;
    let mut lon = f64::from(raw_lon) * 360.0 / 16_777_216.0;
    if lat > 90.0 {
        lat -= 180.0;
    }
    if lon > 180.0 {
        lon -= 360.0;
    }
    (lat, lon)
}
