//! A `SIMWPT02` waypoint pack.

use flightbag_core::{CommIndex, waypoints::AUX_NONE};

/// One record of a pack: identifier, kind code, state, description, place, flags and
/// longest runway in hundreds of feet.
pub(crate) struct Waypoint(
    pub(crate) &'static str,
    pub(crate) u8,
    pub(crate) &'static str,
    pub(crate) &'static str,
    pub(crate) [f64; 2],
    pub(crate) u32,
    pub(crate) u16,
);

/// A pack of `waypoints`, with a radio trailer when `comms` is given.
pub(crate) fn waypoint_pack(waypoints: &[Waypoint], comms: Option<&CommIndex>) -> Vec<u8> {
    let mut pack = b"SIMWPT02".to_vec();
    pack.extend(2_u32.to_le_bytes());
    pack.extend((waypoints.len() as u32).to_le_bytes());
    let mut names: Vec<u8> = Vec::new();
    for Waypoint(ident, kind, state, name, at, flags, runway) in waypoints {
        let mut padded = [0_u8; 10];
        padded[..ident.len()].copy_from_slice(ident.as_bytes());
        pack.extend(&padded[..8]);
        pack.extend([*kind, name.len() as u8]);
        pack.extend(state.as_bytes());
        pack.extend(
            at.map(|degrees| ((degrees * 1e6) as i32).to_le_bytes())
                .concat(),
        );
        pack.extend((names.len() as u32).to_le_bytes());
        pack.extend(flags.to_le_bytes());
        pack.extend(AUX_NONE.to_le_bytes());
        pack.extend(runway.to_le_bytes());
        names.extend(name.as_bytes());
    }
    pack.extend(names);
    pack.extend(comms.map(CommIndex::encode_trailer).unwrap_or_default());
    pack
}
