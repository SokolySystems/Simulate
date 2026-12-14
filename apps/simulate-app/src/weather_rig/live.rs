//! Host-side live weather lifecycle. Keep an immutable fallback for coverage
//! gaps and drop the receiver when the pilot changes the weather source.

use std::sync::{
    Arc,
    mpsc::{Receiver, TryRecvError},
};

use sim_geo::Geodetic;
use sim_weather::{AwcMetar, AwcMetarSimExt, WeatherWorld};

use super::WeatherRig;

#[cfg(test)]
mod tests;
mod transport;

#[derive(Debug)]
pub(super) struct LiveWeather {
    fallback: Arc<WeatherWorld>,
    fallback_selected: bool,
    report: Option<AwcMetar>,
    pending: Option<Receiver<transport::Report>>,
    refresh_at: i64,
    problem: Option<&'static str>,
}

impl LiveWeather {
    pub(super) fn label(&self, evolving: bool) -> String {
        if let Some(report) = self.report.as_ref() {
            let minutes = report.obs_time.rem_euclid(86_400) / 60;
            let state = if !evolving {
                " / HELD"
            } else if self.problem.is_some() {
                " / CACHED"
            } else {
                ""
            };
            format!(
                "LIVE WX / {} {:02}{:02}Z{state}",
                report.icao_id,
                minutes / 60,
                minutes % 60
            )
        } else {
            let waiting = if self.pending.is_some() {
                "FETCHING WX"
            } else {
                "AWAITING WX"
            };
            format!("{} / SIMULATED", self.problem.unwrap_or(waiting))
        }
    }

    pub(super) fn raw_metar(&self) -> Option<&str> {
        self.report.as_ref().map(|m| m.raw_ob.as_str())
    }

    fn receive(&mut self) -> Option<transport::Report> {
        let result = match self.pending.as_ref()?.try_recv() {
            Ok(report) => report,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err("WORKER UNAVAILABLE"),
        };
        self.pending = None;
        Some(result)
    }
}

impl WeatherRig {
    /// Switches between current station observations and the previous local weather.
    pub(crate) fn toggle_live(&mut self) -> bool {
        if let Some(live) = self.live.take() {
            self.restore_weather(&live);
            return false;
        }
        self.live = Some(LiveWeather {
            fallback: self.shared.world(),
            fallback_selected: self.selected,
            report: None,
            pending: None,
            refresh_at: 0,
            problem: None,
        });
        true
    }

    fn restore_weather(&mut self, live: &LiveWeather) {
        let mut fallback = (*live.fallback).clone();
        fallback.frozen_utc = self.frozen_utc;
        self.shared.replace(fallback);
        self.selected = live.fallback_selected;
    }

    /// Whether a station feed has been requested, including while awaiting the first report.
    pub(crate) fn live_enabled(&self) -> bool {
        self.live.is_some()
    }

    /// Accepts results only on the frame thread before advancing the master clock.
    pub(crate) fn poll_live(&mut self, pos: &Geodetic, now_s: i64) {
        self.poll_live_with(pos, now_s, transport::request);
    }

    fn poll_live_with(
        &mut self,
        pos: &Geodetic,
        now_s: i64,
        request: impl FnOnce(Geodetic, i64) -> Receiver<transport::Report>,
    ) {
        let Some(mut live) = self.live.take() else {
            return;
        };
        if live
            .report
            .as_ref()
            .is_some_and(|m| !m.is_current_near(pos, now_s))
        {
            self.restore_weather(&live);
            live.report = None;
            live.problem = Some("REPORT OUT OF RANGE");
            live.refresh_at = 0;
        }
        // A refresh can finish after the operator has held a report.
        // Still allow an initial load when live weather starts on hold.
        if !self.dynamic_evolution && live.report.is_some() {
            live.pending = None;
        }
        if let Some(result) = live.receive() {
            let result = result.and_then(|m| {
                if live
                    .report
                    .as_ref()
                    .is_some_and(|last| last.icao_id == m.icao_id && last.obs_time > m.obs_time)
                {
                    return Err("OLDER REPORT");
                }
                m.is_current_near(pos, now_s)
                    .then_some(m)
                    .ok_or("REPORT OUT OF RANGE")
            });
            match result {
                Ok(m) => {
                    if live.report.as_ref() != Some(&m) {
                        tracing::info!(station = %m.icao_id, observed = m.obs_time, "using live METAR");
                        let mut world = WeatherWorld::clear_earth();
                        world.frozen_utc = self.frozen_utc;
                        // Station pressure reduced to sea level applies to
                        // the full column. Surface wind and temperature still
                        // blend into the background above the boundary layer.
                        world.overrides.sea_level_pressure_pa =
                            m.altim.or(m.slp).map(|hpa| 100.0 * hpa);
                        world.set_feed_bundle(Some(m.clone().into_feed()));
                        self.shared.replace(world);
                        self.selected = true;
                        live.report = Some(m);
                    }
                    live.problem = None;
                    live.refresh_at = now_s.saturating_add(300);
                }
                Err(reason) => {
                    tracing::warn!(reason, "live METAR unavailable");
                    live.problem = Some(reason);
                    live.refresh_at = now_s.saturating_add(60);
                }
            }
        }
        let moving_away = live
            .report
            .as_ref()
            .is_some_and(|m| m.distance_m(pos) > 45_000.0);
        if live.pending.is_none()
            && (self.dynamic_evolution || live.report.is_none())
            && (now_s >= live.refresh_at || moving_away)
            && now_s >= self.next_live_request_s
            && pos.lat_rad.is_finite()
            && pos.lon_rad.is_finite()
        {
            live.pending = Some(request(*pos, now_s));
            self.next_live_request_s = now_s.saturating_add(60);
        }
        self.live = Some(live);
    }
}
