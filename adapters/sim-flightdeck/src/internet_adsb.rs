//! Pure-Rust parser for community/internet ADS-B `readsb` v2 JSON feeds (`adsb.lol`,
//! `airplanes.live`, `adsb.fi`) into [`world::surveillance::TrafficObservation`] records.
//!
//! Avoids pulling external reflection dependencies while safely decoding `"ac": [ { ... } ]`
//! payloads into `SourceRef(30, _, DeliveryPath::NetworkProvider)` observations for multi-source
//! fusion alongside local GDL-90 radios and installed Garmin Connext panels.

use world::surveillance::{
    AddressNamespace, AirGroundState, Callsign, DeliveryPath, EmitterCategory, FieldQuality,
    ObservationOrigin, ObservationTime, PositionObservation, SourceRef, TrackKey,
    TrafficObservation, VelocityObservation, VerticalRateSource, Wgs84Position,
};

/// Runtime source ID assigned to Internet ADS-B network aggregator feeds inside `world::surveillance`.
pub const INTERNET_ADSB_SOURCE_ID: u32 = 30;

#[derive(Default)]
struct RawJsonAircraft {
    hex: Option<String>,
    flight: Option<String>,
    msg_type: Option<String>,
    category: Option<String>,
    lat: Option<f64>,
    lon: Option<f64>,
    alt_baro_ft: Option<i32>,
    alt_geom_ft: Option<i32>,
    on_ground: bool,
    gs_kt: Option<f64>,
    track_deg: Option<f64>,
    true_heading_deg: Option<f64>,
    vert_rate_fpm: Option<i32>,
    nic: Option<u8>,
    nac_p: Option<u8>,
    sil: Option<u8>,
    seen_pos_s: Option<f64>,
}

/// Parses a `readsb` v2 JSON payload (`{"ac":[...]}` or bare `[...]`) received at `now_ms`
/// into normalized [`TrafficObservation`] records.
#[must_use]
pub fn parse_internet_adsb_observations(
    json_bytes: &[u8],
    epoch: u32,
    now_ms: u64,
) -> Vec<TrafficObservation> {
    let Ok(text) = core::str::from_utf8(json_bytes) else {
        return Vec::new();
    };
    let array_slice = find_aircraft_array(text).unwrap_or(text);
    let objects = split_top_level_objects(array_slice);
    let now_us = now_ms.saturating_mul(1_000);
    let source = SourceRef::new(
        INTERNET_ADSB_SOURCE_ID,
        epoch,
        DeliveryPath::NetworkProvider,
    );

    let mut out = Vec::with_capacity(objects.len().min(512));
    for obj_str in objects.into_iter().take(512) {
        let raw = parse_aircraft_object(obj_str);
        if let Some(obs) = build_observation(raw, source, now_us) {
            out.push(obs);
        }
    }
    out
}

fn build_observation(
    raw: RawJsonAircraft,
    source: SourceRef,
    now_us: u64,
) -> Option<TrafficObservation> {
    let hex_str = raw.hex.as_deref()?.trim();
    let (non_icao_tilde, clean_hex) = match hex_str.strip_prefix('~') {
        Some(rest) => (true, rest.trim()),
        None => (false, hex_str),
    };
    if clean_hex.is_empty()
        || clean_hex.len() > 6
        || !clean_hex.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return None;
    }
    let address = u32::from_str_radix(clean_hex, 16).ok()? & 0x00FF_FFFF;
    let lat = raw
        .lat
        .filter(|v| v.is_finite() && (-90.0..=90.0).contains(v))?;
    let lon = raw
        .lon
        .filter(|v| v.is_finite() && (-180.0..=180.0).contains(v))?;

    let (namespace, origin) =
        classify_namespace_and_origin(raw.msg_type.as_deref(), non_icao_tilde);
    let obs_time = match raw.seen_pos_s.filter(|s| s.is_finite() && *s >= 0.0) {
        Some(seen_s) => {
            let age_us = (seen_s.min(55.0) * 1_000_000.0) as u64;
            ObservationTime::mapped(now_us, now_us.saturating_sub(age_us), 500_000)
        }
        None => ObservationTime::unknown_source_time(now_us),
    };

    let mut obs =
        TrafficObservation::new(obs_time, source, origin, TrackKey::new(namespace, address));
    obs.position = Some(PositionObservation::Decoded(Wgs84Position {
        latitude_deg: lat,
        longitude_deg: lon,
    }));
    obs.pressure_altitude_ft = raw.alt_baro_ft;
    obs.geometric_altitude_ft = raw.alt_geom_ft;
    obs.air_ground = Some(if raw.on_ground {
        AirGroundState::Ground
    } else {
        AirGroundState::Airborne
    });
    obs.callsign = raw.flight.as_deref().and_then(clean_callsign);
    obs.emitter_category = raw.category.as_deref().and_then(parse_emitter_category);
    obs.velocity = build_velocity(&raw);
    obs.quality = FieldQuality::new(
        raw.nic.filter(|&v| v <= 11),
        raw.nac_p.filter(|&v| v <= 11),
        None,
        raw.sil.filter(|&v| v <= 3),
    );
    Some(obs)
}

