//! Interface loads and mechanism measurements at one state, plus peak tracking.

use glam::DVec3;
use serde::Serialize;

use super::frames::Body;
use super::interface_forces::{ForceSource, LegStates, MechanismInputs, visit_forces};
use super::mechanism_sources::{ACTUATOR_COUNT, PETAL_COUNT};
use super::sequence::DockingPhase;

/// Loads and gaps of the interface at one state.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct InterfaceSample {
    /// Net mechanism force on the passive client in SCM axes (`z` into client), N.
    pub force_n: DVec3,
    /// Net mechanism moment on the passive client about the SCM plane centre, `N m`.
    pub moment_nm: DVec3,
    /// Seating force of each pole face on its striker, N.
    pub striker_contact_n: [f64; PETAL_COUNT],
    /// Pull of each magnet on its striker, N.
    pub magnet_n: [f64; PETAL_COUNT],
    /// Largest single petal contact force, N.
    pub petal_max_n: f64,
    /// Sum of contact forces exerted on the capture ring, N.
    pub ring_contact_n: f64,
    /// Largest hook tension, N.
    pub hook_max_n: f64,
    /// Gap of each pole face above its striker plane, m.
    pub pad_gap_m: [f64; PETAL_COUNT],
    /// Lateral miss of each pole face from its striker centre, m.
    pub pad_lateral_m: [f64; PETAL_COUNT],
    /// Largest flange gap over the hook stations, m.
    pub flange_gap_max_m: f64,
    /// Lateral distance of the ring centre from the tunnel axis, m.
    pub ring_travel_m: f64,
    /// Rate at which the mechanism does work on the three bodies, W.
    pub power_w: f64,
    /// Actuator states.
    pub legs: LegStates,
}

impl InterfaceSample {
    /// Axial load pressing the client away from the servicer, N.
    #[must_use]
    pub fn axial_n(&self) -> f64 {
        self.force_n.z
    }

    /// In-plane load, N.
    #[must_use]
    pub fn shear_n(&self) -> f64 {
        libm::hypot(self.force_n.x, self.force_n.y)
    }

    /// Moment about the docking axis, `N m`.
    #[must_use]
    pub fn torsion_nm(&self) -> f64 {
        self.moment_nm.z.abs()
    }

    /// Moment about the in-plane axes, `N m`.
    #[must_use]
    pub fn bending_nm(&self) -> f64 {
        libm::hypot(self.moment_nm.x, self.moment_nm.y)
    }

    /// Net pull on striker `i` (magnet pull less seating force), N.
    #[must_use]
    pub fn striker_tension_n(&self, i: usize) -> f64 {
        let pull = self.magnet_n.get(i).copied().unwrap_or(0.0);
        pull - self.striker_contact_n.get(i).copied().unwrap_or(0.0)
    }
}

/// Measures the interface at the state of `inputs`.
#[must_use]
pub fn measure(inputs: &MechanismInputs<'_>) -> InterfaceSample {
    let frames = inputs.frames;
    let scm = &frames.scm;
    let mut s = InterfaceSample::default();
    let (mut force, mut moment) = (DVec3::ZERO, DVec3::ZERO);
    let mut power = 0.0;
    let mut sink = |item: &super::interface_forces::ForceItem| {
        power += item.force.dot(
            frames.body(item.on).velocity_at(item.on_point)
                - frames.body(item.from).velocity_at(item.from_point),
        );
        let (sign, at) = match (item.on, item.from) {
            (Body::Client, _) => (1.0, item.on_point),
            (_, Body::Client) => (-1.0, item.from_point),
            _ => return,
        };
        let on_client = item.force * sign;
        force += on_client;
        moment += (at - scm.origin).cross(on_client);
        let size = item.force.length();
        match item.source {
            ForceSource::Petal => {
                s.petal_max_n = s.petal_max_n.max(size);
                s.ring_contact_n += size;
            }
            ForceSource::Striker(i) => {
                if let Some(slot) = s.striker_contact_n.get_mut(i) {
                    *slot = size;
                }
                s.ring_contact_n += size;
            }
            ForceSource::Magnet(i) => {
                if let Some(slot) = s.magnet_n.get_mut(i) {
                    *slot = size;
                }
            }
            ForceSource::Hook(_) => s.hook_max_n = s.hook_max_n.max(size),
            ForceSource::Leg(_) | ForceSource::Flange(_) | ForceSource::Pin(_) => {}
        }
    };
    let legs = visit_forces(inputs, &mut sink);
    s.legs = legs;
    s.power_w = power;
    s.force_n = scm.dir_to_local(force);
    s.moment_nm = scm.dir_to_local(moment);
    for ((gap, lateral), pad) in s
        .pad_gap_m
        .iter_mut()
        .zip(&mut s.pad_lateral_m)
        .zip(&inputs.layout.pads)
    {
        let seen = scm.to_local(frames.ring.point(*pad));
        *gap = -seen.z;
        *lateral = libm::hypot(seen.x - pad.x, seen.y - pad.y);
    }
    let ring_at = frames.port.to_local(frames.ring.origin);
    s.ring_travel_m = libm::hypot(ring_at.x, ring_at.y);
    s.flange_gap_max_m = inputs
        .layout
        .stations
        .iter()
        .map(|p| frames.port.to_local(scm.point(*p)).z)
        .fold(f64::NEG_INFINITY, f64::max);
    s
}

