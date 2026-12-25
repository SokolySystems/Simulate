//! Cockpit controls (wheel, levers, pedals, trim wheels) and airframe motion channels
//! that turn or slide on joints following where the pilot or flight model has moved them.

use glam::{DMat4, DVec3};
use sim_core::{AirframeArticulation, CockpitControls, FlapSelector};

/// The input or sensed position a [`ControlJoint`] follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlChannel {
    /// Control column, −1 full forward to 1 full back.
    Pitch,
    /// Control wheel, −1 full left to 1 full right.
    Roll,
    /// Rudder pedals, −1 full left to 1 full right.
    Yaw,
    /// An engine's throttle, 0 closed to 1 open (`0..4`).
    Throttle(usize),
    /// An engine's propeller lever, 0 coarse to 1 fine (`0..4`).
    Propeller(usize),
    /// An engine's mixture or condition lever, 0 idle cut-off to 1 full (`0..4`).
    Mixture(usize),
    /// Magneto detent (off, left, right, both).
    Magnetos,
    /// Master ignition paddle, 0 down and 1 up.
    IgnitionMaster,
    /// A trim control, −1 to 1 (`0` aileron, `1` elevator, `2` rudder).
    Trim(usize),
    /// A trim tab deflection, −1 to 1 (`0` aileron, `1` elevator, `2` rudder).
    Tab(usize),
    /// The flap selector's detent: 0 `UP`, 1 `CLOSED`, 2 `MANEUVER`, 3 `DOWN`.
    FlapSelector,
    /// Continuous flap handle position, 0 up to 1 full.
    FlapHandle,
    /// Extra travel on leaving the UP gate of an unevenly spaced selector.
    FlapSelectorOffUp,
    /// The landing-gear lever: 0 up, 1 down.
    GearLever,
    /// Measured tricycle gear extension, 0 stowed to 1 deployed.
    GearPosition,
    /// Measured extension of one landing-gear leg (`0` nose, `1` left main, `2` right main).
    GearLegPosition(usize),
    /// Measured flap angle in degrees, independent of the selector.
    FlapAngle,
    /// Speed-brake / spoiler deployment, 0 stowed to 1 deployed.
    SpeedBrake,
    /// Speed-brake lever/switch command, 0 retracted to 1 extended.
    SpeedBrakeLever,
    /// Movable horizontal stabilizer (tailplane) incidence, radians.
    Tailplane,
    /// Thrust-reverser deployment for one engine (`0..4`), 0 stowed to 1 deployed.
    Reverser(usize),
    /// Integrated turbine fan rotation phase for one engine (`0..4`), radians.
    FanPhase(usize),
    /// Normalized opening of an airframe door (`0..8`), 0 shut to 1 open.
    Door(usize),
    /// Toe brake pedal position (`0` left, `1` right), 0 released to 1 full.
    Brake(usize),
    /// Parking brake handle position, 0 released to 1 set.
    ParkingBrake,
    /// Reading light swivel between vertical and panel settings.
    MapLightAim,
    /// Front bow latch, 0 stowed to 1 swung down, indexed from port.
    HatchLatch(usize),
    /// The canopy's top hatch, 0 shut to 1 fully raised.
    CanopyHatch,
    /// A canopy side window, 0 shut to 1 wound fully down (`0` left, `1` right).
    SideWindow(usize),
    /// Stabilized payload gimbal pan angle (`+` right, radians).
    GimbalPan,
    /// Stabilized payload gimbal roll angle (`+` right-wing down, radians).
    GimbalRoll,
    /// Stabilized payload gimbal tilt angle (`+` up, radians).
    GimbalTilt,
}

fn side_index(side: &str) -> Option<usize> {
    match side {
        "left" | "0" => Some(0),
        "right" | "1" => Some(1),
        _ => None,
    }
}

fn engine_index(engine: &str) -> Option<usize> {
    match engine {
        "left" | "0" => Some(0),
        "right" | "1" => Some(1),
        "2" => Some(2),
        "3" => Some(3),
        _ => None,
    }
}

fn trim_axis(axis: &str) -> Option<usize> {
    match axis {
        "aileron" => Some(0),
        "elevator" => Some(1),
        "rudder" => Some(2),
        _ => None,
    }
}

fn gear_leg_index(leg: &str) -> Option<usize> {
    match leg {
        "position_nose" | "position_0" => Some(0),
        "position_left" | "position_1" => Some(1),
        "position_right" | "position_2" => Some(2),
        _ => None,
    }
}

fn door_index(door: &str) -> Option<usize> {
    match door {
        "0" | "cabin" => Some(0),
        "1" | "emergency" => Some(1),
        "2" | "nose_left" => Some(2),
        "3" | "nose_right" => Some(3),
        "4" | "aft_baggage" => Some(4),
        "5" | "equipment" => Some(5),
        "6" | "battery" => Some(6),
        "7" => Some(7),
        _ => None,
    }
}

