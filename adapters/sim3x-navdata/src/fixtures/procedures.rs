//! An `FBCIFP01` procedure pack.

/// A leg: identifier, place if it has one, altitude code with its two altitudes, flags.
#[derive(Clone, Copy)]
struct Leg(&'static str, Option<[f64; 2]>, (u8, u32, u32), u8);

impl Leg {
    const PLAIN: u8 = 0;
    const MISSED: u8 = 1 << 1;
    const INITIAL: u8 = 1 << 2;
    const FINAL: u8 = 1 << 3;
    const MAP: u8 = 1 << 4;
}

const ANY: (u8, u32, u32) = (0, 0, 0);

const fn at(feet: u32) -> (u8, u32, u32) {
    (1, feet, 0)
}

const fn above(feet: u32) -> (u8, u32, u32) {
    (2, feet, 0)
}

/// A transition: identifier, phase and legs.
struct Branch(&'static str, u8, Vec<Leg>);

/// A procedure: airport, identifier, kind code, route type and transitions.
struct Procedure(&'static str, &'static str, u8, u8, Vec<Branch>);

/// A fix of an airway: identifier, place, whether the airway has a gap after it, and the
/// lowest altitude to the next, hundreds of feet.
type AirwayFix = (&'static str, [f64; 2], bool, u16);

fn ident(name: &str) -> [u8; 8] {
    let mut padded = [0; 8];
    padded[..name.len()].copy_from_slice(name.as_bytes());
    padded
}

fn micro_degrees(at: [f64; 2]) -> Vec<u8> {
    at.map(|degrees| ((degrees * 1e6).round() as i32).to_le_bytes())
        .concat()
}

/// A pack of `airways` and of `procedures`, those of one airport together and the airports
/// in order.
fn pack(airways: &[(&str, Vec<AirwayFix>)], procedures: &[Procedure]) -> Vec<u8> {
    let (mut airway_rows, mut fix_rows) = (Vec::new(), Vec::new());
    for (route, fixes) in airways {
        airway_rows.extend(ident(route));
        airway_rows.extend([0, 0]);
        airway_rows.extend((fixes.len() as u16).to_le_bytes());
        airway_rows.extend((fix_rows.len() as u32 / 24).to_le_bytes());
        for (name, place, gap, minimum) in fixes {
            fix_rows.extend(ident(name));
            fix_rows.extend(*b"K6");
            fix_rows.extend([3, u8::from(*gap)]);
            fix_rows.extend(micro_degrees(*place));
            fix_rows.extend(minimum.to_le_bytes());
            fix_rows.extend([0; 2]);
        }
    }
    let (mut rows, mut branch_rows, mut leg_rows) = (Vec::new(), Vec::new(), Vec::new());
    for Procedure(airport, name, kind, route_type, branches) in procedures {
        rows.extend([ident(airport), ident(name)].concat());
        rows.extend([*kind, *route_type]);
        rows.extend((branches.len() as u16).to_le_bytes());
        rows.extend((branch_rows.len() as u32 / 16).to_le_bytes());
        for Branch(name, phase, legs) in branches {
            branch_rows.extend(ident(name));
            branch_rows.extend([*phase, *route_type]);
            branch_rows.extend((legs.len() as u16).to_le_bytes());
            branch_rows.extend((leg_rows.len() as u32 / 32).to_le_bytes());
            for Leg(name, place, (code, first, second), flags) in legs {
                leg_rows.extend(ident(name));
                leg_rows.extend([b'T', b'F', 3, *code]);
                leg_rows.extend([flags | u8::from(place.is_some()), 0, 0, 0]);
                leg_rows.extend(micro_degrees(place.unwrap_or_default()));
                leg_rows.extend([first.to_le_bytes(), second.to_le_bytes()].concat());
            }
        }
    }
    let mut pack = b"FBCIFP01".to_vec();
    pack.extend(1_u32.to_le_bytes());
    pack.extend(b"2611");
    for (table, row_bytes) in [
        (&airway_rows, 16),
        (&fix_rows, 24),
        (&rows, 24),
        (&branch_rows, 16),
        (&leg_rows, 32),
    ] {
        pack.extend((table.len() as u32 / row_bytes).to_le_bytes());
    }
    pack.extend([0; 12]);
    pack.extend([airway_rows, fix_rows, rows, branch_rows, leg_rows].concat());
    pack
}

const HADIN: Option<[f64; 2]> = Some([39.575, -75.622]);
const ZEMAR: Option<[f64; 2]> = Some([39.520, -75.628]);
const RW01: Option<[f64; 2]> = Some([39.6706, -75.6076]);

fn ils() -> Vec<Branch> {
    vec![
        // This way in meets the final segment beyond its first fix.
        Branch(
            "BAINS",
            2,
            vec![
                Leg("BAINS", Some([39.6, -76.0]), ANY, Leg::PLAIN),
                Leg("HADIN", HADIN, above(2_000), Leg::PLAIN),
                Leg("HADIN", HADIN, at(1_900), Leg::INITIAL),
            ],
        ),
        Branch(
            "BLARE",
            2,
            vec![
                Leg("BLARE", Some([39.3, -75.5]), ANY, Leg::INITIAL),
                Leg("ZEMAR", ZEMAR, above(1_900), Leg::PLAIN),
            ],
        ),
        Branch(
            "",
            1,
            vec![
                Leg("ZEMAR", ZEMAR, at(1_900), Leg::PLAIN),
                Leg("HADIN", HADIN, at(1_900), Leg::FINAL),
                Leg("CASTL", Some([39.63, -75.612]), at(580), Leg::PLAIN),
                Leg("RW01", RW01, at(128), Leg::MAP),
                Leg("", None, above(900), Leg::MISSED),
                Leg("HADIN", HADIN, above(2_000), Leg::MISSED),
                Leg("HADIN", HADIN, above(2_000), Leg::MISSED),
            ],
        ),
    ]
}

/// A departure without a fix.
fn vectors() -> Vec<Branch> {
    vec![Branch("RW09", 0, vec![Leg("", None, above(600), 0)])]
}

/// An approach without a final segment.
fn way_in_alone() -> Vec<Branch> {
    vec![Branch(
        "BAINS",
        2,
        vec![Leg("BAINS", Some([39.6, -76.0]), ANY, 0)],
    )]
}

fn rnav() -> Vec<Branch> {
    vec![Branch(
        "",
        1,
        vec![
            Leg("FESER", Some([39.58, -75.62]), above(1_900), Leg::FINAL),
            Leg("RW01", RW01, at(127), Leg::MAP),
            Leg("RW01", RW01, ANY, Leg::MISSED),
        ],
    )]
}

fn departure() -> Vec<Branch> {
    let runway_end = |name, first| {
        Branch(
            name,
            0,
            vec![
                Leg("", None, above(600), Leg::PLAIN),
                Leg(first, Some([39.7, -75.7]), ANY, Leg::PLAIN),
                Leg("JOINN", Some([39.8, -75.9]), ANY, Leg::PLAIN),
            ],
        )
    };
    vec![
        runway_end("RW09", "EASTT"),
        runway_end("RW01", "NORTH"),
        runway_end("RW32", "NORTH"),
        Branch(
            "",
            1,
            vec![
                Leg("JOINN", Some([39.8, -75.9]), (4, 9_000, 7_000), Leg::PLAIN),
                Leg("OUTER", Some([40.0, -76.2]), ANY, Leg::PLAIN),
            ],
        ),
        Branch(
            "PSB",
            2,
            vec![
                Leg("OUTER", Some([40.0, -76.2]), ANY, Leg::PLAIN),
                Leg("PSB", Some([40.916, -77.993]), ANY, Leg::PLAIN),
            ],
        ),
    ]
}

fn arrival() -> Vec<Branch> {
    vec![
        Branch("BUBBI", 2, vec![Leg("BUBBI", Some([38.0, -77.0]), ANY, 0)]),
        Branch(
            "ALL",
            1,
            vec![Leg("ARLFT", Some([39.0, -76.0]), (3, 9_000, 0), 0)],
        ),
        Branch("RW27", 0, vec![Leg("ENDER", Some([39.6, -75.4]), ANY, 0)]),
    ]
}

/// Wilmington's ILS 01 and RNAV 01 as they are coded, a departure and an arrival whose
/// runway ends differ, and two stretches of V16.
pub(crate) fn delaware_pack() -> Vec<u8> {
    let v16 = vec![
        ("PSK", [37.087_686, -80.712_883], true, 0),
        ("ENO", [39.231_647, -75.515_969], false, 18),
        ("BRIEF", [39.448_669, -75.127_692], false, 0),
        ("VCN", [39.537_672, -74.967_144], false, 0),
    ];
    let j42 = vec![
        ("ENO", [39.231_647, -75.515_969], false, 180),
        ("VCN", [39.537_672, -74.967_144], false, 0),
    ];
    pack(
        &[("J42", j42), ("V16", v16)],
        &[
            Procedure("KILG", "ARLFT2", 1, b'5', arrival()),
            Procedure("KILG", "I01", 2, b'I', ils()),
            Procedure("KILG", "JOINN1", 0, b'5', departure()),
            Procedure("KILG", "R01", 2, b'R', rnav()),
            Procedure("KILG", "V34", 2, b'V', way_in_alone()),
            Procedure("KILG", "VECTR1", 0, b'5', vectors()),
        ],
    )
}
