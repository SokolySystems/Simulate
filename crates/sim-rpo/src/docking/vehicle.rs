//! Rigid-body vehicle inputs and the three-body multibody model (servicer
//! bus, capture ring on six actuators, passive client spacecraft).

use glam::{DMat3, DQuat, DVec3};
use mbd_core::{ComponentSpec, ComponentState, ComponentTree, JointSpec, JointState, Placement};
use mbd_multibody::{
    FloatingBaseState, ModelScale, ModelState, MultibodyError, MultibodyModel, Workspace,
};

use super::element::{DockingInputs, DockingMechanism};
use super::frames::{Body, Frame, MechanismFrames, Mounts};
use super::mechanism_spec::MechanismSpec;
use crate::RpoError;

const SCALE_LENGTH_M: f64 = 0.01;
const SCALE_TIME_S: f64 = 1.0;

/// A vehicle as the compliant docking model sees it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DockingBody {
    /// Mass, kg.
    pub mass_kg: f64,
    /// Inertia about the centre of mass in body axes, `kg m^2`.
    pub inertia_kg_m2: DMat3,
    /// Centre of the docking interface plane from the centre of mass, body axes, m.
    pub port_m: DVec3,
    /// Body-from-port rotation; port `z` points outward along docking axis and `x` fixes clocking.
    pub port_rot: DQuat,
}

impl DockingBody {
    /// Constructs a passive target spacecraft in its `[V1, V2, V3]` body frame whose
    /// aft SCM docking port faces along `-V1` (`z_port = -V1, x_port = +V2, y_port = -V3`).
    #[must_use]
    pub fn from_aft_vehicle_frame(
        mass_kg: f64,
        inertia_vehicle_kg_m2: DMat3,
        aft_offset_m: f64,
        lateral_cg_v23_m: [f64; 2],
    ) -> Self {
        let port_rot =
            DQuat::from_mat3(&DMat3::from_cols(DVec3::Y, DVec3::NEG_Z, DVec3::NEG_X)).normalize();
        Self {
            mass_kg,
            inertia_kg_m2: inertia_vehicle_kg_m2,
            port_m: DVec3::new(-aft_offset_m, -lateral_cg_v23_m[0], -lateral_cg_v23_m[1]),
            port_rot,
        }
    }
}

/// Pose and motion of a vehicle's centre of mass in the inertial frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BodyState {
    /// Centre of mass, m.
    pub position_m: DVec3,
    /// World-from-body rotation.
    pub rotation: DQuat,
    /// Velocity of the centre of mass, `m/s`.
    pub velocity_m_s: DVec3,
    /// Angular velocity in body axes, `rad/s`.
    pub angular_velocity_rad_s: DVec3,
}

/// The three-body compliant docking multibody model.
#[derive(Debug, Clone)]
pub struct DockingModel {
    /// Prepared three-body multibody model.
    pub model: MultibodyModel,
    /// Component tree the model was prepared from.
    pub tree: ComponentTree,
    /// Docking mechanism force element.
    pub mechanism: DockingMechanism,
    bus_offset_m: DVec3,
    masses_kg: [f64; 3],
    inertias_kg_m2: [DMat3; 3],
}

fn parallel_axis(x: DVec3) -> DMat3 {
    DMat3::from_diagonal(DVec3::splat(x.length_squared()))
        - DMat3::from_cols(x * x.x, x * x.y, x * x.z)
}

fn component(
    name: &str,
    placement: Placement,
    mass: f64,
    inertia: DMat3,
    free: bool,
) -> ComponentSpec {
    ComponentSpec {
        name: name.to_owned(),
        placement,
        dry_mass_kg: mass,
        dry_inertia_body: inertia,
        thermal_capacity_j_k: 1.0,
        nominal_power_w: 0.0,
        joint: if free {
            JointSpec::compliant_6dof(DVec3::ZERO, DVec3::ZERO, DVec3::ZERO, DVec3::ZERO)
        } else {
            JointSpec::FIXED
        },
    }
}

impl DockingModel {
    /// Builds the model of `servicer` docking to `client`.
    pub fn new(
        servicer: &DockingBody,
        client: &DockingBody,
        spec: MechanismSpec,
    ) -> Result<Self, RpoError> {
        let ring_mass = spec.ring_mass_kg;
        let bus_mass = servicer.mass_kg - ring_mass;
        if bus_mass <= 0.0 {
            return Err(RpoError::DockingSimulation(format!(
                "servicer mass {:.1} kg does not exceed the {ring_mass:.1} kg capture ring",
                servicer.mass_kg
            )));
        }
        let port_rot = DMat3::from_quat(servicer.port_rot);
        let ring_at = servicer.port_m + port_rot * (DVec3::Z * spec.hexapod.ready_extension_m);
        let r = spec.hexapod.ring_radius_m;
        let ring_own = DMat3::from_diagonal(DVec3::new(0.5, 0.5, 1.0) * (ring_mass * r * r));
        let ring_in_body = port_rot * ring_own * port_rot.transpose();
        let bus_offset_m = ring_at * (-ring_mass / bus_mass);
        let bus_inertia = servicer.inertia_kg_m2
            - ring_in_body
            - parallel_axis(ring_at) * ring_mass
            - parallel_axis(bus_offset_m) * bus_mass;
        let mounts = Mounts {
            servicer_port_m: servicer.port_m - bus_offset_m,
            servicer_rot: servicer.port_rot,
            client_port_m: client.port_m,
            client_rot: (client.port_rot * DQuat::from_rotation_x(core::f64::consts::PI))
                .normalize(),
        };
        let ring_place = Placement {
            parent: Some(Body::Servicer.component()),
            translation_m: ring_at - bus_offset_m,
            rotation: servicer.port_rot,
        };
        let client_place = Placement::child_of(Body::Servicer.component(), DVec3::ZERO);
        let rest = ComponentState::at_temperature(293.15);
        let tree = ComponentTree::new([
            (
                component(
                    "servicer_bus",
                    Placement::ROOT,
                    bus_mass,
                    bus_inertia,
                    false,
                ),
                rest,
            ),
            (
                component("capture_ring", ring_place, ring_mass, ring_own, true),
                rest,
            ),
            (
                component(
                    "client_spacecraft",
                    client_place,
                    client.mass_kg,
                    client.inertia_kg_m2,
                    true,
                ),
                rest,
            ),
        ])
        .map_err(MultibodyError::from)?;
        let scale = ModelScale::new(SCALE_LENGTH_M, servicer.mass_kg, SCALE_TIME_S)?;
        Ok(Self {
            model: MultibodyModel::new(&tree, &[], scale)?,
            tree,
            mechanism: DockingMechanism::new(spec, mounts),
            bus_offset_m,
            masses_kg: [bus_mass, ring_mass, client.mass_kg],
            inertias_kg_m2: [bus_inertia, ring_own, client.inertia_kg_m2],
        })
    }

