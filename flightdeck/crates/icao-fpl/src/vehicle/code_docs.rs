//! Authoritative ICAO Doc 4444 and FAA AIM letter/code documentation for aircraft profiles.

mod com_nav;

use serde::{Deserialize, Serialize};

use com_nav::COM_NAV_SPECS;

/// Documentation entry for a single ICAO flight-plan code or profile field.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IcaoCodeDoc {
    /// Canonical ICAO token or field key (for example `"S"`, `"B1"`, `"L"`).
    pub code: String,
    /// Short human-readable title shown next to the code.
    pub title: String,
    /// Authoritative operational meaning, dependencies, and filing rules.
    pub detail: String,
    /// Standards citation (ICAO Doc 4444 / FAA AIM table or item).
    pub reference: String,
    /// `true` when surfaced in primary GA/IFR quick-pickers; `false` for extended codes.
    pub common: bool,
}

/// Complete catalog of documentation entries for aircraft editor fields.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IcaoCodeCatalog {
    /// Item 9 wake turbulence categories (`L`, `M`, `H`).
    pub wake_turbulence: Vec<IcaoCodeDoc>,
    /// All 37 Field 10a Com/Nav/Approach codes.
    pub com_nav: Vec<IcaoCodeDoc>,
    /// All 9 Field 10b transponder codes.
    pub transponder: Vec<IcaoCodeDoc>,
    /// Field 10b 1090 MHz Extended Squitter ADS-B codes (`B1`, `B2`).
    pub adsb_1090: Vec<IcaoCodeDoc>,
    /// Field 10b 978 MHz UAT ADS-B codes (`U1`, `U2`).
    pub adsb_uat: Vec<IcaoCodeDoc>,
    /// Field 10b VDL Mode 4 ADS-B codes (`V1`, `V2`).
    pub adsb_vdl4: Vec<IcaoCodeDoc>,
    /// Field 10b ADS-C data link codes (`D1`, `G1`).
    pub adsc: Vec<IcaoCodeDoc>,
    /// Field 10b `N` (NIL) documentation.
    pub surveillance_nil: IcaoCodeDoc,
    /// General documentation guides for airframe identity, MEL, and Item 19 fields.
    pub field_guides: Vec<IcaoCodeDoc>,
}

pub(super) struct CodeDocSpec {
    pub(super) code: &'static str,
    pub(super) title: &'static str,
    pub(super) detail: &'static str,
    pub(super) reference: &'static str,
    pub(super) common: bool,
}

fn build_docs(specs: &[CodeDocSpec]) -> Vec<IcaoCodeDoc> {
    specs.iter().map(materialize_doc).collect()
}

fn materialize_doc(spec: &CodeDocSpec) -> IcaoCodeDoc {
    IcaoCodeDoc {
        code: spec.code.to_owned(),
        title: spec.title.to_owned(),
        detail: spec.detail.to_owned(),
        reference: spec.reference.to_owned(),
        common: spec.common,
    }
}

const REF_WAKE: &str = "ICAO Doc 4444 Item 9 · FAA AIM 5-1-9";
const REF_10B: &str = "ICAO Doc 4444 App. 2 · FAA AIM TBL 5-1-5";
const REF_FPL: &str = "ICAO Doc 4444 · FAA AIM 5-1-9";

const WAKE_SPECS: [CodeDocSpec; 3] = [
    CodeDocSpec {
        code: "L",
        title: "Light",
        detail: "Maximum certificated takeoff weight of 7,000 kg (15,500 lb) or less (FAA FSS: 15,000 lb or less).",
        reference: REF_WAKE,
        common: true,
    },
    CodeDocSpec {
        code: "M",
        title: "Medium",
        detail: "Maximum certificated takeoff weight greater than 7,000 kg (15,500 lb) and less than 136,000 kg (300,000 lb).",
        reference: REF_WAKE,
        common: true,
    },
    CodeDocSpec {
        code: "H",
        title: "Heavy",
        detail: "Maximum certificated takeoff weight of 136,000 kg (300,000 lb) or more.",
        reference: REF_WAKE,
        common: true,
    },
];

