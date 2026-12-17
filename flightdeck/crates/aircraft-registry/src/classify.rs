//! ICAO Annex 7 nationality prefix classification and registry routing.

use crate::model::{RegistrationClassification, RegistryAuthority};
use crate::nnumber_hex::{format_mode_s_hex, nnumber_to_icao24};

fn build_classification(
    raw: &str,
    normalized: String,
    authority: RegistryAuthority,
) -> RegistrationClassification {
    RegistrationClassification {
        raw_input: raw.to_string(),
        normalized,
        authority,
        authority_label: authority.display_label().to_string(),
        country_iso2: authority.country_iso2().map(str::to_string),
        lookup_url: None,
        supports_online_lookup: false,
        mode_s_hex_offline: None,
        class_hint: None,
        wake_hint: None,
    }
}

fn german_class_hint(second_letter: char) -> (&'static str, &'static str) {
    match second_letter {
        'A' => ("Multi-engine > 20t MTOW", "M"),
        'B' => ("Multi-engine 14t–20t MTOW", "M"),
        'C' => ("Multi-engine 5.7t–14t MTOW", "L"),
        'E' => ("Single-engine < 2t MTOW", "L"),
        'F' => ("Single-engine 2t–5.7t MTOW", "L"),
        'G' => ("Multi-engine < 2t MTOW", "L"),
        'H' => ("Rotorcraft / Helicopter", "L"),
        'I' => ("Multi-engine 2t–5.7t MTOW", "L"),
        'K' => ("Powered Glider / Touring Motor Glider", "L"),
        'M' => ("Microlight / Ultralight", "L"),
        'O' => ("Hot-air Balloon", "L"),
        _ => ("Registered Civil Aircraft", "L"),
    }
}

fn classify_b_prefix(raw: &str, compact_no_dash: &str) -> Option<RegistrationClassification> {
    let suffix = compact_no_dash.strip_prefix('B')?;
    if suffix.len() == 5 && suffix.chars().all(|c| c.is_ascii_digit()) {
        let normalized = format!("B-{suffix}");
        return Some(build_classification(
            raw,
            normalized,
            RegistryAuthority::TaiwanCaa,
        ));
    }
    if suffix.len() == 4
        && suffix.chars().next().is_some_and(|c| c.is_ascii_digit())
        && suffix.chars().all(|c| c.is_ascii_alphanumeric())
    {
        let normalized = format!("B-{suffix}");
        return Some(build_classification(
            raw,
            normalized,
            RegistryAuthority::ChinaCaac,
        ));
    }
    if suffix.len() == 3
        && let Some(first) = suffix.chars().next()
        && suffix.chars().all(|c| c.is_ascii_alphabetic())
    {
        if matches!(first, 'H' | 'K' | 'L') {
            return Some(build_classification(
                raw,
                format!("B-{suffix}"),
                RegistryAuthority::HongKongCad,
            ));
        }
        if first == 'M' {
            return Some(build_classification(
                raw,
                format!("B-{suffix}"),
                RegistryAuthority::MacauAacm,
            ));
        }
    }
    None
}

fn classify_military(raw: &str, compact: &str) -> Option<RegistrationClassification> {
    let bytes = compact.as_bytes();
    if let [a, b, b'+', c, d] = *bytes
        && [a, b, c, d].iter().all(u8::is_ascii_digit)
    {
        let mut out = build_classification(
            raw,
            compact.to_string(),
            RegistryAuthority::GermanyBundeswehr,
        );
        out.class_hint = Some("German Armed Forces (Bundeswehr)".to_string());
        return Some(out);
    }
    None
}