fn classify_namespace_and_origin(
    msg_type: Option<&str>,
    non_icao_tilde: bool,
) -> (AddressNamespace, ObservationOrigin) {
    let kind = msg_type.unwrap_or("adsb_icao");
    // Community `readsb` JSON endpoints (`adsb.lol`, `airplanes.live`) aggregate unauthenticated
    // volunteer feeders without per-sensor clock attestation (`ProviderFused`), ranking below
    // onboard local receivers (`AdsbDirect` / `Tisb`) and installed Garmin panels (`PanelFused`)
    // when fresh while still enriching missing callsign/category/velocity fields and taking over
    // beyond line-of-sight.
    let origin = ObservationOrigin::ProviderFused;
    let ns = if kind == "tisb_trackfile" {
        AddressNamespace::TisbTrackFile
    } else if kind == "adsb_icao_nt" {
        AddressNamespace::SelfAssigned
    } else if non_icao_tilde || kind.ends_with("_other") {
        AddressNamespace::AdsbNonIcao
    } else {
        AddressNamespace::Icao
    };
    (ns, origin)
}

fn build_velocity(raw: &RawJsonAircraft) -> Option<VelocityObservation> {
    let gs = raw.gs_kt.filter(|v| v.is_finite() && *v >= 0.0);
    let trk = raw
        .track_deg
        .or(raw.true_heading_deg)
        .filter(|v| v.is_finite())
        .map(|v| v.rem_euclid(360.0));
    if gs.is_none() && trk.is_none() && raw.vert_rate_fpm.is_none() {
        return None;
    }
    let mut vel = VelocityObservation::default();
    vel.ground_speed_kt = gs;
    vel.track_angle_deg_true = trk;
    vel.vertical_rate_fpm = raw.vert_rate_fpm;
    if raw.vert_rate_fpm.is_some() {
        vel.vertical_rate_source = Some(VerticalRateSource::Barometric);
    }
    Some(vel)
}

fn parse_emitter_category(cat: &str) -> Option<EmitterCategory> {
    match cat.trim() {
        "A1" => Some(EmitterCategory::LightAircraft),
        "A2" => Some(EmitterCategory::SmallAircraft),
        "A3" => Some(EmitterCategory::LargeAircraft),
        "A4" => Some(EmitterCategory::HighVortexAircraft),
        "A5" => Some(EmitterCategory::HeavyAircraft),
        "A6" => Some(EmitterCategory::HighPerformanceAircraft),
        "A7" => Some(EmitterCategory::Rotorcraft),
        "B1" => Some(EmitterCategory::Glider),
        "B2" => Some(EmitterCategory::LighterThanAir),
        "B3" => Some(EmitterCategory::Parachutist),
        "B4" => Some(EmitterCategory::Ultralight),
        "B6" => Some(EmitterCategory::UncrewedAircraft),
        "B7" => Some(EmitterCategory::SpaceVehicle),
        "C1" => Some(EmitterCategory::SurfaceEmergencyVehicle),
        "C2" => Some(EmitterCategory::SurfaceServiceVehicle),
        "C3" => Some(EmitterCategory::PointObstacle),
        _ => None,
    }
}

fn clean_callsign(raw: &str) -> Option<Callsign> {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(8)
        .collect();
    (!cleaned.is_empty()).then(|| Callsign::new(cleaned))
}

fn find_aircraft_array(text: &str) -> Option<&str> {
    for needle in ["\"ac\"", "\"aircraft\""] {
        if let Some(pos) = text.find(needle) {
            let after = text.get(pos.saturating_add(needle.len())..)?;
            let bracket = after.find('[')?;
            return after.get(bracket..);
        }
    }
    None
}

fn split_top_level_objects(array_text: &str) -> Vec<&str> {
    let bytes = array_text.as_bytes();
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut obj_start: Option<usize> = None;
    let mut in_str = false;
    let mut escaped = false;
    let mut idx = 0usize;

    while let Some(&b) = bytes.get(idx) {
        if in_str {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_str = false;
            }
        } else {
            match b {
                b'"' => in_str = true,
                b'{' => {
                    if depth == 0 {
                        obj_start = Some(idx);
                    }
                    depth = depth.saturating_add(1);
                }
                b'}' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0
                        && let Some(start) = obj_start.take()
                        && let Some(slice) = array_text.get(start..=idx)
                    {
                        out.push(slice);
                    }
                }
                b']' if depth == 0 && !out.is_empty() => break,
                _ => {}
            }
        }
        idx = idx.wrapping_add(1);
    }
    out
}

