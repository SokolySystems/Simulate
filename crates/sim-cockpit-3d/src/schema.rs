//! Serde representation of `cockpit/controls.json` (schema version 1).

use std::collections::BTreeMap;

use serde::Deserialize;

/// Top-level `cockpit/controls.json` document.
#[derive(Debug, Deserialize)]
pub(crate) struct ControlsFile {
    pub(crate) schema_version: u32,
    #[serde(default)]
    pub(crate) controls: Vec<ControlSpec>,
}

/// One control entry from the manifest.
#[derive(Debug, Deserialize)]
pub(crate) struct ControlSpec {
    pub(crate) id: String,
    /// The control comes with avionics, which not every aircraft of the model has: without
    /// them the entry is left out.
    #[serde(default)]
    pub(crate) avionics: bool,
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
