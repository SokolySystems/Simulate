//! What flight data logging records every second.
//!
//! The avionics only make the row: they have neither a clock nor a file of their own.

#[cfg(test)]
mod tests;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::calendar::{Date, time_of_day};

use super::Suite;
use super::afcs::Afcs;

/// One value of a row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogCell {
    /// What it is.
    pub name: String,
    /// Its unit, empty when it has none.
    pub unit: &'static str,
    /// The value, empty when nothing measures it now.
    pub value: String,
}

/// The values of one second.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LogRow {
    /// The values, every time the same ones in the same order.
    pub cells: Vec<LogCell>,
}

/// A line of a file of comma-separated values.
fn line(cells: &[LogCell], text: impl Fn(&LogCell) -> String) -> String {
    let cells: Vec<String> = cells.iter().map(|cell| quoted(&text(cell))).collect();
    cells.join(",")
}

/// `text` as a spreadsheet reads it back, whatever is in it.
fn quoted(text: &str) -> String {
    if text.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_string()
    }
}

impl LogRow {
    /// The names of the values, for the first line of a file.
    #[must_use]
    pub fn header(&self) -> String {
        line(&self.cells, |cell| match cell.unit {
            "" => cell.name.clone(),
            unit => format!("{} ({unit})", cell.name),
        })
    }

    /// The values, for a line of a file.
    #[must_use]
    pub fn line(&self) -> String {
        line(&self.cells, |cell| cell.value.clone())
    }

    fn text(&mut self, name: impl Into<String>, value: impl Into<String>) {
        self.cells.push(LogCell {
            name: name.into(),
            unit: "",
            value: value.into(),
        });
    }

    fn number(
        &mut self,
        name: impl Into<String>,
        unit: &'static str,
        places: usize,
        value: Option<f64>,
    ) {
        self.cells.push(LogCell {
            name: name.into(),
            unit,
            value: value.map_or_else(String::new, |value| format!("{value:.places$}")),
        });
    }
}

impl Suite {
    /// What is recorded of this second.
    #[must_use]
    pub fn log_row(&self) -> LogRow {
        let mut row = LogRow::default();
        self.log_place(&mut row);
        self.log_motion(&mut row);
        self.log_navigation(&mut row);
        self.log_engine(&mut row);
        let alerts = self.alerts.crew.iter().map(|alert| alert.text.as_str());
        row.text("Crew alerts", alerts.collect::<Vec<_>>().join("; "));
        row
    }

    fn log_place(&self, row: &mut LogRow) {
        let utc = self.sensed.utc_s;
        let day = utc.map(Date::of);
        let date = day.map(|d| format!("{:04}-{:02}-{:02}", d.year, d.month, d.day));
        row.text("UTC date", date.unwrap_or_default());
        let time = utc
            .map(time_of_day)
            .map(|[h, m, s]| format!("{h:02}:{m:02}:{s:02}"));
        row.text("UTC time", time.unwrap_or_default());
        let fix = self.sensed.gps;
        row.text("GPS state", self.receiver.state.text());
        row.number("Latitude", "deg", 6, fix.map(|f| f.at.lat_deg));
        row.number("Longitude", "deg", 6, fix.map(|f| f.at.lon_deg));
        row.number("GPS altitude", "ft", 0, fix.map(|f| f.altitude_ft));
        row.number("Ground speed", "kt", 1, fix.map(|f| f.ground_speed_kt));
        row.number("Ground track", "deg true", 1, fix.map(|f| f.track_deg));
        row.number("GPS vertical speed", "fpm", 0, fix.map(|f| f.vertical_fpm));
        row.number("GPS accuracy", "ft", 0, fix.map(|f| f.accuracy_ft));
    }

