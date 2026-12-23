//! One station, as the host has it.

use std::collections::VecDeque;
use std::net::{Shutdown, TcpStream};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

use serde::de::DeserializeOwned;
use tracing::warn;

use super::{Shared, locked};
use crate::error::LinkError;
use crate::files::{FileHead, Offered, Sending};
use crate::wire::{self, Hello, Kind, TO_HOST, Welcome};

/// A station says something at least every second; one this quiet is gone.
const QUIET: Duration = Duration::from_secs(6);
/// A station that takes nothing for this long is gone too.
const STUCK: Duration = Duration::from_secs(6);

/// What waits to be sent to a station.
#[derive(Debug, Default)]
struct Outbox {
    state: Option<Arc<Vec<u8>>>,
    list: Option<Vec<FileHead>>,
    offered: Vec<Offered>,
    files: VecDeque<Sending>,
    closed: bool,
}

/// The next thing to send.
enum Next {
    State(Arc<Vec<u8>>),
    List(Vec<FileHead>),
    Piece(Sending),
}

/// A station that has been greeted.
#[derive(Debug)]
pub(super) struct Session {
    number: u32,
    stream: TcpStream,
    outbox: Mutex<Outbox>,
    waiting: Condvar,
}

impl Session {
    /// Greets the station on `stream`; `None` if it only wanted to know who is here.
    pub(super) fn greet(mut stream: TcpStream, shared: &Shared) -> Result<Option<Self>, LinkError> {
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(QUIET))?;
        stream.set_write_timeout(Some(STUCK))?;
        let hello: Hello = wire::read_value(&mut stream, Kind::Hello, TO_HOST)?;
        if !hello.is_ours() {
            return Err(LinkError::Foreign("it is no glass panel"));
        }
        let welcome = Welcome {
            name: shared.name.clone(),
            schema: shared.schema,
        };
        wire::write_value(&mut stream, Kind::Welcome, &welcome)?;
        if hello.looking {
            return Ok(None);
        }
        if hello.schema != shared.schema {
            return Err(LinkError::OtherVersion);
        }
        Ok(Some(Self {
            number: shared.next.fetch_add(1, Ordering::Relaxed),
            stream,
            outbox: Mutex::default(),
            waiting: Condvar::new(),
        }))
    }

    pub(super) const fn number(&self) -> u32 {
        self.number
    }

    /// Sends `state` next, in place of one that still waits.
    pub(super) fn show(&self, state: &Arc<Vec<u8>>) {
        locked(&self.outbox).state = Some(Arc::clone(state));
        self.waiting.notify_one();
    }

    pub(super) fn offer(&self, files: &[Offered]) {
        let mut outbox = locked(&self.outbox);
        outbox.list = Some(files.iter().map(|file| file.head.clone()).collect());
        outbox.offered = files.to_vec();
        outbox.files.clear();
        drop(outbox);
        self.waiting.notify_one();
    }

    /// Ends the connection, which ends both threads of the session.
    pub(super) fn close(&self) {
        locked(&self.outbox).closed = true;
        self.stream.shutdown(Shutdown::Both).ok();
        self.waiting.notify_all();
    }

    /// Talks with the station until one of the two has had enough, and says why. `take`
    /// takes an action, or says that there is no room for it.
    pub(super) fn serve<A: DeserializeOwned>(&self, take: impl Fn(A) -> bool) -> LinkError {
        std::thread::scope(|scope| {
            let sending = std::thread::Builder::new()
                .name("glass link sender".to_owned())
                .spawn_scoped(scope, || {
                    let ended = self.send();
                    self.close();
                    ended
                });
            let heard = match sending {
                Ok(_) => self.listen(take),
                Err(error) => Err(LinkError::Thread(error)),
            };
            self.close();
            heard.err().unwrap_or(LinkError::Foreign("it said goodbye"))
        })
    }

    fn listen<A: DeserializeOwned>(&self, take: impl Fn(A) -> bool) -> Result<(), LinkError> {
        let mut from = &self.stream;
        loop {
            let (kind, body) = wire::read(&mut from, TO_HOST)?;
            match kind {
                Kind::Here => {}
                Kind::Action => {
                    if !take(wire::value(&body)?) {
                        return Err(LinkError::Foreign("it does more than anyone can follow"));
                    }
                }
                Kind::Want => self.want(wire::value(&body)?)?,
                _ => return Err(LinkError::Foreign("a station does not send that")),
            }
        }
    }

    fn want(&self, number: u32) -> Result<(), LinkError> {
        let mut outbox = locked(&self.outbox);
        let offered = outbox.offered.get(number as usize);
        let offered = offered.ok_or(LinkError::Foreign("it wants a file nobody offered"))?;
        if outbox.files.len() >= outbox.offered.len() {
            return Err(LinkError::Foreign("it wants files over and over"));
        }
        let sending = Sending::begin(number, offered)?;
        outbox.files.push_back(sending);
        drop(outbox);
        self.waiting.notify_one();
        Ok(())
    }

    /// Waits for something to send; `None` once the session is closed.
    fn next_blocking(&self) -> Option<Next> {
        let mut outbox = locked(&self.outbox);
        loop {
            if outbox.closed {
                return None;
            }
            if let Some(state) = outbox.state.take() {
                return Some(Next::State(state));
            }
            if let Some(list) = outbox.list.take() {
                return Some(Next::List(list));
            }
            if let Some(file) = outbox.files.pop_front() {
                return Some(Next::Piece(file));
            }
            outbox = self
                .waiting
                .wait(outbox)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    fn send(&self) -> Result<(), LinkError> {
        let mut out = &self.stream;
        while let Some(next) = self.next_blocking() {
            match next {
                Next::State(state) => wire::write(&mut out, Kind::State, &[&state])?,
                Next::List(list) => wire::write_value(&mut out, Kind::Files, &list)?,
                Next::Piece(mut file) => match file.piece() {
                    Ok(Some((head, piece))) => {
                        wire::write(&mut out, Kind::Piece, &[&head, &piece])?;
                        locked(&self.outbox).files.push_front(file);
                    }
                    Ok(None) => {}
                    Err(error) => warn!(%error, "a file for a glass panel is cut short"),
                },
            }
        }
        Ok(())
    }
}
