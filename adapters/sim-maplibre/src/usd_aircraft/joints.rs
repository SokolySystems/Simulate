//! Articulation joint matrices for OpenUSD aircraft parts (`evaluate_draws_exposed`).

use glam::{DMat4, DQuat, DVec3};
use sim_core::AirframeArticulation;

use super::{PartRole, UsdMeshPart, controls, dials};

pub(super) fn mount_vibration_matrix([rx, ry, rz]: [f64; 3]) -> DMat4 {
    DMat4::from_quat(
        DQuat::from_rotation_y(rx) * DQuat::from_rotation_x(ry) * DQuat::from_rotation_z(-rz),
    )
}

/// False for purely static roles without control joints or moving prim names,
/// letting `evaluate_draws_exposed` skip `joint_delta_matrix`.
pub(super) fn part_may_articulate(part: &UsdMeshPart) -> bool {
    if !part.control_joints.is_empty() || part.prim_path.starts_with("/Wp3d/") {
        return true;
    }
    let static_role = matches!(
        part.role,
        PartRole::CabinInterior
            | PartRole::CabinExterior
            | PartRole::WingStructure
            | PartRole::NoseCowling
            | PartRole::DisplaySurface
            | PartRole::NavReadout(_)
            | PartRole::CabinGlass
            | PartRole::PilotFigure
            | PartRole::BeaconLight
    );
    if !static_role {
        return true;
    }
    let p = part.prim_path.as_str();
    p.contains("CoolantFlap")
        || p.contains("OilShutter")
        || p.contains("TrimTab")
        || p.contains("GearDoor")
        || p.starts_with("/P38g/Gear/")
        || (p.starts_with("/P38g/")
            && (p.contains("Aileron")
                || p.contains("Elevator")
                || p.contains("Rudder")
                || p.contains("Flap")
                || p.contains("FowlerRail")))
}

fn vehicle_joint_override(part: &UsdMeshPart, art: &AirframeArticulation) -> Option<DMat4> {
    if part.prim_path.starts_with("/P38g/") {
        if let Some(delta) = p38_surface(part, art) {
            return Some(delta);
        }
        if part.prim_path.starts_with("/P38g/Gear/") {
            return Some(p38_gear(part, art));
        }
    } else if part.prim_path.starts_with("/Wp3d/") {
        if let Some(delta) = wp3d_surface(part, art) {
            return Some(delta);
        }
        if part.prim_path.starts_with("/Wp3d/Gear/") {
            return Some(wp3d_gear(part, art));
        }
        if part.prim_path.starts_with("/Wp3d/Radome/LfBellyForwardCap")
            || part.prim_path.starts_with("/Wp3d/Radome/LfBellyAftShell")
        {
            let drop = sim_wp3d::lf_radome_offset_m(art.gear_pos_norm);
            return Some(DMat4::from_translation(DVec3::Z * drop));
        }
    }
    None
}

pub(super) fn joint_delta_matrix(part: &UsdMeshPart, art: &AirframeArticulation) -> DMat4 {
    if let Some(delta) = vehicle_joint_override(part, art) {
        return delta;
    }
    let [comp_nose, comp_left, comp_right] = art.gear_compression_m;
    let [spin_nose, spin_left, spin_right] = art.wheel_phase_rad;
    let retract = (1.0 - art.gear_pos_norm.clamp(0.0, 1.0)).max(0.0);
    match part.role {
        PartRole::PropellerSpinner | PartRole::PropellerBlades => propeller_joint_matrix(part, art),
        PartRole::FlapLeft | PartRole::FlapRight => {
            surface_with_joints(DMat4::from_rotation_x(art.flap_deg.to_radians()), part, art)
        }
        PartRole::AileronLeft => {
            surface_with_joints(DMat4::from_rotation_x(art.left_aileron_rad), part, art)
        }
        PartRole::AileronRight => {
            surface_with_joints(DMat4::from_rotation_x(art.right_aileron_rad), part, art)
        }
        PartRole::Elevator => {
            surface_with_joints(DMat4::from_rotation_x(art.elevator_rad), part, art)
        }
        PartRole::RuddervatorLeft => DMat4::from_rotation_x(art.elevator_rad - art.rudder_rad),
        PartRole::RuddervatorRight => DMat4::from_rotation_x(art.elevator_rad + art.rudder_rad),
        PartRole::Rudder => {
            let default_axis = DVec3::new(0.0, -0.261_309, 0.965_255);
            let axis = part
                .custom_hinge_axis
                .unwrap_or(default_axis)
                .normalize_or_zero();
            surface_with_joints(DMat4::from_axis_angle(axis, -art.rudder_rad), part, art)
        }
        PartRole::GearStruts if !part.control_joints.is_empty() => {
            controls::control_matrix(&part.control_joints, art)
        }
        PartRole::LandingLight | PartRole::GearStruts if is_retracting_lamp(part, retract) => {
            DMat4::from_translation(DVec3::new(0.0, 0.0, retract * 0.08))
                * DMat4::from_rotation_x(-retract * 1.35)
        }
        PartRole::GearStruts if retract > 1e-4 => {
            DMat4::from_translation(DVec3::new(0.0, -retract * 0.45, retract * 1.15))
        }
        PartRole::SpringLeft => spring_leg_with_joints(part, comp_left, art),
        PartRole::SpringRight => spring_leg_with_joints(part, comp_right, art),
        PartRole::NoseWheel | PartRole::NoseFork => {
            nose_gear_matrix(part, art, comp_nose, spin_nose)
        }
        PartRole::WheelLeft | PartRole::WheelRight | PartRole::BrakeLeft | PartRole::BrakeRight => {
            main_gear_matrix(part, art, [comp_left, comp_right], [spin_left, spin_right])
        }
        PartRole::InstrumentNeedle | PartRole::InstrumentDrum | PartRole::InstrumentCard => {
            dials::moving_part_matrix(part, &art.instrument_needles)
        }
        PartRole::InstrumentPlate(link) => link
            .pose(&art.instrument_needles.analog)
            .map_or(DMat4::IDENTITY, plate_motion),
        PartRole::CockpitControl => controls::control_matrix(&part.control_joints, art),
        // Glazing, exterior panels, wing hardware, and placards may carry control joints.
        PartRole::CabinGlass
        | PartRole::CabinExterior
        | PartRole::CabinInterior
        | PartRole::WingHardware
        | PartRole::DisplaySurface
            if !part.control_joints.is_empty() =>
        {
            controls::control_matrix(&part.control_joints, art)
        }
        _ => articulate_auxiliary_part(part, art),
    }
}

