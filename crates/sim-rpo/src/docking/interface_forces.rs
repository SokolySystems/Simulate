//! Every force the docking mechanism applies, as a pure function of the
//! frames, the actuators' held lengths, and the sequence phase.

use glam::DVec3;

use super::frames::{Body, Frame, MechanismFrames};
use super::guide_petal::GuidePetal;
use super::hard_capture::visit_hard_capture;
use super::mechanism_sources::{ACTUATOR_COUNT, HOOK_COUNT, PETAL_COUNT};
use super::mechanism_spec::MechanismSpec;
use super::sequence::DockingPhase;

const EDGE_POINTS: usize = 12;
const BORE_POINTS: usize = 36;
const STRIKER_BAND_M: f64 = 0.10;

/// Origin of a force inside the docking mechanism.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForceSource {
    /// Actuator `i`.
    Leg(usize),
    /// Guide petal against the opposing bore or petal.
    Petal,
    /// Magnet pole face `i` pressing on its striker.
    Striker(usize),
    /// Magnet `i` pulling its striker.
    Magnet(usize),
    /// Flange contact at hook station `i`.
    Flange(usize),
    /// Hook pair `i`.
    Hook(usize),
    /// Guide pin `i`.
    Pin(usize),
}

/// One force and its equal-and-opposite reaction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ForceItem {
    /// Origin of the force in the mechanism.
    pub source: ForceSource,
    /// Body receiving `-force` at `from_point`.
    pub from: Body,
    /// Body receiving `+force` at `on_point`.
    pub on: Body,
    /// Reaction application point, world axes, m.
    pub from_point: DVec3,
    /// Action application point, world axes, m.
    pub on_point: DVec3,
    /// Force vector on `on`, world axes, N.
    pub force: DVec3,
}

/// Fixed contact geometry of the active and passive rings.
#[derive(Debug, Clone, PartialEq)]
pub struct ContactLayout {
    /// Petals of the active ring, ring frame.
    pub ring_petals: [GuidePetal; PETAL_COUNT],
    /// Petals of the passive SCM, SCM frame.
    pub scm_petals: [GuidePetal; PETAL_COUNT],
    /// Bore and petal-edge sample points of the active ring, ring frame.
    pub ring_points: Vec<DVec3>,
    /// Bore and petal-edge sample points of the passive SCM, SCM frame.
    pub scm_points: Vec<DVec3>,
    /// Magnet pole faces in ring frame (strikers share these SCM coordinates).
    pub pads: [DVec3; PETAL_COUNT],
    /// Hook stations in SCM and servicer port frames.
    pub stations: [DVec3; HOOK_COUNT],
}

fn on_circle(radius: f64, azimuth: f64) -> DVec3 {
    DVec3::new(
        radius * libm::cos(azimuth),
        radius * libm::sin(azimuth),
        0.0,
    )
}

fn ring_points(spec: &MechanismSpec, petals: &[GuidePetal]) -> Vec<DVec3> {
    let p = &spec.petals;
    let mut points = Vec::with_capacity(BORE_POINTS + 2 * EDGE_POINTS * petals.len());
    for i in 0..BORE_POINTS {
        let az = core::f64::consts::TAU * (i as f64) / (BORE_POINTS as f64);
        points.push(on_circle(p.base_radius_m + p.bore_play_m, az));
    }
    for petal in petals {
        for side in [-1.0, 1.0] {
            for j in 0..EDGE_POINTS {
                let h = p.height_m * (j as f64 + 0.5) / (EDGE_POINTS as f64);
                points.push(p.edge_point(petal, side, h));
            }
        }
    }
    points
}

impl ContactLayout {
    /// Layout derived from `spec` (`[0, 120, 240]` deg active petals,
    /// `[60, 180, 300]` deg passive petals, strikers per
    /// [`crate::lids_scm::striker_azimuths_rad`]).
    #[must_use]
    pub fn new(spec: &MechanismSpec) -> Self {
        let third = core::f64::consts::TAU / 3.0;
        let petal = |offset: f64, direction: f64| {
            core::array::from_fn(|k| GuidePetal {
                azimuth_rad: offset + third * k as f64,
                direction,
            })
        };
        let ring_petals: [GuidePetal; PETAL_COUNT] = petal(0.0, 1.0);
        let scm_petals: [GuidePetal; PETAL_COUNT] = petal(0.5 * third, -1.0);
        Self {
            ring_points: ring_points(spec, &ring_petals),
            scm_points: ring_points(spec, &scm_petals),
            ring_petals,
            scm_petals,
            pads: core::array::from_fn(|k| {
                let az = 0.5 * third - crate::lids_scm::SCM_STRIKER_FROM_PETAL_DEG.to_radians()
                    + third * k as f64;
                on_circle(spec.magnets.radius_m, az)
            }),
            stations: core::array::from_fn(|k| {
                let az = core::f64::consts::TAU * (k as f64) / (HOOK_COUNT as f64);
                on_circle(spec.hard_capture.hook_radius_m, az)
            }),
        }
    }
}

/// Inputs required for one force evaluation.
#[derive(Debug, Clone, Copy)]
pub struct MechanismInputs<'a> {
    /// Mechanism parameters.
    pub spec: &'a MechanismSpec,
    /// Contact geometry.
    pub layout: &'a ContactLayout,
    /// Current body and interface frames.
    pub frames: &'a MechanismFrames,
    /// Held length of each actuator, m.
    pub held_m: [f64; ACTUATOR_COUNT],
    /// Sequence phase.
    pub phase: DockingPhase,
    /// Elapsed time in current phase, s.
    pub phase_time_s: f64,
}

