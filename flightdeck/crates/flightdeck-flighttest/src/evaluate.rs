use crate::{
    attitude::Attitude,
    catalog::{Book, Range, utc},
    navigation::Navigation,
    panel::{self, Panel},
    position::Fix,
    pressure::{Pressure, altitude},
    reader::{Row, frames},
    weather::Weather,
};
use flightdeck_link::connext::{framing::FragmentAssembler, nmea::decode_ahrs};
use serde_json::Value;
use std::{collections::BTreeSet, io};

#[derive(Default)]
pub(crate) struct Segment {
    clock: Option<(u64, i64)>,
    stepped: bool,
    air: bool,
    fix: Option<Fix>,
    motion: crate::position::Motion,
    inbound: FragmentAssembler,
    outbound: FragmentAssembler,
    partial: BTreeSet<(bool, u16, u16)>,
    panel: Panel,
    starts: std::collections::BTreeMap<(bool, u16, u16), crate::inventory::Place>,
    pressure: Pressure,
    nav: Navigation,
    attitude: Attitude,
    weather: Weather,
}
impl Segment {
    fn utc(&self, ms: u64) -> Option<i64> {
        let (start, time) = self.clock?;
        if self.stepped {
            return None;
        }
        time.checked_add(i64::try_from(ms.checked_sub(start)? / 1000).ok()?)
    }
    fn clock_row(&mut self, ms: u64, payload: &str, book: &mut Book) {
        if let Some(time) = utc(payload) {
            if self.utc(ms).is_some_and(|t| t.abs_diff(time) > 2) {
                self.stepped = true;
                book.stat("fisb-age").pending = Some("stable UTC clock".into());
            }
            self.clock = Some((ms, time));
        } else {
            self.clock = None;
        }
    }
    fn interrupt(&mut self, row: &Row<'_>, book: &mut Book) -> io::Result<()> {
        // A recovery part can put the new clock immediately before its gap.
        // Preserve that UTC anchor alone. Close measurement ranges before loss.
        let gap: Value = serde_json::from_str(row.payload)?;
        if let Some(from) = gap.get("from_ms").and_then(Value::as_u64)
            && let Some(range) = book.range.as_mut()
        {
            range.to_ms = range.to_ms.min(from).max(range.from_ms);
        }
        if let Some(r) = book.range {
            book.session.interrupt(r.flight);
        }
        let old = std::mem::take(self);
        self.clock = old.clock.filter(|(t, _)| *t == row.ms);
        self.stepped = old.stepped;
        // A lost sweep end must never turn probing time into quiet evidence.
        if old.panel.probing() {
            self.panel.probe("PROBE_SWEEP_START");
        }
        old.finish(book);
        book.range = None;
        book.position = None;
        Ok(())
    }
    pub fn row(&mut self, row: Row<'_>, flight: usize, book: &mut Book) -> io::Result<()> {
        let ms = row.ms;
        if row.stream == "gap" {
            return self.interrupt(&row, book);
        }
        book.range
            .get_or_insert(Range {
                flight,
                position_source: None,
                from_ms: ms,
                to_ms: ms,
            })
            .to_ms = ms;
        let now = self.utc(ms);
        match row.stream {
            "clock" => self.clock_row(ms, row.payload, book),
            "app_state" => {
                self.state(ms, now, serde_json::from_str(row.payload)?, book);
            }
            "# MARKER" => {
                if let Some((_, s)) = row.payload.split_once('\t')
                    && let Some((label, detail)) = s.split_once('\t')
                {
                    self.panel.probe(label);
                    book.session.marker(flight, label, detail);
                    self.nav.marker(ms, now, label, detail, book);
                }
            }
            "device_pressure" => {
                self.pressure.cabin = row
                    .payload
                    .parse::<f64>()
                    .ok()
                    .filter(|v| (100.0..=1100.).contains(v))
                    .map(|p| (ms, altitude(p)));
                self.complete_pressure(ms, book);
            }
            "device_gps" => {
                if !book.position.is_some_and(|r| {
                    r.position_source == Some("panel") && ms.saturating_sub(r.to_ms) <= 1500
                }) && let Some(fix) = Fix::parse(ms, now, row.payload)
                {
                    self.position(fix, "device_gps", book);
                }
            }
            _ => {
                for frame in frames(&row.bytes) {
                    book.place = crate::inventory::Place {
                        flight,
                        part: row.part,
                        record: row.record,
                    };
                    self.frame(ms, row.stream == "device_to_controller", frame, book);
                }
            }
        }
        Ok(())
    }
    // Receiver bursts can finish in any order. Use the fix timestamp on
    // each attempt. The monitor admits a complete interval only once.
    fn complete_pressure(&mut self, ms: u64, book: &mut Book) {
        if let Some(fix) = self
            .fix
            .filter(|f| ms.abs_diff(f.ms) <= flightdeck_ownship::altimetry::limits::MAX_SKEW_MS)
        {
            self.pressure.sample(fix, self.air, book);
        }
    }
    fn position(&mut self, fix: Fix, source: &'static str, book: &mut Book) {
        if book
            .position
            .is_some_and(|r| r.position_source != Some(source))
        {
            // Close every comparison before a change of GPS. Sensor readings may
            // still pair with this fix, but GPS baselines and motion may not.
            self.pressure.change_source(book);
            self.nav.change_source(book);
            self.attitude.end_vertical(book);
            self.motion = crate::position::Motion::default();
            book.position = None;
        }
        if let Some(range) = book.range {
            book.position
                .get_or_insert(Range {
                    position_source: Some(source),
                    from_ms: fix.ms,
                    ..range
                })
                .to_ms = fix.ms;
        }
        self.pressure.device_gps = source == "device_gps";
        self.fix = Some(fix);
        self.pressure.sample(fix, self.air, book);
        self.motion.push(fix);
        self.nav.position(fix, self.motion.vertical(fix.ms), book);
    }
    fn state(&mut self, ms: u64, now: Option<i64>, state: Value, book: &mut Book) {
        let airborne = state.get("flight_phase").and_then(Value::as_str);
        if self.air
            && airborne == Some("on_ground")
            && let Some(fix) = self.fix.filter(|f| ms.saturating_sub(f.ms) < 2000)
        {
            self.pressure.landing(ms, fix, book);
            if let Some(station) = &self.nav.destination {
                book.request(station, now);
            }
        }
        if self.air && airborne == Some("on_ground") {
            self.pressure.landed();
        }
        // Read the pre-landing selection first: the landing row already cleared it.
        let local = state.get("baro_standard").and_then(Value::as_bool) == Some(false);
        let hpa = state
            .get("baro_setting_hpa")
            .and_then(Value::as_f64)
            .filter(|_| local);
        self.pressure.setting(ms, hpa);
        self.air = airborne == Some("airborne");
        self.pressure.on_ground(airborne == Some("on_ground"));
        self.panel.lock |= state.get("screen_locked").and_then(Value::as_bool) == Some(true);
        self.panel.background |= state.get("app").and_then(Value::as_str) == Some("background");
    }
    fn fragment(&mut self, key: (bool, u16, u16), kind: u8, book: &mut Book) {
        let lost = match kind {
            4 => self.partial.len() >= 16 || !self.partial.insert(key),
            0 => !self.partial.contains(&key),
            8 => !self.partial.remove(&key),
            _ => self.partial.remove(&key),
        };
        if lost {
            self.panel.lost = self.panel.lost.wrapping_add(1);
        }
        if kind == 4 && self.starts.len() < 16 {
            self.starts.insert(key, book.place);
        } else if matches!(kind, 8 | 12)
            && let Some(start) = self.starts.remove(&key)
            && kind == 8
        {
            book.place = start;
        }
    }
    fn frame(&mut self, ms: u64, input: bool, frame: &[u8], book: &mut Book) {
        let [_, _, _, kind, src, svc, lo, hi, raw @ ..] = frame else {
            return;
        };
        if *kind == 2 {
            return;
        }
        let (id, sub) = (
            u16::from_le_bytes([*src, *svc]),
            u16::from_le_bytes([*lo, *hi]),
        );
        self.fragment((input, id, sub), *kind, book);
        let decoder = if input {
            &mut self.inbound
        } else {
            &mut self.outbound
        };
        let Some(body) = decoder.push(*kind, *src, *svc, sub, raw) else {
            return;
        };
        if input {
            book.channel(id, sub, &body);
            self.panel.record(ms, id, sub, &body, book);
        }
        if *svc == 0x50 && sub == 0x1000 {
            self.nav.wire(ms, *src, input, &body, self.air, book);
        }
        if !input || sub != 0 {
            return;
        }
        let utc = self.utc(ms);
        match id {
            0x1000 => self.nav.routes.connected(),
            0x2000..=0x2005 => {
                if let Some(var) = self.panel.gps(ms, *src, &body) {
                    self.nav.variation(ms, var);
                }
                if let Some(fix) = self.panel.position(ms, utc) {
                    self.position(fix, "panel", book);
                }
            }
            0x2100 => {
                self.panel.attitude |= decode_ahrs(0, &body).is_some_and(|s| s.roll_deg.is_some());
                if self.air {
                    self.attitude
                        .sample(ms, &body, self.motion.vertical(ms), book);
                }
            }
            0x2200 => {
                self.pressure.panel = <[u8; 4]>::try_from(body.as_slice())
                    .ok()
                    .map(f32::from_le_bytes)
                    .filter(|v| v.is_finite())
                    .map(|x| (ms, f64::from(x)));
                self.complete_pressure(ms, book);
            }
            0x3002 => {
                panel::traffic(&body, utc, book);
            }
            0x3010 => self.weather.uplink(
                self.air,
                &body,
                self.fix.filter(|f| ms.saturating_sub(f.ms) <= 2000),
                utc,
                book,
            ),
            _ => {}
        }
    }
    pub fn finish(mut self, book: &mut Book) {
        self.panel.lost = self.panel.lost.saturating_add(self.partial.len() as u64);
        self.attitude.finish(book);
        self.panel.finish(book);
        self.pressure.finish(book);
        self.nav.finish(book);
        self.weather.finish(book);
        book.end_segment();
    }
}