fn is_retracting_lamp(part: &UsdMeshPart, retract: f64) -> bool {
    retract > 1e-4
        && (part.role == PartRole::LandingLight
            || part.prim_path == "/P38g/Lights/LandingLightHousing")
}

fn surface_with_joints(surface: DMat4, part: &UsdMeshPart, art: &AirframeArticulation) -> DMat4 {
    if part.control_joints.is_empty() {
        return surface;
    }
    let split = part
        .control_joints
        .iter()
        .position(|j| {
            matches!(
                j.channel,
                controls::ControlChannel::Tab(_) | controls::ControlChannel::Trim(_)
            )
        })
        .unwrap_or(part.control_joints.len());
    let Some((outer, inner)) = part.control_joints.split_at_checked(split) else {
        return surface;
    };
    let placed = if outer.is_empty() {
        surface
    } else {
        controls::control_matrix(outer, art) * surface
    };
    if inner.is_empty() {
        return placed;
    }
    surface_tab_matrix(placed, inner, art)
}

fn surface_tab_matrix(
    placed: DMat4,
    joints: &[controls::ControlJoint],
    art: &AirframeArticulation,
) -> DMat4 {
    if joints.len() == 1
        && let Some(t) = joints.first()
        && !t.slides
        && let controls::ControlChannel::Trim(i) = t.channel
        && (t.per_unit.abs() - 1.0).abs() < 1e-9
    {
        let delta = art.trim_tab_rad.get(i).copied().unwrap_or(0.0) * t.per_unit.signum();
        return placed
            * DMat4::from_translation(t.origin)
            * DMat4::from_axis_angle(t.axis.normalize_or_zero(), delta)
            * DMat4::from_translation(-t.origin);
    }
    placed * controls::control_matrix(joints, art)
}

fn spring_leg_with_joints(part: &UsdMeshPart, comp: f64, art: &AirframeArticulation) -> DMat4 {
    let leg = spring_leg(part, comp);
    if part.control_joints.is_empty() {
        leg
    } else {
        controls::control_matrix(&part.control_joints, art) * leg
    }
}

fn nose_gear_matrix(
    part: &UsdMeshPart,
    art: &AirframeArticulation,
    comp_nose: f64,
    spin_nose: f64,
) -> DMat4 {
    let spin = if part.role == PartRole::NoseWheel {
        spin_nose
    } else {
        0.0
    };
    if !part.control_joints.is_empty() {
        return controls::control_matrix(&part.control_joints, art)
            * DMat4::from_translation(DVec3::Z * comp_nose)
            * DMat4::from_rotation_z(-art.nosewheel_steer_rad)
            * DMat4::from_rotation_x(-spin);
    }
    let retract = (1.0 - art.gear_leg_pos(0).clamp(0.0, 1.0)).max(0.0);
    DMat4::from_translation(DVec3::new(0.0, -retract * 0.72, comp_nose + retract * 1.16))
        * DMat4::from_rotation_x(-retract * 1.35)
        * DMat4::from_rotation_z(-art.nosewheel_steer_rad)
        * DMat4::from_rotation_x(-spin)
}

