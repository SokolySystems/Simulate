//! Moving frames of the three bodies and of their docking interfaces.
//!
//! Interface frames share one convention so the two rings' geometry can be
//! written once: the `z` axis is the docking axis pointing from the servicer
//! toward the passive client, and the three frames coincide when hard mated
//! with the ring retracted.

use glam::{DMat3, DQuat, DVec3};
use mbd_core::ComponentId;
use mbd_multibody::{Kinematics, MultibodyError};

/// The three bodies of the compliant docking model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Body {
    /// Servicer bus, the floating base.
    Servicer,
    /// Capture ring carried by the six actuators.
    Ring,
    /// Passive target spacecraft carrying the SCM.
    Client,
}

impl Body {
    /// Component identifier of this body in the model's tree.
    #[must_use]
    pub const fn component(self) -> ComponentId {
        match self {
            Self::Servicer => ComponentId(0),
            Self::Ring => ComponentId(1),
            Self::Client => ComponentId(2),
        }
    }
}

/// Pose and motion of a frame rigidly fixed to a body.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    /// Origin in world axes, m.
    pub origin: DVec3,
    /// World-from-frame rotation.
    pub rot: DMat3,
    /// Inertial velocity of the origin, world axes, `m/s`.
    pub vel: DVec3,
    /// Inertial angular velocity, world axes, `rad/s`.
    pub omega: DVec3,
}

impl Frame {
    /// A frame fixed to this one at `offset` with relative rotation `rot`.
    #[must_use]
    pub fn child(&self, offset: DVec3, rot: DMat3) -> Self {
        let arm = self.rot * offset;
        Self {
            origin: self.origin + arm,
            rot: self.rot * rot,
            vel: self.vel + self.omega.cross(arm),
            omega: self.omega,
        }
    }

    /// World position of a point given in this frame.
    #[must_use]
    pub fn point(&self, local: DVec3) -> DVec3 {
        self.origin + self.rot * local
    }

    /// Inertial velocity of the body point at world position `world`.
    #[must_use]
    pub fn velocity_at(&self, world: DVec3) -> DVec3 {
        self.vel + self.omega.cross(world - self.origin)
    }

    /// A world position expressed in this frame.
    #[must_use]
    pub fn to_local(&self, world: DVec3) -> DVec3 {
        self.rot.transpose() * (world - self.origin)
    }

    /// A world direction expressed in this frame.
    #[must_use]
    pub fn dir_to_local(&self, world: DVec3) -> DVec3 {
        self.rot.transpose() * world
    }
}

/// Where each vehicle's docking interface sits on its body.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mounts {
    /// Centre of the servicer hard-capture plane from servicer CG, body axes, m.
    pub servicer_port_m: DVec3,
    /// Servicer-body-from-interface rotation (`z` out of the servicer).
    pub servicer_rot: DQuat,
    /// Centre of the SCM mating plane from passive client CG, body axes, m.
    pub client_port_m: DVec3,
    /// Client-body-from-interface rotation (`z` into the client).
    pub client_rot: DQuat,
}

/// Frames of one evaluation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MechanismFrames {
    /// Servicer body frame at its centre of mass.
    pub servicer: Frame,
    /// Passive client body frame at its centre of mass.
    pub client: Frame,
    /// Servicer hard-capture interface.
    pub port: Frame,
    /// Capture ring; its origin is the centre of the ring's mating face.
    pub ring: Frame,
    /// Passive SCM mating plane.
    pub scm: Frame,
}

fn body_frame(kin: &Kinematics<'_>, body: Body) -> Result<Frame, MultibodyError> {
    let k = kin.point(body.component(), DVec3::ZERO)?;
    Ok(Frame {
        origin: k.position_world_m,
        rot: k.rotation_world_from_link,
        vel: k.velocity_world_m_s,
        omega: k.angular_vel_world_rad_s,
    })
}

impl MechanismFrames {
    /// Frames at the state `kin` was evaluated at.
    pub fn of(kin: &Kinematics<'_>, mounts: &Mounts) -> Result<Self, MultibodyError> {
        let servicer = body_frame(kin, Body::Servicer)?;
        let client = body_frame(kin, Body::Client)?;
        Ok(Self {
            servicer,
            client,
            port: servicer.child(
                mounts.servicer_port_m,
                DMat3::from_quat(mounts.servicer_rot),
            ),
            ring: body_frame(kin, Body::Ring)?,
            scm: client.child(mounts.client_port_m, DMat3::from_quat(mounts.client_rot)),
        })
    }

    /// Body frame of `body`.
    #[must_use]
    pub const fn body(&self, body: Body) -> &Frame {
        match body {
            Body::Servicer => &self.servicer,
            Body::Ring => &self.ring,
            Body::Client => &self.client,
        }
    }
}
