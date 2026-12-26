//! Cockpit controls (wheel, levers, pedals, trim wheels) that turn or slide on joints
//! following where the pilot has set them, so the cockpit shows the inputs the flight
//! model is flying.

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
    /// The flap selector's detent: 0 `UP`, 1 `CLOSED`, 2 `MANEUVER`, 3 `DOWN`.
    FlapSelector,
    /// Extra travel on leaving the UP gate of an unevenly spaced selector.
    FlapSelectorOffUp,
    /// The landing-gear lever: 0 up, 1 down.
    GearLever,
    /// Measured tricycle gear extension, 0 stowed to 1 deployed.
    GearPosition,
    /// Measured flap angle in degrees, independent of the selector.
    FlapAngle,
    /// Glove box lid, zero shut to one fully open.
    GloveBox,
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

impl ControlChannel {
    /// The channel named by a `sim:control*:channel` token, if any.
    #[must_use]
    pub fn from_token(token: &str) -> Option<Self> {
        let side_index = |side: &str| match side {
            "left" => Some(0),
            "right" => Some(1),
            _ => None,
        };
        let engine_index = |engine: &str| match engine {
            "left" | "0" => Some(0),
            "right" | "1" => Some(1),
            "2" => Some(2),
            "3" => Some(3),
            _ => None,
        };
        Some(match token.split_once('_') {
            None => match token {
                "pitch" => Self::Pitch,
                "roll" => Self::Roll,
                "yaw" => Self::Yaw,
                "magnetos" => Self::Magnetos,
                _ => return None,
            },
            Some(("ignition", "master")) => Self::IgnitionMaster,
            Some(("throttle", engine)) => Self::Throttle(engine_index(engine)?),
            Some(("propeller", engine)) => Self::Propeller(engine_index(engine)?),
            Some(("mixture", engine)) => Self::Mixture(engine_index(engine)?),
            Some(("trim", axis)) => Self::Trim(match axis {
                "aileron" => 0,
                "elevator" => 1,
                "rudder" => 2,
                _ => return None,
            }),
            Some(("flap", "selector")) => Self::FlapSelector,
            Some(("flap", "selector_off_up")) => Self::FlapSelectorOffUp,
            Some(("gear", "position")) => Self::GearPosition,
            Some(("flap", "angle")) => Self::FlapAngle,
            Some(("latch", side)) => Self::HatchLatch(side_index(side)?),
            Some(("glove", "box")) => Self::GloveBox,
            Some(("map", "light_aim")) => Self::MapLightAim,
            Some(("gear", "lever")) => Self::GearLever,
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
            Self::Trim(i) => pick(&cockpit.trim_norm, i),
            Self::FlapSelector => match cockpit.flap_selector {
                FlapSelector::Up => 0.0,
                FlapSelector::Closed => 1.0,
                FlapSelector::Maneuver => 2.0,
                FlapSelector::Down => 3.0,
            },
            Self::FlapSelectorOffUp => {
                f64::from(u8::from(cockpit.flap_selector != FlapSelector::Up))
            }
            Self::GearPosition
            | Self::FlapAngle
            | Self::GimbalPan
            | Self::GimbalRoll
            | Self::GimbalTilt => f64::NAN,
            Self::GloveBox => cockpit.glove_box_norm.clamp(0., 1.),
            Self::MapLightAim => cockpit.map_light_aim_norm.clamp(0., 1.),
            Self::GearLever => f64::from(u8::from(cockpit.gear_lever_down)),
            Self::HatchLatch(i) => pick(&cockpit.hatch_latch_norm, i).clamp(0., 1.),
            Self::CanopyHatch => cockpit.canopy.hatch,
            Self::SideWindow(i) => pick(&cockpit.canopy.side_windows, i),
        }
    }
}

/// One joint of a cockpit control, in its part's local frame: it turns about (or
/// slides along) `axis` through `origin` by `per_unit` for each unit its channel's
/// value is away from `rest`, the value the mesh is modelled at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ControlJoint {
    /// The control followed.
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
            ControlChannel::FlapAngle => state.flap_deg,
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

/// The export stage has no mesh inventory. Use the centre and unit direction
/// of the pin endpoints after inclined_fascia, PANEL_FRAME and the cabin
/// installation in cabin_stations.py, in aircraft metres. The
/// differential shift along the rail also turns the axis slightly. The open
/// angle is the lowered survey pose in build_detail.py.
pub(super) fn lid_matrix(art: &AirframeArticulation) -> DMat4 {
    ControlJoint {
        channel: ControlChannel::GloveBox,
        origin: DVec3::new(0.38194475, 0.6647662457740194, 0.05900337510865115),
        axis: DVec3::new(
            0.999682201376875,
            0.025160154963218884,
            -0.001569347798315762,
        ),
        per_unit: 98_f64.to_radians() + 0.087,
        rest: 0.,
        slides: false,
    }
    .matrix(art)
}

#[cfg(test)]
mod tests;
