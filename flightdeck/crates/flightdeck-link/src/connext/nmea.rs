//! Decoders for Connext NMEA navigation sentences, Flight Stream AHRS, and ADS-B traffic.

pub use super::plan::decode_fpn_waypoints;
use crate::telemetry::OwnshipIdentity;
use world::surveillance::{AddressNamespace, EmitterCategory};

const AHRS_CONFIRMED_FORMAT: u32 = 0x103f_6403;
const AHRS_DEG_PER_COUNT: f64 = 180.0 / 32_768.0;
const TRAFFIC_ENTRY_LEN: usize = 31;

/// Position fix parsed from a `$GPGGA`, `$GNGGA`, `$GPRMC`, or `$GNRMC` sentence.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConnextPositionFix {
    /// Latitude in degrees (`-90..=90`).
    pub latitude_deg: f64,
    /// Longitude in degrees (`-180..=180`).
    pub longitude_deg: f64,
    /// Geometric / MSL altitude in metres when carried (`GGA`).
    pub altitude_m: Option<f64>,
    /// A GGA sentence reports altitude validity. RMC has no vertical field.
    pub reports_altitude: bool,
    /// Tracked satellite count when carried (`GGA`).
    pub satellites: Option<u8>,
    /// Fix validity (`quality > 0` for `GGA`, status `'A'` for `RMC`).
    pub fix_valid: bool,
}

/// Ground track and speed parsed from a `$GPRMC` or `$GNRMC` sentence.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConnextGroundVector {
    /// True ground track in degrees `[0, 360)`.
    pub track_true_deg: f64,
    /// Ground speed in knots.
    pub speed_kt: f64,
    /// Magnetic variation in degrees, east positive.
    pub magnetic_variation_deg_east: Option<f64>,
    /// Fix validity (`'A'` active vs `'V'` void).
    pub fix_valid: bool,
}

/// Confirmed Flight Stream 210 / Connext AHRS attitude sample (`0x103f6403`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConnextAttitude {
    /// Wire format tag (`0x103f6403` for confirmed Euler layout).
    pub format: u32,
    /// Magnetic heading in degrees `[0, 360)`, when format is confirmed.
    pub magnetic_heading_deg: Option<f64>,
    /// Pitch in degrees (positive nose-up), when format is confirmed.
    pub pitch_deg: Option<f64>,
    /// Roll in degrees (positive right-wing-down), when format is confirmed.
    pub roll_deg: Option<f64>,
    /// Uninterpreted motion-correlated fields 4..6 preserved losslessly.
    pub raw_axes_456: [i16; 3],
}

/// One position-valid ADS-B / TIS-B traffic target decoded from Connext service `0x30`.
#[derive(Clone, Debug, PartialEq)]
pub struct ConnextTrafficTarget {
    /// GDL-90-compatible address qualifier (`0` ICAO, `1` self-assigned, `2` TIS-B ICAO, `3` TIS-B track file, `4` surface).
    pub address_type: u8,
    /// Normalized [`world::surveillance::AddressNamespace`] derived from `address_type`.
    pub namespace: AddressNamespace,
    /// 24-bit Mode-S or track-file address (`entry[1..4]` little-endian).
    pub address: u32,
    /// Raw 32-bit target header word (`u32::from_le_bytes(entry[0..4])`) preserved for diagnostics.
    pub raw_id: u32,
    /// Trimmed ASCII callsign when present (`entry[18..26]`).
    pub callsign: Option<String>,
    /// Latitude in degrees (`-90..=90`).
    pub latitude_deg: f64,
    /// Longitude in degrees (`-180..=180`).
    pub longitude_deg: f64,
    /// Pressure altitude in feet (`raw * 25 - 1000` when 12-bit altitude code is non-zero and `!= 0xFFF`).
    pub pressure_altitude_ft: Option<i32>,
    /// Horizontal ground speed in knots when valid (`entry[13..15]` 12-bit code `!= 0xFFF`).
    pub ground_speed_kt: Option<f64>,
    /// Barometric vertical speed in feet per minute when valid (`entry[14..16]` signed 12-bit `* 64`, `!= -2048`).
    pub vertical_speed_fpm: Option<i32>,
    /// True ground track or heading in degrees `[0, 360)` when `misc` track-type bits are non-zero.
    pub track_true_deg: Option<f64>,
    /// Whether the target is airborne (`(entry[11] & 0x80) != 0`).
    pub airborne: bool,
    /// DO-260B / GDL-90 emitter category (`entry[17]`), when known.
    pub emitter_category: Option<EmitterCategory>,
    /// Whether the panel flagged a Traffic Alert (`(entry[0] & 0x10) != 0`).
    pub traffic_alert: bool,
}

