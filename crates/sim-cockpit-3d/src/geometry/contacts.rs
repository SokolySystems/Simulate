//! A split rocker. Its enabling contact has no independent pointer target.
use super::{CompiledControl, ControlSpec};
use crate::error::Cockpit3dError;
use sim_aircraft_systems::{Cockpit, ControlId, ControlKind, Travel};
use std::collections::BTreeSet;

#[derive(Clone, Debug)]
pub(crate) struct SpringPair {
    pub(crate) button: ControlId,
    pub(crate) released: u8,
    pub(crate) neutral: u8,
    pub(crate) ends: Vec<u8>,
}

fn pair(spec: &ControlSpec, cockpit: &Cockpit) -> Option<SpringPair> {
    let p = spec.pair.as_ref()?;
    let id = cockpit.find(&spec.id)?;
    let button = cockpit.find(&p.button)?;
    let arm = cockpit.control(button)?;
    let switch = cockpit.control(id)?;
    if id.panel != button.panel
        || arm.kind != ControlKind::Button
        || switch.guard.is_some()
        || arm.guard.is_some()
        || spec.push.is_some()
        || id == button
    {
        return None;
    }
    let Travel::Detents { places, rest } = &arm.travel else {
        return None;
    };
    let released = *rest;
    if places.len() != 2
        || places.get(usize::from(released))?.springs_back
        || !places.iter().any(|p| p.springs_back)
    {
        return None;
    }
    let Travel::Detents { places, rest } = &switch.travel else {
        return None;
    };
    if p.places.len() != spec.touch.len()
        || p.places.is_empty()
        || places.get(usize::from(*rest))?.springs_back
    {
        return None;
    }
    let mut ends = Vec::with_capacity(p.places.len());
    for name in &p.places {
        let k = switch.place_called(name)?;
        if !places.get(usize::from(k))?.springs_back {
            return None;
        }
        ends.push(k);
    }
    Some(SpringPair {
        button,
        released,
        neutral: *rest,
        ends,
    })
}

pub(super) fn bind(
    specs: &[ControlSpec],
    controls: &mut [CompiledControl],
    cockpit: &Cockpit,
) -> Result<(), Cockpit3dError> {
    let mut used: BTreeSet<_> = controls
        .iter()
        .flat_map(|c| [Some(c.id), c.push])
        .flatten()
        .collect();
    for (spec, c) in specs.iter().zip(controls) {
        if spec.pair.is_none() {
            continue;
        }
        let contacts=pair(spec,cockpit)
            .filter(|p|used.insert(p.button))
            .ok_or_else(||Cockpit3dError::InvalidGeometry{
                control:spec.id.clone(),
                detail:"a pair needs spring targets and a dedicated spring button on the same panel",
            })?;
        c.pair = Some(contacts);
    }
    Ok(())
}
