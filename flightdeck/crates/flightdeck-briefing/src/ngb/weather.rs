//! TFR, SIGMET/AIRMET/G-AIRMET weather advisory, PIREP, METAR, and TAF parsers.

use super::geometry::{
    centroid, decode_html_entities, parse_altitude, parse_effective, parse_geometry, parse_passing,
    truncated,
};
use crate::models::{BriefingAttentionItem, BriefingHazardCategory, BriefingSeverity};
use serde_json::Value;

/// Parses the `tfr` section into `.warning` `BriefingAttentionItem`s.
pub fn parse_tfrs(section: Option<&Value>, emit: &mut dyn FnMut(BriefingAttentionItem)) {
    let Some(map) = section.and_then(Value::as_object) else {
        return;
    };
    if map.get("isEmpty").and_then(Value::as_bool) == Some(true) {
        return;
    }
    let Some(list) = map
        .get("temporaryFlightRestrictionList")
        .and_then(Value::as_array)
    else {
        return;
    };
    for (idx, raw) in list.iter().enumerate() {
        let record = raw.get("notamRecord");
        let geom = parse_geometry(raw.get("geometry"))
            .or_else(|| parse_geometry(record.and_then(|r| r.get("geometry"))));
        let center = centroid(geom.as_ref());
        let num_display = idx.wrapping_add(1);
        let number = record
            .and_then(|r| r.get("notamNumber"))
            .and_then(Value::as_str)
            .or_else(|| raw.get("notamNumber").and_then(Value::as_str))
            .or_else(|| raw.get("notamId").and_then(Value::as_str))
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| format!("TFR #{num_display}"));
        let plain = decode_html_entities(
            record
                .and_then(|r| r.get("notamTextPlainText").and_then(Value::as_str))
                .or_else(|| record.and_then(|r| r.get("plainText").and_then(Value::as_str)))
                .or_else(|| raw.get("plainText").and_then(Value::as_str))
                .or_else(|| raw.get("text").and_then(Value::as_str))
                .unwrap_or("Temporary Flight Restriction"),
        );
        let encoded = decode_html_entities(
            record
                .and_then(|r| r.get("encodedText").and_then(Value::as_str))
                .or_else(|| raw.get("encodedText").and_then(Value::as_str))
                .unwrap_or(&plain),
        );
        let altitude = parse_altitude(
            raw.get("altitudeRange")
                .or_else(|| record?.get("altitudeRange")),
        );
        emit(BriefingAttentionItem {
            id: format!("tfr-{idx}-{number}"),
            category: BriefingHazardCategory::Tfr,
            severity: BriefingSeverity::Warning,
            code: number.clone(),
            title: format!("TFR {number}"),
            summary: truncated(&plain, 180),
            encoded_text: encoded,
            plain_text: plain,
            flight_category: None,
            latitude_deg: center.map(|c| c.0),
            longitude_deg: center.map(|c| c.1),
            geometry: geom,
            altitude_label: altitude.as_ref().map(crate::BriefingAltitudeRange::label),
            notam_keyword: None,
            sections: vec!["tfr".to_owned()],
            altitude,
            passing: parse_passing(raw),
            effective: parse_effective(record.or(Some(raw))),
        });
    }
}