/// Decodes a position fix from a Connext NMEA sentence.
#[must_use]
pub fn decode_nmea_position(sentence_bytes: &[u8]) -> Option<ConnextPositionFix> {
    let text = core::str::from_utf8(sentence_bytes).ok()?;
    let trimmed = strip_nmea_checksum(trim_nmea(text));
    let fields: Vec<&str> = trimmed.split(',').collect();
    match fields.first().copied()? {
        "$GPGGA" | "$GNGGA" => decode_gga(&fields),
        "$GPRMC" | "$GNRMC" => decode_rmc_position(&fields),
        _ => None,
    }
}

/// Decodes ground track, speed, and variation from a `$GPRMC` / `$GNRMC` sentence.
#[must_use]
pub fn decode_nmea_ground_vector(sentence_bytes: &[u8]) -> Option<ConnextGroundVector> {
    let text = core::str::from_utf8(sentence_bytes).ok()?;
    let trimmed = strip_nmea_checksum(trim_nmea(text));
    let fields: Vec<&str> = trimmed.split(',').collect();
    let talker = *fields.first()?;
    if talker != "$GPRMC" && talker != "$GNRMC" {
        return None;
    }
    let status = *fields.get(2)?;
    if status != "A" && status != "V" {
        return None;
    }
    let speed_opt = fields.get(7).and_then(|s| s.parse::<f64>().ok());
    let track_opt = fields.get(8).and_then(|s| s.parse::<f64>().ok());
    let mag_var = decode_variation(&fields);
    let vector_complete = status == "A" && speed_opt.is_some() && track_opt.is_some();
    Some(ConnextGroundVector {
        track_true_deg: track_opt.unwrap_or(0.0).rem_euclid(360.0),
        speed_kt: speed_opt.unwrap_or(0.0).max(0.0),
        magnetic_variation_deg_east: mag_var,
        fix_valid: vector_complete,
    })
}

/// Decodes a 16-byte Connext AHRS service `0x21` payload (`source == 0`).
#[must_use]
pub fn decode_ahrs(source: u8, body: &[u8]) -> Option<ConnextAttitude> {
    if source != 0 || body.len() != 16 {
        return None;
    }
    let format = u32_le(body, 0)?;
    let a0 = i16_le(body, 4)?;
    let a1 = i16_le(body, 6)?;
    let a2 = i16_le(body, 8)?;
    let a3 = i16_le(body, 10)?;
    let a4 = i16_le(body, 12)?;
    let a5 = i16_le(body, 14)?;
    if format == AHRS_CONFIRMED_FORMAT {
        let signed_hdg = f64::from(a0) * AHRS_DEG_PER_COUNT;
        let mag_hdg = if signed_hdg < 0.0 {
            signed_hdg + 360.0
        } else {
            signed_hdg
        };
        Some(ConnextAttitude {
            format,
            magnetic_heading_deg: Some(mag_hdg.rem_euclid(360.0)),
            pitch_deg: Some(f64::from(a1) * AHRS_DEG_PER_COUNT),
            roll_deg: Some(f64::from(a2) * AHRS_DEG_PER_COUNT),
            raw_axes_456: [a3, a4, a5],
        })
    } else {
        Some(ConnextAttitude {
            format,
            magnetic_heading_deg: None,
            pitch_deg: None,
            roll_deg: None,
            raw_axes_456: [a3, a4, a5],
        })
    }
}

