//! Compiling and validating a `cockpit/controls.json` manifest against a [`Cockpit`].

use std::collections::{BTreeMap, BTreeSet};

use sim_aircraft_systems::{Cockpit, Control, ControlId, GuardKind, Travel};

use crate::error::Cockpit3dError;
use crate::schema::{ControlSpec, ControlsFile, GuardSpec, MotionSpec};

mod carriers;
mod contacts;
mod fitted;
mod flight;
mod lamps;
mod travel;

pub(crate) use contacts::SpringPair;
pub(crate) use flight::FlightCarrier;
pub(crate) use travel::{MotionAxis, Obb, TravelMap};
use travel::{compile_travel, parse_motion_axis, validate_obb};

#[derive(Debug, Clone)]
pub(crate) struct CompiledMotion {
    pub(crate) axis: MotionAxis,
    pub(crate) travel: TravelMap,
    pub(crate) prim_indices: Vec<usize>,
    pub(crate) shared_with_guard: Vec<bool>,
}

#[derive(Debug, Clone)]
pub(crate) struct CompiledGuard {
    pub(crate) motion: Option<(MotionAxis, f64, f64)>,
    pub(crate) touch: Option<Obb>,
    pub(crate) blocks_when_shut: bool,
    pub(crate) shares_control_prims: bool,
    pub(crate) separate_prim_indices: Vec<usize>,
}

