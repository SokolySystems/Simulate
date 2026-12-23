//! The keys of the mode controller.

use serde::{Deserialize, Serialize};

use super::laws::State;
use super::modes::Rejoin;
use super::{Afcs, Disconnect, FLASH_S, Lateral, Situation, Vertical};
use crate::refusal::Refusal;

/// Farthest the wheel moves altitude hold from where it began, feet.
const ALTITUDE_TRIM_FT: f64 = 200.0;
/// Limits of the vertical speed reference, feet per minute.
const VS_LIMIT_FPM: f64 = 2_000.0;

/// A key of the mode controller, or a button on the yoke.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AfcsKey {
    /// Engages or disengages the autopilot.
    Autopilot,
    /// Turns the flight director on or off.
    Director,
    /// Levels the aircraft.
    Level,
    /// Heading select.
    Heading,
    /// Track select.
    Track,
    /// Navigation.
    Nav,
    /// Approach.
    Approach,
    /// Altitude hold.
    Altitude,
    /// Vertical speed.
    VerticalSpeed,
    /// Indicated airspeed.
    Airspeed,
    /// Vertical navigation.
    VerticalNav,
    /// The nose up/down wheel, in clicks, nose up positive.
    Wheel(i32),
    /// The bank reference of roll hold, in clicks, right positive.
    Bank(i32),
    /// The yaw damper.
    YawDamper,
    /// Takeoff or go-around.
    TakeoffGoAround,
    /// The disconnect button on the yoke.
    Disconnect,
    /// Turns envelope protection on or off.
    Protection,
    /// A touch on the alert of a disconnection, which silences it and does nothing else.
    Acknowledge,
}

impl AfcsKey {
    /// The key asks for something that air data are needed for.
    const fn needs_air_data(self) -> bool {
        matches!(
            self,
            Self::Autopilot
                | Self::Level
                | Self::Altitude
                | Self::VerticalSpeed
                | Self::Airspeed
                | Self::VerticalNav
        )
    }
}

impl Afcs {
    /// Does what pressing `key` does, or tells why it cannot. The caller keeps what the
    /// director was when it cannot.
    pub(in crate::suite) fn press(
        &mut self,
        key: AfcsKey,
        situation: &Situation<'_>,
    ) -> Result<(), Refusal> {
        match key {
            AfcsKey::Protection => {
                self.protection.enabled = !self.protection.enabled;
                return Ok(());
            }
            AfcsKey::Disconnect => {
                if self.engaged || self.yaw_damper {
                    self.disconnect_by_hand();
                } else {
                    self.acknowledge();
                }
                return Ok(());
            }
            AfcsKey::Acknowledge => {
                self.acknowledge();
                return Ok(());
            }
            _ => {}
        }
        let state = situation.state().ok_or(Refusal::AttitudeOrAirDataInvalid)?;
        if state.air.is_none() && key.needs_air_data() {
            return Err(Refusal::AttitudeOrAirDataInvalid);
        }
        match key {
            AfcsKey::Autopilot if self.engaged => self.disengage(),
            AfcsKey::Autopilot => return self.engage(situation, &state),
            AfcsKey::Director => return self.toggle_director(&state),
            AfcsKey::YawDamper => {
                if !situation.limits.yaw_damper {
                    return Err(Refusal::NoYawDamper);
                }
                if self.yaw_damper {
                    self.yaw_disconnect = Some(Disconnect::Manual(0.0));
                }
                self.yaw_damper = !self.yaw_damper;
            }
            AfcsKey::Level if self.engaged && self.lateral == Lateral::Level => {
                self.select_lateral(Lateral::Roll, &state);
                self.select_vertical(Vertical::Pitch, &state);
            }
            AfcsKey::Level => {
                self.clear_modes();
                self.turn_on(&state);
                self.select_lateral(Lateral::Level, &state);
                self.select_vertical(Vertical::Level, &state);
                if !self.engaged {
                    return self.engage(situation, &state);
                }
            }
            AfcsKey::TakeoffGoAround => self.takeoff_go_around(situation, &state),
            AfcsKey::Heading => self.toggle_lateral(Lateral::Heading, &state),
            AfcsKey::Track => self.toggle_lateral(Lateral::Track, &state),
            AfcsKey::Nav => return self.navigate(situation, &state),
            AfcsKey::Approach => return self.approach(situation, &state),
            AfcsKey::Altitude => self.toggle_vertical(Vertical::Altitude, &state),
            AfcsKey::VerticalSpeed => self.toggle_vertical(Vertical::VerticalSpeed, &state),
            AfcsKey::Airspeed => {
                self.toggle_vertical(Vertical::Airspeed, &state);
                // Before the takeoff the only speed worth holding is the one to climb at.
                if situation.sensed.on_ground {
                    self.reference.ias_kt = situation.limits.climb_kt;
                }
            }
            AfcsKey::VerticalNav => return self.descend(situation, &state),
            AfcsKey::Wheel(clicks) => return self.wheel(clicks, situation),
            AfcsKey::Bank(clicks) if self.lateral == Lateral::Roll => {
                let turned = self.reference.roll_deg + f64::from(clicks);
                self.reference.roll_deg = turned.clamp(-20.0, 20.0);
            }
            AfcsKey::Bank(_) => return Err(Refusal::NoReference),
            AfcsKey::Protection | AfcsKey::Disconnect | AfcsKey::Acknowledge => {}
        }
        Ok(())
    }