/// Decodes ownship Mode-S & callsign (if present in slot 0) and airborne traffic from service `0x30`.
#[must_use]
pub fn decode_traffic_payload(
    source: u8,
    body: &[u8],
) -> (Option<OwnshipIdentity>, Vec<ConnextTrafficTarget>) {
    let ownship = if source == 2 && body.first() == Some(&0) {
        body.get(1..32).and_then(|entry| {
            if !is_ownship_identity_slot(entry) {
                return None;
            }
            let b0 = u32::from(*entry.first()?);
            let b1 = u32::from(*entry.get(1)?) << 8;
            let b2 = u32::from(*entry.get(2)?) << 16;
            Some(OwnshipIdentity {
                mode_s_code: b0 | b1 | b2,
                callsign: decode_entry_callsign(entry),
            })
        })
    } else {
        None
    };

    let mut targets = Vec::new();
    let mut offset = 1usize;
    let skip_first_ownship = ownship.is_some();
    let mut slot_index = 0usize;
    while let Some(entry) = body.get(offset..offset.saturating_add(TRAFFIC_ENTRY_LEN)) {
        if !(skip_first_ownship && slot_index == 0)
            && let Some(target) = decode_traffic_entry(entry)
        {
            targets.push(target);
        }
        offset = offset.saturating_add(TRAFFIC_ENTRY_LEN);
        slot_index = slot_index.wrapping_add(1);
    }
    (ownship, targets)
}

fn trim_nmea(text: &str) -> &str {
    text.trim_matches(|c: char| c.is_whitespace() || c == '\0')
}

fn is_ownship_identity_slot(entry: &[u8]) -> bool {
    let Some(raw_lat) = i24_le(entry, 4) else {
        return false;
    };
    let lat = f64::from(raw_lat) * (180.0 / 8_388_608.0);
    if !(-90.0..=90.0).contains(&lat) {
        return true;
    }
    let misc_hi = entry.get(11).copied().unwrap_or(0);
    let raw_alt = i32::from(entry.get(10).copied().unwrap_or(0)) | (i32::from(misc_hi & 0x0f) << 8);
    if raw_alt == 0 && (misc_hi & 0xf0) == 0 {
        return true;
    }
    entry.get(17).is_some_and(|&b| b.is_ascii_alphanumeric())
        && entry
            .get(18)
            .is_some_and(|&b| b.is_ascii_alphanumeric() || b == b' ')
}

fn strip_nmea_checksum(s: &str) -> &str {
    s.split_once('*').map_or(s, |(body, _)| body)
}

fn decode_gga(fields: &[&str]) -> Option<ConnextPositionFix> {
    let lat = parse_nmea_coord(fields.get(2)?, fields.get(3)?)?;
    let lon = parse_nmea_coord(fields.get(4)?, fields.get(5)?)?;
    let quality: u8 = fields.get(6)?.parse().ok()?;
    let satellites: Option<u8> = fields.get(7).and_then(|s| s.parse().ok());
    // GGA field 9 is already orthometric. Field 11 is the geoid separation.
    let altitude_m = fields
        .get(9)
        .filter(|_| fields.get(10) == Some(&"M"))
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|m| m.is_finite());
    Some(ConnextPositionFix {
        latitude_deg: lat,
        longitude_deg: lon,
        altitude_m,
        reports_altitude: true,
        satellites,
        fix_valid: quality > 0,
    })
}

fn decode_rmc_position(fields: &[&str]) -> Option<ConnextPositionFix> {
    let status = *fields.get(2)?;
    if status != "A" && status != "V" {
        return None;
    }
    let lat = parse_nmea_coord(fields.get(3)?, fields.get(4)?)?;
    let lon = parse_nmea_coord(fields.get(5)?, fields.get(6)?)?;
    Some(ConnextPositionFix {
        latitude_deg: lat,
        longitude_deg: lon,
        altitude_m: None,
        reports_altitude: false,
        satellites: None,
        fix_valid: status == "A",
    })
}

