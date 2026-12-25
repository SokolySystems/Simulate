//! Share baked values within one part in the detailed Skyhawk. Occlusion rays
//! start 10 mm above the sheet. Multiple vertices within that scale often
//! describe the same patch. Group in local space so hinges never share light.

use std::collections::HashMap;

use glam::Vec3;

use super::UsdMeshPart;

/// Table slots in first-vertex order. Other airframes retain their dense layout.
pub(super) struct ProbeMap {
    slots: Vec<usize>,
    leaders: Vec<usize>,
    count: usize,
}

impl ProbeMap {
    /// The same order is used by the baker and by the runtime table reader.
    pub(super) fn new(parts: &[UsdMeshPart], receives: fn(&UsdMeshPart) -> bool) -> Self {
        let share = parts.first().is_some_and(|p| p.detail.share_light_probes);
        let mut leaders = Vec::new();
        let mut slots = Vec::new();
        let mut count = 0_usize;
        for part in parts.iter().filter(|p| receives(p)) {
            if !share {
                count = count.saturating_add(part.vertices.len());
                continue;
            }
            let mut patch = HashMap::new();
            for v in &part.vertices {
                let key = (
                    (Vec3::from_array(v.position) * 96.0).round().as_ivec3(),
                    (Vec3::from_array(v.normal) * 3.0).round().as_ivec3(),
                );
                let slot = patch.entry(key).or_insert_with(|| {
                    leaders.push(slots.len());
                    count = count.wrapping_add(1);
                    leaders.len().saturating_sub(1)
                });
                slots.push(*slot);
            }
        }
        Self {
            slots,
            leaders,
            count,
        }
    }

    /// Number of stored rows.
    pub(super) fn len(&self) -> usize {
        self.count
    }

    /// Which sample lights a given vertex.
    pub(super) fn slot(&self, index: usize) -> usize {
        self.slots.get(index).copied().unwrap_or(index)
    }

    /// Whether this vertex contributes a row of its own.
    pub(super) fn first(&self, index: usize) -> bool {
        self.leaders
            .get(self.slot(index))
            .is_none_or(|&leader| leader == index)
    }

    /// Supply one representative index per window sample for ray tracing.
    #[cfg(test)]
    pub(super) fn shared(self) -> Option<(Vec<usize>, Vec<usize>)> {
        (!self.slots.is_empty()).then_some((self.leaders, self.slots))
    }
}
