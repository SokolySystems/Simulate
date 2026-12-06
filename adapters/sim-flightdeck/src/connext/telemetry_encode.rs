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
        "GPGGA,{ts}.00,{lat_str},{lat_h},{lon_str},{lon_h},1,{sats:02},0.9,{altitude_msl_m:.2},M,0.0,M,,"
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
        "GPRMC,{ts}.00,A,{lat_str},{lat_h},{lon_str},{lon_h},{spd:.2},{trk:.2},021226,{var_abs:.1},{var_hemi},A"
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
    push_ownship_identity_slot(
        &mut body,
        ownship_address,
        ownship_lat_deg,
        ownship_lon_deg,
        ownship_alt_ft,
        ownship_callsign,
    );
    for t in targets {
        push_traffic_target_slot(&mut body, t);
    }
    encode_data_record(DATA_KIND, 0x02, 0x30, 0x0000, &body)
}

fn push_ownship_identity_slot(
    out: &mut Vec<u8>,
    address: u32,
    lat_deg: f64,
    lon_deg: f64,
    alt_ft: i32,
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
    write_lat_lon_alt(entry, lat_deg, lon_deg, Some(alt_ft), 0x80);
    if let (Some(cs), Some(cs_slot)) = (callsign, entry.get_mut(17..25)) {
        cs_slot.fill(b' ');
        for (dst, src) in cs_slot.iter_mut().zip(cs.bytes()) {
            *dst = src.to_ascii_uppercase();
        }
    }
}

fn push_traffic_target_slot(out: &mut Vec<u8>, target: &Gdl90ParticipantReport) {
    let start = out.len();
    out.resize(start.saturating_add(31), 0);
    let Some(entry) = out.get_mut(start..start.saturating_add(31)) else {
        return;
    };
    let addr_type: u8 = match target.namespace {
        world::surveillance::AddressNamespace::Icao => 0,
        world::surveillance::AddressNamespace::AdsbNonIcao
        | world::surveillance::AddressNamespace::SelfAssigned => 1,
        world::surveillance::AddressNamespace::TisbTrackFile
        | world::surveillance::AddressNamespace::TisbModeATrackFile => 3,
        world::surveillance::AddressNamespace::SurfaceVehicle => 4,
        _ => 5,
    };
    let alert_bit = if target.traffic_alert { 0x10 } else { 0x00 };
    if let Some(b0) = entry.get_mut(0) {
        *b0 = (addr_type & 0x0f) | alert_bit;
    }
    let addr = (target.address & 0x00ff_ffff).to_le_bytes();
    if let (Some(dst), Some(src)) = (entry.get_mut(1..4), addr.get(0..3)) {
        dst.copy_from_slice(src);
    }
    let misc_flags = (if target.airborne { 0x80 } else { 0x00 })
        | (if target.track_or_heading_deg.is_some() {
            0x10
        } else {
            0x00
        });
    write_lat_lon_alt(
        entry,
        target.latitude_deg,
        target.longitude_deg,
        target.pressure_altitude_ft,
        misc_flags,
    );
    write_velocity_track_category(entry, target);
}

fn write_lat_lon_alt(
    entry: &mut [u8],
    lat_deg: f64,
    lon_deg: f64,
    alt_ft: Option<i32>,
    misc_flags: u8,
) {
    let lat_raw = ((lat_deg / 180.0) * 8_388_608.0).round() as i32;
    let lon_raw = ((lon_deg / 180.0) * 8_388_608.0).round() as i32;
    if let Some(dst) = entry.get_mut(4..7) {
        dst.copy_from_slice(lat_raw.to_le_bytes().get(0..3).unwrap_or(&[0; 3]));
    }
    if let Some(dst) = entry.get_mut(7..10) {
        dst.copy_from_slice(lon_raw.to_le_bytes().get(0..3).unwrap_or(&[0; 3]));
    }
    let raw_alt = alt_ft
        .and_then(|ft| u16::try_from(((ft + 1_000) / 25).clamp(1, 0x0FFE)).ok())
        .unwrap_or(0);
    if let Some(b10) = entry.get_mut(10) {
        *b10 = (raw_alt & 0x00ff) as u8;
    }
    if let Some(b11) = entry.get_mut(11) {
        *b11 = (((raw_alt >> 8) & 0x0f) as u8) | (misc_flags & 0xf0);
    }
}