/// Actuator kinematics and held-length rates from one evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LegStates {
    /// Actuator lengths, m.
    pub length_m: [f64; ACTUATOR_COUNT],
    /// Actuator length rates, `m/s`.
    pub rate_m_s: [f64; ACTUATOR_COUNT],
    /// Actuator forces, N.
    pub force_n: [f64; ACTUATOR_COUNT],
    /// Rates of held lengths, `m/s`.
    pub held_rate_m_s: [f64; ACTUATOR_COUNT],
}

fn visit_legs(inputs: &MechanismInputs<'_>, sink: &mut dyn FnMut(&ForceItem)) -> LegStates {
    let hexapod = &inputs.spec.hexapod;
    let command = inputs.phase.leg_command(hexapod);
    let (port, ring) = (&inputs.frames.port, &inputs.frames.ring);
    let mut out = LegStates::default();
    let slots = out
        .length_m
        .iter_mut()
        .zip(&mut out.rate_m_s)
        .zip(out.force_n.iter_mut().zip(&mut out.held_rate_m_s));
    for (i, (((length, rate), (force, held_rate)), held)) in slots.zip(inputs.held_m).enumerate() {
        let base = port.point(hexapod.base_joint(i));
        let tip = ring.point(hexapod.ring_joint(i));
        let span = tip - base;
        *length = span.length();
        let axis = span / length.max(1.0e-9);
        *rate = axis.dot(ring.velocity_at(tip) - port.velocity_at(base));
        let response = hexapod.respond(&command, *length, *rate, held);
        *force = response.force_n;
        *held_rate = response.held_rate_m_s;
        sink(&ForceItem {
            source: ForceSource::Leg(i),
            from: Body::Servicer,
            on: Body::Ring,
            from_point: base,
            on_point: tip,
            force: axis * response.force_n,
        });
    }
    out
}

fn visit_petals(
    spec: &MechanismSpec,
    (petal_body, petal_frame, petals): (Body, &Frame, &[GuidePetal]),
    (point_body, point_frame, points): (Body, &Frame, &[DVec3]),
    sink: &mut dyn FnMut(&ForceItem),
) {
    for local in points {
        let world = point_frame.point(*local);
        let seen = petal_frame.to_local(world);
        if seen.z.abs() >= spec.petals.height_m {
            continue;
        }
        for petal in petals {
            let Some(hit) = spec.petals.hit(petal, seen) else {
                continue;
            };
            let relative = point_frame.velocity_at(world) - petal_frame.velocity_at(world);
            let force = spec
                .contact
                .force(hit.depth_m, petal_frame.rot * hit.normal, relative);
            sink(&ForceItem {
                source: ForceSource::Petal,
                from: petal_body,
                on: point_body,
                from_point: world,
                on_point: world,
                force,
            });
        }
    }
}

fn visit_strikers(inputs: &MechanismInputs<'_>, sink: &mut dyn FnMut(&ForceItem)) {
    let magnets = &inputs.spec.magnets;
    let (ring, scm) = (&inputs.frames.ring, &inputs.frames.scm);
    let toward_servicer = -scm.rot.z_axis;
    for (i, pad) in inputs.layout.pads.iter().enumerate() {
        let world = ring.point(*pad);
        let seen = scm.to_local(world);
        let radial = libm::hypot(seen.x, seen.y);
        if (radial - magnets.radius_m).abs() > STRIKER_BAND_M {
            continue;
        }
        let relative = ring.velocity_at(world) - scm.velocity_at(world);
        let gap = -seen.z;
        let reach = 2.0 * magnets.sensor_gap_m;
        let plunger = (magnets.precapture_resistance_n / inputs.layout.pads.len() as f64)
            * (1.0 - gap / reach).clamp(0.0, 1.0);
        let seat = magnets.pad_contact.force(-gap, toward_servicer, relative);
        sink(&ForceItem {
            source: ForceSource::Striker(i),
            from: Body::Client,
            on: Body::Ring,
            from_point: world,
            on_point: world,
            force: seat + toward_servicer * plunger,
        });
        if !inputs.phase.magnets_on() {
            continue;
        }
        let lateral = libm::hypot(seen.x - pad.x, seen.y - pad.y);
        let plate = magnets.plate_radius_m;
        let overlap = ((1.2 * plate - lateral) / (0.2 * plate)).clamp(0.0, 1.0);
        let fall = 1.0 + gap.max(0.0) / magnets.gap_scale_m;
        sink(&ForceItem {
            source: ForceSource::Magnet(i),
            from: Body::Client,
            on: Body::Ring,
            from_point: scm.point(DVec3::new(seen.x, seen.y, 0.0)),
            on_point: world,
            force: -toward_servicer * (magnets.hold_force_n * overlap / (fall * fall)),
        });
    }
}

/// Enumerates every mechanism force into `sink` and returns the actuator states.
pub fn visit_forces(inputs: &MechanismInputs<'_>, sink: &mut dyn FnMut(&ForceItem)) -> LegStates {
    let legs = visit_legs(inputs, sink);
    let (frames, layout) = (inputs.frames, inputs.layout);
    visit_petals(
        inputs.spec,
        (Body::Ring, &frames.ring, &layout.ring_petals),
        (Body::Client, &frames.scm, &layout.scm_points),
        sink,
    );
    visit_petals(
        inputs.spec,
        (Body::Client, &frames.scm, &layout.scm_petals),
        (Body::Ring, &frames.ring, &layout.ring_points),
        sink,
    );
    visit_strikers(inputs, sink);
    visit_hard_capture(inputs, sink);
    legs
}
