//! Articulation joint matrices for OpenUSD aircraft parts (`evaluate_draws_exposed`).

use glam::{DMat4, DQuat, DVec3};
use sim_core::AirframeArticulation;

use super::{PartRole, UsdMeshPart, controls, dials};

pub(super) fn mount_vibration_matrix([rx, ry, rz]: [f64; 3]) -> DMat4 {
    DMat4::from_quat(
        DQuat::from_rotation_y(rx) * DQuat::from_rotation_x(ry) * DQuat::from_rotation_z(-rz),
    )
}

pub(super) fn joint_delta_matrix(part: &UsdMeshPart, art: &AirframeArticulation) -> DMat4 {
    if part.prim_path.starts_with("/P38g/")
        && let Some(delta) = p38_surface(part, art)
    {
        return delta;
    }
    if part.prim_path.starts_with("/P38g/Gear/") {
        return p38_gear(part, art);
    }
    let [comp_nose, comp_left, comp_right] = art.gear_compression_m;
    let [spin_nose, spin_left, spin_right] = art.wheel_phase_rad;
    let retract = (1.0 - art.gear_pos_norm.clamp(0.0, 1.0)).max(0.0);
    match part.role {
        PartRole::PropellerSpinner | PartRole::PropellerBlades => propeller_joint_matrix(part, art),
        PartRole::FlapLeft | PartRole::FlapRight => {
            DMat4::from_rotation_x(art.flap_deg.to_radians())
        }
        PartRole::AileronLeft => DMat4::from_rotation_x(art.left_aileron_rad),
        PartRole::AileronRight => DMat4::from_rotation_x(art.right_aileron_rad),
        PartRole::Elevator => DMat4::from_rotation_x(art.elevator_rad),
        PartRole::RuddervatorLeft => DMat4::from_rotation_x(art.elevator_rad - art.rudder_rad),
        PartRole::RuddervatorRight => DMat4::from_rotation_x(art.elevator_rad + art.rudder_rad),
        PartRole::Rudder => {
            let default_axis = DVec3::new(0.0, -0.261_309, 0.965_255);
            let axis = part
                .custom_hinge_axis
                .unwrap_or(default_axis)
                .normalize_or_zero();
            DMat4::from_axis_angle(axis, -art.rudder_rad)
        }
        PartRole::GearStruts if retract > 1e-4 => {
            DMat4::from_translation(DVec3::new(0.0, -retract * 0.45, retract * 1.15))
        }
        PartRole::LandingLight if retract > 1e-4 => {
            DMat4::from_translation(DVec3::new(0.0, 0.0, retract * 0.08))
                * DMat4::from_rotation_x(-retract * 1.35)
        }
        PartRole::SpringLeft => spring_leg(part, comp_left),
        PartRole::SpringRight => spring_leg(part, comp_right),
        PartRole::NoseWheel | PartRole::NoseFork => {
            let spin = if part.role == PartRole::NoseWheel {
                spin_nose
            } else {
                0.0
            };
            DMat4::from_translation(DVec3::new(0.0, -retract * 0.72, comp_nose + retract * 1.16))
                * DMat4::from_rotation_x(-retract * 1.35)
                * DMat4::from_rotation_z(-art.nosewheel_steer_rad)
                * DMat4::from_rotation_x(-spin)
        }
        PartRole::WheelLeft | PartRole::WheelRight | PartRole::BrakeLeft | PartRole::BrakeRight => {
            let (comp, spin) = match part.role {
                PartRole::WheelLeft => (comp_left, spin_left),
                PartRole::WheelRight => (comp_right, spin_right),
                PartRole::BrakeLeft => (comp_left, 0.0),
                _ => (comp_right, 0.0),
            };
            let t = DVec3::new(0.0, -retract * 0.78, comp + retract * 1.22);
            DMat4::from_translation(t) * DMat4::from_rotation_x(-retract * 1.35 - spin)
        }
        PartRole::InstrumentNeedle | PartRole::InstrumentDrum | PartRole::InstrumentCard => {
            dials::moving_part_matrix(part, &art.instrument_needles)
        }
        PartRole::InstrumentPlate(link) => link
            .pose(&art.instrument_needles.analog)
            .map_or(DMat4::IDENTITY, plate_motion),
        PartRole::CockpitControl => controls::control_matrix(&part.control_joints, art),
        // Glazing and printed placards can share the motion of their support.
        PartRole::CabinGlass | PartRole::CabinExterior | PartRole::DisplaySurface
            if !part.control_joints.is_empty() =>
        {
            controls::control_matrix(&part.control_joints, art)
        }
        _ => articulate_auxiliary_part(part, art),
    }
}

fn plate_motion(p: sim_indicate::analog::Pose) -> DMat4 {
    let travel = DVec3::new(f64::from(p.right_m), 0., -f64::from(p.down_m));
    DMat4::from_rotation_y(f64::from(p.rotation_rad)) * DMat4::from_translation(travel)
}

/// A rigid approximation to the deflected spring chord. Its origin follows
/// the axle. The inboard end slides into the sill as the leg levels out.
fn spring_leg(part: &UsdMeshPart, travel: f64) -> DMat4 {
    if travel.abs() < 1e-8 {
        return DMat4::IDENTITY;
    }
    let span = part
        .vertices
        .iter()
        .map(|v| {
            let [x, _, _] = v.position;
            f64::from(x)
        })
        .fold(0.0_f64, |a, b| if a.abs() > b.abs() { a } else { b });
    let angle = if span.abs() > 1e-6 {
        (travel / span).atan()
    } else {
        0.0
    };
    DMat4::from_translation(DVec3::Z * travel) * DMat4::from_rotation_y(angle)
}

