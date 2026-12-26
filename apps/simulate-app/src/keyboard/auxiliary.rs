//! Shifted cockpit keys for the two 172S installations. Configured flight
//! bindings take priority. Release momentaries even if Shift came up first.

use winit::keyboard::KeyCode;

use crate::flight::Flight;
use crate::vehicles::FreeFlightVehicle;

/// Queue a shifted control for the selected installation.
pub(super) fn key(
    flight: &mut Flight,
    code: KeyCode,
    shift: bool,
    pressed: bool,
    repeat: bool,
) -> bool {
    use KeyCode::{
        BracketLeft, BracketRight, Digit0, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7,
        Digit8, Digit9, KeyG,
    };
    if pressed && !shift {
        return false;
    }
    if code == KeyG
        && shift
        && flight
            .free_vehicle()
            .and_then(FreeFlightVehicle::aircraft_id)
            == Some("c172s")
    {
        if pressed && !repeat {
            flight.update_system_controls(|sys| {
                sys.glove_box_norm = if sys.glove_box_norm < 0.5 { 1. } else { 0. };
            });
        }
        return true;
    }
    if !matches!(
        code,
        Digit0
            | Digit1
            | Digit2
            | Digit3
            | Digit4
            | Digit5
            | Digit6
            | Digit7
            | Digit8
            | Digit9
            | BracketLeft
            | BracketRight
    ) || !flight.conventional_panel()
    {
        return false;
    }
    if !pressed && !matches!(code, Digit1 | Digit2 | Digit3 | Digit5) {
        return false;
    }
    if !repeat || matches!(code, BracketLeft | BracketRight) {
        flight.update_system_controls(|sys| {
            let s = &mut sys.auxiliary;
            match code {
                Digit1 => s.buttons.environment = pressed,
                Digit2 => s.buttons.select = pressed,
                Digit3 => s.buttons.control = pressed,
                Digit4 => s.dim = !s.dim,
                Digit5 => s.test = pressed,
                Digit6 => {
                    s.battery = !s.battery;
                    s.alternator = s.battery;
                }
                Digit7 => s.alternator = s.battery && !s.alternator,
                Digit8 => s.avionics = !s.avionics,
                Digit9 | Digit0 => {
                    let [l, r] = &mut s.failed_pumps;
                    let pump = if code == Digit9 { l } else { r };
                    *pump = !*pump;
                }
                BracketLeft => s.peak_divisions = s.peak_divisions.saturating_sub(1),
                BracketRight => s.peak_divisions = s.peak_divisions.saturating_add(1).min(18),
                _ => {}
            }
        });
    }
    true
}

/// Release held keys on focus loss.
pub(super) fn release(flight: &mut Flight) {
    if flight.conventional_panel() {
        flight.update_system_controls(|sys| {
            sys.auxiliary.test = false;
            sys.auxiliary.buttons = Default::default();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::AppSimError;
    use sim_core::ControlInputs;
    use sim_scenario::SimTimeScale;

    #[test]
    fn both_tails_open_and_close_only_the_conventional_tail_has_test() -> Result<(), AppSimError> {
        let mut f = Flight::new()?;
        for tail in ["n642sp", "n172sp"] {
            f.select_livery("c172s", tail)?;
            for expected in [1., 0.] {
                assert!(key(&mut f, KeyCode::KeyG, true, true, false));
                assert!(key(&mut f, KeyCode::KeyG, true, true, true));
                f.advance_by(0.04, ControlInputs::default(), SimTimeScale::RealTime)?;
                let art = f.display_articulation();
                assert_eq!(art.cockpit.glove_box_norm, expected);
                assert_eq!(art.instrument_needles.auxiliary.is_some(), tail == "n172sp");
            }
            assert_eq!(
                key(&mut f, KeyCode::Digit5, true, true, false),
                tail == "n172sp"
            );
        }
        assert!(key(&mut f, KeyCode::Digit5, false, false, false));
        assert!(f.system_controls().is_some_and(|s| !s.auxiliary.test));
        f.select_vehicle(FreeFlightVehicle::JsbsimC172p)?;
        let before = f.system_controls();
        assert!(!key(&mut f, KeyCode::KeyG, true, true, false));
        assert!(!key(&mut f, KeyCode::Digit6, true, true, false));
        assert_eq!(before, f.system_controls());
        assert_eq!(f.display_articulation().instrument_needles.auxiliary, None);
        Ok(())
    }

    #[test]
    fn a_tap_between_batches_selects_once_even_when_shift_comes_up_first() -> Result<(), AppSimError>
    {
        use sim_core::analog::auxiliary::{Environment, Switches, Timing};
        let mut f = Flight::new()?;
        f.select_livery("c172s", "n172sp")?;
        f.update_system_controls(|s| s.auxiliary = Switches::new(true));
        let advance =
            |f: &mut Flight| f.advance_by(0.05, ControlInputs::default(), SimTimeScale::RealTime);
        advance(&mut f)?;
        for code in [KeyCode::Digit1, KeyCode::Digit2] {
            assert!(key(&mut f, code, true, true, false));
            assert!(key(&mut f, code, false, false, false));
        }
        for _ in 0..2 {
            advance(&mut f)?;
            let windows = f.display_articulation().instrument_needles.auxiliary;
            assert!(matches!(
                windows.and_then(|w| w.upper),
                Some(Environment::Fahrenheit(_))
            ));
            assert_eq!(
                windows.and_then(|w| w.lower).map(|t| t.mode),
                Some(Timing::Local)
            );
        }
        Ok(())
    }
}
