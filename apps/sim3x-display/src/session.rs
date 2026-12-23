//! Whose avionics are shown: a simulator's, found on the network, or a demonstration's.

mod library;
#[cfg(test)]
mod tests;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use sim_glass_link::{Fetched, Found, LinkError, Station, search};
use sim_glass_maps::Charts;
use sim3x_avionics::Suite;
use sim3x_avionics::demo::Flier;
use sim3x_panel::{CrewAction, DataLog, PROTOCOL, Received, Shown};
use tracing::{info, warn};

use library::Library;

/// How long a simulator has to answer a call.
const PATIENCE: Duration = Duration::from_secs(3);
/// The time between two calls to a simulator that has gone.
const CALL_AGAIN: Duration = Duration::from_secs(2);
/// A simulator that sends nothing for this long is no longer shown as if it flew.
const SILENCE: Duration = Duration::from_millis(1_500);
/// The most the demonstration makes up for at once, after the display was put away.
const CATCH_UP: Duration = Duration::from_millis(250);
/// The file with the address of the last simulator.
const ADDRESS: &str = "simulator.txt";

type Link = Station<Received, CrewAction>;

/// What the session is doing.
enum Doing {
    /// It asks everyone on the network. One may have answered whose panel it cannot show.
    Looking {
        found: Receiver<Found>,
        other: Option<Found>,
    },
    /// It calls the simulator at an address it was given, or knew.
    Calling {
        address: SocketAddr,
        answer: Receiver<Result<Link, LinkError>>,
        /// What it does if nobody answers.
        otherwise: Otherwise,
    },
    /// It will call again.
    Waiting { address: SocketAddr, since: Instant },
    /// It shows a simulator's avionics.
    Linked(Box<Linked>),
    /// It flies by itself.
    Demonstration(Box<Flier>, Instant),
    /// It has given up, for this reason.
    Idle(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Otherwise {
    Look,
    CallAgain,
    GiveUp,
}

struct Linked {
    station: Link,
    shown: Option<Box<Suite>>,
    heard: Instant,
}

/// What to tell the crew.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Status {
    Looking,
    Calling(SocketAddr),
    /// The link broke, and it is trying to restore it.
    Lost(SocketAddr),
    Linked {
        host: String,
        /// What is being fetched from it, and how far that is.
        fetching: Option<(&'static str, Fetched)>,
    },
    Demonstration,
    Idle(String),
}

/// Whose avionics are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Whose {
    Simulator,
    Demonstration,
}

/// Avionics that can be heard.
pub(crate) struct Heard<'a> {
    pub(crate) whose: Whose,
    /// The number of the link or the demonstration, another for each.
    pub(crate) number: u32,
    pub(crate) suite: &'a Suite,
}

/// What shows the avionics and finds them.
pub(crate) struct Session {
    folder: PathBuf,
    port: u16,
    doing: Doing,
    /// How many simulators and demonstrations it has shown.
    number: u32,
    library: Library,
    /// Where flight data is logged to.
    data_log: Option<DataLog>,
}

impl Session {
    /// Calls the simulator used last, or looks for one that listens on `port`. What is to
    /// be kept is kept in `folder`.
    pub(crate) fn begin(folder: PathBuf, port: u16) -> Self {
        let known = std::fs::read_to_string(folder.join(ADDRESS)).ok();
        let known = known.and_then(|text| text.trim().parse().ok());
        Self {
            library: Library::new(folder.join("data")),
            data_log: None,
            folder,
            port,
            number: 0,
            doing: known.map_or_else(|| look(port), |address| call(address, Otherwise::Look)),
        }
    }

    /// Logs the data of the flights it shows to files in `folder`.
    pub(crate) fn log_to(&mut self, folder: PathBuf) {
        self.data_log = Some(DataLog::new(folder));
    }

    /// Looks for simulators on the network.
    pub(crate) fn look(&mut self) {
        self.doing = look(self.port);
    }

