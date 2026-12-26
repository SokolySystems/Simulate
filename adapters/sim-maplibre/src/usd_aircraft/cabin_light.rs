//! Daylight reaching each point of an enclosed cabin through its windows, baked ahead of
//! time from the airframe's own rest-pose triangles.
//!
//! A cabin is lit by the patch of sky and ground its windows leave open, and by what the
//! lining returns. Each vertex stores the share of its cosine-weighted hemisphere that sees
//! out, the mean direction of that opening, and the light that arrives after bouncing inside
//! under a uniform world of unit radiance; and the same for the cabin's own lamps. The shader multiplies these by the radiance of
//! the scene, so one table serves every sky.

use std::io::Read;

use flate2::read::ZlibDecoder;

use super::{UsdMeshPart, probe_map::ProbeMap};

#[cfg(test)]
pub(super) mod bake;

/// Magic prefix of a zlib-compressed table of [`WindowLight`] planes.
const MAGIC: &[u8; 4] = b"CLT1";
/// Bytes per vertex.
const PLANES: usize = 8;

/// Daylight reaching one cabin vertex, packed as the shader reads it. Outdoors only byte `0`
/// counts: the square root of the share of the sky the airframe itself hides.
///
/// Bytes `0..4` are unsigned: square roots of the open share, of the bounced share and of the
/// share the cabin's own lamps give, then `255` once traced. Bytes `4..8` are signed: the prim-local
/// unit direction of the opening and its concentration, the length of the mean direction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WindowLight([u8; PLANES]);

impl WindowLight {
    /// A vertex no table covers; the shader falls back to an even cabin fill.
    pub const NONE: Self = Self([0; PLANES]);

    /// Outdoors, where the airframe hides `share` of the sky.
    pub(super) fn hidden_sky(share: f32) -> Self {
        Self::from_hidden_byte((share.clamp(0.0, 1.0).sqrt() * 255.0).round() as u8)
    }

    /// [`Self::hidden_sky`] from its packed byte.
    pub(super) const fn from_hidden_byte(byte: u8) -> Self {
        Self([byte, 0, 0, 0, 0, 0, 0, 0])
    }

    /// The packed bytes, in the order the vertex buffer holds them.
    #[must_use]
    pub const fn to_bytes(self) -> [u8; PLANES] {
        self.0
    }
}

/// Whether `part` is lit through the windows.
pub(super) fn receives(part: &UsdMeshPart) -> bool {
    part.role.is_cabin() && !part.detail.omit_cabin_light && !super::occlusion::image_screen(part)
}

/// Count stored light samples and expanded vertices after the loader adds instrument geometry.
#[cfg(test)]
pub(super) fn receiver_counts(parts: &[UsdMeshPart]) -> (usize, usize) {
    let leaders = ProbeMap::new(parts, receives).len();
    let vertices = parts
        .iter()
        .filter(|part| receives(part))
        .map(|part| part.vertices.len())
        .sum();
    (leaders, vertices)
}

/// Writes the cabin light of `table` into `parts`. Returns `false`, leaving `parts`
/// untouched, when the table is corrupt or not this airframe's size.
pub(super) fn apply(parts: &mut [UsdMeshPart], table: &[u8]) -> bool {
    let map = ProbeMap::new(parts, receives);
    let receiving = map.len();
    let Some((count, compressed)) = table
        .strip_prefix(MAGIC)
        .and_then(<[u8]>::split_first_chunk::<4>)
    else {
        return false;
    };
    let expected = receiving.saturating_mul(PLANES);
    if receiving == 0 || u32::from_le_bytes(*count) as usize != receiving {
        return false;
    }
    let mut raw = Vec::with_capacity(expected);
    let limit = u64::try_from(expected)
        .unwrap_or(u64::MAX)
        .saturating_add(1);
    let read = ZlibDecoder::new(compressed)
        .take(limit)
        .read_to_end(&mut raw);
    if read.is_err() || raw.len() != expected {
        return false;
    }
    let vertices = parts
        .iter_mut()
        .filter(|part| receives(part))
        .flat_map(|part| &mut part.vertices);
    for (index, vertex) in vertices.enumerate() {
        for (plane, byte) in vertex.window.0.iter_mut().enumerate() {
            let at = plane
                .saturating_mul(receiving)
                .saturating_add(map.slot(index));
            *byte = raw.get(at).copied().unwrap_or(0);
        }
    }
    true
}