#[derive(Debug, Clone)]
pub(crate) struct CompiledTouch {
    pub(crate) rocker: bool,
    pub(crate) obb: Obb,
    /// The motion that takes the box along. None does with a knob without ends: it is as
    /// round after any turn, and its box would swing out over its neighbours or away.
    pub(crate) motion_slot: Option<usize>,
    pub(crate) shares_guard: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct CompiledControl {
    pub(crate) id: ControlId,
    pub(crate) increases_down: bool,
    pub(crate) motion_slots: Vec<usize>,
    pub(crate) touches: Vec<CompiledTouch>,
    pub(crate) guard: Option<CompiledGuard>,
    /// The motions of other controls that take it along.
    pub(crate) carriers: Vec<usize>,
    /// The parts moved by the flight controls that it is mounted on.
    pub(crate) flight_carriers: Vec<usize>,
    /// It moves with the flight controls, on such a part or on a control that is on one.
    pub(crate) on_flight_controls: bool,
    /// The button a click on it pushes.
    pub(crate) push: Option<ControlId>,
    pub(crate) pair: Option<SpringPair>,
}

/// Validated 3D cockpit scene compiled from `cockpit/controls.json` and a [`Cockpit`].
///
/// Hollow or open-framed controls (such as control wheels, yokes, or open handles) should
/// declare multiple smaller `touch` boxes over their solid limbs rather than a single
/// enclosing box across the opening; see the crate-level documentation for details.
#[derive(Debug, Clone)]
pub struct CockpitScene {
    pub(crate) controls: Vec<CompiledControl>,
    pub(crate) motions: Vec<CompiledMotion>,
    pub(crate) flight_carriers: Vec<FlightCarrier>,
    pub(crate) topo_order: Vec<usize>,
    pub(crate) prim_paths: Vec<String>,
    prim_lookup: BTreeMap<String, usize>,
    control_lookup: BTreeMap<ControlId, usize>,
    left_out: Vec<String>,
    lamps: lamps::LampParts,
}

impl CockpitScene {
    /// Parses and validates `json` against `cockpit`.
    ///
    /// An entry with `"avionics": true` is of a control that avionics bring, and one with
    /// `"panel": "<id>"` of a control on that panel. The control, or the panel, may be missing
    /// from `cockpit`, and the entry is left out then ([`left_out`](Self::left_out)).
    ///
    /// Hollow or open-framed controls should supply multiple smaller `touch` boxes over
    /// solid limbs so controls behind an opening remain pickable, list `touch[].prims`
    /// matching `motion[].prims` for independent motions, and declare `carried_by` on
    /// controls mounted on moving limbs.
    ///
    /// # Errors
    ///
    /// Returns [`Cockpit3dError`] if the JSON is malformed, the schema version is unsupported,
    /// any control or guard disagrees with `cockpit`, geometry is degenerate, travel entries
    /// are missing, a `push` is no button that springs back, a carrier follows no flight
    /// control, `carried_by` references neither a control nor a carrier or forms a cycle, or two
    /// lamps share a name or a part.
    pub fn from_json(json: &str, cockpit: &Cockpit) -> Result<Self, Cockpit3dError> {
        let mut file: ControlsFile = serde_json::from_str(json)?;
        if file.schema_version != 1 {
            return Err(Cockpit3dError::UnsupportedSchema(file.schema_version));
        }
        fitted::install(&mut file.controls, file.fittings, cockpit)?;
        let left_out = fitted::leave_out_missing(&mut file.controls, cockpit);
        let mut seen = BTreeSet::new();
        let mut id_to_idx = BTreeMap::new();
        let mut prim_paths = Vec::new();
        let mut prim_lookup = BTreeMap::new();
        let mut controls = Vec::with_capacity(file.controls.len());
        let mut motions = Vec::new();
        let mut control_lookup = BTreeMap::new();

        for (idx, spec) in file.controls.iter().enumerate() {
            if !seen.insert(spec.id.as_str()) {
                return Err(Cockpit3dError::DuplicateControl(spec.id.clone()));
            }
            let cid = cockpit
                .find(&spec.id)
                .ok_or_else(|| Cockpit3dError::UnknownControl(spec.id.clone()))?;
            let inv = cockpit
                .control(cid)
                .ok_or_else(|| Cockpit3dError::UnknownControl(spec.id.clone()))?;
            id_to_idx.insert(spec.id.as_str(), idx);
            control_lookup.insert(cid, idx);
            let mut compiled = compile_control(
                spec,
                cid,
                inv,
                &mut motions,
                &mut prim_paths,
                &mut prim_lookup,
            )?;
            compiled.push = fitted::push_of(spec, inv, cockpit)?;
            controls.push(compiled);
        }

        contacts::bind(&file.controls, &mut controls, cockpit)?;
        let flight_carriers = flight::compile(&file.carriers, &file.controls)?;
        let topo_order = carriers::resolve(
            &file.controls,
            &id_to_idx,
            &flight_carriers,
            &mut controls,
            &motions,
        )?;
        Ok(Self {
            controls,
            motions,
            flight_carriers,
            topo_order,
            prim_paths,
            prim_lookup,
            control_lookup,
            left_out,
            lamps: lamps::LampParts::compile(file.lamps)?,
        })
    }

    /// Number of compiled controls in the scene.
    #[must_use]
    pub fn control_count(&self) -> usize {
        self.controls.len()
    }

    /// The controls of the manifest that come with avionics, or with a panel, and are not in the
    /// cockpit.
    #[must_use]
    pub fn left_out(&self) -> &[String] {
        &self.left_out
    }

    /// Whether a hand reaches the control `id` in the scene: it has boxes to touch, or a
    /// control with boxes operates it as a second contact.
    #[must_use]
    pub fn reaches(&self, id: ControlId) -> bool {
        self.controls.iter().any(|control| {
            !control.touches.is_empty()
                && (control.id == id
                    || control.push == Some(id)
                    || control.pair.as_ref().is_some_and(|pair| pair.button == id))
        })
    }

    /// All distinct USD prim paths animated by this scene.
    #[must_use]
    pub fn prim_paths(&self) -> &[String] {
        &self.prim_paths
    }

    /// Looks up the dense pose-buffer index for a USD prim path.
    #[must_use]
    pub fn prim_index(&self, path: &str) -> Option<usize> {
        self.prim_lookup.get(path).copied()
    }