impl ControlChannel {
    /// The channel named by a `sim:control*:channel` token, if any.
    #[must_use]
    pub fn from_token(token: &str) -> Option<Self> {
        Some(match token.split_once('_') {
            None => match token {
                "pitch" => Self::Pitch,
                "roll" => Self::Roll,
                "yaw" => Self::Yaw,
                "magnetos" => Self::Magnetos,
                "tailplane" => Self::Tailplane,
                _ => return None,
            },
            Some(("ignition", "master")) => Self::IgnitionMaster,
            Some(("throttle", engine)) => Self::Throttle(engine_index(engine)?),
            Some(("propeller", engine)) => Self::Propeller(engine_index(engine)?),
            Some(("mixture", engine)) => Self::Mixture(engine_index(engine)?),
            Some(("reverser", engine)) => Self::Reverser(engine_index(engine)?),
            Some(("fan", engine)) => Self::FanPhase(engine_index(engine)?),
            Some(("trim", axis)) => Self::Trim(trim_axis(axis)?),
            Some(("tab", axis)) => Self::Tab(trim_axis(axis)?),
            Some(("flap", "selector")) => Self::FlapSelector,
            Some(("flap", "handle")) => Self::FlapHandle,
            Some(("flap", "selector_off_up")) => Self::FlapSelectorOffUp,
            Some(("flap", "angle")) => Self::FlapAngle,
            Some(("gear", "position")) => Self::GearPosition,
            Some(("gear", "lever")) => Self::GearLever,
            Some(("gear", leg)) => Self::GearLegPosition(gear_leg_index(leg)?),
            Some(("speed", "brake")) => Self::SpeedBrake,
            Some(("speed", "brake_lever")) => Self::SpeedBrakeLever,
            Some(("door", door)) => Self::Door(door_index(door)?),
            Some(("brake", side)) => Self::Brake(side_index(side)?),
            Some(("parking", "brake")) => Self::ParkingBrake,
            Some(("latch", side)) => Self::HatchLatch(side_index(side)?),
            Some(("map", "light_aim")) => Self::MapLightAim,
            Some(("canopy", "hatch")) => Self::CanopyHatch,
            Some(("window", side)) => Self::SideWindow(side_index(side)?),
            Some(("gimbal", "pan")) => Self::GimbalPan,
            Some(("gimbal", "roll")) => Self::GimbalRoll,
            Some(("gimbal", "tilt")) => Self::GimbalTilt,
            Some(_) => return None,
        })
    }

    /// Pilot input, or NaN for a position sensed at the airframe.
    #[must_use]
    pub fn value(self, cockpit: &CockpitControls) -> f64 {
        let pick = |values: &[f64], i: usize| values.get(i).copied().unwrap_or(0.0);
        match self {
            Self::Pitch => cockpit.pitch_norm,
            Self::Roll => cockpit.roll_norm,
            Self::Yaw => cockpit.yaw_norm,
            Self::Throttle(i) => cockpit.throttle_for(i),
            Self::Propeller(i) => cockpit.prop_for(i),
            Self::Mixture(i) => cockpit.mixture_for(i),
            Self::Magnetos => match cockpit.ignition.magnetos {
                sim_core::MagnetoSwitch::Off => 0.0,
                sim_core::MagnetoSwitch::Left => 1.0,
                sim_core::MagnetoSwitch::Right => 2.0,
                sim_core::MagnetoSwitch::Both | sim_core::MagnetoSwitch::Start => 3.0,
            },
            Self::IgnitionMaster => f64::from(u8::from(cockpit.ignition.master_on)),
            Self::Trim(i) | Self::Tab(i) => pick(&cockpit.trim_norm, i),
            Self::FlapSelector => match cockpit.flap_selector {
                FlapSelector::Up => 0.0,
                FlapSelector::Closed => 1.0,
                FlapSelector::Maneuver => 2.0,
                FlapSelector::Down => 3.0,
            },
            Self::FlapHandle => cockpit.flap_handle_norm.clamp(0.0, 1.0),
            Self::SpeedBrakeLever => cockpit.speed_brake_lever_norm.clamp(0.0, 1.0),
            Self::Brake(i) => pick(&cockpit.brake_norm, i).clamp(0.0, 1.0),
            Self::ParkingBrake => cockpit.parking_brake_norm.clamp(0.0, 1.0),
            Self::FlapSelectorOffUp => {
                f64::from(u8::from(cockpit.flap_selector != FlapSelector::Up))
            }
            Self::GearPosition
            | Self::GearLegPosition(_)
            | Self::FlapAngle
            | Self::SpeedBrake
            | Self::Tailplane
            | Self::Reverser(_)
            | Self::FanPhase(_)
            | Self::Door(_)
            | Self::GimbalPan
            | Self::GimbalRoll
            | Self::GimbalTilt => f64::NAN,
            Self::MapLightAim => cockpit.map_light_aim_norm.clamp(0., 1.),
            Self::GearLever => f64::from(u8::from(cockpit.gear_lever_down)),
            Self::HatchLatch(i) => pick(&cockpit.hatch_latch_norm, i).clamp(0., 1.),
            Self::CanopyHatch => cockpit.canopy.hatch,
            Self::SideWindow(i) => pick(&cockpit.canopy.side_windows, i),
        }
    }
}

