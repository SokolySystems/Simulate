//! Device-side Connext telemetry wire encoders (`svc 0x10`, `0x20`, `0x22`, `0x30`).

use super::{DATA_KIND, encode_data_record};
use crate::gdl90::Gdl90ParticipantReport;

/// Encodes panel device identification strings (`svc 0x10`, `src 0x00`).
#[must_use]
pub fn encode_device_info_record(
    firmware: &str,
    serial: &str,
    model: &str,
    part_number: &str,
) -> Vec<u8> {
    let mut body = vec![0xf0, 0x0a];
    for field in [firmware, serial, model, part_number] {
        body.extend_from_slice(field.as_bytes());
        body.push(0);
    }
    encode_data_record(DATA_KIND, 0x00, 0x10, 0x0000, &body)
}

/// Encodes a `$GPGGA` GNSS position sentence into a Connext `svc 0x20` record.
#[must_use]
pub fn encode_nmea_gga_record(
    latitude_deg: f64,
    longitude_deg: f64,
    altitude_msl_m: f64,
    satellites: u8,
    utc_seconds: u32,
) -> Vec<u8> {
    let (lat_str, lat_h) = format_nmea_lat(latitude_deg);
    let (lon_str, lon_h) = format_nmea_lon(longitude_deg);
    let ts = format_utc_hhmmss(utc_seconds);
    let sats = satellites.min(99);
    let core = format!(
        "GPGGA,{ts}.00,{lat_str},{lat_h},{lon_str},{lon_h},1,{sats:02},0.9,{altitude_msl_m:.1},M,0.0,M,,"
    );
    let sentence = format_nmea_sentence(&core);
    encode_data_record(DATA_KIND, 0x00, 0x20, 0x0000, sentence.as_bytes())
}

/// Encodes a `$GPRMC` ground vector sentence into a Connext `svc 0x20` record.
#[must_use]
pub fn encode_nmea_rmc_record(
    latitude_deg: f64,
    longitude_deg: f64,
    ground_speed_kt: f64,
    track_true_deg: f64,
    mag_var_east_deg: f64,
    utc_seconds: u32,
) -> Vec<u8> {
    let (lat_str, lat_h) = format_nmea_lat(latitude_deg);
    let (lon_str, lon_h) = format_nmea_lon(longitude_deg);
    let ts = format_utc_hhmmss(utc_seconds);
    let spd = ground_speed_kt.max(0.0);
    let trk = track_true_deg.rem_euclid(360.0);
    let var_abs = mag_var_east_deg.abs();
    let var_hemi = if mag_var_east_deg >= 0.0 { 'E' } else { 'W' };
    let core = format!(
        "GPRMC,{ts}.00,A,{lat_str},{lat_h},{lon_str},{lon_h},{spd:.1},{trk:.1},021226,{var_abs:.1},{var_hemi},A"
    );
    let sentence = format_nmea_sentence(&core);
    encode_data_record(DATA_KIND, 0x00, 0x20, 0x0000, sentence.as_bytes())
}

/// Encodes a barometric pressure altitude record (`svc 0x22`, `sub 0x0000`) in feet.
#[must_use]
pub fn encode_pressure_altitude_record(pressure_altitude_ft: f32) -> Vec<u8> {
    encode_data_record(
        DATA_KIND,
        0x00,
        0x22,
        0x0000,
        &pressure_altitude_ft.to_le_bytes(),
    )
}

/// Encodes ownship identity (`slot 0`) and traffic entries into a Connext `svc 0x30` record.
#[must_use]
pub fn encode_traffic_record(
    ownship_address: u32,
    ownship_callsign: Option<&str>,
    ownship_lat_deg: f64,
    ownship_lon_deg: f64,
    ownship_alt_ft: i32,
    targets: &[Gdl90ParticipantReport],
) -> Vec<u8> {
    let mut body = Vec::with_capacity(1 + 31 * targets.len().saturating_add(1));
    body.push(0x00);
    push_traffic_slot(
        &mut body,
        ownship_address,
        ownship_lat_deg,
        ownship_lon_deg,
        Some(ownship_alt_ft),
        ownship_callsign,
    );
    for t in targets {
        push_traffic_slot(
            &mut body,
            t.address,
            t.latitude_deg,
            t.longitude_deg,
            t.pressure_altitude_ft,
            t.callsign.as_deref(),
        );
    }
    encode_data_record(DATA_KIND, 0x02, 0x30, 0x0000, &body)
}

fn push_traffic_slot(
    out: &mut Vec<u8>,
    address: u32,
    lat_deg: f64,
    lon_deg: f64,
    alt_ft: Option<i32>,
    callsign: Option<&str>,
) {
    let start = out.len();
    out.resize(start.saturating_add(31), 0);
    let Some(entry) = out.get_mut(start..start.saturating_add(31)) else {
        return;
    };
    let addr = address & 0x00ff_ffff;
    if let Some(dst) = entry.get_mut(0..4) {
        dst.copy_from_slice(&addr.to_le_bytes());
    }
    let lat_raw = ((lat_deg / 180.0) * 8_388_608.0).round() as i32;
    let lon_raw = ((lon_deg / 180.0) * 8_388_608.0).round() as i32;
    if let Some(dst) = entry.get_mut(4..7) {
        let le = lat_raw.to_le_bytes();
        dst.copy_from_slice(le.get(0..3).unwrap_or(&[0; 3]));
    }
    if let Some(dst) = entry.get_mut(7..10) {
        let le = lon_raw.to_le_bytes();
        dst.copy_from_slice(le.get(0..3).unwrap_or(&[0; 3]));
    }
    let raw_alt = alt_ft
        .and_then(|ft| u16::try_from(((ft + 1_000) / 25).clamp(1, 0x0FFE)).ok())
        .unwrap_or(0);
    if let Some(b10) = entry.get_mut(10) {
        *b10 = (raw_alt & 0x00ff) as u8;
    }
    if let Some(b11) = entry.get_mut(11) {
        *b11 = (((raw_alt >> 8) & 0x0f) as u8) | 0x80;
    }
    if let (Some(cs), Some(cs_slot)) = (callsign, entry.get_mut(17..25)) {
        cs_slot.fill(b' ');
        for (dst, src) in cs_slot.iter_mut().zip(cs.bytes()) {
            *dst = src.to_ascii_uppercase();
        }
    }
}

fn format_nmea_lat(latitude_deg: f64) -> (String, char) {
    let hemi = if latitude_deg < 0.0 { 'S' } else { 'N' };
    let abs = latitude_deg.abs().min(90.0);
    let deg = abs.floor() as u32;
    let min = (abs - f64::from(deg)) * 60.0;
    (format!("{deg:02}{min:07.4}"), hemi)
}

fn format_nmea_lon(longitude_deg: f64) -> (String, char) {
    let hemi = if longitude_deg < 0.0 { 'W' } else { 'E' };
    let abs = longitude_deg.abs().min(180.0);
    let deg = abs.floor() as u32;
    let min = (abs - f64::from(deg)) * 60.0;
    (format!("{deg:03}{min:07.4}"), hemi)
}

fn format_utc_hhmmss(utc_seconds: u32) -> String {
    let s = utc_seconds % 86_400;
    let hh = s / 3_600;
    let mm = (s % 3_600) / 60;
    let ss = s % 60;
    format!("{hh:02}{mm:02}{ss:02}")
}

fn format_nmea_sentence(core: &str) -> String {
    let checksum = core.bytes().fold(0u8, |acc, b| acc ^ b);
    format!("${core}*{checksum:02X}\r\n")
}