use crate::{Report, Verdict, catalog, reader};
use std::path::Path;
pub(crate) fn analyse(
    paths: &[&Path],
    reference: Option<&Path>,
    active: bool,
    cancelled: impl Fn() -> bool,
) -> io::Result<Report> {
    let guard = || -> io::Result<()> {
        if cancelled() {
            Err(io::ErrorKind::Interrupted.into())
        } else {
            Ok(())
        }
    };
    let tests = catalog::catalogue()?;
    let mut book = catalog::Book::default();
    book.load(&tests, reference)?;
    book.session.configure(&tests);
    let mut flights = Vec::new();
    for (index, path) in paths.iter().enumerate() {
        guard()?;
        let flight = match one_flight(path, index + 1, active && index == 0, &mut book, &guard) {
            Ok(flight) => flight,
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::Interrupted | io::ErrorKind::FileTooLarge
                ) =>
            {
                return Err(e);
            }
            Err(e) => reader::Flight {
                excluded: true,
                cut: true,
                issues: vec![format!("Cannot read recording ({e})")],
                ..Default::default()
            },
        };
        flights.push(flight);
        if book.overflow {
            return Err(reader::invalid("evidence limit exceeded"));
        }
    }
    guard()?;
    book.range = None;
    crate::attitude::yaw(&mut book);
    if book.overflow {
        return Err(reader::invalid("evidence limit exceeded"));
    }
    let entries = tests
        .into_iter()
        .map(|test| book.result(test))
        .collect::<Vec<_>>();
    let settled = entries
        .iter()
        .filter(|e| matches!(e.verdict, Verdict::Settled { .. }))
        .count();
    Ok(Report {
        swept: book.session.swept,
        flights,
        entries,
        references: book.requests.into_iter().collect(),
        settled,
    })
}

