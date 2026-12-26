//! What the satellite receivers of the aircraft give its avionics.

use glam::DVec3;
use sim_core::SimInstant;
use sim_geo::{Geodetic, UtcTime};
use sim_gnss::{Bounds, SatelliteInView};

/// One satellite receiver. It is the simulator's: interference around the aircraft takes its
/// satellites and with them its fix, and what then shows a position reckons on by itself.
#[derive(Debug, Clone, Copy)]
pub struct SatelliteReceiver<'a> {
    /// Its last fix, or `None` while it has none. The same fix comes back at every step until
    /// there is a new one; [`SatelliteFix::at`] tells them apart.
    pub fix: Option<SatelliteFix>,
    /// The satellites over the horizon, whether it hears them or not.
    pub satellites: &'a [SatelliteInView],
}

/// A position and velocity by satellite.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SatelliteFix {
    /// When the receiver took it.
    pub at: SimInstant,
    /// The time of day and the date it gives with it.
    pub utc: UtcTime,
    /// Where the antenna was, with its height over the ellipsoid.
    pub position: Geodetic,
    /// Velocity over the ground, north, east and down, m/s.
    pub velocity_ned_m_s: DVec3,
    /// The position errs by less than this in 95 % of cases.
    pub accuracy: Bounds,
    /// The receiver vouches that the position errs by no more than this, if it can.
    pub protection: Option<Bounds>,
    /// Whether the corrections of a satellite service are in it.
    pub corrected: bool,
    /// Whether it is good across the ground only, with the last height known.
    pub height_held: bool,
}