    /// Model state with vehicles at `servicer` and `client`.
    pub fn state(&self, servicer: &BodyState, client: &BodyState) -> Result<ModelState, RpoError> {
        let rs = DMat3::from_quat(servicer.rotation);
        let arm = rs * self.bus_offset_m;
        let ws = rs * servicer.angular_velocity_rad_s;
        let base = FloatingBaseState {
            position_world_m: servicer.position_m + arm,
            rotation_world_from_root: servicer.rotation,
            linear_vel_world_m_s: servicer.velocity_m_s + ws.cross(arm),
            angular_vel_root_rad_s: servicer.angular_velocity_rad_s,
        };
        let to_root = rs.transpose();
        let offset = to_root * (client.position_m - base.position_world_m);
        let rotation = (servicer.rotation.conjugate() * client.rotation).normalize();
        let client_joint = JointState::compliant_6dof(
            offset,
            to_root * (client.velocity_m_s - base.linear_vel_world_m_s)
                - servicer.angular_velocity_rad_s.cross(offset),
            rotation,
            rotation * client.angular_velocity_rad_s - servicer.angular_velocity_rad_s,
        );
        let lift =
            self.mechanism.initial_extension_m - self.mechanism.spec.hexapod.ready_extension_m;
        let ring_joint =
            JointState::compliant_6dof(DVec3::Z * lift, DVec3::ZERO, DQuat::IDENTITY, DVec3::ZERO);
        let mut state = self.model.state(
            &self.tree,
            &base,
            &self.mechanism,
            &DockingInputs::default(),
        )?;
        self.model
            .set_joint_state(&mut state, Body::Ring.component(), &ring_joint)?;
        self.model
            .set_joint_state(&mut state, Body::Client.component(), &client_joint)?;
        Ok(state)
    }

    /// Frames of the bodies and interfaces at `state`.
    pub fn frames(
        &self,
        state: &ModelState,
        work: &mut Workspace,
    ) -> Result<MechanismFrames, RpoError> {
        let kin = self.model.kinematics(state, work)?;
        Ok(MechanismFrames::of(&kin, &self.mechanism.mounts)?)
    }

    /// Kinetic energy of the three bodies, J.
    #[must_use]
    pub fn kinetic_energy_j(&self, frames: &MechanismFrames) -> f64 {
        [Body::Servicer, Body::Ring, Body::Client]
            .iter()
            .zip(self.masses_kg.iter().zip(&self.inertias_kg_m2))
            .map(|(body, (mass, inertia))| {
                let f = frames.body(*body);
                let w = f.dir_to_local(f.omega);
                0.5 * mass * f.vel.length_squared() + 0.5 * w.dot(*inertia * w)
            })
            .sum()
    }

    /// Reduced mass of the servicer against the passive client, kg.
    #[must_use]
    pub fn reduced_mass_kg(&self) -> f64 {
        let [bus, ring, client] = self.masses_kg;
        (bus + ring) * client / (bus + ring + client)
    }

    /// State of the passive client's centre of mass.
    #[must_use]
    pub fn client_state(frames: &MechanismFrames) -> BodyState {
        body_state(&frames.client, frames.client.origin, frames.client.vel)
    }

    /// State of the whole servicer (bus + ring composite CG and linear momentum).
    #[must_use]
    pub fn servicer_state(&self, frames: &MechanismFrames) -> BodyState {
        let [bus, ring, _] = self.masses_kg;
        let total = bus + ring;
        let position = (frames.servicer.origin * bus + frames.ring.origin * ring) / total;
        let velocity = (frames.servicer.vel * bus + frames.ring.vel * ring) / total;
        body_state(&frames.servicer, position, velocity)
    }
}

fn body_state(frame: &Frame, position_m: DVec3, velocity_m_s: DVec3) -> BodyState {
    BodyState {
        position_m,
        rotation: DQuat::from_mat3(&frame.rot).normalize(),
        velocity_m_s,
        angular_velocity_rad_s: frame.dir_to_local(frame.omega),
    }
}
