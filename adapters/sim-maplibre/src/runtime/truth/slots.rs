//! Which built-in truth slots a frame renders.
//!
//! The OTW and sensor slots share one `HeadlessMap`. A registered slot left out of a
//! frame keeps the tiles and drapes it last retained (`maplibre`'s multi-view residency
//! floor unions them into the frame's retention set), so a host may render the sensor
//! slot only on frames with a sensor exposure without evicting the OTW slot's terrain.

use maplibre::headless::{CoveringPolicy, ViewSlotConfig, ViewSlotId, map::HeadlessMap};

use super::super::validate_size;
use super::TruthSceneFrame;
use crate::{ConformalFrameStamp, MapAdapterError, entity_depth_probes};

/// Which built-in [`super::TruthSceneMap`] slots a frame may render.
///
/// A slot renders only when its bit is set *and* the frame supplies its stamp. Slots left
/// out are not stepped at all: their camera, tiles, and drapes stay untouched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TruthSlotMask {
    /// Primary OTW slot (and its stereo companion).
    pub otw: bool,
    /// Optical / EVS sensor slot.
    pub sensor: bool,
}

impl TruthSlotMask {
    /// OTW and sensor slots.
    pub const BOTH: Self = Self {
        otw: true,
        sensor: true,
    };
    /// OTW slot (and stereo companion) only.
    pub const OTW_ONLY: Self = Self {
        otw: true,
        sensor: false,
    };
    /// Sensor slot only.
    pub const SENSOR_ONLY: Self = Self {
        otw: false,
        sensor: true,
    };
}

/// Built-in slots one frame renders, after combining the mask with the supplied stamps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct SlotPlan {
    pub(super) otw: bool,
    pub(super) stereo: bool,
    pub(super) sensor: bool,
}

/// Plans which built-in slots render. The stereo companion reuses the primary OTW covering,
/// so it renders only alongside it.
pub(super) const fn plan_slots(
    mask: TruthSlotMask,
    has_otw_stamp: bool,
    has_stereo: bool,
    has_sensor_stamp: bool,
) -> SlotPlan {
    let otw = mask.otw && has_otw_stamp;
    SlotPlan {
        otw,
        stereo: otw && has_stereo,
        sensor: mask.sensor && has_sensor_stamp,
    }
}

impl super::TruthSceneMap {
    /// Terrain drapes the last frame drew again for the views it rendered. A view
    /// draws a bounded number of its drapes a frame, so a host that needs a view
    /// whole, such as one reading its pixels back, draws until a frame redraws none.
    #[must_use]
    pub fn drape_redraws_last_frame(&self) -> u32 {
        self.map.last_frame_stats().drape_redraws
    }

    /// Terrain drapes shown on the OTW slot that are still loading or waiting to bake.
    #[must_use]
    pub fn otw_pending_drapes(&self) -> usize {
        self.map
            .view_slot_pending_drapes(self.otw_slot)
            .unwrap_or(0)
    }

    pub(super) fn planned_views(
        &self,
        frame: &TruthSceneFrame<'_>,
        plan: SlotPlan,
    ) -> Vec<(ViewSlotId, [u32; 2], ConformalFrameStamp, CoveringPolicy)> {
        let mut views = Vec::with_capacity(3_usize.saturating_add(frame.extra_camera_slots.len()));
        if let Some(otw_stamp) = frame.otw_stamp.filter(|_| plan.otw) {
            views.push((
                self.otw_slot,
                self.otw_size,
                otw_stamp,
                CoveringPolicy::Independent,
            ));
        }
        if let (Some(right_slot), Some(right_stamp), true) =
            (self.otw_right_slot, frame.stereo_right_stamp, plan.stereo)
        {
            views.push((
                right_slot,
                self.otw_size,
                right_stamp,
                CoveringPolicy::StereoReuse(self.otw_slot),
            ));
        }
        if let Some(sensor_stamp) = frame.sensor_stamp.filter(|_| plan.sensor) {
            views.push((
                self.sensor_slot,
                self.sensor_size,
                sensor_stamp,
                CoveringPolicy::Independent,
            ));
        }
        for &(slot, stamp) in frame.extra_camera_slots {
            let size = self
                .extra_slots
                .get(&slot)
                .copied()
                .unwrap_or(self.sensor_size);
            views.push((slot, size, stamp, CoveringPolicy::Independent));
        }
        views
    }

    pub(super) fn submit_probes(
        &mut self,
        slot: ViewSlotId,
        viewport_px: [u32; 2],
        stamp: &ConformalFrameStamp,
        frame: &TruthSceneFrame<'_>,
    ) -> Result<(), MapAdapterError> {
        let probes = entity_depth_probes(stamp, viewport_px, frame.entities, Some(slot));
        if !probes.is_empty() {
            let _request = self
                .map
                .set_view_slot_depth_probes(slot, probes)
                .map_err(|source| MapAdapterError::MultiView { source })?;
        }
        Ok(())
    }
}

pub(super) fn register_core_slots(
    map: &mut HeadlessMap,
    otw_size: [u32; 2],
    sen_size: [u32; 2],
    stereo_otw: bool,
    otw_depth_readout: bool,
) -> Result<(ViewSlotId, Option<ViewSlotId>, ViewSlotId), MapAdapterError> {
    let [otw_phys, sen_phys] = [
        validate_size(otw_size[0], otw_size[1])?,
        validate_size(sen_size[0], sen_size[1])?,
    ];
    let otw_slot = map.register_view_slot(ViewSlotConfig {
        size: otw_phys,
        depth_readout: otw_depth_readout,
    });
    let otw_right_slot = stereo_otw.then(|| {
        map.register_view_slot(ViewSlotConfig {
            size: otw_phys,
            depth_readout: false,
        })
    });
    let sensor_slot = map.register_view_slot(ViewSlotConfig {
        size: sen_phys,
        depth_readout: true,
    });
    Ok((otw_slot, otw_right_slot, sensor_slot))
}