fn parse_aircraft_object(obj: &str) -> RawJsonAircraft {
    let mut ac = RawJsonAircraft::default();
    let inner = obj
        .trim()
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .unwrap_or(obj);
    let bytes = inner.as_bytes();
    let mut idx = 0usize;

    while idx < bytes.len() {
        idx = skip_ws_and_commas(bytes, idx);
        let Some((key, after_key)) = read_json_string(inner, idx) else {
            break;
        };
        idx = skip_ws(bytes, after_key);
        if bytes.get(idx) != Some(&b':') {
            break;
        }
        idx = skip_ws(bytes, idx.wrapping_add(1));
        let (val_raw, next_idx, was_str) = read_json_value(inner, idx);
        apply_field(&mut ac, key, val_raw, was_str);
        idx = next_idx;
    }
    ac
}

fn apply_field(ac: &mut RawJsonAircraft, key: &str, val: &str, was_str: bool) {
    match key {
        "hex" | "icao" => ac.hex = Some(val.to_owned()),
        "flight" | "callsign" | "r" => {
            if ac.flight.is_none() && !val.trim().is_empty() {
                ac.flight = Some(val.to_owned());
            }
        }
        "type" => ac.msg_type = Some(val.to_owned()),
        "category" => ac.category = Some(val.to_owned()),
        "lat" => ac.lat = val.parse().ok(),
        "lon" => ac.lon = val.parse().ok(),
        "alt_baro" => {
            if was_str && val.trim().eq_ignore_ascii_case("ground") {
                ac.on_ground = true;
                ac.alt_baro_ft = Some(0);
            } else if let Ok(ft) = val.parse::<f64>() {
                ac.alt_baro_ft = Some(ft.round() as i32);
            }
        }
        "alt_geom" => {
            if let Ok(ft) = val.parse::<f64>() {
                ac.alt_geom_ft = Some(ft.round() as i32);
            }
        }
        "ground" => {
            if val == "true" || val == "1" {
                ac.on_ground = true;
            }
        }
        "gs" => ac.gs_kt = val.parse().ok(),
        "track" => ac.track_deg = val.parse().ok(),
        "true_heading" => ac.true_heading_deg = val.parse().ok(),
        "baro_rate" | "geom_rate" => {
            if ac.vert_rate_fpm.is_none()
                && let Ok(fpm) = val.parse::<f64>()
            {
                ac.vert_rate_fpm = Some(fpm.round() as i32);
            }
        }
        "nic" => ac.nic = val.parse().ok(),
        "nac_p" => ac.nac_p = val.parse().ok(),
        "sil" => ac.sil = val.parse().ok(),
        "seen_pos" => ac.seen_pos_s = val.parse().ok(),
        _ => {}
    }
}

fn skip_ws(bytes: &[u8], mut idx: usize) -> usize {
    while let Some(&b) = bytes.get(idx) {
        if b.is_ascii_whitespace() {
            idx = idx.wrapping_add(1);
        } else {
            break;
        }
    }
    idx
}

fn skip_ws_and_commas(bytes: &[u8], mut idx: usize) -> usize {
    while let Some(&b) = bytes.get(idx) {
        if b.is_ascii_whitespace() || b == b',' {
            idx = idx.wrapping_add(1);
        } else {
            break;
        }
    }
    idx
}

fn read_json_string(text: &str, start: usize) -> Option<(&str, usize)> {
    let bytes = text.as_bytes();
    if bytes.get(start) != Some(&b'"') {
        return None;
    }
    let content_start = start.wrapping_add(1);
    let mut idx = content_start;
    let mut escaped = false;
    while let Some(&b) = bytes.get(idx) {
        if escaped {
            escaped = false;
        } else if b == b'\\' {
            escaped = true;
        } else if b == b'"' {
            return Some((text.get(content_start..idx)?, idx.wrapping_add(1)));
        }
        idx = idx.wrapping_add(1);
    }
    None
}

fn read_json_value(text: &str, start: usize) -> (&str, usize, bool) {
    if let Some((s, next)) = read_json_string(text, start) {
        return (s, next, true);
    }
    let bytes = text.as_bytes();
    let mut idx = start;
    let mut depth = 0i32;
    let mut in_str = false;
    let mut escaped = false;
    while let Some(&b) = bytes.get(idx) {
        if in_str {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_str = false;
            }
        } else {
            match b {
                b'"' => in_str = true,
                b'[' | b'{' => depth = depth.saturating_add(1),
                b']' | b'}' => {
                    if depth == 0 {
                        break;
                    }
                    depth = depth.saturating_sub(1);
                }
                b',' if depth == 0 => break,
                _ => {}
            }
        }
        idx = idx.wrapping_add(1);
    }
    let raw = text.get(start..idx).map_or("", str::trim);
    (raw, idx, false)
}