fn propeller_joint_matrix(part: &UsdMeshPart, art: &AirframeArticulation) -> DMat4 {
    let r = part.prim_path.contains("PropRight");
    let s = if r {
        art.propeller_right.sense
    } else {
        art.propeller_sense
    };
    let ph = if r {
        art.propeller_right.phase_rad
    } else {
        art.propeller_phase_rad
    };
    let deg = if r {
        art.propeller_right.blade_angle_deg
    } else {
        art.propeller_blade_angle_deg
    };
    if part.prim_path.starts_with("/P38g/") {
        // The flight model integrates signed phase. The Curtiss blade frame
        // already sits on the pitch shaft at FS 61.875.
        let spin = DMat4::from_rotation_y(ph);
        return match (part.role, part.custom_hinge_axis) {
            (PartRole::PropellerBlades, Some(axis)) => {
                spin * DMat4::from_axis_angle(
                    axis.normalize_or_zero(),
                    (deg - sim_p38g::P38_BLADE_REST_DEG).to_radians(),
                )
            }
            _ => spin,
        };
    }
    let spin = DMat4::from_rotation_y(-s * ph);
    if part.role == PartRole::PropellerBlades
        && part.custom_hinge_axis.is_some_and(|a| a.x.abs() > 0.9)
    {
        spin * DMat4::from_rotation_x((deg - 24.0).to_radians())
    } else {
        spin
    }
}

fn articulate_auxiliary_part(part: &UsdMeshPart, art: &AirframeArticulation) -> DMat4 {
    let [cl, cr] = art.coolant_flap_norm;
    let [ol, or] = art.oil_shutter_norm;
    let [tr, tp, ty] = art.trim_tab_rad;
    let path = part.prim_path.as_str();
    let sign = part.custom_hinge_axis.map_or(1.0, |a| a.z.signum());
    if path.contains("CoolantFlap") {
        let v = if path.contains("Left") { cl } else { cr };
        DMat4::from_rotation_z(sign * v.clamp(0.0, 1.0) * 0.48)
    } else if path.contains("OilShutter") {
        let v = if path.contains("Left") { ol } else { or };
        DMat4::from_rotation_x(-v.clamp(0.0, 1.0) * 0.45)
    } else if path.contains("ElevatorTrimTab") {
        DMat4::from_rotation_x(art.elevator_rad - tp)
    } else if path.contains("AileronTrimTab") {
        DMat4::from_rotation_x(art.left_aileron_rad - tr)
    } else if path.contains("GearDoor") {
        let open = part.custom_hinge_axis.unwrap_or(DVec3::Y * 1.45);
        let fraction = if path.starts_with("/P38g/") {
            sim_p38g::P38GearPose::door_fraction(art.gear_pos_norm)
        } else {
            art.gear_pos_norm.clamp(0.0, 1.0)
        };
        DMat4::from_quat(DQuat::from_scaled_axis(open * fraction))
    } else if path.contains("RudderTrimTab") {
        DMat4::from_rotation_z(-(art.rudder_rad - ty))
    } else {
        DMat4::IDENTITY
    }
}

/// A tab rotates about its own hinge in the parent's moving frame.
/// The aileron and its tab follow different swept lines.
fn p38_surface(part: &UsdMeshPart, art: &AirframeArticulation) -> Option<DMat4> {
    let axis = part.custom_hinge_axis?.normalize_or_zero();
    let name = part.prim_path.rsplit('/').next()?;
    let angle = if name.starts_with("Aileron") {
        if name.contains("Right") {
            art.right_aileron_rad
        } else {
            art.left_aileron_rad
        }
    } else if name.starts_with("Elevator") {
        art.elevator_rad
    } else if name.starts_with("Rudder") {
        -art.rudder_rad
    } else if name.starts_with("Flap") || name.starts_with("FowlerRail") {
        let angle_deg = art.flap_deg.clamp(0.0, 40.0);
        let slide = DMat4::from_translation(sim_p38g::FOWLER_TRAVEL_M * (angle_deg / 40.0));
        return Some(if name.starts_with("FowlerRail") {
            slide
        } else {
            slide * DMat4::from_axis_angle(axis, angle_deg.to_radians())
        });
    } else {
        return None;
    };
    let parent = DMat4::from_axis_angle(axis, angle);
    let Some(t) = part.control_joints.first() else {
        return Some(parent);
    };
    let controls::ControlChannel::Trim(i) = t.channel else {
        return None;
    };
    let delta = art.trim_tab_rad.get(i)? * t.per_unit.signum();
    Some(
        parent
            * DMat4::from_translation(t.origin)
            * DMat4::from_axis_angle(t.axis.normalize(), delta)
            * DMat4::from_translation(-t.origin),
    )
}

fn p38_gear(part: &UsdMeshPart, art: &AirframeArticulation) -> DMat4 {
    sim_p38g::P38GearPose {
        extension: art.gear_pos_norm,
        compression_m: art.gear_compression_m,
        phase_rad: art.wheel_phase_rad,
        steer_rad: art.nosewheel_steer_rad,
    }
    .delta(&part.prim_path)
    .unwrap_or(DMat4::IDENTITY)
}
