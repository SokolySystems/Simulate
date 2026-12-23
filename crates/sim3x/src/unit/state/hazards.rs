//! What one display shows of the hazards.

use super::super::act::HazardAct;

/// The rings of the traffic page at each of its ranges, nautical miles, inner and outer.
const RINGS_NM: [[f64; 2]; 4] = [[0.5, 2.0], [2.0, 6.0], [6.0, 12.0], [12.0, 40.0]];

/// What one display shows of the hazards.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct HazardLook {
    /// Place of the traffic page's range among [`RINGS_NM`].
    traffic_range: usize,
    /// Name of the aircraft picked out on the traffic page.
    pub(crate) chosen: Option<String>,
    /// The radar pictures of the last hour run.
    pub(crate) animated: bool,
}

impl Default for HazardLook {
    fn default() -> Self {
        Self {
            traffic_range: 1,
            chosen: None,
            animated: false,
        }
    }
}

impl HazardLook {
    /// The rings of the traffic page, nautical miles, inner and outer.
    pub(crate) fn rings_nm(&self) -> [f64; 2] {
        let [_, smallest, ..] = RINGS_NM;
        RINGS_NM
            .get(self.traffic_range)
            .copied()
            .unwrap_or(smallest)
    }

    pub(crate) fn act(&mut self, act: HazardAct) {
        match act {
            HazardAct::ZoomTraffic(steps) => {
                let last = RINGS_NM.len() as i32 - 1;
                self.traffic_range = (self.traffic_range as i32 - steps).clamp(0, last) as usize;
            }
            HazardAct::Choose(ident) => self.chosen = ident,
            HazardAct::Animate => self.animated = !self.animated,
        }
    }
}

/// Seconds the relative vectors look ahead on a picture whose edge is at `range_nm`.
pub(crate) fn look_ahead_s(range_nm: f64) -> f64 {
    match range_nm {
        ..=2.0 => 30.0,
        ..=6.0 => 60.0,
        ..=12.0 => 120.0,
        _ => 300.0,
    }
}