/// Parses SIGMET / AIRMET / G-AIRMET / CWA / Flow Control advisories.
pub fn parse_weather_advisories(
    ngb: &serde_json::Map<String, Value>,
    emit: &mut dyn FnMut(BriefingAttentionItem),
) {
    let keys: [(&str, &str, BriefingSeverity); 21] = [
        ("wst", "Convective SIGMET", BriefingSeverity::Warning),
        ("sevwx", "Severe Weather", BriefingSeverity::Warning),
        (
            "volcanicAshAdvisory",
            "Volcanic Ash Advisory",
            BriefingSeverity::Warning,
        ),
        ("nhcbulletin", "NHC Bulletin", BriefingSeverity::Warning),
        ("flowControl", "Flow Control", BriefingSeverity::Caution),
        ("ws", "SIGMET", BriefingSeverity::Warning),
        ("cwa", "Center Weather Advisory", BriefingSeverity::Caution),
        ("gicing", "G-AIRMET Icing", BriefingSeverity::Caution),
        ("gifr", "G-AIRMET IFR", BriefingSeverity::Caution),
        ("gturblo", "G-AIRMET Low Turb", BriefingSeverity::Caution),
        ("gturbhigh", "G-AIRMET High Turb", BriefingSeverity::Caution),
        ("gmtnobscn", "G-AIRMET Mtn Obscn", BriefingSeverity::Caution),
        ("gllws", "G-AIRMET LLWS", BriefingSeverity::Caution),
        (
            "gwindsgt30",
            "G-AIRMET Surface Winds >30kt",
            BriefingSeverity::Caution,
        ),
        ("icing", "AIRMET Icing", BriefingSeverity::Caution),
        ("ifr", "AIRMET IFR", BriefingSeverity::Caution),
        ("turbolo", "AIRMET Low Turb", BriefingSeverity::Caution),
        ("turbohigh", "AIRMET High Turb", BriefingSeverity::Caution),
        ("mtnobscn", "AIRMET Mtn Obscn", BriefingSeverity::Caution),
        ("llws", "AIRMET LLWS", BriefingSeverity::Caution),
        (
            "windsgt30",
            "AIRMET Surface Winds >30kt",
            BriefingSeverity::Caution,
        ),
    ];

    for (section_key, label, severity) in keys {
        let Some(raw_val) = ngb.get(section_key) else {
            continue;
        };
        let containers: Vec<&serde_json::Map<String, Value>> =
            if let Some(obj) = raw_val.as_object() {
                vec![obj]
            } else if let Some(arr) = raw_val.as_array() {
                arr.iter()
                    .filter_map(|v| v.get("airmets").and_then(Value::as_object))
                    .collect()
            } else {
                continue;
            };
        emit_advisory_containers(section_key, label, severity, &containers, emit);
    }
}

fn emit_advisory_containers(
    section_key: &str,
    label: &str,
    severity: BriefingSeverity,
    containers: &[&serde_json::Map<String, Value>],
    emit: &mut dyn FnMut(BriefingAttentionItem),
) {
    let mut running_idx: usize = 0;
    for section in containers {
        if section.get("isEmpty").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let mut sorted_keys: Vec<&String> = section.keys().collect();
        sorted_keys.sort();
        for key in sorted_keys {
            let Some(list) = section.get(key).and_then(Value::as_array) else {
                continue;
            };
            for entry in list {
                let idx = running_idx;
                running_idx = running_idx.wrapping_add(1);
                let geom = parse_geometry(entry.get("geometry"));
                let center = centroid(geom.as_ref());
                let text = extract_advisory_text(entry);
                let altitude = parse_altitude(entry.get("altitudeRange"));
                let code = entry
                    .get("series")
                    .and_then(Value::as_str)
                    .or_else(|| entry.get("id").and_then(Value::as_str))
                    .or_else(|| entry.get("hazard").and_then(Value::as_str))
                    .map(ToOwned::to_owned)
                    .unwrap_or_else(|| section_key.to_ascii_uppercase());
                let summary_src = if text.is_empty() { label } else { &text };
                emit(BriefingAttentionItem {
                    id: format!("wx-{section_key}-{code}-{idx}"),
                    category: BriefingHazardCategory::WeatherAdvisory,
                    severity,
                    code: code.clone(),
                    title: format!("{label} {code}"),
                    summary: truncated(summary_src, 170),
                    encoded_text: text.clone(),
                    plain_text: text,
                    flight_category: None,
                    latitude_deg: center.map(|c| c.0),
                    longitude_deg: center.map(|c| c.1),
                    geometry: geom,
                    altitude_label: altitude.as_ref().map(crate::BriefingAltitudeRange::label),
                    notam_keyword: None,
                    sections: vec![section_key.to_owned()],
                    altitude,
                    passing: parse_passing(entry),
                    effective: parse_effective(entry.get("ngbSummarizationInformation")),
                });
            }
        }
    }
}

fn extract_advisory_text(entry: &Value) -> String {
    if let Some(text_obj) = entry.get("text").and_then(Value::as_object) {
        let raw = text_obj
            .get("plainText")
            .and_then(Value::as_str)
            .or_else(|| text_obj.get("encodedText").and_then(Value::as_str))
            .unwrap_or("");
        if !raw.is_empty() {
            return decode_html_entities(raw);
        }
    }
    for key in [
        "plainText",
        "rawText",
        "encodedText",
        "text",
        "summary",
        "hazard",
    ] {
        if let Some(s) = entry.get(key).and_then(Value::as_str)
            && !s.trim().is_empty()
        {
            return decode_html_entities(s);
        }
    }
    String::new()
}