fn parse_nmea_coord(raw: &str, hemi: &str) -> Option<f64> {
    let packed: f64 = raw.parse().ok()?;
    if !packed.is_finite() {
        return None;
    }
    let degrees = libm::floor(packed / 100.0);
    let minutes = packed - degrees * 100.0;
    let mut decimal = degrees + minutes / 60.0;
    match hemi {
        "N" | "E" => {}
        "S" | "W" => decimal = -decimal,
        _ => return None,
    }
    Some(decimal)
}

fn decode_variation(fields: &[&str]) -> Option<f64> {
    let mag: f64 = fields.get(10)?.parse().ok()?;
    match *fields.get(11)? {
        "E" => Some(mag),
        "W" => Some(-mag),
        _ => None,
    }
}

fn decode_traffic_entry(entry: &[u8]) -> Option<ConnextTrafficTarget> {
    let raw_id = u32_le(entry, 0)?;
    let status_addr = *entry.first()?;
    let standard_header = (status_addr & 0xef) <= 4;
    let address_type = if standard_header {
        status_addr & 0x0f
    } else {
        5
    };
    let traffic_alert = standard_header && (status_addr & 0x10) != 0;
    let shifted_addr = u32::from(*entry.get(1)?)
        | (u32::from(*entry.get(2)?) << 8)
        | (u32::from(*entry.get(3)?) << 16);
    let address = if shifted_addr != 0 {
        shifted_addr
    } else {
        raw_id & 0x00ff_ffff
    };
    if address == 0 {
        return None;
    }
    let lat = f64::from(i24_le(entry, 4)?) * (180.0 / 8_388_608.0);
    let lon = f64::from(i24_le(entry, 7)?) * (180.0 / 8_388_608.0);
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
        return None;
    }
    let misc_hi = *entry.get(11)?;
    let raw_alt = i32::from(*entry.get(10)?) | (i32::from(misc_hi & 0x0f) << 8);
    let pressure_altitude_ft = (raw_alt != 0 && raw_alt != 0x0fff).then_some(raw_alt * 25 - 1_000);
    let (ground_speed_kt, vertical_speed_fpm) = decode_entry_velocity(entry)?;
    let track_true_deg = ((misc_hi & 0x30) != 0)
        .then(|| entry.get(16).copied())
        .flatten()
        .map(|raw| (f64::from(raw) * (360.0 / 256.0)).rem_euclid(360.0));
    let byte17 = entry.get(17).copied().unwrap_or(0);
    let emitter_category = (byte17 < 0x20)
        .then(|| map_emitter_category(byte17))
        .flatten();
    Some(ConnextTrafficTarget {
        address_type,
        namespace: map_address_namespace(address_type),
        address,
        raw_id,
        callsign: decode_target_callsign(entry),
        latitude_deg: lat,
        longitude_deg: lon,
        pressure_altitude_ft,
        ground_speed_kt,
        vertical_speed_fpm,
        track_true_deg,
        airborne: (misc_hi & 0x80) != 0,
        emitter_category,
        traffic_alert,
    })
}

fn decode_entry_velocity(entry: &[u8]) -> Option<(Option<f64>, Option<i32>)> {
    let b13 = u16::from(*entry.get(13)?);
    let b14 = u16::from(*entry.get(14)?);
    let b15 = i16::from(*entry.get(15)?);
    let raw_gs = b13 | ((b14 & 0x000f) << 8);
    let gs_kt = (raw_gs != 0x0fff && raw_gs <= 1_200).then_some(f64::from(raw_gs));
    let mut raw_vs = i16::try_from(b14 >> 4).unwrap_or(0) | (b15 << 4);
    if (raw_vs & 0x0800) != 0 {
        raw_vs |= -4_096;
    }
    let vs = i32::from(raw_vs) * 64;
    let vs_fpm = (raw_vs != -2_048 && vs.abs() <= 15_000).then_some(vs);
    Some((gs_kt, vs_fpm))
}

