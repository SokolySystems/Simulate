//! The panel on other devices of the network, such as a tablet beside the simulator.

use std::net::{Ipv4Addr, SocketAddr};
use std::time::{Duration, Instant};

use sim_glass_link::{DEFAULT_PORT, Heard, Host, LinkError};
use sim_glass_maps::Charts;
use sim3x_avionics::navdata::NavDb;
use sim3x_avionics::sensed::Yoke;
use sim3x_navdata::Parts;
use sim3x_panel::{CrewAction, PROTOCOL, Published, Survey};
use tracing::{info, warn};

use super::navdata;
use crate::flight::Flight;

/// Environment variable with the address to listen on, or `off`.
const LINK_ENV: &str = "SIMULATE_GLASS_LINK";
/// The time between two states of the avionics.
const PERIOD: Duration = Duration::from_millis(33);

/// Shows the panel of the aircraft flown to every device that asks, while it has one.
#[derive(Default)]
pub(in crate::app) struct GlassLink {
    host: Option<Host<CrewAction>>,
    /// The host could not listen, or is not to.
    silent: bool,
    survey: Survey,
    shown: Option<Instant>,
    /// Devices whose crew holds a button on the yoke.
    holding: Vec<u32>,
}

impl GlassLink {
    /// Whether a device shows the panel.
    pub(in crate::app) fn has_stations(&self) -> bool {
        self.host.as_ref().is_some_and(|host| host.stations() > 0)
    }

    /// Shows the avionics as they are, and does what the crews at the other devices ask.
    pub(super) fn step(&mut self, flight: &mut Flight) {
        if flight.glass().is_none() {
            self.host = None;
            return;
        }
        if self.host.is_none() && !self.silent {
            self.host = listen();
            self.silent = self.host.is_none();
        }
        let Some(host) = &self.host else {
            return;
        };
        for heard in host.heard() {
            let action = match heard {
                Heard::Joined(_) => continue,
                Heard::Action(station, action) => {
                    if let CrewAction::Hold(yoke) = action {
                        self.holding.retain(|other| *other != station);
                        let held = yoke != Yoke::default();
                        self.holding.extend(held.then_some(station));
                    }
                    action
                }
                Heard::Left(station) if self.holding.contains(&station) => {
                    self.holding.retain(|other| *other != station);
                    CrewAction::Hold(Yoke::default())
                }
                Heard::Left(_) => continue,
            };
            flight.work_glass(action);
        }
        let recent = self.shown.is_some_and(|at| at.elapsed() < PERIOD);
        if host.stations() == 0 || recent {
            return;
        }
        let Some((suite, database)) = flight.glass_in_use() else {
            return;
        };
        self.shown = Some(Instant::now());
        if let Some(fix) = suite.sensed.gps {
            self.survey.go_on(fix.at, |at| database.terrain_ft(at));
        }
        let ground = self.survey.ground();
        if let Err(error) = host.publish(&Published { suite, ground }) {
            warn!(%error, "the panel is not shown to other devices");
        }
    }
}

fn listen() -> Option<Host<CrewAction>> {
    let wanted = std::env::var(LINK_ENV).unwrap_or_default();
    if wanted == "off" || std::env::args().any(|arg| arg == "--no-panel-bridge") {
        return None;
    }
    let everywhere = SocketAddr::new(Ipv4Addr::UNSPECIFIED.into(), DEFAULT_PORT);
    let address = wanted.parse().unwrap_or(everywhere);
    match host(address) {
        Ok(host) => {
            info!(address = %host.address(), "the glass panel can be shown on other devices");
            Some(host)
        }
        Err(error) => {
            warn!(%error, "the glass panel cannot be shown on other devices");
            None
        }
    }
}

#[cfg(test)]
impl GlassLink {
    /// A link on a port of its own, and where it is.
    pub(super) fn on_any_port() -> (Self, SocketAddr) {
        let own = host(SocketAddr::new(Ipv4Addr::LOCALHOST.into(), 0)).unwrap();
        let address = own.address();
        let link = Self {
            host: Some(own),
            ..Self::default()
        };
        (link, address)
    }
}

/// A host on `address` that offers the navigation data and the charts this disk has.
fn host(address: SocketAddr) -> Result<Host<CrewAction>, LinkError> {
    let host = Host::listen(address, "Simulate", PROTOCOL)?;
    let directories = navdata::directories();
    let mut files = Parts::files(&directories);
    files.extend(Charts::files(&directories));
    host.offer(&files);
    Ok(host)
}
