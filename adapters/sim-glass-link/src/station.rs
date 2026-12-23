//! The end that shows the avionics.

mod inbox;

use std::marker::PhantomData;
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::Duration;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::error::LinkError;
use crate::files::{Fetched, Shelf};
use crate::schema::Schema;
use crate::wire::{self, Hello, Kind, TO_HOST, Welcome};
use inbox::Inbox;

/// Without anything else to say, a station says this often that it is there.
const STILL_HERE: Duration = Duration::from_secs(1);
/// A host sends a state many times a second; one this quiet is gone.
const QUIET: Duration = Duration::from_secs(6);

/// What waits to be sent to the host.
pub(crate) type Outgoing = (Kind, Vec<u8>);

/// A panel beside a host, showing states `S` and sending actions `A`.
#[derive(Debug)]
pub struct Station<S, A> {
    host: String,
    address: SocketAddr,
    stream: TcpStream,
    inbox: Arc<Inbox<S>>,
    send: Option<Sender<Outgoing>>,
    threads: Vec<JoinHandle<()>>,
    actions: PhantomData<fn(A)>,
}

/// Greets the host at `address` and returns what it answers.
pub(crate) fn greet(
    address: SocketAddr,
    patience: Duration,
    hello: &Hello,
) -> Result<(TcpStream, Welcome), LinkError> {
    let mut stream = TcpStream::connect_timeout(&address, patience)
        .map_err(|source| LinkError::Connect { address, source })?;
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(QUIET))?;
    stream.set_write_timeout(Some(QUIET))?;
    wire::write_value(&mut stream, Kind::Hello, hello)?;
    let welcome = wire::read_value(&mut stream, Kind::Welcome, TO_HOST)?;
    Ok((stream, welcome))
}

impl<S: DeserializeOwned + Send + 'static, A: Serialize> Station<S, A> {
    /// Connects to the host at `address`, which has `patience` to answer.
    ///
    /// # Errors
    ///
    /// When nobody answers, or it is another kind of host or one of another version.
    pub fn connect_blocking(
        address: SocketAddr,
        schema: Schema,
        patience: Duration,
    ) -> Result<Self, LinkError> {
        let (stream, welcome) = greet(address, patience, &Hello::new(schema, false))?;
        if welcome.schema != schema {
            return Err(LinkError::OtherVersion);
        }
        let (send, outgoing) = channel::<Outgoing>();
        let inbox = Arc::new(Inbox::new(send.clone()));
        let (reading, filling) = (stream.try_clone()?, Arc::clone(&inbox));
        let reader = std::thread::Builder::new()
            .name("glass link reader".to_owned())
            .spawn(move || filling.fill_from(reading))
            .map_err(LinkError::Thread)?;
        let writing = stream.try_clone()?;
        let writer = std::thread::Builder::new()
            .name("glass link writer".to_owned())
            .spawn(move || {
                let mut out = &writing;
                loop {
                    let (kind, body) = match outgoing.recv_timeout(STILL_HERE) {
                        Ok(message) => message,
                        Err(RecvTimeoutError::Timeout) => (Kind::Here, Vec::new()),
                        Err(RecvTimeoutError::Disconnected) => break,
                    };
                    if wire::write(&mut out, kind, &[&body]).is_err() {
                        break;
                    }
                }
                // The reader finds out, and says so to whoever asks.
                writing.shutdown(Shutdown::Both).ok();
            });
        let station = Self {
            host: welcome.name,
            address,
            stream,
            inbox,
            send: Some(send),
            threads: vec![reader],
            actions: PhantomData,
        };
        // Without a writer the station is dropped here, which ends the reader too.
        let writer = writer.map_err(LinkError::Thread)?;
        Ok(station.with(writer))
    }

    fn with(mut self, thread: JoinHandle<()>) -> Self {
        self.threads.push(thread);
        self
    }

    /// Sends what the crew did.
    ///
    /// # Errors
    ///
    /// When it cannot be written. That the host is gone is no error here, but
    /// [`ended`](Self::ended) then says so.
    pub fn send(&self, action: &A) -> Result<(), LinkError> {
        let body = postcard::to_stdvec(action).map_err(LinkError::Write)?;
        if let Some(send) = &self.send {
            send.send((Kind::Action, body)).ok();
        }
        Ok(())
    }
}

impl<S, A> Station<S, A> {
    /// What the host calls itself.
    #[must_use]
    pub fn host(&self) -> &str {
        &self.host
    }

    /// Where the host is.
    #[must_use]
    pub const fn address(&self) -> SocketAddr {
        self.address
    }

    /// The newest state, if one has come since this was last asked.
    #[must_use]
    pub fn latest(&self) -> Option<S> {
        self.inbox.latest()
    }

    /// The next state, waiting up to `patience` for it.
    #[must_use]
    pub fn latest_blocking(&self, patience: Duration) -> Option<S> {
        self.inbox.latest_blocking(patience)
    }

    /// Why the link ended, once it has.
    #[must_use]
    pub fn ended(&self) -> Option<Arc<LinkError>> {
        self.inbox.ended()
    }

    /// Fetches the files called `names` into `folder`, those the host offers and that are
    /// not there yet. One that changes at the host is fetched again.
    ///
    /// # Errors
    ///
    /// When there is no such folder and it cannot be made.
    pub fn fetch(&self, folder: PathBuf, names: Vec<String>) -> Result<(), LinkError> {
        self.inbox.keep_files_on(Shelf::new(folder, names)?);
        Ok(())
    }

    /// How far the fetching is.
    #[must_use]
    pub fn fetched(&self) -> Fetched {
        self.inbox.fetched()
    }
}

impl<S, A> Drop for Station<S, A> {
    fn drop(&mut self) {
        self.stream.shutdown(Shutdown::Both).ok();
        self.send = None;
        self.inbox.hang_up();
        for thread in self.threads.drain(..) {
            if thread.join().is_err() {
                tracing::warn!("a thread of the glass link had stopped by itself");
            }
        }
    }
}
