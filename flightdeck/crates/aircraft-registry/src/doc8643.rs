//! Compact ICAO Doc 8643 manufacturer/model normalizer for civil registry pre-fill.

/// Suggested ICAO Item 9 type designator, wake turbulence category, and Item 18 `TYP/` note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Doc8643Match {
    /// Four-character ICAO aircraft type code (or `ZZZZ` when non-standard/unmatched).
    pub icao_type: String,
    /// ICAO Item 9 wake turbulence category (`L`, `M`, `H`, or `J`).
    pub wake: String,
    /// Suggested Field 18 `TYP/` text when `icao_type == "ZZZZ"`.
    pub typ_description: Option<String>,
}

fn contains_any(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| haystack.contains(needle))
}

fn match_cessna(model: &str) -> Option<(&'static str, &'static str)> {
    if contains_any(model, &["R172", "172", "F172"]) {
        Some(("C172", "L"))
    } else if contains_any(model, &["150", "A150"]) {
        Some(("C150", "L"))
    } else if contains_any(model, &["152", "A152"]) {
        Some(("C152", "L"))
    } else if contains_any(model, &["182", "R182", "T182"]) {
        Some(("C182", "L"))
    } else if contains_any(model, &["206", "U206", "T206", "P206"]) {
        Some(("C206", "L"))
    } else if model.contains("208") {
        Some(("C208", "L"))
    } else if contains_any(model, &["210", "P210", "T210"]) {
        Some(("C210", "L"))
    } else if model.contains("177") {
        Some(("C177", "L"))
    } else if model.contains("310") {
        Some(("C310", "L"))
    } else if model.contains("525") {
        Some(("C525", "L"))
    } else {
        None
    }
}

fn match_piper_beech(mfr: &str, model: &str) -> Option<(&'static str, &'static str)> {
    if mfr.contains("PIPER") {
        if contains_any(model, &["PA-28R", "PA28R"]) {
            return Some(("P28R", "L"));
        }
        if contains_any(model, &["PA-28", "PA28"]) {
            return Some(("P28A", "L"));
        }
        if contains_any(model, &["PA-32", "PA32"]) {
            return Some(("PA32", "L"));
        }
        if contains_any(model, &["PA-34", "PA34"]) {
            return Some(("PA34", "L"));
        }
        if contains_any(model, &["PA-44", "PA44"]) {
            return Some(("PA44", "L"));
        }
        if contains_any(model, &["PA-46", "PA46"]) {
            return Some(("PA46", "L"));
        }
        if contains_any(model, &["PA-18", "PA18"]) {
            return Some(("PA18", "L"));
        }
    }
    if mfr.contains("BEECH") {
        if contains_any(model, &["36", "A36", "G36", "B36"]) {
            return Some(("BE36", "L"));
        }
        if model.contains("35") {
            return Some(("BE35", "L"));
        }
        if model.contains("33") {
            return Some(("BE33", "L"));
        }
        if model.contains("58") {
            return Some(("BE58", "L"));
        }
        if contains_any(model, &["200", "B200"]) {
            return Some(("BE20", "L"));
        }
    }
    None
}

fn match_other_ga_and_transport(mfr: &str, model: &str) -> Option<(&'static str, &'static str)> {
    if mfr.contains("CIRRUS") {
        if model.contains("SR20") {
            return Some(("SR20", "L"));
        }
        if model.contains("SR22") {
            return Some(("SR22", "L"));
        }
        if model.contains("SF50") {
            return Some(("SF50", "L"));
        }
    }
    if mfr.contains("DIAMOND") {
        if model.contains("DA20") || model.contains("DA 20") {
            return Some(("DA20", "L"));
        }
        if model.contains("DA40") || model.contains("DA 40") {
            return Some(("DA40", "L"));
        }
        if model.contains("DA42") || model.contains("DA 42") {
            return Some(("DA42", "L"));
        }
        if model.contains("DA62") || model.contains("DA 62") {
            return Some(("DA62", "L"));
        }
    }
    if mfr.contains("MOONEY") && model.contains("M20") {
        return Some(("M20P", "L"));
    }
    if mfr.contains("PILATUS") && model.contains("PC-12") {
        return Some(("PC12", "L"));
    }
    if (mfr.contains("DAHER") || mfr.contains("SOCATA")) && model.contains("TBM") {
        return Some(("TBM9", "L"));
    }
    if mfr.contains("ROBINSON") {
        if model.contains("R22") {
            return Some(("R22", "L"));
        }
        if model.contains("R44") {
            return Some(("R44", "L"));
        }
        if model.contains("R66") {
            return Some(("R66", "L"));
        }
    }
    if mfr.contains("VANS") {
        for (tag, code) in [
            ("RV-6", "RV6"),
            ("RV6", "RV6"),
            ("RV-7", "RV7"),
            ("RV7", "RV7"),
            ("RV-8", "RV8"),
            ("RV8", "RV8"),
            ("RV-10", "RV10"),
            ("RV10", "RV10"),
            ("RV-12", "RV12"),
            ("RV12", "RV12"),
            ("RV-14", "RV14"),
            ("RV14", "RV14"),
        ] {
            if model.contains(tag) {
                return Some((code, "L"));
            }
        }
    }
    None
}

/// Resolves a registry manufacturer + model string to an ICAO Doc 8643 code + wake category.
#[must_use]
pub fn resolve_icao_type(
    manufacturer: Option<&str>,
    model: Option<&str>,
    classification: Option<&str>,
) -> Option<Doc8643Match> {
    let mfr_raw = manufacturer.unwrap_or("").trim();
    let model_raw = model.unwrap_or("").trim();
    if mfr_raw.is_empty() && model_raw.is_empty() {
        return None;
    }

    let mfr = mfr_raw.to_ascii_uppercase();
    let mdl = model_raw.to_ascii_uppercase();
    let is_experimental = classification
        .unwrap_or("")
        .to_ascii_uppercase()
        .contains("EXPERIMENTAL");

    if !is_experimental {
        let hit = if mfr.contains("CESSNA") || mfr.contains("TEXTRON AVIATION") {
            match_cessna(&mdl)
        } else {
            None
        }
        .or_else(|| match_piper_beech(&mfr, &mdl))
        .or_else(|| match_other_ga_and_transport(&mfr, &mdl));

        if let Some((code, wake)) = hit {
            return Some(Doc8643Match {
                icao_type: code.to_string(),
                wake: wake.to_string(),
                typ_description: None,
            });
        }
    }

    let combined = format!("{mfr_raw} {model_raw}").trim().to_ascii_uppercase();
    Some(Doc8643Match {
        icao_type: "ZZZZ".to_string(),
        wake: "L".to_string(),
        typ_description: if combined.is_empty() {
            None
        } else {
            Some(combined)
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_common_ga_airframes() {
        let cessna = resolve_icao_type(Some("CESSNA"), Some("R172K"), Some("Standard"));
        assert_eq!(
            cessna,
            Some(Doc8643Match {
                icao_type: "C172".to_string(),
                wake: "L".to_string(),
                typ_description: None,
            })
        );

        let cirrus = resolve_icao_type(Some("CIRRUS DESIGN CORP"), Some("SR22T"), Some("Standard"));
        assert_eq!(cirrus.as_ref().map(|m| m.icao_type.as_str()), Some("SR22"));

        let rv = resolve_icao_type(
            Some("VANS AIRCRAFT INC"),
            Some("RV-10"),
            Some("Experimental"),
        );
        assert_eq!(rv.as_ref().map(|m| m.icao_type.as_str()), Some("ZZZZ"));
    }
}