/// Peak interface loads of one part of the sequence.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
pub struct LoadPeaks {
    /// Largest axial load pulling the client toward the servicer, N.
    pub tension_n: f64,
    /// Largest axial load pressing the client away, N.
    pub compression_n: f64,
    /// Largest in-plane load, N.
    pub shear_n: f64,
    /// Largest moment about the docking axis, `N m`.
    pub torsion_nm: f64,
    /// Largest moment about the in-plane axes, `N m`.
    pub bending_nm: f64,
}

impl LoadPeaks {
    fn absorb(&mut self, s: &InterfaceSample) {
        self.tension_n = self.tension_n.max(-s.axial_n());
        self.compression_n = self.compression_n.max(s.axial_n());
        self.shear_n = self.shear_n.max(s.shear_n());
        self.torsion_nm = self.torsion_nm.max(s.torsion_nm());
        self.bending_nm = self.bending_nm.max(s.bending_nm());
    }
}

/// Peaks recorded at every accepted integrator step of a run.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Peaks {
    /// While only the soft-capture system joins the vehicles.
    pub soft_capture: LoadPeaks,
    /// While the hooks close and after they lock.
    pub hard_capture: LoadPeaks,
    /// Largest net pull on each striker, N.
    pub striker_tension_n: [f64; PETAL_COUNT],
    /// Largest seating force on each striker, N.
    pub striker_compression_n: [f64; PETAL_COUNT],
    /// Largest single petal contact force, N.
    pub petal_n: f64,
    /// Largest hook tension, N.
    pub hook_n: f64,
    /// Largest force magnitude of each actuator, N.
    pub leg_force_n: [f64; ACTUATOR_COUNT],
    /// Shortest length of each actuator, m.
    pub leg_min_m: [f64; ACTUATOR_COUNT],
    /// Longest length of each actuator, m.
    pub leg_max_m: [f64; ACTUATOR_COUNT],
}

impl Default for Peaks {
    fn default() -> Self {
        Self {
            soft_capture: LoadPeaks::default(),
            hard_capture: LoadPeaks::default(),
            striker_tension_n: [0.0; PETAL_COUNT],
            striker_compression_n: [0.0; PETAL_COUNT],
            petal_n: 0.0,
            hook_n: 0.0,
            leg_force_n: [0.0; ACTUATOR_COUNT],
            leg_min_m: [f64::INFINITY; ACTUATOR_COUNT],
            leg_max_m: [f64::NEG_INFINITY; ACTUATOR_COUNT],
        }
    }
}

impl Peaks {
    /// Number of scalar values stored by [`Peaks::write`].
    pub const LEN: usize = 12 + 2 * PETAL_COUNT + 3 * ACTUATOR_COUNT;

    /// Folds one sample taken in `phase` into the peaks.
    pub fn absorb(&mut self, phase: DockingPhase, s: &InterfaceSample) {
        if phase.is_soft_capture() {
            self.soft_capture.absorb(s);
        } else {
            self.hard_capture.absorb(s);
        }
        for (i, (tension, compression)) in self
            .striker_tension_n
            .iter_mut()
            .zip(&mut self.striker_compression_n)
            .enumerate()
        {
            *tension = tension.max(s.striker_tension_n(i));
            *compression = compression.max(-s.striker_tension_n(i));
        }
        self.petal_n = self.petal_n.max(s.petal_max_n);
        self.hook_n = self.hook_n.max(s.hook_max_n);
        let legs = self
            .leg_force_n
            .iter_mut()
            .zip(&mut self.leg_min_m)
            .zip(&mut self.leg_max_m);
        for (((force, min), max), (f, l)) in legs.zip(s.legs.force_n.iter().zip(&s.legs.length_m)) {
            *force = force.max(f.abs());
            *min = min.min(*l);
            *max = max.max(*l);
        }
    }

    fn fields(&self) -> impl Iterator<Item = f64> + '_ {
        let load = |p: &LoadPeaks| {
            [
                p.tension_n,
                p.compression_n,
                p.shear_n,
                p.torsion_nm,
                p.bending_nm,
            ]
        };
        load(&self.soft_capture)
            .into_iter()
            .chain(load(&self.hard_capture))
            .chain([self.petal_n, self.hook_n])
            .chain(self.striker_tension_n)
            .chain(self.striker_compression_n)
            .chain(self.leg_force_n)
            .chain(self.leg_min_m)
            .chain(self.leg_max_m)
    }

    /// Stores the peaks in a mode block.
    pub fn write(&self, out: &mut [f64]) {
        for (slot, value) in out.iter_mut().zip(self.fields()) {
            *slot = value;
        }
    }

    /// Reads peaks stored by [`Peaks::write`]; missing values read as defaults.
    #[must_use]
    pub fn read(values: &[f64]) -> Self {
        let mut it = values.iter().copied();
        let mut next = |fallback: f64| it.next().unwrap_or(fallback);
        let load = |next: &mut dyn FnMut(f64) -> f64| LoadPeaks {
            tension_n: next(0.0),
            compression_n: next(0.0),
            shear_n: next(0.0),
            torsion_nm: next(0.0),
            bending_nm: next(0.0),
        };
        let soft_capture = load(&mut next);
        let hard_capture = load(&mut next);
        let (petal_n, hook_n) = (next(0.0), next(0.0));
        Self {
            soft_capture,
            hard_capture,
            petal_n,
            hook_n,
            striker_tension_n: core::array::from_fn(|_| next(0.0)),
            striker_compression_n: core::array::from_fn(|_| next(0.0)),
            leg_force_n: core::array::from_fn(|_| next(0.0)),
            leg_min_m: core::array::from_fn(|_| next(f64::INFINITY)),
            leg_max_m: core::array::from_fn(|_| next(f64::NEG_INFINITY)),
        }
    }
}
