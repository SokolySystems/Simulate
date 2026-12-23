//! What is set on the panel for equipment FlightGear simulates.

use sim3x_avionics::Suite;

use crate::protocol::line;

/// The line that tunes FlightGear's radios as those of `suite` are, and gives its
/// transponder the code and its altimeter the setting.
#[must_use]
pub fn settings(suite: &Suite) -> String {
    let radios = &suite.radios;
    let mhz = |khz: u32| f64::from(khz) / 1_000.0;
    let mut values: Vec<f64> = radios
        .com
        .iter()
        .chain(&radios.nav)
        .flat_map(|radio| [mhz(radio.active_khz), mhz(radio.standby_khz)])
        .collect();
    values.push(decimal(radios.transponder.code));
    values.push(suite.selections.baro_inhg);
    line(&values)
}

/// The number whose decimal digits are the octal ones of `code`, which is how FlightGear
/// keeps a transponder code.
fn decimal(code: u16) -> f64 {
    let digit = |place: u32| f64::from((code >> (3 * place)) & 0o7) * 10_f64.powi(place as i32);
    (0..4).map(digit).sum()
}