    /// Calls the simulator at what a person wrote for its address.
    pub(crate) fn call(&mut self, written: &str) {
        let port = self.port;
        let address = written
            .parse()
            .or_else(|_| written.parse().map(|ip| SocketAddr::new(ip, port)));
        self.doing = match address {
            Ok(address) => call(address, Otherwise::GiveUp),
            Err(_) => Doing::Idle(format!("\"{written}\" is no address")),
        };
    }

    /// Flies the demonstration.
    pub(crate) fn demonstrate(&mut self) {
        let mut flier = Box::new(Flier::touring());
        flier.fault = |sensed| sensed.demonstration = true;
        self.number = self.number.wrapping_add(1);
        self.doing = Doing::Demonstration(flier, Instant::now());
    }

    pub(crate) fn status(&self) -> Status {
        match &self.doing {
            Doing::Looking { .. } => Status::Looking,
            Doing::Calling {
                address,
                otherwise: Otherwise::CallAgain,
                ..
            }
            | Doing::Waiting { address, .. } => Status::Lost(*address),
            Doing::Calling { address, .. } => Status::Calling(*address),
            Doing::Linked(linked) if linked.is_silent() => Status::Lost(linked.station.address()),
            Doing::Linked(linked) => Status::Linked {
                host: linked.station.host().to_owned(),
                fetching: self.library.fetching(&linked.station),
            },
            Doing::Demonstration(..) => Status::Demonstration,
            Doing::Idle(why) => Status::Idle(why.clone()),
        }
    }

    /// The avionics as they are now, if anyone's are known.
    pub(crate) fn shown(&self) -> Option<Shown<'_>> {
        match &self.doing {
            Doing::Linked(linked) if !linked.is_silent() => {
                Some((linked.shown.as_deref()?, self.library.database()))
            }
            Doing::Demonstration(flier, _) => Some((&flier.suite, &flier.world)),
            _ => None,
        }
    }

    /// The avionics as they are now, for whoever makes them heard.
    pub(crate) fn heard(&self) -> Option<Heard<'_>> {
        let (suite, _) = self.shown()?;
        let whose = match self.doing {
            Doing::Demonstration(..) => Whose::Demonstration,
            _ => Whose::Simulator,
        };
        Some(Heard {
            whose,
            number: self.number,
            suite,
        })
    }

    /// The charts at hand, once whenever they have changed.
    pub(crate) fn new_charts(&mut self) -> Option<Charts> {
        self.library.new_charts()
    }

    /// Has the avionics do what the crew did.
    pub(crate) fn work(&mut self, action: CrewAction) {
        match (&mut self.doing, action) {
            (Doing::Linked(linked), action) => {
                if let Err(error) = linked.station.send(&action) {
                    warn!(%error, "an action is lost");
                }
            }
            (Doing::Demonstration(flier, _), CrewAction::Command(command)) => flier.send(command),
            _ => {}
        }
    }

    /// Goes on with what it is doing, once for every frame.
    pub(crate) fn step(&mut self) {
        self.library.step();
        let next = match &mut self.doing {
            Doing::Looking { found, other } => looked(found, other),
            Doing::Calling {
                address,
                answer,
                otherwise,
            } => {
                let (address, otherwise) = (*address, *otherwise);
                match answer.try_recv() {
                    Ok(Ok(station)) => Some(self.join(station)),
                    Ok(Err(error)) => {
                        info!(%address, %error, "no link to a simulator");
                        Some(self.unanswered(address, otherwise, &error))
                    }
                    Err(TryRecvError::Empty) => None,
                    Err(TryRecvError::Disconnected) => {
                        Some(Doing::Idle("The call could not be made".to_owned()))
                    }
                }
            }
            Doing::Waiting { address, since } => {
                (since.elapsed() >= CALL_AGAIN).then(|| call(*address, Otherwise::CallAgain))
            }
            Doing::Linked(linked) => linked.step(&mut self.library),
            Doing::Demonstration(flier, flown) => {
                demonstrate(flier, flown);
                None
            }
            Doing::Idle(_) => None,
        };
        if let Some(next) = next {
            self.doing = next;
        }
        self.log_blocking();
    }

    /// Logs a row of the flight that is shown. A log that cannot be written is given up.
    fn log_blocking(&mut self) {
        let Some(mut data_log) = self.data_log.take() else {
            return;
        };
        let logged = self
            .shown()
            .map_or(Ok(()), |(suite, _)| data_log.step_blocking(suite));
        match logged {
            Ok(()) => self.data_log = Some(data_log),
            Err(error) => {
                let error = &error as &dyn std::error::Error;
                warn!(error, "flight data is no longer logged");
            }
        }
    }

    fn join(&mut self, station: Link) -> Doing {
        let address = station.address().to_string();
        if let Err(error) = std::fs::write(self.folder.join(ADDRESS), address) {
            warn!(%error, "the simulator's address is not kept");
        }
        self.library.fetch_from(&station);
        self.number = self.number.wrapping_add(1);
        Doing::Linked(Box::new(Linked {
            station,
            shown: None,
            heard: Instant::now(),
        }))
    }

    fn unanswered(&self, address: SocketAddr, otherwise: Otherwise, error: &LinkError) -> Doing {
        match (otherwise, error) {
            (_, LinkError::OtherVersion { .. } | LinkError::OtherPanel { .. })
            | (Otherwise::GiveUp, _) => Doing::Idle(reason(error)),
            (Otherwise::Look, _) => look(self.port),
            (Otherwise::CallAgain, _) => Doing::Waiting {
                address,
                since: Instant::now(),
            },
        }
    }
}

