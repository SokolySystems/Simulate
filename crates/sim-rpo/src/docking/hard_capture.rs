//! Hard-capture interface: mating flange, hook pairs, and guide pins.

use glam::DVec3;

use super::frames::Body;
use super::interface_forces::{ForceItem, ForceSource, MechanismInputs};
use super::mechanism_sources::{GUIDE_PIN_COUNT, HOOK_COUNT};

const HOOK_REACH_FACTOR: f64 = 3.0;

fn hook_travel(inputs: &MechanismInputs<'_>) -> f64 {
    use super::sequence::DockingPhase;
    match inputs.phase {
        DockingPhase::HooksClosing => {
            (inputs.phase_time_s / inputs.spec.hard_capture.close_time_s).clamp(0.0, 1.0)
        }
        DockingPhase::HardDocked => 1.0,
        _ => 0.0,
    }
}

/// Enumerates flange, hook, and guide-pin forces on the passive client.
pub fn visit_hard_capture(inputs: &MechanismInputs<'_>, sink: &mut dyn FnMut(&ForceItem)) {
    let hard = &inputs.spec.hard_capture;
    let (port, scm) = (&inputs.frames.port, &inputs.frames.scm);
    let outward = port.rot.z_axis;
    let travel = hook_travel(inputs);
    let stretch_at_preload =
        hard.preload_n * (1.0 / hard.hook_stiffness_n_m + 1.0 / hard.flange_contact.stiffness);
    let hook_tip = hard.ready_gap_m * (1.0 - travel) - stretch_at_preload * travel;
    let pin_every = HOOK_COUNT / GUIDE_PIN_COUNT;
    for (i, station) in inputs.layout.stations.iter().enumerate() {
        let world = scm.point(*station);
        let seen = port.to_local(world);
        let gap = seen.z;
        if gap > hard.pin_height_m {
            continue;
        }
        let item = |source, force| ForceItem {
            source,
            from: Body::Servicer,
            on: Body::Client,
            from_point: world,
            on_point: world,
            force,
        };
        let relative = scm.velocity_at(world) - port.velocity_at(world);
        if gap < 0.0 {
            let force = hard.flange_contact.force(-gap, outward, relative);
            sink(&item(ForceSource::Flange(i), force));
        }
        let stretch = gap - hook_tip;
        if inputs.phase.hooks_on() && stretch > 0.0 && gap < HOOK_REACH_FACTOR * hard.ready_gap_m {
            let tension = hard.hook_stiffness_n_m * stretch;
            sink(&item(ForceSource::Hook(i), -outward * tension));
        }
        if i.is_multiple_of(pin_every) {
            let offset = DVec3::new(seen.x - station.x, seen.y - station.y, 0.0);
            let miss = offset.length();
            if miss > hard.pin_play_m {
                let force = offset * (-hard.pin_stiffness_n_m * (miss - hard.pin_play_m) / miss);
                sink(&item(ForceSource::Pin(i / pin_every), port.rot * force));
            }
        }
    }
}
