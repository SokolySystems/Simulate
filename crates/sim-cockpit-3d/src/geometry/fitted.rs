//! The entries of a manifest that depend on what is fitted: controls that only some
//! avionics bring, and knobs that push a button.

use sim_aircraft_systems::{Cockpit, Control, ControlId, Travel};

use crate::error::Cockpit3dError;
use crate::schema::ControlSpec;

/// Takes the entries of avionics' controls that `cockpit` does not have out of `specs`, and
/// out of what carries others, and returns their names. Any other entry stays, to be refused
/// when it names nothing.
pub(super) fn leave_out_missing(specs: &mut Vec<ControlSpec>, cockpit: &Cockpit) -> Vec<String> {
    let mut left_out = Vec::new();
    specs.retain(|spec| {
        let stays = !spec.avionics || cockpit.find(&spec.id).is_some();
        if !stays {
            left_out.push(spec.id.clone());
        }
        stays
    });
    for spec in specs {
        spec.carried_by
            .retain(|carrier| !left_out.contains(carrier));
    }
    left_out
}

/// The button that a click on the knob `inv` of `spec` pushes. That of a knob of avionics may
/// be missing, as the knob itself may.
pub(super) fn push_of(
    spec: &ControlSpec,
    inv: &Control,
    cockpit: &Cockpit,
) -> Result<Option<ControlId>, Cockpit3dError> {
    let Some(push) = &spec.push else {
        return Ok(None);
    };
    let refused = |detail| Cockpit3dError::InvalidPush {
        control: spec.id.clone(),
        push: push.clone(),
        detail,
    };
    if !matches!(inv.travel, Travel::Endless) {
        return Err(refused("only a knob without ends is clicked to push"));
    }
    let Some(id) = cockpit.find(push) else {
        return if spec.avionics {
            Ok(None)
        } else {
            Err(refused("the inventory does not have it"))
        };
    };
    let springs = cockpit.control(id).is_some_and(|button| {
        button.guard.is_none()
            && matches!(&button.travel, Travel::Detents { places, .. }
                if places.iter().any(|place| place.springs_back))
    });
    if springs {
        Ok(Some(id))
    } else {
        Err(refused("it is no button that springs back, or has a guard"))
    }
}
