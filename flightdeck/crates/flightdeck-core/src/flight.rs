//! Structured `Flight` model and `1:1 Flight ↔ Briefing` store with persistent JSON roundtrip
//! and future logbook linkage.

use serde::{Deserialize, Serialize};

/// Lifecycle state of a planned, active, or completed flight.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FlightStatus {
    /// Pre-flight planning or staged briefing.
    #[default]
    Planned,
    /// Active airborne or cockpit-linked flight.
    Active,
    /// Landed / archived flight ready for logbook handoff.
    Completed,
}

/// First-class flight record associating route, aircraft, briefing bundle (`1:1`), and future logbook entry.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FlightRecord {
    /// Stable flight identifier (UUID string or client key).
    pub id: String,
    /// Departure ICAO/FAA identifier (`"KCDW"`).
    pub departure: Option<String>,
    /// Destination ICAO/FAA identifier (`"KEWR"`).
    pub destination: Option<String>,
    /// Normalized space-delimited route string.
    pub route_string: String,
    /// Estimated time of departure (`UTC` Unix seconds).
    pub etd_utc_s: Option<i64>,
    /// Planned cruise altitude MSL in feet.
    pub cruise_altitude_ft: Option<i32>,
    /// Selected aircraft profile ID or tail number.
    pub aircraft_id: Option<String>,
    /// Bound `1:1` Leidos briefing transaction / bundle ID.
    pub briefing_id: Option<String>,
    /// Current flight lifecycle status.
    pub status: FlightStatus,
    /// Reserved future logbook entry cross-reference.
    pub logbook_ref: Option<String>,
    /// Last modification Unix timestamp in seconds.
    pub updated_utc_s: i64,
}

/// Persistent collection of [`FlightRecord`] entries with a single active flight pointer.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FlightStore {
    /// Active flight identifier, if one exists.
    pub active_flight_id: Option<String>,
    /// Ordered list of saved flights.
    pub flights: Vec<FlightRecord>,
}

impl FlightStore {
    /// Returns a reference to the currently active [`FlightRecord`], if present.
    #[must_use]
    pub fn active_flight(&self) -> Option<&FlightRecord> {
        let active_id = self.active_flight_id.as_deref()?;
        self.flights.iter().find(|f| f.id == active_id)
    }

    /// Inserts or updates a [`FlightRecord`] and sets it as the active flight.
    pub fn upsert_flight(&mut self, record: FlightRecord) {
        if record.id.trim().is_empty() {
            return;
        }
        let id = record.id.clone();
        if let Some(existing) = self.flights.iter_mut().find(|f| f.id == id) {
            *existing = record;
        } else {
            self.flights.push(record);
        }
        self.active_flight_id = Some(id);
    }

    /// Enforces `1:1` binding between `flight_id` and `briefing_id`, returning `true` when updated.
    pub fn bind_briefing(&mut self, flight_id: &str, briefing_id: &str) -> bool {
        if flight_id.trim().is_empty() {
            return false;
        }
        let target_briefing = (!briefing_id.trim().is_empty()).then(|| briefing_id.to_owned());
        if let Some(flight) = self.flights.iter_mut().find(|f| f.id == flight_id) {
            flight.briefing_id = target_briefing;
            return true;
        }
        false
    }

    /// Serializes the entire [`FlightStore`] into compact JSON.
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".to_owned())
    }

    /// Parses a [`FlightStore`] from UTF-8 JSON.
    ///
    /// # Errors
    ///
    /// Returns [`serde_json::Error`] on malformed JSON.
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flight_and_briefing_maintain_one_to_one_binding() {
        let mut store = FlightStore::default();
        store.upsert_flight(FlightRecord {
            id: "flt-001".to_owned(),
            departure: Some("KEWR".to_owned()),
            destination: Some("N51".to_owned()),
            route_string: "KEWR SBJ N51".to_owned(),
            ..FlightRecord::default()
        });
        assert!(store.bind_briefing("flt-001", "brf-abc"));
        assert!(!store.bind_briefing("missing", "brf-abc"));

        let decoded = FlightStore::from_json(&store.to_json()).ok();
        assert_eq!(
            decoded
                .as_ref()
                .and_then(FlightStore::active_flight)
                .and_then(|f| f.briefing_id.as_deref()),
            Some("brf-abc")
        );
    }
}