fn classify_europe_dash(raw: &str, compact_no_dash: &str) -> Option<RegistrationClassification> {
    if let Some(suffix) = compact_no_dash.strip_prefix('D')
        && suffix.len() == 4
        && suffix.chars().all(|c| c.is_ascii_alphabetic())
    {
        let mut out =
            build_classification(raw, format!("D-{suffix}"), RegistryAuthority::GermanyLba);
        if let Some(second) = suffix.chars().next() {
            let (hint, wake) = german_class_hint(second);
            out.class_hint = Some(hint.to_string());
            out.wake_hint = Some(wake.to_string());
        }
        return Some(out);
    }
    if let Some(suffix) = compact_no_dash.strip_prefix('F')
        && suffix.len() == 4
        && suffix.chars().all(|c| c.is_ascii_alphabetic())
    {
        return Some(build_classification(
            raw,
            format!("F-{suffix}"),
            RegistryAuthority::FranceDgac,
        ));
    }
    if let Some(suffix) = compact_no_dash.strip_prefix('I')
        && suffix.len() == 4
        && suffix.chars().all(|c| c.is_ascii_alphabetic())
    {
        return Some(build_classification(
            raw,
            format!("I-{suffix}"),
            RegistryAuthority::ItalyEnac,
        ));
    }
    if let Some(suffix) = compact_no_dash.strip_prefix('G')
        && suffix.len() == 4
        && suffix.chars().all(|c| c.is_ascii_alphabetic())
    {
        return Some(build_classification(
            raw,
            format!("G-{suffix}"),
            RegistryAuthority::UkCaa,
        ));
    }
    for (prefix, auth, digits_ok) in [
        ("HB", RegistryAuthority::SwitzerlandFoca, true),
        ("OE", RegistryAuthority::AustriaAustroControl, false),
        ("PH", RegistryAuthority::NetherlandsIlt, true),
        ("EC", RegistryAuthority::SpainAesa, false),
    ] {
        if let Some(suffix) = compact_no_dash.strip_prefix(prefix)
            && suffix.len() == 3
            && suffix
                .chars()
                .all(|c| c.is_ascii_alphabetic() || (digits_ok && c.is_ascii_digit()))
        {
            return Some(build_classification(
                raw,
                format!("{prefix}-{suffix}"),
                auth,
            ));
        }
    }
    None
}

fn classify_americas_and_apac(
    raw: &str,
    compact_no_dash: &str,
) -> Option<RegistrationClassification> {
    if let Some(suffix) = compact_no_dash.strip_prefix('C')
        && suffix.len() == 4
        && suffix
            .chars()
            .next()
            .is_some_and(|c| matches!(c, 'F' | 'G' | 'I'))
        && suffix.chars().all(|c| c.is_ascii_alphabetic())
    {
        return Some(build_classification(
            raw,
            format!("C-{suffix}"),
            RegistryAuthority::CanadaTc,
        ));
    }
    for (prefix, auth) in [
        ("VH", RegistryAuthority::AustraliaCasa),
        ("ZK", RegistryAuthority::NewZealandCaa),
        ("PP", RegistryAuthority::BrazilAnac),
        ("PR", RegistryAuthority::BrazilAnac),
        ("PS", RegistryAuthority::BrazilAnac),
        ("PT", RegistryAuthority::BrazilAnac),
        ("PU", RegistryAuthority::BrazilAnac),
    ] {
        if let Some(suffix) = compact_no_dash.strip_prefix(prefix)
            && suffix.len() == 3
            && suffix.chars().all(|c| c.is_ascii_alphabetic())
        {
            return Some(build_classification(
                raw,
                format!("{prefix}-{suffix}"),
                auth,
            ));
        }
    }
    if let Some(suffix) = compact_no_dash.strip_prefix("9V")
        && suffix.len() == 3
        && suffix.chars().all(|c| c.is_ascii_alphabetic())
    {
        return Some(build_classification(
            raw,
            format!("9V-{suffix}"),
            RegistryAuthority::SingaporeCaas,
        ));
    }
    if let Some(suffix) = compact_no_dash.strip_prefix("JA")
        && suffix.len() == 4
        && suffix.chars().all(|c| c.is_ascii_alphanumeric())
    {
        return Some(build_classification(
            raw,
            format!("JA{suffix}"),
            RegistryAuthority::JapanJcab,
        ));
    }
    if let Some(suffix) = compact_no_dash.strip_prefix("HL")
        && suffix.len() == 4
        && suffix.chars().all(|c| c.is_ascii_digit())
    {
        return Some(build_classification(
            raw,
            format!("HL{suffix}"),
            RegistryAuthority::SouthKoreaMolit,
        ));
    }
    None
}