const TRANSPONDER_SPECS: [CodeDocSpec; 9] = [
    CodeDocSpec {
        code: "C",
        title: "Modes A and C",
        detail: "Transmits 4-digit squawk identity (Mode A) and pressure altitude (Mode C).",
        reference: REF_10B,
        common: true,
    },
    CodeDocSpec {
        code: "S",
        title: "Mode S (ID & Altitude)",
        detail: "Mode S transponder transmitting both aircraft identification (Flight ID) and pressure altitude.",
        reference: REF_10B,
        common: true,
    },
    CodeDocSpec {
        code: "E",
        title: "Mode S (ID, Alt & ES)",
        detail: "Mode S transmitting aircraft ID, pressure altitude, and 1090 MHz Extended Squitter (ADS-B).",
        reference: REF_10B,
        common: true,
    },
    CodeDocSpec {
        code: "L",
        title: "Mode S (ID, Alt, ES & EHS)",
        detail: "Mode S with aircraft ID, pressure altitude, 1090 MHz Extended Squitter, and Enhanced Surveillance.",
        reference: REF_10B,
        common: true,
    },
    CodeDocSpec {
        code: "H",
        title: "Mode S (ID, Alt & EHS)",
        detail: "Mode S transmitting aircraft ID, pressure altitude, and Enhanced Surveillance parameters.",
        reference: REF_10B,
        common: false,
    },
    CodeDocSpec {
        code: "A",
        title: "Mode A Only",
        detail: "Transmits 4-digit squawk code only, with no pressure-altitude encoding.",
        reference: REF_10B,
        common: false,
    },
    CodeDocSpec {
        code: "I",
        title: "Mode S (ID, No Alt)",
        detail: "Mode S transmitting aircraft identification without pressure-altitude reporting.",
        reference: REF_10B,
        common: false,
    },
    CodeDocSpec {
        code: "P",
        title: "Mode S (Alt, No ID)",
        detail: "Mode S transmitting pressure altitude without aircraft identification.",
        reference: REF_10B,
        common: false,
    },
    CodeDocSpec {
        code: "X",
        title: "Mode S (No ID, No Alt)",
        detail: "Mode S transponder transmitting neither aircraft identification nor pressure altitude.",
        reference: REF_10B,
        common: false,
    },
];

const ADSB_1090_SPECS: [CodeDocSpec; 2] = [
    CodeDocSpec {
        code: "B1",
        title: "1090 MHz ADS-B Out",
        detail: "Dedicated 1090 MHz Extended Squitter ADS-B Out capability (pair with Mode S transponder E, L, or S).",
        reference: REF_10B,
        common: true,
    },
    CodeDocSpec {
        code: "B2",
        title: "1090 MHz ADS-B Out & In",
        detail: "Dedicated 1090 MHz Extended Squitter ADS-B Out and In capability (pair with Mode S transponder E, L, or S).",
        reference: REF_10B,
        common: true,
    },
];

const ADSB_UAT_SPECS: [CodeDocSpec; 2] = [
    CodeDocSpec {
        code: "U1",
        title: "978 MHz UAT ADS-B Out",
        detail: "Universal Access Transceiver (978 MHz) ADS-B Out capability (US airspace below FL180).",
        reference: REF_10B,
        common: true,
    },
    CodeDocSpec {
        code: "U2",
        title: "978 MHz UAT ADS-B Out & In",
        detail: "Universal Access Transceiver (978 MHz) ADS-B Out and In (TIS-B/FIS-B) capability.",
        reference: REF_10B,
        common: true,
    },
];

const ADSB_VDL4_SPECS: [CodeDocSpec; 2] = [
    CodeDocSpec {
        code: "V1",
        title: "VDL Mode 4 ADS-B Out",
        detail: "VHF Data Link Mode 4 ADS-B Out capability.",
        reference: REF_10B,
        common: false,
    },
    CodeDocSpec {
        code: "V2",
        title: "VDL Mode 4 ADS-B Out & In",
        detail: "VHF Data Link Mode 4 ADS-B Out and In capability.",
        reference: REF_10B,
        common: false,
    },
];

const ADSC_SPECS: [CodeDocSpec; 2] = [
    CodeDocSpec {
        code: "D1",
        title: "ADS-C FANS 1/A",
        detail: "Automatic Dependent Surveillance - Contract with FANS 1/A capabilities.",
        reference: REF_10B,
        common: false,
    },
    CodeDocSpec {
        code: "G1",
        title: "ADS-C ATN",
        detail: "Automatic Dependent Surveillance - Contract over Aeronautical Telecommunications Network.",
        reference: REF_10B,
        common: false,
    },
];

const SURVEILLANCE_NIL_SPEC: CodeDocSpec = CodeDocSpec {
    code: "N",
    title: "NIL (No Surveillance Equipment)",
    detail: "No surveillance equipment carried for the route or all surveillance equipment unserviceable.",
    reference: REF_10B,
    common: true,
};