/// Parses `uua` (urgent PIREP -> `.warning`) and `pirep` (routine PIREP -> `.advisory`).
pub fn parse_pireps(
    section: Option<&Value>,
    is_urgent: bool,
    emit: &mut dyn FnMut(BriefingAttentionItem),
) {
    let Some(map) = section.and_then(Value::as_object) else {
        return;
    };
    if map.get("isEmpty").and_then(Value::as_bool) == Some(true) {
        return;
    }
    let mut keys: Vec<&String> = map.keys().collect();
    keys.sort();
    for key in keys {
        let Some(list) = map.get(key).and_then(Value::as_array) else {
            continue;
        };
        for (idx, entry) in list.iter().enumerate() {
            emit(build_pirep_item(entry, idx, is_urgent));
        }
    }
}

fn build_pirep_item(entry: &Value, idx: usize, is_urgent: bool) -> BriefingAttentionItem {
    let text_obj = entry.get("text").and_then(Value::as_object);
    let encoded = decode_html_entities(
        text_obj
            .and_then(|t| t.get("encodedText").and_then(Value::as_str))
            .or_else(|| entry.get("encodedText").and_then(Value::as_str))
            .unwrap_or(""),
    );
    let fallback_plain = if encoded.is_empty() {
        "Pilot Report"
    } else {
        &encoded
    };
    let plain_raw = decode_html_entities(
        text_obj
            .and_then(|t| t.get("plainText").and_then(Value::as_str))
            .or_else(|| entry.get("rawText").and_then(Value::as_str))
            .or_else(|| entry.get("plainText").and_then(Value::as_str))
            .or_else(|| entry.get("text").and_then(Value::as_str))
            .unwrap_or(fallback_plain),
    );
    let plain = strip_html_tags(&plain_raw);
    let geom = parse_geometry(entry.get("geometry"));
    let center = centroid(geom.as_ref());
    let code = entry
        .get("location")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned)
        .or_else(|| pirep_location(&encoded))
        .unwrap_or_else(|| (if is_urgent { "UUA" } else { "UA" }).to_owned());
    let tag = if is_urgent { "uua" } else { "ua" };
    BriefingAttentionItem {
        id: format!("pirep-{tag}-{idx}-{code}"),
        category: BriefingHazardCategory::Pirep,
        severity: if is_urgent {
            BriefingSeverity::Warning
        } else {
            BriefingSeverity::Advisory
        },
        code: code.clone(),
        title: if is_urgent {
            format!("Urgent PIREP ({code})")
        } else {
            format!("PIREP ({code})")
        },
        summary: truncated(&plain, 170),
        encoded_text: if encoded.is_empty() {
            plain.clone()
        } else {
            encoded
        },
        plain_text: plain,
        flight_category: None,
        latitude_deg: center.map(|c| c.0),
        longitude_deg: center.map(|c| c.1),
        geometry: geom,
        altitude_label: None,
        notam_keyword: None,
        sections: vec![(if is_urgent { "uua" } else { "pirep" }).to_owned()],
        altitude: None,
        passing: None,
        effective: None,
    }
}

/// `/OV ORD` or `/OV MAD250010` -> `Some("ORD")` / `Some("MAD")`.
#[must_use]
pub fn pirep_location(encoded: &str) -> Option<String> {
    let pos = encoded.find("/OV ")?;
    let after = encoded.get(pos.wrapping_add(4)..)?;
    let alnum: String = after
        .chars()
        .take_while(char::is_ascii_alphanumeric)
        .collect();
    let letters: String = alnum
        .chars()
        .take_while(char::is_ascii_alphabetic)
        .collect();
    (letters.len() >= 3).then_some(letters)
}