fn one_flight(
    path: &Path,
    number: usize,
    live: bool,
    book: &mut Book,
    guard: &impl Fn() -> io::Result<()>,
) -> io::Result<reader::Flight> {
    let mut check = reader::scan_prefix(path, None, live, |_| guard())?;
    if check.used_through_ms.is_some() {
        // Keep all effects of replay transactional, including catalogue-wide
        // baselines, reference requests and distinct IDs. Archives are shared.
        let mut trial = book.clone();
        trial.range = None;
        trial.position = None;
        let mut segment = Segment::default();
        let replay = reader::scan_prefix(path, Some(&check.verified), true, |row| {
            guard()?;
            segment.row(row, number, &mut trial)?;
            if trial.overflow {
                return Err(io::Error::new(
                    io::ErrorKind::FileTooLarge,
                    "evidence limit exceeded",
                ));
            }
            Ok(())
        })?;
        if replay.cut
            || replay.rows != check.rows
            || replay.used_through_ms != check.used_through_ms
        {
            return Err(reader::invalid("recording changed during analysis"));
        }
        segment.finish(&mut trial);
        trial.end_flight();
        *book = trial;
    } else if check.cut {
        check.excluded = true;
    }
    check.verified = Vec::new();
    Ok(check)
}

#[cfg(test)]
mod cabin_tests {
    use super::*;

    #[test]
    fn replay_retains_isolation_across_gps_handoffs() {
        let mut segment = Segment {
            air: true,
            ..Segment::default()
        };
        let mut book = Book::default();
        book.range = Some(Range {
            flight: 1,
            from_ms: 0,
            to_ms: 30_000,
            position_source: None,
        });
        for n in 0..=15 {
            let ms = n * 1000;
            let fix = Fix {
                ms,
                ft: Some(n as f64 * 50.),
                ..Fix::default()
            };
            segment.pressure.cabin = Some((ms, 50.));
            segment.position(fix, if n < 15 { "panel" } else { "device_gps" }, &mut book);
        }
        assert!(segment.pressure.isolated_for_test(15_000));
    }
}
