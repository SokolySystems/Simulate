//! Exercise the record consumer, including pairs too far apart to learn.
use super::*;

fn replay(rate: f64, offset: u64, sealed: bool) -> bool {
    let mut watch = Pressure::default();
    let mut book = Book::default();
    for n in 0..=60 {
        let ms = n * 2000;
        let g = 5000. + rate * ms as f64 / 60_000.;
        let fix = Fix {
            ms,
            ft: Some(g),
            ..Fix::default()
        };
        let d = if sealed {
            5000.
        } else {
            5000. + rate * (ms + offset) as f64 / 60_000.
        };
        watch.cabin = Some((ms + offset, 288.15 / 308.15 * d));
        watch.sample(fix, true, &mut book);
    }
    watch.isolated_for_test(121_000)
}

#[test]
fn replay_keeps_a_following_cabin_in_warm_air() {
    for rate in [-1500., 1500.] {
        assert!(!replay(rate, 0, false));
    }
}

#[test]
fn replay_rejects_a_seal_even_with_staggered_sensor_delivery() {
    for rate in [-1500., 1500.] {
        assert!(replay(rate, 750, true));
        assert!(!replay(rate, 750, false));
    }
}

impl Pressure {
    pub(crate) fn isolated_for_test(&mut self, now: u64) -> bool {
        self.display
            .frame(&Inputs {
                now,
                phase: FlightPhase::Airborne,
                ..Inputs::default()
            })
            .blocked
    }
}
