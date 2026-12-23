//! Whose avionics are shown: a simulator's, found on the network, or a demonstration's.

mod library;
#[cfg(test)]
mod tests;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use sim_glass_link::{Fetched, Found, LinkError, Schema, Station, search};
use sim3x::demo::Flier;
use sim3x_panel::{CrewAction, Received, Shown, specimen};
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
    /// It asks everyone on the network. Some may have answered that it cannot use.
    Looking {
        found: Receiver<Found>,
        other_version: bool,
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
    shown: Option<Box<sim3x::Suite>>,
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
        fetched: Fetched,
    },
    Demonstration,
    Idle(String),
}

/// What shows the avionics and finds them.
pub(crate) struct Session {
    folder: PathBuf,
    port: u16,
    schema: Schema,
    doing: Doing,
    library: Library,
}

impl Session {
    /// Calls the simulator used last, or looks for one that listens on `port`. What is to
    /// be kept is kept in `folder`.
    pub(crate) fn begin(folder: PathBuf, port: u16) -> Result<Self, LinkError> {
        let schema = Schema::of(&specimen())?;
        let known = std::fs::read_to_string(folder.join(ADDRESS)).ok();
        let known = known.and_then(|text| text.trim().parse().ok());
        Ok(Self {
            library: Library::new(folder.join("navdata")),
            folder,
            port,
            schema,
            doing: known.map_or_else(
                || look(port, schema),
                |address| call(address, schema, Otherwise::Look),
            ),
        })
    }

    /// Looks for simulators on the network.
    pub(crate) fn look(&mut self) {
        self.doing = look(self.port, self.schema);
    }

    /// Calls the simulator at what a person wrote for its address.
    pub(crate) fn call(&mut self, written: &str) {
        let port = self.port;
        let address = written
            .parse()
            .or_else(|_| written.parse().map(|ip| SocketAddr::new(ip, port)));
        self.doing = match address {
            Ok(address) => call(address, self.schema, Otherwise::GiveUp),
            Err(_) => Doing::Idle(format!("\"{written}\" is no address")),
        };
    }

    /// Flies the demonstration.
    pub(crate) fn demonstrate(&mut self) {
        let flier = Box::new(Flier::touring());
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
                fetched: linked.station.fetched(),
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
        let schema = self.schema;
        let next = match &mut self.doing {
            Doing::Looking {
                found,
                other_version,
            } => looked(found, other_version, schema),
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
            Doing::Waiting { address, since } => (since.elapsed() >= CALL_AGAIN)
                .then(|| call(*address, schema, Otherwise::CallAgain)),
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
    }

    fn join(&mut self, station: Link) -> Doing {
        let address = station.address().to_string();
        if let Err(error) = std::fs::write(self.folder.join(ADDRESS), address) {
            warn!(%error, "the simulator's address is not kept");
        }
        self.library.fetch_from(&station);
        Doing::Linked(Box::new(Linked {
            station,
            shown: None,
            heard: Instant::now(),
        }))
    }

    fn unanswered(&self, address: SocketAddr, otherwise: Otherwise, error: &LinkError) -> Doing {
        match (otherwise, error) {
            (_, LinkError::OtherVersion) | (Otherwise::GiveUp, _) => Doing::Idle(reason(error)),
            (Otherwise::Look, _) => look(self.port, self.schema),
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
        library.read_when_fetched(self.station.fetched());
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
fn looked(found: &Receiver<Found>, other_version: &mut bool, schema: Schema) -> Option<Doing> {
    match found.try_recv() {
        Ok(host) if host.same_version => {
            info!(address = %host.address, name = host.name, "found a simulator");
            Some(call(host.address, schema, Otherwise::GiveUp))
        }
        Ok(_) => {
            *other_version = true;
            None
        }
        Err(TryRecvError::Empty) => None,
        Err(TryRecvError::Disconnected) => Some(Doing::Idle(if *other_version {
            reason(&LinkError::OtherVersion)
        } else {
            "No simulator answers on this network".to_owned()
        })),
    }
}

/// Flies `flier` as far as the clock has gone since it was `flown`.
fn demonstrate(flier: &mut Flier, flown: &mut Instant) {
    let step = Duration::from_secs_f64(sim3x::demo::STEP_S);
    let owed = flown.elapsed();
    if owed > CATCH_UP {
        *flown = Instant::now();
    } else if owed >= step {
        flier.fly(step.as_secs_f64());
        *flown += step;
    }
}

fn look(port: u16, schema: Schema) -> Doing {
    Doing::Looking {
        found: search(port, schema),
        other_version: false,
    }
}

fn call(address: SocketAddr, schema: Schema, otherwise: Otherwise) -> Doing {
    let (tell, answer) = channel();
    let calling = std::thread::Builder::new()
        .name("call to a simulator".to_owned())
        .spawn(move || {
            // Someone who has since called another simulator does not wait for this one.
            tell.send(Link::connect_blocking(address, schema, PATIENCE))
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