fn main_gear_matrix(
    part: &UsdMeshPart,
    art: &AirframeArticulation,
    [comp_left, comp_right]: [f64; 2],
    [spin_left, spin_right]: [f64; 2],
) -> DMat4 {
    let (leg, comp, spin) = match part.role {
        PartRole::WheelLeft => (1, comp_left, spin_left),
        PartRole::WheelRight => (2, comp_right, spin_right),
        PartRole::BrakeLeft => (1, comp_left, 0.0),
        _ => (2, comp_right, 0.0),
    };
    if !part.control_joints.is_empty() {
        return controls::control_matrix(&part.control_joints, art)
            * DMat4::from_translation(DVec3::Z * comp)
            * DMat4::from_rotation_x(-spin);
    }
    let retract = (1.0 - art.gear_leg_pos(leg).clamp(0.0, 1.0)).max(0.0);
    let t = DVec3::new(0.0, -retract * 0.78, comp + retract * 1.22);
    DMat4::from_translation(t) * DMat4::from_rotation_x(-retract * 1.35 - spin)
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
    // A spring's Y hinge vector holds the lever arm, one for all its fittings.
    let span = part.custom_hinge_axis.map_or_else(
        || {
            part.vertices
                .iter()
                .map(|v| {
                    let [x, _, _] = v.position;
                    f64::from(x)
                })
                .fold(0.0_f64, |a, b| if a.abs() > b.abs() { a } else { b })
        },
        |axis| axis.y,
    );
    let angle = if span.abs() > 1e-6 {
        (travel / span).atan()
    } else {
        0.0
    };
    DMat4::from_translation(DVec3::Z * travel) * DMat4::from_rotation_y(angle)
}

/// Engine index (`0..4`) a propeller prim path belongs to.
///
/// Handles 1-based multi-engine names (`Prop1`..`Prop4`, `PropDisc1`..`PropDisc4`),
/// 0-based names (`PropEngine0`..`PropEngine3`), and twin-engine `PropRight`/`PropDiscRight`.
pub(super) fn engine_index_for_path(path: &str) -> usize {
    if path.contains("Prop4") || path.contains("PropDisc4") || path.contains("PropEngine3") {
        3
    } else if path.contains("Prop3") || path.contains("PropDisc3") || path.contains("PropEngine2") {
        2
    } else if path.contains("Prop2")
        || path.contains("PropDisc2")
        || path.contains("PropEngine1")
        || path.contains("PropRight")
        || path == "/P38g/PropDiscRight"
    {
        1
    } else {
        0
    }
}

fn propeller_joint_matrix(part: &UsdMeshPart, art: &AirframeArticulation) -> DMat4 {
    if part.prim_path.starts_with("/X500/Rotors/") {
        let spin_sign = part
            .custom_hinge_axis
            .map_or(1.0, |a| if a.y >= 0.0 { 1.0 } else { -1.0 });
        return DMat4::from_rotation_y(spin_sign * art.propeller_phase_rad);
    }
    let shaft = art.propeller_shaft(engine_index_for_path(&part.prim_path));
    let s = shaft.sense;
    let ph = shaft.phase_rad;
    let deg = shaft.blade_angle_deg;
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
    if part.prim_path.starts_with("/Wp3d/") {
        // All four Hamilton Standard 54H60-77 propellers spin clockwise viewed
        // from the cockpit (+Y rotation moves +X toward -Z), pitching about +X.
        let spin = DMat4::from_rotation_y(ph);
        return match (part.role, part.custom_hinge_axis) {
            (PartRole::PropellerBlades, Some(axis)) => {
                spin * DMat4::from_axis_angle(
                    axis.normalize_or_zero(),
                    (deg - f64::from(sim_wp3d::WP3D_BLADE_REST_DEG)).to_radians(),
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

/// WP-3D cut-out control surfaces (4-segment Lockheed-Fowler flaps + rails, ailerons,
/// 8.5°-dihedral elevators, vertical rudder) and their parent-carried trim tabs.
fn wp3d_surface(part: &UsdMeshPart, art: &AirframeArticulation) -> Option<DMat4> {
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
        let slide = DMat4::from_translation(
            DVec3::NEG_Y * f64::from(sim_wp3d::FOWLER_TRAVEL_M) * (angle_deg / 40.0),
        );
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
            * DMat4::from_axis_angle(t.axis.normalize_or_zero(), delta)
            * DMat4::from_translation(-t.origin),
    )
}

fn wp3d_gear(part: &UsdMeshPart, art: &AirframeArticulation) -> DMat4 {
    if part.prim_path.contains("Bay/") {
        return DMat4::IDENTITY;
    }
    if part.prim_path.contains("GearDoor") || part.prim_path.starts_with("/Wp3d/Gear/Doors/") {
        let open = part.custom_hinge_axis.unwrap_or(DVec3::Y * 1.45);
        let fraction = sim_wp3d::Wp3dGearPose::door_fraction(art.gear_pos_norm);
        return DMat4::from_quat(DQuat::from_scaled_axis(open * fraction));
    }
    sim_wp3d::Wp3dGearPose {
        extension: art.gear_pos_norm,
        compression_m: art.gear_compression_m,
        phase_rad: art.wheel_phase_rad,
        steer_rad: art.nosewheel_steer_rad,
    }
    .delta(&part.prim_path)
    .unwrap_or(DMat4::IDENTITY)
}