    fn log_motion(&self, row: &mut LogRow) {
        let air = self.sensed.air;
        let attitude = self.sensed.attitude;
        let flight = &self.flight;
        row.number("Pressure altitude", "ft", 0, air.map(|a| a.pressure_alt_ft));
        row.number("Baro altitude", "ft", 0, flight.altitude_ft);
        row.number("Baro setting", "inHg", 2, Some(self.selections.baro_inhg));
        row.number("Height above ground", "ft", 0, flight.above_ground_ft);
        row.number("Indicated airspeed", "kt", 1, air.map(|a| a.ias_kt));
        row.number("True airspeed", "kt", 1, flight.tas_kt);
        row.number("Vertical speed", "fpm", 0, air.map(|a| a.vs_fpm));
        row.number("Outside air temp", "deg C", 1, air.and_then(|a| a.oat_c));
        row.number("Angle of attack", "of stall", 2, air.and_then(|a| a.aoa));
        row.number("Pitch", "deg", 1, attitude.map(|a| a.pitch_deg));
        row.number("Roll", "deg", 1, attitude.map(|a| a.roll_deg));
        let heading = attitude.and_then(|a| a.heading_deg);
        row.number("Heading", "deg mag", 1, heading);
        row.number("Turn rate", "deg/s", 1, attitude.map(|a| a.turn_rate_dps));
        row.number("Lateral accel", "g", 2, attitude.map(|a| a.lateral_g));
        row.number("Normal accel", "g", 2, attitude.map(|a| a.normal_g));
        let wind = flight.wind;
        row.number(
            "Wind speed",
            "kt",
            0,
            wind.map(super::flight::Wind::speed_kt),
        );
        row.number(
            "Wind from",
            "deg true",
            0,
            wind.map(super::flight::Wind::from_deg),
        );
    }

    fn log_navigation(&self, row: &mut LogRow) {
        let selected = &self.selections;
        row.number("Selected heading", "deg mag", 0, Some(selected.heading_deg));
        row.number("Selected altitude", "ft", 0, Some(selected.altitude_ft));
        let to = self.fms.leg.as_ref().map(|leg| leg.to.point.ident.clone());
        row.text("Active waypoint", to.unwrap_or_default());
        let guidance = self.fms.guidance;
        row.number(
            "Distance to waypoint",
            "NM",
            1,
            guidance.map(|g| g.distance_nm),
        );
        row.number("CDI course", "deg mag", 0, Some(self.nav.cdi.course_deg));
        row.number("CDI deflection", "of full scale", 2, self.nav.cdi.right);
        let up = self.nav.vdi.and_then(|vdi| vdi.up);
        row.number("VDI deflection", "of full scale", 2, up);
        for (number, com) in (1_u8..).zip(&self.radios.com) {
            let mhz = f64::from(com.active_khz) / 1_000.0;
            row.number(format!("COM{number}"), "MHz", 3, Some(mhz));
        }
        for (number, nav) in (1_u8..).zip(&self.radios.nav) {
            let mhz = f64::from(nav.active_khz) / 1_000.0;
            row.number(format!("NAV{number}"), "MHz", 2, Some(mhz));
        }
        log_autopilot(&self.afcs, row);
    }

    fn log_engine(&self, row: &mut LogRow) {
        let engine = &self.sensed.engine;
        row.number("RPM", "", 0, engine.rpm);
        row.number("Manifold pressure", "inHg", 1, engine.manifold_inhg);
        let power = self.engine.power.map(|power| power * 100.0);
        row.number("Power", "%", 0, power);
        row.number("Fuel flow", "gph", 1, engine.fuel_flow_gph);
        row.number("Fuel pressure", "psi", 1, engine.fuel_psi);
        row.number("Fuel left", "gal", 1, engine.fuel_left_gal);
        row.number("Fuel right", "gal", 1, engine.fuel_right_gal);
        let remaining = Some(self.engine.fuel_remaining_gal);
        row.number("Fuel remaining", "gal", 1, remaining);
        row.number("Oil pressure", "psi", 0, engine.oil_psi);
        row.number("Oil temperature", "deg F", 0, engine.oil_f);
        for (number, cht) in (1_u8..).zip(engine.cht_f) {
            row.number(format!("CHT{number}"), "deg F", 0, cht);
        }
        for (number, egt) in (1_u8..).zip(engine.egt_f) {
            row.number(format!("EGT{number}"), "deg F", 0, egt);
        }
        row.number("Volts", "V", 1, engine.volts);
        row.number("Amps", "A", 0, engine.amps);
        row.number("Flaps", "deg", 0, engine.flaps_deg);
        row.number("Pitch trim", "of full travel", 2, engine.pitch_trim);
    }
}

fn log_autopilot(afcs: &Afcs, row: &mut LogRow) {
    let on = |on: bool| if on { "1" } else { "0" };
    row.text("Flight director", on(afcs.director));
    row.text("Autopilot", on(afcs.engaged));
    let modes = afcs.director || afcs.engaged;
    let lateral = if modes { afcs.lateral.label() } else { "" };
    let vertical = if modes { afcs.vertical.label() } else { "" };
    row.text("Lateral mode", lateral);
    row.text("Vertical mode", vertical);
}
