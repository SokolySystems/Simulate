//! Serde representation of `cockpit/controls.json` (schema version 1).

use std::collections::BTreeMap;

use serde::Deserialize;

/// Top-level `cockpit/controls.json` document.
#[derive(Debug, Deserialize)]
pub(crate) struct ControlsFile {
    pub(crate) schema_version: u32,
    #[serde(default)]
    pub(crate) carriers: Vec<CarrierSpec>,
    #[serde(default)]
    pub(crate) controls: Vec<ControlSpec>,
    /// Alternative hardware fitted by a systems installation, selected by panel and id.
    #[serde(default)]
    pub(crate) fittings: Vec<ControlSpec>,
    #[serde(default)]
    pub(crate) lamps: Vec<LampSpec>,
}

/// A part that moves with the flight controls and has controls on it, but is none itself.
#[derive(Debug, Deserialize)]
pub(crate) struct CarrierSpec {
    /// The name that `carried_by` gives it.
    pub(crate) id: String,
    /// Its joints, the outermost first.
    pub(crate) joints: Vec<JointSpec>,
}

/// One joint of a carrier. Its travel is that at `least` and `most` of the flight control,
/// which are full forward and full aft, or full left and full right.
#[derive(Debug, Deserialize)]
pub(crate) struct JointSpec {
    /// The flight control it follows, `pitch` or `roll`.
    pub(crate) channel: String,
    #[serde(flatten)]
    pub(crate) motion: MotionSpec,
}

/// A lamp that avionics light, and the parts that glow with it.
#[derive(Debug, Deserialize)]
pub(crate) struct LampSpec {
    /// Its name among the lamps. A control may have the same.
    pub(crate) id: String,
    #[serde(default)]
    pub(crate) prims: Vec<String>,
}

/// An adjacent spring button operated by the same thumb as a directional switch.
#[derive(Debug, Deserialize)]
pub(crate) struct PairSpec {
    pub(crate) button: String,
    /// One named spring detent per picking box.
    pub(crate) places: Vec<String>,
}

/// One control entry from the manifest.
#[derive(Debug, Deserialize)]
pub(crate) struct ControlSpec {
    pub(crate) id: String,
    /// A fitting relinquishes its hardware to any of these avionics controls.
    #[serde(default)]
    pub(crate) fallback_for: Vec<String>,
    #[serde(default)]
    pub(crate) pair: Option<PairSpec>,
    /// More travel by moving the hand down the instrument panel.
    #[serde(default)]
    pub(crate) increases_down: bool,
    /// The control comes with avionics, which not every aircraft of the model has: without
    /// them the entry is left out.
    #[serde(default)]
    pub(crate) avionics: bool,
    /// The panel the control is on, where not every aircraft of the model has that panel:
    /// without it the entry is left out.
    #[serde(default)]
    pub(crate) panel: Option<String>,
    /// The button that a click on this knob without ends pushes.
    #[serde(default)]
    pub(crate) push: Option<String>,
    #[serde(default)]
    pub(crate) prims: PrimsSpec,
    #[serde(default)]
    pub(crate) touch: Vec<TouchBoxSpec>,
    #[serde(default)]
    pub(crate) motion: Vec<MotionSpec>,
    #[serde(default)]
    pub(crate) guard: Option<GuardSpec>,
    /// The controls and carriers it is mounted on.
    #[serde(default)]
    pub(crate) carried_by: Vec<String>,
}

/// USD prim paths owned by a control.
#[derive(Debug, Default, Deserialize)]
pub(crate) struct PrimsSpec {
    #[serde(default)]
    pub(crate) moving: Vec<String>,
    #[serde(default)]
    pub(crate) follow: Vec<String>,
}

/// An oriented bounding box in USD airframe rest coordinates.
#[derive(Debug, Deserialize)]
pub(crate) struct TouchBoxSpec {
    /// A rocker is pressed into its visible face. Its third box axis points out.
    #[serde(default)]
    pub(crate) rocker: bool,
    #[serde(default)]
    pub(crate) prims: Vec<String>,
    pub(crate) centre: [f64; 3],
    pub(crate) axes: [[f64; 3]; 3],
    pub(crate) half: [f64; 3],
}

/// One rigid turn or slide motion attached to a control (or a subset of its prims).
#[derive(Debug, Deserialize)]
pub(crate) struct MotionSpec {
    #[serde(rename = "type")]
    pub(crate) kind: String,
    pub(crate) origin: [f64; 3],
    pub(crate) axis: [f64; 3],
    /// The travel at each place by its name, at `least` and `most` of a range, or of one
    /// `step` of a knob without ends.
    #[serde(default)]
    pub(crate) travel: BTreeMap<String, f64>,
    /// The detent photographed in the authored mesh, if different from inventory rest.
    #[serde(default)]
    pub(crate) drawn_at: Option<String>,
    #[serde(default)]
    pub(crate) prims: Vec<String>,
}

/// A physical or logical guard over a control.
#[derive(Debug, Deserialize)]
pub(crate) struct GuardSpec {
    pub(crate) kind: String,
    #[serde(default)]
    pub(crate) prims: Vec<String>,
    #[serde(default)]
    pub(crate) motion: Option<MotionSpec>,
    #[serde(default)]
    pub(crate) touch: Option<TouchBoxSpec>,
}
