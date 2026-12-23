//! The two navigation receivers.

use sim_geo::{Geodetic, egm96_undulation_m};
use sim_scenery::radio::{Field, Listener};
use sim3x_avionics::Suite;
use sim3x_avionics::sensed::{NavGuidance, NavSignal};

/// The receivers' memory: the station each has locked on to.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct Receivers {
    locked: [Option<(u32, [u8; 4])>; 2],
}

impl Receivers {
    /// What each receiver of `suite` hears with its antenna at `antenna`.
    pub(crate) fn receive(&mut self, suite: &Suite, antenna: Geodetic) -> [Option<NavSignal>; 2] {
        let geoid_m = egm96_undulation_m(antenna.lat_rad, antenna.lon_rad);
        let listener = Listener::new(antenna, geoid_m);
        let mut heard = [None, None];
        for ((heard, locked), radio) in heard
            .iter_mut()
            .zip(&mut self.locked)
            .zip(&suite.radios.nav)
        {
            let khz = radio.active_khz;
            let held = locked.filter(|(tuned, _)| *tuned == khz).map(|(_, id)| id);
            let reception = listener.receive_locked(khz, held);
            *locked = reception.map(|r| (r.khz, r.ident));
            *heard = reception.map(|r| NavSignal {
                khz: r.khz,
                ident: String::from_utf8_lossy(&r.ident)
                    .trim_matches(|c: char| c == '\0' || c.is_whitespace())
                    .to_owned(),
                guidance: match r.field {
                    Field::Vor { radial_deg } => NavGuidance::Vor { radial_deg },
                    Field::Localizer {
                        course_deg,
                        right_deg,
                        up_deg,
                    } => NavGuidance::Localizer {
                        course_deg,
                        right_deg,
                        up_deg,
                    },
                },
                dme_nm: None,
            });
        }
        heard
    }
}