    fn engage(&mut self, situation: &Situation<'_>, state: &State) -> Result<(), Refusal> {
        let servos = situation.sensed.servos;
        if !servos.available || servos.disconnect_held {
            return Err(Refusal::ServosUnavailable);
        }
        if self.testing {
            return Err(Refusal::PreflightTest);
        }
        self.turn_on(state);
        self.engaged = true;
        self.yaw_damper = situation.limits.yaw_damper;
        self.acknowledge();
        Ok(())
    }

    /// Turns the director on in its default modes, if it is off.
    fn turn_on(&mut self, state: &State) {
        if !self.director {
            self.director = true;
            self.clear_modes();
            self.select_lateral(Lateral::Roll, state);
            self.select_vertical(Vertical::Pitch, state);
        }
    }

    pub(super) fn clear_modes(&mut self) {
        self.lateral_armed = None;
        self.path_armed = None;
        self.altitude_armed = None;
    }

    fn toggle_director(&mut self, state: &State) -> Result<(), Refusal> {
        // The key is dead while the autopilot follows the director.
        if self.engaged {
            return Err(Refusal::KeyInhibited);
        }
        if self.director {
            self.turn_off();
        } else {
            self.turn_on(state);
        }
        Ok(())
    }

    fn toggle_lateral(&mut self, mode: Lateral, state: &State) {
        self.turn_on(state);
        let chosen = if self.lateral == mode {
            Lateral::Roll
        } else {
            mode
        };
        self.leave_path(state);
        self.select_lateral(chosen, state);
        self.drop_stray_path();
    }

    fn toggle_vertical(&mut self, mode: Vertical, state: &State) {
        self.turn_on(state);
        // A descent another mode interrupts waits to be captured again.
        if self.vertical == Vertical::Profile {
            self.path_armed = Some(Vertical::Profile);
            self.rejoin = Rejoin::Interrupted;
        }
        let chosen = if self.vertical == mode {
            Vertical::Pitch
        } else {
            mode
        };
        self.select_vertical(chosen, state);
    }

    /// A glide slope means nothing off its localizer.
    fn leave_path(&mut self, state: &State) {
        if self.vertical.is_approach_path() {
            self.select_vertical(Vertical::Pitch, state);
        }
    }

    fn navigate(&mut self, situation: &Situation<'_>, state: &State) -> Result<(), Refusal> {
        self.flashing.lost_lateral = None;
        // The first press gives up the path of the approach and keeps its course.
        if self.on_approach_path() {
            self.path_armed = self.path_armed.filter(|mode| !mode.is_approach_path());
            self.leave_path(state);
            return Ok(());
        }
        if self.lateral.navigates() && self.lateral_armed.is_none() {
            self.select_lateral(Lateral::Roll, state);
            return Ok(());
        }
        if self.lateral_armed.take().is_some() {
            return Ok(());
        }
        let mode = Self::lateral_for_source(situation, state).ok_or(Refusal::NoGuidance)?;
        self.turn_on(state);
        self.lateral_armed = Some(mode);
        self.capture_lateral(situation, state);
        self.flashing.lateral_s = 0.0;
        Ok(())
    }