const fn map_address_namespace(address_type: u8) -> AddressNamespace {
    match address_type & 0x0f {
        0 | 2 => AddressNamespace::Icao,
        1 => AddressNamespace::SelfAssigned,
        3 => AddressNamespace::TisbTrackFile,
        4 => AddressNamespace::SurfaceVehicle,
        _ => AddressNamespace::AdsbNonIcao,
    }
}

const fn map_emitter_category(code: u8) -> Option<EmitterCategory> {
    match code {
        1 => Some(EmitterCategory::LightAircraft),
        2 => Some(EmitterCategory::SmallAircraft),
        3 => Some(EmitterCategory::LargeAircraft),
        4 => Some(EmitterCategory::HighVortexAircraft),
        5 => Some(EmitterCategory::HeavyAircraft),
        6 => Some(EmitterCategory::HighPerformanceAircraft),
        7 => Some(EmitterCategory::Rotorcraft),
        9 => Some(EmitterCategory::Glider),
        10 => Some(EmitterCategory::LighterThanAir),
        11 => Some(EmitterCategory::Parachutist),
        12 => Some(EmitterCategory::Ultralight),
        14 => Some(EmitterCategory::UncrewedAircraft),
        15 => Some(EmitterCategory::SpaceVehicle),
        17 => Some(EmitterCategory::SurfaceEmergencyVehicle),
        18 => Some(EmitterCategory::SurfaceServiceVehicle),
        19 => Some(EmitterCategory::PointObstacle),
        _ => None,
    }
}

fn decode_target_callsign(entry: &[u8]) -> Option<String> {
    if entry.get(17).is_some_and(|&b| b < 0x20) {
        decode_ascii_callsign_slice(entry.get(18..26)?)
    } else {
        decode_ascii_callsign_slice(entry.get(17..25)?)
    }
}

fn decode_entry_callsign(entry: &[u8]) -> Option<String> {
    decode_ascii_callsign_slice(entry.get(17..25)?)
}

fn decode_ascii_callsign_slice(slice: &[u8]) -> Option<String> {
    let start = usize::from(slice.first().is_some_and(|&b| b < 0x20));
    let sub = slice.get(start..)?;
    let mut end = 0usize;
    while let Some(&b) = sub.get(end) {
        if b == 0 {
            break;
        }
        end = end.wrapping_add(1);
    }
    let until_nul = sub.get(..end)?;
    let trimmed_str = core::str::from_utf8(until_nul).ok()?.trim();
    if trimmed_str.is_empty()
        || trimmed_str
            .bytes()
            .any(|b| !b.is_ascii_graphic() && b != b' ')
    {
        return None;
    }
    Some(trimmed_str.to_owned())
}

fn i16_le(bytes: &[u8], offset: usize) -> Option<i16> {
    let b0 = *bytes.get(offset)?;
    let b1 = *bytes.get(offset.saturating_add(1))?;
    Some(i16::from_le_bytes([b0, b1]))
}

fn i24_le(bytes: &[u8], offset: usize) -> Option<i32> {
    let b0 = i32::from(*bytes.get(offset)?);
    let b1 = i32::from(*bytes.get(offset.saturating_add(1))?) << 8;
    let b2 = i32::from(*bytes.get(offset.saturating_add(2))?) << 16;
    let mut val = b0 | b1 | b2;
    if (val & 0x0080_0000) != 0 {
        val |= -16_777_216; // sign-extend 24-bit
    }
    Some(val)
}

fn u32_le(bytes: &[u8], offset: usize) -> Option<u32> {
    let b0 = *bytes.get(offset)?;
    let b1 = *bytes.get(offset.saturating_add(1))?;
    let b2 = *bytes.get(offset.saturating_add(2))?;
    let b3 = *bytes.get(offset.saturating_add(3))?;
    Some(u32::from_le_bytes([b0, b1, b2, b3]))
}
