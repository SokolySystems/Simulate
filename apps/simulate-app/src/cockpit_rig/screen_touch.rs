//! Fingers on the screens of the drawn flight deck, brought to the avionics behind them.

use std::collections::BTreeMap;

use sim_cockpit_3d::{Glass, Ray};
use sim_geo::BodyEllipsoid;
use sim_scenario::OperatorViewportMode;

use super::CockpitRig;
use crate::avionics_panel::{FingerPhase, ScreenPlace, ScreenTouch};
use crate::flight::Flight;
use crate::map_rig::MapLibreRig;

#[cfg(test)]
mod tests;

/// A finger on the window, or the mouse, and what it points at in the cockpit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct SightedFinger {
    /// Which finger.
    pub(crate) id: u64,
    /// What it does.
    pub(crate) phase: FingerPhase,
    /// The line of sight through it, in the rest frame of the airframe.
    pub(crate) sight: Option<Ray>,
    /// How far along that line the nearest control of the cockpit is, metres. It hides a
    /// screen behind it.
    pub(crate) control_m: Option<f64>,
}

/// A finger that a screen took.
#[derive(Debug, Clone, PartialEq)]
struct Held {
    /// The avionics it was put down on.
    unit: u32,
    place: ScreenPlace,
    glass: Glass,
    /// The pixel of the picture it was last at.
    at_px: [f64; 2],
}

impl Held {
    /// What `finger` comes to if it is put down on one of `glasses`: the nearest it points at.
    fn put_down(
        glasses: Vec<(ScreenPlace, Glass)>,
        unit: u32,
        finger: SightedFinger,
    ) -> Option<Self> {
        let sight = finger.sight?;
        let met = glasses.into_iter().filter_map(|(place, glass)| {
            let hit = glass.met_by(sight).filter(|hit| hit.on_picture())?;
            Some((hit, place, glass))
        });
        let (hit, place, glass) =
            met.min_by(|(a, ..), (b, ..)| a.distance_m.total_cmp(&b.distance_m))?;
        let hidden = finger.control_m.is_some_and(|at_m| at_m < hit.distance_m);
        (!hidden).then(|| Self {
            unit,
            at_px: pixel(hit.at, place.size_px),
            place,
            glass,
        })
    }

    fn touch(&self, id: u64, phase: FingerPhase) -> ScreenTouch<'_> {
        ScreenTouch {
            screen: &self.place.name,
            id,
            phase,
            at_px: self.at_px,
        }
    }
}

/// The pixel at these parts of the width and height of a picture of `size_px`.
fn pixel(at: [f64; 2], size_px: [u32; 2]) -> [f64; 2] {
    let ([x, y], [wide, high]) = (at, size_px.map(f64::from));
    [x * wide, y * high]
}

/// The fingers that screens of the flight deck took.
#[derive(Default)]
pub(super) struct ScreenHands {
    held: BTreeMap<u64, Held>,
}

impl ScreenHands {
    /// Goes on with a `finger` that is moved or lifted. Returns nothing for one that no screen
    /// took, and else where it is and what the avionics `unit` are to be told, if anything.
    fn follow(
        &mut self,
        unit: Option<u32>,
        finger: SightedFinger,
    ) -> Option<(Held, Option<FingerPhase>)> {
        let mut held = self.held.remove(&finger.id)?;
        let same = unit == Some(held.unit);
        let hit = finger.sight.and_then(|sight| held.glass.met_by(sight));
        if let Some(hit) = hit {
            held.at_px = pixel(hit.at, held.place.size_px);
        }
        let phase = match finger.phase {
            // Lifted where the glass is not seen, it was not lifted on the screen.
            FingerPhase::Up if hit.is_none() => FingerPhase::Cancel,
            phase => phase,
        };
        let moves = matches!(phase, FingerPhase::Move | FingerPhase::Down);
        if moves {
            self.held.insert(finger.id, held.clone());
        }
        let told = same && (hit.is_some() || !moves);
        Some((held, told.then_some(phase)))
    }
}

impl CockpitRig {
    /// The screens within reach of the crew: none away from its seats, nor off the Earth,
    /// where no pictures are drawn on them.
    fn screens_in_reach(&self, flight: &Flight) -> Vec<(ScreenPlace, Glass)> {
        let at_the_seat = self.show_cockpit_interior
            && self.supervisor.viewport_mode() == OperatorViewportMode::Cockpit
            && flight.world().body() == BodyEllipsoid::WGS84;
        let maps = self.maps.as_ref().filter(|_| at_the_seat);
        maps.map(MapLibreRig::screen_glasses).unwrap_or_default()
    }

    /// The name of the nearest screen that `sight` meets within reach of the crew of `flight`,
    /// and how far along it that is, metres.
    pub(crate) fn screen_at(&self, flight: &Flight, sight: Ray) -> Option<(String, f64)> {
        let glasses = self.screens_in_reach(flight).into_iter();
        let met = glasses.filter_map(|(place, glass)| {
            let hit = glass.met_by(sight).filter(|hit| hit.on_picture())?;
            Some((place.name, hit.distance_m))
        });
        met.min_by(|(_, a), (_, b)| a.total_cmp(b))
    }

    /// Follows `finger` on the screens of the flight deck of `flight`. Returns whether a
    /// screen takes it as it is put down, or took it then.
    pub(crate) fn touch_screen(&mut self, flight: &mut Flight, finger: SightedFinger) -> bool {
        let unit = flight.avionics_id().map(|id| id.number);
        if finger.phase != FingerPhase::Down {
            let Some((held, told)) = self.screen_hands.follow(unit, finger) else {
                return false;
            };
            if let Some(phase) = told {
                self.tell_screen(flight, held.touch(finger.id, phase));
            }
            return true;
        }
        // Its last time on a screen ended without a word.
        if let Some(held) = self.screen_hands.held.remove(&finger.id)
            && unit == Some(held.unit)
        {
            self.tell_screen(flight, held.touch(finger.id, FingerPhase::Cancel));
        }
        let Some(unit) = unit else {
            return false;
        };
        let glasses = self.screens_in_reach(flight);
        let Some(held) = Held::put_down(glasses, unit, finger) else {
            return false;
        };
        let taken = self.tell_screen(flight, held.touch(finger.id, FingerPhase::Down));
        if taken {
            self.screen_hands.held.insert(finger.id, held);
        }
        taken
    }

    /// Takes every finger off the screens.
    pub(crate) fn let_go_of_screens(&mut self, flight: &mut Flight) {
        let unit = flight.avionics_id().map(|id| id.number);
        for (id, held) in std::mem::take(&mut self.screen_hands.held) {
            if unit == Some(held.unit) {
                self.tell_screen(flight, held.touch(id, FingerPhase::Cancel));
            }
        }
    }

    fn tell_screen(&mut self, flight: &mut Flight, touch: ScreenTouch<'_>) -> bool {
        self.installed.work(flight, |panel, avionics| {
            panel.touch_screen(avionics, touch)
        })
    }
}
