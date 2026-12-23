//! The end that has the avionics.

mod session;

use std::marker::PhantomData;
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TryIter, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use serde::Serialize;
use serde::de::DeserializeOwned;
use tracing::{debug, info, warn};

use crate::error::LinkError;
use crate::files::Offered;
use crate::protocol::Protocol;
use session::Session;

/// The most stations at a time.
const MOST_STATIONS: usize = 4;
/// The most actions kept for a host that does not ask for them.
const MOST_WAITING: usize = 1_024;
/// How long the last connection to a host that stops may take.
const LAST_CALL: Duration = Duration::from_millis(500);

/// What a host hears from its stations, each of which has a number.
#[derive(Debug, Clone, PartialEq)]
pub enum Heard<A> {
    /// One has come.
    Joined(u32),
    /// The crew at one did something.
    Action(u32, A),
    /// One has gone. Whatever its crew held down is let go of.
    Left(u32),
}

/// Shows the avionics to every station that asks.
#[derive(Debug)]
pub struct Host<A> {
    address: SocketAddr,
    shared: Arc<Shared>,
    heard: Receiver<Heard<A>>,
    listening: Option<JoinHandle<()>>,
    actions: PhantomData<A>,
}

/// What the threads of a host have in common.
#[derive(Debug)]
struct Shared {
    name: String,
    protocol: Protocol,
    stopping: AtomicBool,
    next: AtomicU32,
    sessions: Mutex<Vec<Arc<Session>>>,
    offered: Mutex<Vec<Offered>>,
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<A: DeserializeOwned + Send + 'static> Host<A> {
    /// Listens on `address`, as `name`, for stations that show the panel of `protocol`.
    ///
    /// # Errors
    ///
    /// When the address cannot be listened on.
    pub fn listen(address: SocketAddr, name: &str, protocol: Protocol) -> Result<Self, LinkError> {
        let failed = |source| LinkError::Listen { address, source };
        let listener = TcpListener::bind(address).map_err(failed)?;
        let address = listener.local_addr().map_err(failed)?;
        let shared = Arc::new(Shared {
            name: name.to_owned(),
            protocol,
            stopping: AtomicBool::new(false),
            next: AtomicU32::new(1),
            sessions: Mutex::default(),
            offered: Mutex::default(),
        });
        let (tell, heard) = sync_channel(MOST_WAITING);
        let for_thread = Arc::clone(&shared);
        let listening = std::thread::Builder::new()
            .name("glass link listener".to_owned())
            .spawn(move || listen(&listener, &for_thread, &tell))
            .map_err(LinkError::Thread)?;
        Ok(Self {
            address,
            shared,
            heard,
            listening: Some(listening),
            actions: PhantomData,
        })
    }
}

impl<A> Host<A> {
    /// Where it listens.
    #[must_use]
    pub const fn address(&self) -> SocketAddr {
        self.address
    }

    /// How many stations there are.
    #[must_use]
    pub fn stations(&self) -> usize {
        locked(&self.shared.sessions).len()
    }

    /// Shows `state` to the stations, in place of one they have not been sent yet.
    ///
    /// # Errors
    ///
    /// When the state cannot be written.
    pub fn publish(&self, state: &impl Serialize) -> Result<(), LinkError> {
        if self.stations() == 0 {
            return Ok(());
        }
        let bytes = Arc::new(postcard::to_stdvec(state).map_err(LinkError::Write)?);
        for session in locked(&self.shared.sessions).iter() {
            session.show(&bytes);
        }
        Ok(())
    }

    /// Offers the files at `paths`, and no others any more. One that cannot be read is
    /// left out, which is logged.
    pub fn offer(&self, paths: &[PathBuf]) {
        let files: Vec<Offered> = paths
            .iter()
            .filter_map(|path| {
                Offered::at(path)
                    .inspect_err(|error| warn!(%error, "a file is not offered to the panels"))
                    .ok()
            })
            .collect();
        locked(&self.shared.offered).clone_from(&files);
        for session in locked(&self.shared.sessions).iter() {
            session.offer(&files);
        }
    }

    /// What the stations have said since this was last asked.
    pub fn heard(&self) -> TryIter<'_, Heard<A>> {
        self.heard.try_iter()
    }

    /// The next a station says, waiting up to `patience` for it.
    #[must_use]
    pub fn next_blocking(&self, patience: Duration) -> Option<Heard<A>> {
        self.heard.recv_timeout(patience).ok()
    }
}

impl<A> Drop for Host<A> {
    fn drop(&mut self) {
        self.shared.stopping.store(true, Ordering::SeqCst);
        for session in locked(&self.shared.sessions).iter() {
            session.close();
        }
        // The listener waits for a station, and this is the last one.
        let own = if self.address.ip().is_unspecified() {
            SocketAddr::new(Ipv4Addr::LOCALHOST.into(), self.address.port())
        } else {
            self.address
        };
        let woken = TcpStream::connect_timeout(&own, LAST_CALL);
        if let (Ok(_), Some(listening)) = (woken, self.listening.take())
            && listening.join().is_err()
        {
            warn!("the listener for glass panels had stopped by itself");
        }
    }
}

fn listen<A: DeserializeOwned + Send + 'static>(
    listener: &TcpListener,
    shared: &Arc<Shared>,
    tell: &SyncSender<Heard<A>>,
) {
    let mut threads: Vec<JoinHandle<()>> = Vec::new();
    for stream in listener.incoming() {
        if shared.stopping.load(Ordering::SeqCst) {
            break;
        }
        threads.retain(|thread| !thread.is_finished());
        let stream = match stream {
            Ok(stream) => stream,
            Err(error) => {
                debug!(%error, "a glass panel could not connect");
                continue;
            }
        };
        if threads.len() >= MOST_STATIONS {
            debug!("one glass panel more than the most there can be was turned away");
            stream.shutdown(Shutdown::Both).ok();
            continue;
        }
        let (shared, tell) = (Arc::clone(shared), tell.clone());
        let serving = std::thread::Builder::new()
            .name("glass link station".to_owned())
            .spawn(move || serve(stream, &shared, &tell));
        match serving {
            Ok(thread) => threads.push(thread),
            Err(error) => warn!(%error, "no thread for a glass panel"),
        }
    }
    for thread in threads {
        if thread.join().is_err() {
            warn!("the thread of a glass panel had stopped by itself");
        }
    }
}

fn serve<A: DeserializeOwned>(stream: TcpStream, shared: &Shared, tell: &SyncSender<Heard<A>>) {
    let from = stream.peer_addr().ok();
    let session = match Session::greet(stream, shared) {
        Ok(Some(session)) => Arc::new(session),
        Ok(None) => return,
        Err(error) => {
            debug!(?from, %error, "a glass panel was turned away");
            return;
        }
    };
    let number = session.number();
    // The offer is made under the lock that puts the session on the list, so that files
    // offered meanwhile are not missed.
    {
        let mut sessions = locked(&shared.sessions);
        session.offer(&locked(&shared.offered));
        sessions.push(Arc::clone(&session));
        if shared.stopping.load(Ordering::SeqCst) {
            session.close();
        }
    }
    info!(?from, number, "a glass panel joined");
    let told = tell.try_send(Heard::Joined(number)).is_ok();
    if told {
        let ended = session.serve(|action| tell.try_send(Heard::Action(number, action)).is_ok());
        info!(?from, number, why = %ended, "a glass panel left");
    }
    locked(&shared.sessions).retain(|other| !Arc::ptr_eq(other, &session));
    // Whatever it held down must be let go of, even with the queue full of its actions.
    tell.send(Heard::Left(number)).ok();
}