fn strip_html_tags(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut inside_tag = false;
    for ch in raw.chars() {
        match ch {
            '<' => inside_tag = true,
            '>' => inside_tag = false,
            _ if !inside_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

/// Parses `metar.metarSection[].metars[]`.
pub fn parse_metars(section: Option<&Value>, emit: &mut dyn FnMut(BriefingAttentionItem)) {
    let Some(map) = section.and_then(Value::as_object) else {
        return;
    };
    if map.get("isEmpty").and_then(Value::as_bool) == Some(true) {
        return;
    }
    let Some(sections) = map.get("metarSection").and_then(Value::as_array) else {
        return;
    };
    for sec in sections {
        let Some(metars) = sec.get("metars").and_then(Value::as_array) else {
            continue;
        };
        for entry in metars {
            let station = entry.get("airportId").and_then(Value::as_str).unwrap_or("");
            let Some(current) = entry.get("currentMetar").and_then(Value::as_object) else {
                continue;
            };
            if station.is_empty() {
                continue;
            }
            let condition = current
                .get("condition")
                .and_then(Value::as_str)
                .map(str::to_ascii_uppercase);
            let text_obj = current.get("text").and_then(Value::as_object);
            let encoded = decode_html_entities(
                text_obj
                    .and_then(|t| t.get("encodedText").and_then(Value::as_str))
                    .unwrap_or(""),
            );
            let plain = decode_html_entities(
                text_obj
                    .and_then(|t| t.get("plainText").and_then(Value::as_str))
                    .unwrap_or(&encoded),
            );
            let geom = parse_geometry(entry.get("geometry"));
            let center = centroid(geom.as_ref());
            let severity = match condition.as_deref() {
                Some("IFR" | "LIFR") => BriefingSeverity::Warning,
                Some("MVFR") => BriefingSeverity::Caution,
                _ => BriefingSeverity::Advisory,
            };
            let obs = condition.as_deref().unwrap_or("OBS");
            emit(BriefingAttentionItem {
                id: format!("metar-{station}"),
                category: BriefingHazardCategory::Metar,
                severity,
                code: station.to_owned(),
                title: format!("{station} METAR \u{00b7} {obs}"),
                summary: if encoded.is_empty() {
                    truncated(&plain, 160)
                } else {
                    encoded.clone()
                },
                encoded_text: encoded,
                plain_text: plain,
                flight_category: condition,
                latitude_deg: center.map(|c| c.0),
                longitude_deg: center.map(|c| c.1),
                geometry: geom,
                altitude_label: None,
                notam_keyword: None,
                sections: vec!["metar".to_owned()],
                altitude: None,
                passing: None,
                effective: None,
            });
        }
    }
}

/// Parses `taf.terminalAreaForecast[]`.
pub fn parse_tafs(section: Option<&Value>, emit: &mut dyn FnMut(BriefingAttentionItem)) {
    let Some(map) = section.and_then(Value::as_object) else {
        return;
    };
    if map.get("isEmpty").and_then(Value::as_bool) == Some(true) {
        return;
    }
    let Some(tafs) = map.get("terminalAreaForecast").and_then(Value::as_array) else {
        return;
    };
    for taf in tafs {
        let station = taf
            .get("icaoLocation")
            .and_then(Value::as_str)
            .unwrap_or("");
        if station.is_empty() {
            continue;
        }
        let passing = taf
            .get("passingCondition")
            .and_then(|p| p.get("timeCondition"))
            .and_then(Value::as_str);
        let taf_data = taf
            .get("tafData")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let mut encoded_lines = Vec::new();
        let mut plain_lines = Vec::new();
        for row in taf_data {
            let text = row.get("text").and_then(Value::as_object);
            if let Some(s) = text.and_then(|t| t.get("encodedText").and_then(Value::as_str)) {
                encoded_lines.push(s);
            }
            if let Some(s) = text.and_then(|t| t.get("plainText").and_then(Value::as_str)) {
                plain_lines.push(s);
            }
        }
        let encoded = decode_html_entities(&encoded_lines.join(" "));
        let plain = decode_html_entities(&plain_lines.join("\n"));
        let geom = parse_geometry(taf.get("geometry"));
        let center = centroid(geom.as_ref());
        let severity = if matches!(passing, Some("IFR" | "LIFR")) {
            BriefingSeverity::Caution
        } else {
            BriefingSeverity::Advisory
        };
        let title = match passing {
            Some(p) => format!("{station} TAF \u{00b7} {p}"),
            None => format!("{station} TAF"),
        };
        emit(BriefingAttentionItem {
            id: format!("taf-{station}"),
            category: BriefingHazardCategory::Taf,
            severity,
            code: station.to_owned(),
            title,
            summary: truncated(if encoded.is_empty() { &plain } else { &encoded }, 170),
            encoded_text: encoded,
            plain_text: plain,
            flight_category: passing.map(str::to_ascii_uppercase),
            latitude_deg: center.map(|c| c.0),
            longitude_deg: center.map(|c| c.1),
            geometry: geom,
            altitude_label: None,
            notam_keyword: None,
            sections: vec!["taf".to_owned()],
            altitude: None,
            passing: None,
            effective: None,
        });
    }
}