/// Classifies an arbitrary aircraft tail registration offline and resolves lookup routing.
#[must_use]
pub fn classify_registration(raw: &str) -> RegistrationClassification {
    let trimmed_upper = raw.trim().to_ascii_uppercase();
    let compact: String = trimmed_upper
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '+')
        .collect();

    if let Some(out) = classify_military(raw, &compact) {
        return out;
    }

    let compact_no_dash: String = compact.chars().filter(|c| *c != '-' && *c != '+').collect();

    if let Some(suffix) = compact_no_dash.strip_prefix('N')
        && let Some(hex) = nnumber_to_icao24(&compact_no_dash)
    {
        let mut out = build_classification(raw, compact_no_dash.clone(), RegistryAuthority::UsFaa);
        out.lookup_url = Some(format!(
            "https://registry.faa.gov/AircraftInquiry/Search/NNumberResult?nNumberTxt={suffix}"
        ));
        out.supports_online_lookup = true;
        out.mode_s_hex_offline = Some(format_mode_s_hex(hex));
        return out;
    }

    if let Some(out) = classify_b_prefix(raw, &compact_no_dash) {
        return out;
    }
    if let Some(out) = classify_europe_dash(raw, &compact_no_dash) {
        return out;
    }
    if let Some(out) = classify_americas_and_apac(raw, &compact_no_dash) {
        return out;
    }

    build_classification(raw, compact, RegistryAuthority::Unknown)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_us_china_taiwan_and_germany_tails() {
        let us = classify_registration(" n172sp ");
        assert_eq!(us.authority, RegistryAuthority::UsFaa);
        assert_eq!(us.normalized, "N172SP");
        assert!(us.supports_online_lookup);
        assert_eq!(us.mode_s_hex_offline.as_deref(), Some("A12239"));
        assert_eq!(
            us.lookup_url.as_deref(),
            Some("https://registry.faa.gov/AircraftInquiry/Search/NNumberResult?nNumberTxt=172SP")
        );

        let cn = classify_registration("b1234");
        assert_eq!(cn.authority, RegistryAuthority::ChinaCaac);
        assert_eq!(cn.normalized, "B-1234");
        assert_eq!(cn.country_iso2.as_deref(), Some("CN"));

        let tw = classify_registration("B18301");
        assert_eq!(tw.authority, RegistryAuthority::TaiwanCaa);
        assert_eq!(tw.normalized, "B-18301");
        assert_eq!(tw.country_iso2.as_deref(), Some("TW"));

        let de = classify_registration("DEABC");
        assert_eq!(de.authority, RegistryAuthority::GermanyLba);
        assert_eq!(de.normalized, "D-EABC");
        assert_eq!(de.class_hint.as_deref(), Some("Single-engine < 2t MTOW"));
        assert_eq!(de.wake_hint.as_deref(), Some("L"));
    }

    #[test]
    fn classifies_bundeswehr_and_expanded_global_prefixes() {
        let bw1 = classify_registration("30+45");
        assert_eq!(bw1.authority, RegistryAuthority::GermanyBundeswehr);
        assert_eq!(bw1.normalized, "30+45");
        assert_eq!(bw1.country_iso2.as_deref(), Some("DE"));

        let bw2 = classify_registration(" 54+01 ");
        assert_eq!(bw2.authority, RegistryAuthority::GermanyBundeswehr);
        assert_eq!(bw2.normalized, "54+01");

        for (raw, expected_norm, expected_auth) in [
            ("F-GABC", "F-GABC", RegistryAuthority::FranceDgac),
            ("HB-SIA", "HB-SIA", RegistryAuthority::SwitzerlandFoca),
            ("OE-ABC", "OE-ABC", RegistryAuthority::AustriaAustroControl),
            ("PH-KLM", "PH-KLM", RegistryAuthority::NetherlandsIlt),
            ("I-ABCE", "I-ABCE", RegistryAuthority::ItalyEnac),
            ("EC-MNO", "EC-MNO", RegistryAuthority::SpainAesa),
            ("ZK-NZL", "ZK-NZL", RegistryAuthority::NewZealandCaa),
            ("HL7428", "HL7428", RegistryAuthority::SouthKoreaMolit),
            ("9V-SIA", "9V-SIA", RegistryAuthority::SingaporeCaas),
            ("PR-GXA", "PR-GXA", RegistryAuthority::BrazilAnac),
        ] {
            let res = classify_registration(raw);
            assert_eq!(res.authority, expected_auth, "raw={raw}");
            assert_eq!(res.normalized, expected_norm, "raw={raw}");
        }
    }
}