/// One joint of a cockpit control or airframe part, in its part's local frame: it turns
/// about (or slides along) `axis` through `origin` by `per_unit` for each unit its channel's
/// value is away from `rest`, the value the mesh is modelled at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ControlJoint {
    /// The control or motion channel followed.
    pub channel: ControlChannel,
    /// A point on the joint axis, part-local metres.
    pub origin: DVec3,
    /// The joint axis, part-local unit vector.
    pub axis: DVec3,
    /// Radians (or metres, sliding) per unit of the channel's value.
    pub per_unit: f64,
    /// The channel value the mesh is modelled at.
    pub rest: f64,
    /// Whether the joint slides along its axis instead of turning about it.
    pub slides: bool,
}

impl ControlJoint {
    fn matrix(&self, state: &AirframeArticulation) -> DMat4 {
        // With no feedback, leave the printed OFF sector in the aperture.
        // A lever setting does not tell us where a mechanism stopped.
        let value = match self.channel {
            ControlChannel::GearPosition => state.gear_pos_norm,
            ControlChannel::GearLegPosition(leg) => state.gear_leg_pos(leg),
            ControlChannel::FlapAngle => state.flap_deg,
            ControlChannel::SpeedBrake => state.speed_brake_norm,
            ControlChannel::Tailplane => state.tailplane_rad,
            ControlChannel::Reverser(i) => state.reverser_for(i),
            ControlChannel::FanPhase(i) => state.fan_phase_for(i),
            ControlChannel::Door(i) => state.door(i),
            ControlChannel::GimbalPan => state.gimbal_pan_rad,
            ControlChannel::GimbalRoll => state.gimbal_roll_rad,
            ControlChannel::GimbalTilt => state.gimbal_tilt_rad,
            channel => channel.value(&state.cockpit),
        };
        let travel = if value.is_finite() {
            (value - self.rest) * self.per_unit
        } else {
            0.0
        };
        let axis = self.axis.normalize_or_zero();
        if self.slides {
            DMat4::from_translation(axis * travel)
        } else {
            DMat4::from_translation(self.origin)
                * DMat4::from_axis_angle(axis, travel)
                * DMat4::from_translation(-self.origin)
        }
    }
}

/// The part-local motion of a control on `joints`, the first joint outermost: a
/// wheel turning on a column that itself pitches lists the column's joint first.
pub(super) fn control_matrix(joints: &[ControlJoint], state: &AirframeArticulation) -> DMat4 {
    joints
        .iter()
        .fold(DMat4::IDENTITY, |m, joint| m * joint.matrix(state))
}

/// The renderer's joints for the P-38G's authored ones, dropping any whose channel
/// token is unknown.
pub(super) fn from_p38(authored: &[sim_p38g::P38ControlJoint]) -> Vec<ControlJoint> {
    authored
        .iter()
        .filter_map(|joint| {
            let Some(channel) = ControlChannel::from_token(joint.channel) else {
                tracing::warn!(
                    token = joint.channel,
                    "cockpit control joint follows an unknown channel"
                );
                return None;
            };
            Some(ControlJoint {
                channel,
                origin: DVec3::from_array(joint.origin_m.map(f64::from)),
                axis: DVec3::from_array(joint.axis.map(f64::from)),
                per_unit: f64::from(joint.per_unit),
                rest: f64::from(joint.rest),
                slides: joint.slides,
            })
        })
        .collect()
}

/// The renderer's joints for the WP-3D's authored ones, dropping any whose channel
/// token is unknown.
pub(super) fn from_wp3d(authored: &[sim_wp3d::Wp3dControlJoint]) -> Vec<ControlJoint> {
    authored
        .iter()
        .filter_map(|joint| {
            let Some(channel) = ControlChannel::from_token(joint.channel) else {
                tracing::warn!(
                    token = joint.channel,
                    "WP-3D cockpit control joint follows an unknown channel"
                );
                return None;
            };
            Some(ControlJoint {
                channel,
                origin: DVec3::from_array(joint.origin_m.map(f64::from)),
                axis: DVec3::from_array(joint.axis.map(f64::from)),
                per_unit: f64::from(joint.per_unit),
                rest: f64::from(joint.rest),
                slides: joint.slides,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests;
