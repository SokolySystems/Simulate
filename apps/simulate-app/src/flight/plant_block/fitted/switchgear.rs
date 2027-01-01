//! Join optional 172S switch and lamp tells to the visible hardware. Neither the interior
//! wiring nor the bus solver needs to be loaded by a renderer.

use std::sync::OnceLock;

use sim_avionics_bay::{Signal, SignalKind};
use sim_core::{AirframeArticulation, MagnetoSwitch, SystemControls};

use super::PlantBlock;

const SLOTS: &str = include_str!("../../../../../../vehicles/c172s/design/contacts.csv");

fn contacts() -> impl Iterator<Item = (u8, &'static str, &'static str)> {
    SLOTS.lines().skip(1).filter_map(|line| {
        let mut fields = line.split(',');
        Some((fields.next()?.parse().ok()?, fields.next()?, fields.next()?))
    })
}

struct Contact {
    slot: u8,
    index: usize,
    breaker: bool,
    battery: bool,
}

/// Indices into one installation's signal table. A different aircraft has no bindings.
#[derive(Default)]
pub(super) struct Panel {
    contacts: Vec<Contact>,
    ignition: Option<usize>,
    lamps: [Option<usize>; 8],
}

impl Panel {
    pub(super) fn bind(aircraft: &str, signals: &[Signal]) -> Self {
        if aircraft != "c172s" {
            return Self::default();
        }
        let find = |key: &str, states: &[&str]| {
            signals
                .iter()
                .position(|s| s.name == key && states.iter().all(|v| s.kind.value_of(v).is_some()))
        };
        let contacts = contacts()
            .filter_map(|(slot, kind, name)| {
                let index = match kind {
                    "breaker" => find(
                        &format!("breaker.{name}.state"),
                        &["closed", "open", "tripped", "failed_closed"],
                    )?,
                    "switch" => find(&format!("switch.{name}"), &["off", "on"])?,
                    _ => return None,
                };
                Some(Contact {
                    slot,
                    index,
                    breaker: kind == "breaker",
                    battery: name == "battery",
                })
            })
            .collect();
        let lamps = [
            "beacon", "landing", "taxi", "nav_l", "nav_r", "nav_tail", "strobe_l", "strobe_r",
        ]
        .map(|id| {
            let key = format!("light.{id}");
            signals.iter().position(|s| {
                s.name == key && matches!(&s.kind, SignalKind::Quantity { unit } if unit == "1")
            })
        });
        Self {
            contacts,
            ignition: find(
                "switch.ignition",
                &["off", "right", "left", "both", "start"],
            ),
            lamps,
        }
    }

    fn apply(&self, signals: &[Signal], values: &[Option<f64>], art: &mut AirframeArticulation) {
        let value = |i: usize| values.get(i).copied().flatten().filter(|v| v.is_finite());
        let state = |i: usize| signals.get(i)?.kind.state_of(value(i)?);
        for contact in &self.contacts {
            let position = match (contact.breaker, state(contact.index)) {
                (true, Some("open" | "tripped")) | (false, Some("on")) => Some(true),
                (true, Some("closed" | "failed_closed")) | (false, Some("off")) => Some(false),
                _ => None,
            };
            if contact.battery
                && let Some(on) = position
            {
                art.cockpit.ignition.master_on = on;
            }
            art.electrical.set_contact(contact.slot, position);
        }
        let key = match self.ignition.and_then(state) {
            Some("off") => Some(MagnetoSwitch::Off),
            Some("left") => Some(MagnetoSwitch::Left),
            Some("right") => Some(MagnetoSwitch::Right),
            Some("both") => Some(MagnetoSwitch::Both),
            Some("start") => Some(MagnetoSwitch::Start),
            _ => None,
        };
        if let Some(key) = key {
            art.cockpit.ignition.magnetos = key;
        }
        let [beacon, landing, taxi, left, right, tail, port, starboard] = self
            .lamps
            .map(|index| index.map(|i| value(i).unwrap_or_default().clamp(0., 1.)));
        // Preserve a legacy lamp only if this installation never supplied the channel.
        if let Some(power) = beacon {
            art.lights.beacon_flash_norm = power;
        }
        if let Some(power) = landing {
            art.lights.landing_light_norm = power;
        }
        art.electrical.taxi_norm = taxi.unwrap_or_default();
        art.electrical.navigation_norm = [left, right, tail].map(Option::unwrap_or_default);
        art.electrical.strobe_norm = [port, starboard].map(Option::unwrap_or_default);
    }
}

fn basic(system: SystemControls, art: &mut AirframeArticulation) {
    static BASIC: OnceLock<Vec<(u8, &'static str)>> = OnceLock::new();
    let switches = BASIC.get_or_init(|| {
        contacts()
            .filter_map(|(slot, kind, name)| (kind == "switch").then_some((slot, name)))
            .collect()
    });
    for &(slot, name) in switches {
        let high = match name {
            "battery" => system.auxiliary.battery,
            "alternator" => system.auxiliary.alternator,
            "avionics" => system.auxiliary.avionics,
            "land" => system.landing_light,
            "pitot" => system.pitot_heat,
            _ => continue,
        };
        art.electrical.set_contact(slot, Some(high));
    }
    art.cockpit.ignition.master_on = system.auxiliary.battery;
}

impl PlantBlock {
    /// Use only the last completed tick. Reading a pose cannot advance the plant.
    pub(in crate::flight) fn pose_systems(&self, basic_172: bool, art: &mut AirframeArticulation) {
        if basic_172 {
            super::trim::unfitted(art);
            if let Some(system) = self.plant().system_controls() {
                basic(system, art);
            }
        }
        if let Some(fit) = self.fitted() {
            fit.pose_flaps(art);
            fit.pose_trim(art);
            fit.panel.apply(&fit.signals, fit.told(), art);
        }
    }
}

#[cfg(test)]
mod tests;