    fn approach(&mut self, situation: &Situation<'_>, state: &State) -> Result<(), Refusal> {
        if self.on_approach_path() {
            // A satellite course on the way to a localizer is not part of the approach.
            let on_the_way = self.lateral_armed == Some(Lateral::Localizer);
            self.path_armed = None;
            self.lateral_armed = None;
            self.leave_path(state);
            if self.lateral.navigates() && !on_the_way {
                self.select_lateral(Lateral::Roll, state);
            }
            return Ok(());
        }
        let Some((lateral, vertical)) = Self::approach_path(situation) else {
            // Without a path the approach is flown by its course, which may be flown already.
            if self.lateral.navigates() || self.lateral_armed.is_some() {
                return Err(Refusal::KeyInhibited);
            }
            return self.navigate(situation, state);
        };
        self.flashing.lost_lateral = None;
        if situation.nav.cdi.right.is_none() {
            return Err(Refusal::NoGuidance);
        }
        self.turn_on(state);
        // Armed first: the path tells which way its localizer is meant.
        self.path_armed = Some(vertical);
        if self.lateral != lateral {
            self.lateral_armed = Some(lateral);
            self.capture_lateral(situation, state);
            self.flashing.lateral_s = 0.0;
        }
        Ok(())
    }

    /// The glide slope or glidepath of an approach is being flown or waited for.
    fn on_approach_path(&self) -> bool {
        let armed = self.path_armed.is_some_and(Vertical::is_approach_path);
        armed || self.vertical.is_approach_path()
    }

    /// Arms the descent, which is captured where it begins.
    fn descend(&mut self, situation: &Situation<'_>, state: &State) -> Result<(), Refusal> {
        if self.vertical == Vertical::Profile {
            self.select_vertical(Vertical::Pitch, state);
            return Ok(());
        }
        if self.path_armed == Some(Vertical::Profile) {
            self.path_armed = None;
            return Ok(());
        }
        situation.vnav.path.ok_or(Refusal::NoVerticalProfile)?;
        self.turn_on(state);
        self.path_armed = Some(Vertical::Profile);
        self.rejoin = Rejoin::InScale;
        self.flashing.lost_vertical = None;
        Ok(())
    }

    fn takeoff_go_around(&mut self, situation: &Situation<'_>, state: &State) {
        self.turn_on(state);
        self.clear_modes();
        let (lateral, vertical) = if situation.sensed.on_ground {
            (Lateral::Takeoff, Vertical::Takeoff)
        } else {
            (Lateral::GoAround, Vertical::GoAround)
        };
        self.select_lateral(lateral, state);
        self.select_vertical(vertical, state);
    }

    fn wheel(&mut self, clicks: i32, situation: &Situation<'_>) -> Result<(), Refusal> {
        let clicks = f64::from(clicks);
        self.flashing.reference_s = FLASH_S;
        let limits = situation.limits;
        let reference = &mut self.reference;
        match self.vertical {
            Vertical::Pitch => {
                let turned = reference.pitch_deg + clicks * 0.5;
                reference.pitch_deg = turned.clamp(limits.pitch_deg[0], limits.pitch_deg[1]);
            }
            Vertical::Altitude => {
                let begun = reference.altitude_begun_ft;
                let turned = reference.altitude_ft + clicks * 10.0;
                reference.altitude_ft =
                    turned.clamp(begun - ALTITUDE_TRIM_FT, begun + ALTITUDE_TRIM_FT);
            }
            Vertical::VerticalSpeed => {
                let turned = reference.vs_fpm + clicks * 100.0;
                reference.vs_fpm = turned.clamp(-VS_LIMIT_FPM, VS_LIMIT_FPM);
            }
            // Nose up is slower.
            Vertical::Airspeed => {
                let turned = reference.ias_kt - clicks;
                reference.ias_kt = turned.clamp(limits.speed_kt[0], limits.speed_kt[1]);
            }
            _ => return Err(Refusal::NoReference),
        }
        Ok(())
    }
}