fn write_velocity_track_category(entry: &mut [u8], target: &Gdl90ParticipantReport) {
    let raw_gs: u16 = target
        .horizontal_speed_kt
        .map(|kt| kt.round().clamp(0.0, 1_200.0) as u16)
        .unwrap_or(0x0FFF);
    let raw_vs: u16 = target
        .vertical_speed_fpm
        .map(|fpm| ((fpm / 64.0).round().clamp(-2047.0, 2047.0) as i16 as u16) & 0x0FFF)
        .unwrap_or(0x0800);
    if let Some(b13) = entry.get_mut(13) {
        *b13 = (raw_gs & 0x00ff) as u8;
    }
    if let Some(b14) = entry.get_mut(14) {
        *b14 = (((raw_gs >> 8) & 0x0f) as u8) | (((raw_vs & 0x0f) as u8) << 4);
    }
    if let Some(b15) = entry.get_mut(15) {
        *b15 = ((raw_vs >> 4) & 0xff) as u8;
    }
    if let Some(b16) = entry.get_mut(16) {
        *b16 = target
            .track_or_heading_deg
            .map(|deg| ((deg.rem_euclid(360.0) / 360.0) * 256.0).round() as u8)
            .unwrap_or(0);
    }
    if let Some(b17) = entry.get_mut(17) {
        *b17 = encode_emitter_category(target.emitter_category);
    }
    if let (Some(cs), Some(cs_slot)) = (target.callsign.as_deref(), entry.get_mut(18..26)) {
        cs_slot.fill(b' ');
        for (dst, src) in cs_slot.iter_mut().zip(cs.bytes()) {
            *dst = src.to_ascii_uppercase();
        }
    }
}

const fn encode_emitter_category(cat: Option<world::surveillance::EmitterCategory>) -> u8 {
    use world::surveillance::EmitterCategory;
    match cat {
        Some(EmitterCategory::LightAircraft) => 1,
        Some(EmitterCategory::SmallAircraft) => 2,
        Some(EmitterCategory::LargeAircraft) => 3,
        Some(EmitterCategory::HighVortexAircraft) => 4,
        Some(EmitterCategory::HeavyAircraft) => 5,
        Some(EmitterCategory::HighPerformanceAircraft) => 6,
        Some(EmitterCategory::Rotorcraft) => 7,
        Some(EmitterCategory::Glider) => 9,
        Some(EmitterCategory::LighterThanAir) => 10,
        Some(EmitterCategory::Parachutist) => 11,
        Some(EmitterCategory::Ultralight) => 12,
        Some(EmitterCategory::UncrewedAircraft) => 14,
        Some(EmitterCategory::SpaceVehicle) => 15,
        Some(EmitterCategory::SurfaceEmergencyVehicle) => 17,
        Some(EmitterCategory::SurfaceServiceVehicle) => 18,
        Some(EmitterCategory::PointObstacle) => 19,
        _ => 1,
    }
}

fn format_nmea_lat(latitude_deg: f64) -> (String, char) {
    let hemi = if latitude_deg < 0.0 { 'S' } else { 'N' };
    let abs = latitude_deg.abs().min(90.0);
    let deg = abs.floor() as u32;
    let min = (abs - f64::from(deg)) * 60.0;
    (format!("{deg:02}{min:08.5}"), hemi)
}

fn format_nmea_lon(longitude_deg: f64) -> (String, char) {
    let hemi = if longitude_deg < 0.0 { 'W' } else { 'E' };
    let abs = longitude_deg.abs().min(180.0);
    let deg = abs.floor() as u32;
    let min = (abs - f64::from(deg)) * 60.0;
    (format!("{deg:03}{min:08.5}"), hemi)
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
