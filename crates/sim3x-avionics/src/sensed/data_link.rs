//! The data link receiver: what it says of itself, and the traffic it hears.

use alloc::string::String;
use alloc::vec::Vec;
use serde::{Deserialize, Serialize};

use super::Sensed;
use crate::earth::LatLon;

/// What the receiver says of itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ReceiverState {
    /// It has failed, or nothing is heard from it.
    #[default]
    Failed,
    /// It is on and does not listen.
    Standby,
    /// It works and can give nothing, as without a position of its own.
    Unavailable,
    /// It works.
    Operating,
}

/// A ground station the receiver hears.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GroundStation {
    /// Where it stands.
    pub at: LatLon,
    /// Strength of its signal, zero to one.
    pub signal: f32,
}

/// The state of the data link receiver.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct DataLink {
    /// What it says of itself.
    pub state: ReceiverState,
    /// It hears a ground station, which relays the traffic its radar sees and the weather.
    pub uplink: bool,
    /// The ground stations it hears, where it tells them apart.
    pub stations: Vec<GroundStation>,
}

/// How much of the traffic around is being received.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
pub enum TrafficService {
    /// None.
    #[default]
    None,
    /// Only aircraft that send their own position.
    AirToAir,
    /// Those, and what a ground station relays.
    Full,
}

/// An aircraft, or a vehicle on an airport, reported by the traffic receiver.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Traffic {
    /// Its flight identification, or its address when it sends none.
    pub ident: String,
    /// Where it is.
    pub at: LatLon,
    /// Pressure altitude, feet, when it reports one.
    pub altitude_ft: Option<f64>,
    /// Height above the ellipsoid, feet, when it reports one.
    pub geometric_ft: Option<f64>,
    /// Vertical speed, feet per minute.
    pub vs_fpm: f64,
    /// True ground track, degrees, when known.
    pub track_deg: Option<f64>,
    /// Ground speed, knots.
    pub ground_speed_kt: f64,
    /// It is on the ground.
    pub on_ground: bool,
    /// It is no aircraft but a vehicle on the ground.
    pub vehicle: bool,
    /// Seconds since it was last heard.
    pub age_s: f64,
}

impl Sensed {
    /// How much of the traffic around is being received.
    #[must_use]
    pub fn traffic_service(&self) -> TrafficService {
        match (&self.traffic, self.data_link.uplink) {
            (None, _) => TrafficService::None,
            (Some(_), false) => TrafficService::AirToAir,
            (Some(_), true) => TrafficService::Full,
        }
    }

    /// A receiver that does not operate gives nothing, whatever it gave last.
    pub(super) fn discard_unheard(&mut self) {
        if self.data_link.state != ReceiverState::Operating {
            self.traffic = None;
            self.data_link.uplink = false;
            self.data_link.stations.clear();
        }
    }
}