const FIELD_GUIDE_SPECS: [CodeDocSpec; 6] = [
    CodeDocSpec {
        code: "ITEM 7",
        title: "Aircraft ID & REG/",
        detail: "Up to 7 alphanumeric characters. Tail registration is filed as Item 7 by default; setting a separate Callsign fills Item 7 and automatically adds REG/ to Field 18.",
        reference: REF_FPL,
        common: true,
    },
    CodeDocSpec {
        code: "ITEM 9",
        title: "ICAO Type, Wake & TYP/",
        detail: "2-to-4 character ICAO Doc 8643 designator (e.g. C172, SR22) paired with Wake category (L, M, H), or ZZZZ with plain-language TYP/ description in Field 18.",
        reference: REF_FPL,
        common: true,
    },
    CodeDocSpec {
        code: "CODE/",
        title: "ICAO 24-bit Mode S Hex",
        detail: "Six hexadecimal digits written to Field 18 CODE/ for ATC correlation and used to filter ownship from GDL-90 traffic targets.",
        reference: REF_FPL,
        common: true,
    },
    CodeDocSpec {
        code: "10a / 10b",
        title: "Equipment & Surveillance",
        detail: "Filed as 10a/10b: COM/NAV/approach aids before the slash, transponder and ADS-B/ADS-C after the slash. Filing ADS-B or ADS-C requires a transponder letter.",
        reference: "FAA AIM TBL 5-1-4 & TBL 5-1-5",
        common: true,
    },
    CodeDocSpec {
        code: "MEL",
        title: "Minimum Equipment List (OK / INOP)",
        detail: "Mark an installed unit INOP to omit its letter from filed flight plans without erasing it from your saved aircraft profile.",
        reference: REF_FPL,
        common: true,
    },
    CodeDocSpec {
        code: "ITEM 19",
        title: "Color & Emergency Radios",
        detail: "A/ exterior color and markings (separate colors with colons, e.g. WHITE:BLUE) and R/E carried 406/121.5 MHz ELT/ELBA for Search and Rescue.",
        reference: "ICAO Doc 4444 Item 19 · FAA AIM 5-1-9",
        common: true,
    },
];

/// Returns the authoritative ICAO/FAA documentation catalog for aircraft editor fields.
#[must_use]
pub fn vehicle_code_catalog() -> IcaoCodeCatalog {
    IcaoCodeCatalog {
        wake_turbulence: build_docs(&WAKE_SPECS),
        com_nav: build_docs(&COM_NAV_SPECS),
        transponder: build_docs(&TRANSPONDER_SPECS),
        adsb_1090: build_docs(&ADSB_1090_SPECS),
        adsb_uat: build_docs(&ADSB_UAT_SPECS),
        adsb_vdl4: build_docs(&ADSB_VDL4_SPECS),
        adsc: build_docs(&ADSC_SPECS),
        surveillance_nil: materialize_doc(&SURVEILLANCE_NIL_SPEC),
        field_guides: build_docs(&FIELD_GUIDE_SPECS),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use crate::vehicle::{
        Adsb1090Code, AdsbUatCode, AdsbVdl4Code, ComNavCode, TransponderCode,
        WakeTurbulenceCategory,
    };

    use super::*;

    fn assert_non_empty_docs(docs: &[IcaoCodeDoc]) {
        for doc in docs {
            assert!(!doc.code.trim().is_empty(), "empty code");
            assert!(!doc.title.trim().is_empty(), "empty title for {}", doc.code);
            assert!(
                !doc.detail.trim().is_empty(),
                "empty detail for {}",
                doc.code
            );
            assert!(
                !doc.reference.trim().is_empty(),
                "empty reference for {}",
                doc.code
            );
        }
    }

    fn assert_exact_codes(docs: &[IcaoCodeDoc], expected: &[&str], label: &str) {
        assert_non_empty_docs(docs);
        let doc_codes: BTreeSet<&str> = docs.iter().map(|d| d.code.as_str()).collect();
        let expected_codes: BTreeSet<&str> = expected.iter().copied().collect();
        assert_eq!(docs.len(), expected.len(), "duplicate count in {label}");
        assert_eq!(doc_codes, expected_codes, "code mismatch in {label}");
    }

    #[test]
    fn catalog_covers_every_vehicle_enum_code_without_duplicates() {
        let cat = vehicle_code_catalog();

        let wake: Vec<&str> = WakeTurbulenceCategory::ALL
            .iter()
            .map(|w| w.as_str())
            .collect();
        assert_exact_codes(&cat.wake_turbulence, &wake, "wake_turbulence");

        let com_nav: Vec<&str> = ComNavCode::ALL.iter().map(|c| c.as_str()).collect();
        assert_exact_codes(&cat.com_nav, &com_nav, "com_nav");
        assert_eq!(cat.com_nav.iter().filter(|d| d.common).count(), 13);

        let xpdr: Vec<&str> = TransponderCode::ALL.iter().map(|t| t.as_str()).collect();
        assert_exact_codes(&cat.transponder, &xpdr, "transponder");

        assert_exact_codes(
            &cat.adsb_1090,
            &[Adsb1090Code::B1.as_str(), Adsb1090Code::B2.as_str()],
            "adsb_1090",
        );
        assert_exact_codes(
            &cat.adsb_uat,
            &[AdsbUatCode::U1.as_str(), AdsbUatCode::U2.as_str()],
            "adsb_uat",
        );
        assert_exact_codes(
            &cat.adsb_vdl4,
            &[AdsbVdl4Code::V1.as_str(), AdsbVdl4Code::V2.as_str()],
            "adsb_vdl4",
        );
        assert_exact_codes(&cat.adsc, &["D1", "G1"], "adsc");
        assert_eq!(cat.surveillance_nil.code, "N");
        assert_non_empty_docs(&[cat.surveillance_nil]);
        assert_non_empty_docs(&cat.field_guides);
    }
}