    /// Whether the scene includes geometry for `id`.
    #[must_use]
    pub fn contains_control(&self, id: ControlId) -> bool {
        self.control_lookup.contains_key(&id)
    }
}

fn intern_prim(path: &str, paths: &mut Vec<String>, lookup: &mut BTreeMap<String, usize>) -> usize {
    if let Some(&idx) = lookup.get(path) {
        return idx;
    }
    let idx = paths.len();
    paths.push(path.to_owned());
    lookup.insert(path.to_owned(), idx);
    idx
}

fn compile_control(
    spec: &ControlSpec,
    cid: ControlId,
    inv: &Control,
    motions: &mut Vec<CompiledMotion>,
    prim_paths: &mut Vec<String>,
    prim_lookup: &mut BTreeMap<String, usize>,
) -> Result<CompiledControl, Cockpit3dError> {
    let guard_set: BTreeSet<&str> = spec
        .guard
        .as_ref()
        .map(|g| g.prims.iter().map(String::as_str).collect())
        .unwrap_or_default();
    let control_prims: BTreeSet<&str> = spec
        .prims
        .moving
        .iter()
        .chain(&spec.prims.follow)
        .map(String::as_str)
        .collect();
    let guard = match &spec.guard {
        Some(g) => Some(compile_guard(
            &spec.id,
            g,
            inv,
            &control_prims,
            prim_paths,
            prim_lookup,
        )?),
        None if inv.guard.is_some() => {
            return Err(Cockpit3dError::InvalidGuard {
                control: spec.id.clone(),
                detail: "inventory declares a guard but manifest omits it".to_owned(),
            });
        }
        None => None,
    };

    let (motion_slots, prim_to_slot) =
        compile_motions(spec, inv, &guard_set, motions, prim_paths, prim_lookup)?;
    let touches = compile_touches(spec, inv, &guard_set, &guard, &motion_slots, &prim_to_slot)?;
    Ok(CompiledControl {
        id: cid,
        increases_down: spec.increases_down,
        motion_slots,
        touches,
        guard,
        carriers: Vec::new(),
        flight_carriers: Vec::new(),
        on_flight_controls: false,
        pair: None,
        push: None,
    })
}

fn compile_motions<'a>(
    spec: &'a ControlSpec,
    inv: &Control,
    guard_set: &BTreeSet<&str>,
    motions: &mut Vec<CompiledMotion>,
    prim_paths: &mut Vec<String>,
    prim_lookup: &mut BTreeMap<String, usize>,
) -> Result<(Vec<usize>, BTreeMap<&'a str, usize>), Cockpit3dError> {
    let mut motion_slots = Vec::with_capacity(spec.motion.len());
    let mut prim_to_slot: BTreeMap<&'a str, usize> = BTreeMap::new();
    for ms in &spec.motion {
        let axis = parse_motion_axis(&spec.id, ms)?;
        let travel = compile_travel(&spec.id, inv, ms)?;
        let bound: Vec<&'a str> = if ms.prims.is_empty() {
            spec.prims
                .moving
                .iter()
                .chain(&spec.prims.follow)
                .map(String::as_str)
                .collect()
        } else {
            ms.prims.iter().map(String::as_str).collect()
        };
        let slot = motions.len();
        let mut prim_indices = Vec::with_capacity(bound.len());
        let mut shared_with_guard = Vec::with_capacity(bound.len());
        for p in bound {
            prim_to_slot.entry(p).or_insert(slot);
            prim_indices.push(intern_prim(p, prim_paths, prim_lookup));
            shared_with_guard.push(guard_set.contains(p));
        }
        motions.push(CompiledMotion {
            axis,
            travel,
            prim_indices,
            shared_with_guard,
        });
        motion_slots.push(slot);
    }
    Ok((motion_slots, prim_to_slot))
}