impl Linked {
    /// Takes the newest avionics, and says what to do once there will be no more.
    fn step(&mut self, library: &mut Library) -> Option<Doing> {
        if let Some(received) = self.station.latest() {
            self.shown = Some(received.suite);
            self.heard = Instant::now();
            library.stand_on(received.ground);
        }
        library.go_on(&self.station);
        self.station.ended().map(|error| {
            info!(%error, "the link to the simulator ended");
            Doing::Waiting {
                address: self.station.address(),
                since: Instant::now(),
            }
        })
    }

    fn is_silent(&self) -> bool {
        self.heard.elapsed() > SILENCE
    }
}

/// What to do about those who have answered.
fn looked(found: &Receiver<Found>, other: &mut Option<Found>) -> Option<Doing> {
    match found.try_recv() {
        Ok(host) if host.speaks(PROTOCOL) => {
            info!(address = %host.address, name = host.name, "found a simulator");
            Some(call(host.address, Otherwise::GiveUp))
        }
        Ok(host) => {
            *other = Some(host);
            None
        }
        Err(TryRecvError::Empty) => None,
        Err(TryRecvError::Disconnected) => Some(Doing::Idle(match other {
            Some(host) if host.panel == PROTOCOL.panel() => reason(&LinkError::OtherVersion {
                own: PROTOCOL.version(),
                other: host.version,
            }),
            Some(host) => reason(&LinkError::OtherPanel {
                panel: host.panel.clone(),
            }),
            None => "No simulator answers on this network".to_owned(),
        })),
    }
}

/// Flies `flier` as far as the clock has gone since it was `flown`.
fn demonstrate(flier: &mut Flier, flown: &mut Instant) {
    let step = Duration::from_secs_f64(sim3x_avionics::demo::STEP_S);
    let owed = flown.elapsed();
    if owed > CATCH_UP {
        *flown = Instant::now();
    } else if owed >= step {
        flier.fly(step.as_secs_f64());
        *flown += step;
    }
}

fn look(port: u16) -> Doing {
    Doing::Looking {
        found: search(port),
        other: None,
    }
}

fn call(address: SocketAddr, otherwise: Otherwise) -> Doing {
    let (tell, answer) = channel();
    let calling = std::thread::Builder::new()
        .name("call to a simulator".to_owned())
        .spawn(move || {
            // Someone who has since called another simulator does not wait for this one.
            tell.send(Link::connect_blocking(address, PROTOCOL, PATIENCE))
                .ok();
        });
    if let Err(error) = calling {
        warn!(%error, "no thread to call a simulator with");
    }
    Doing::Calling {
        address,
        answer,
        otherwise,
    }
}

/// What to tell a person about it.
fn reason(error: &LinkError) -> String {
    let said = error.to_string();
    let mut letters = said.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}
