//! The frequencies of whoever controls an airspace, as the archive writes them.

use flightbag_core::{CommFrequencyRecord, CommFrequencyRole};
use sim3x_avionics::navdata::AirportFrequency;

use crate::airports;

/// Reads `126.00|TWR|WILMINGTON|;118.35|APCH|PHILADELPHIA|`: megahertz, service, call sign
/// and sector of each. What cannot be read is left out.
pub(super) fn read(published: &str) -> Vec<AirportFrequency> {
    let records = published.split(';').filter_map(record);
    records
        .map(|(call_sign, record)| {
            let mut offered = airports::offered(&record);
            // Several services answer for one airspace: their names alone tell them apart.
            offered.service = format!("{call_sign} {}", offered.service)
                .trim_start()
                .to_owned();
            offered
        })
        .collect()
}

fn record(written: &str) -> Option<(&str, CommFrequencyRecord)> {
    let mut fields = written.split('|');
    let megahertz: f64 = fields.next()?.trim().parse().ok()?;
    let code = fields.next()?;
    let call_sign = fields.next().unwrap_or_default().trim();
    let khz = (megahertz * 1_000.0).round();
    let mut roles = (0..=u8::MAX).map_while(CommFrequencyRole::from_u8);
    let record = CommFrequencyRecord {
        role: roles
            .find(|role| role.code() == code)
            .unwrap_or(CommFrequencyRole::Other),
        freq_khz: (khz > 0.0 && khz < 1e6).then_some(khz as u32)?,
        callsign: String::new(),
        sector: fields.next().unwrap_or_default().trim().to_owned(),
        hours: String::new(),
        remark: String::new(),
    };
    record.is_vhf().then_some((call_sign, record))
}