fn compile_touches(
    spec: &ControlSpec,
    inv: &Control,
    guard_set: &BTreeSet<&str>,
    guard: &Option<CompiledGuard>,
    motion_slots: &[usize],
    prim_to_slot: &BTreeMap<&str, usize>,
) -> Result<Vec<CompiledTouch>, Cockpit3dError> {
    let mut touches = Vec::with_capacity(spec.touch.len());
    for ts in &spec.touch {
        let obb = validate_obb(&spec.id, ts)?;
        let motion_slot = ts
            .prims
            .iter()
            .find_map(|p| prim_to_slot.get(p.as_str()).copied())
            .or_else(|| motion_slots.first().copied())
            .filter(|_| !matches!(inv.travel, Travel::Endless));
        let shares_guard = guard.as_ref().is_some_and(|g| {
            g.shares_control_prims && ts.prims.iter().any(|p| guard_set.contains(p.as_str()))
        });
        touches.push(CompiledTouch {
            rocker: ts.rocker,
            obb,
            motion_slot,
            shares_guard,
        });
    }
    Ok(touches)
}

fn compile_guard(
    ctrl_id: &str,
    spec: &GuardSpec,
    inv: &Control,
    control_prims: &BTreeSet<&str>,
    prim_paths: &mut Vec<String>,
    prim_lookup: &mut BTreeMap<String, usize>,
) -> Result<CompiledGuard, Cockpit3dError> {
    let expected_kind =
        inv.guard
            .as_ref()
            .map(|g| g.kind)
            .ok_or_else(|| Cockpit3dError::InvalidGuard {
                control: ctrl_id.to_owned(),
                detail: "manifest declares a guard but inventory has none".to_owned(),
            })?;
    let parsed_kind = match spec.kind.as_str() {
        "cover" => GuardKind::Cover,
        "gate" => GuardKind::Gate,
        "lift" => GuardKind::Lift,
        "pull" => GuardKind::Pull,
        "wire" => GuardKind::Wire,
        other => {
            return Err(Cockpit3dError::InvalidGuard {
                control: ctrl_id.to_owned(),
                detail: format!("unknown guard kind `{other}`"),
            });
        }
    };
    if parsed_kind != expected_kind {
        return Err(Cockpit3dError::InvalidGuard {
            control: ctrl_id.to_owned(),
            detail: format!(
                "manifest guard `{}` disagrees with inventory `{expected_kind:?}`",
                spec.kind
            ),
        });
    }
    let motion = match &spec.motion {
        Some(ms) => {
            let axis = parse_motion_axis(ctrl_id, ms)?;
            let (shut, open) = resolve_guard_travel(ctrl_id, ms)?;
            Some((axis, shut, open))
        }
        None => None,
    };
    let touch = spec
        .touch
        .as_ref()
        .map(|t| validate_obb(ctrl_id, t))
        .transpose()?;
    let shares_control_prims = spec
        .prims
        .iter()
        .any(|p| control_prims.contains(p.as_str()));
    let separate_prim_indices = spec
        .prims
        .iter()
        .filter(|p| !control_prims.contains(p.as_str()))
        .map(|p| intern_prim(p, prim_paths, prim_lookup))
        .collect();
    Ok(CompiledGuard {
        motion,
        touch,
        blocks_when_shut: matches!(parsed_kind, GuardKind::Cover | GuardKind::Wire),
        shares_control_prims,
        separate_prim_indices,
    })
}

fn resolve_guard_travel(ctrl_id: &str, ms: &MotionSpec) -> Result<(f64, f64), Cockpit3dError> {
    let pair = [
        ("shut", "open"),
        ("latched", "pulled"),
        ("latched", "lifted"),
    ]
    .into_iter()
    .find_map(|(k0, k1)| Some((*ms.travel.get(k0)?, *ms.travel.get(k1)?)));
    let (shut, open) = pair.ok_or_else(|| Cockpit3dError::InvalidGuard {
        control: ctrl_id.to_owned(),
        detail: "guard motion travel needs shut/open, latched/pulled, or latched/lifted".to_owned(),
    })?;
    if !shut.is_finite() || !open.is_finite() {
        return Err(Cockpit3dError::InvalidGuard {
            control: ctrl_id.to_owned(),
            detail: "guard travel values must be finite".to_owned(),
        });
    }
    Ok((shut, open))
}
