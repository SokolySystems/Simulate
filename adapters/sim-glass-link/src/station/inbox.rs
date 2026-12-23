//! What has come from the host.

use std::collections::VecDeque;
use std::net::TcpStream;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde::de::DeserializeOwned;
use tracing::warn;

use super::Outgoing;
use crate::error::LinkError;
use crate::files::{Fetched, FileHead, Receiving, Shelf};
use crate::wire::{self, Kind, TO_STATION};

#[derive(Debug)]
struct Contents<S> {
    state: Option<S>,
    ended: Option<Arc<LinkError>>,
    /// Where files go, once they are asked for.
    shelf: Option<Arc<Shelf>>,
    /// What the host offers, once it has said so.
    offered: Option<Vec<FileHead>>,
    /// Files still to come, the one on its way first, by their number with the host.
    owed: VecDeque<(u32, FileHead)>,
    fetched: Fetched,
    /// To the host, until the station hangs up.
    send: Option<Sender<Outgoing>>,
}

/// The newest state, and the files.
#[derive(Debug)]
pub(super) struct Inbox<S> {
    contents: Mutex<Contents<S>>,
    news: Condvar,
}

impl<S> Inbox<S> {
    pub(super) fn new(send: Sender<Outgoing>) -> Self {
        Self {
            contents: Mutex::new(Contents {
                state: None,
                ended: None,
                shelf: None,
                offered: None,
                owed: VecDeque::new(),
                fetched: Fetched::default(),
                send: Some(send),
            }),
            news: Condvar::new(),
        }
    }

    fn contents(&self) -> MutexGuard<'_, Contents<S>> {
        self.contents.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn latest(&self) -> Option<S> {
        self.contents().state.take()
    }

    pub(super) fn latest_blocking(&self, patience: Duration) -> Option<S> {
        let none =
            |contents: &mut Contents<S>| contents.state.is_none() && contents.ended.is_none();
        let (mut contents, _) = self
            .news
            .wait_timeout_while(self.contents(), patience, none)
            .unwrap_or_else(PoisonError::into_inner);
        contents.state.take()
    }

    pub(super) fn ended(&self) -> Option<Arc<LinkError>> {
        self.contents().ended.clone()
    }

    pub(super) fn fetched(&self) -> Fetched {
        self.contents().fetched
    }

    pub(super) fn hang_up(&self) {
        self.contents().send = None;
    }

    pub(super) fn keep_files_on(&self, shelf: Shelf) {
        let mut contents = self.contents();
        contents.shelf = Some(Arc::new(shelf));
        contents.order();
    }
}

impl<S: DeserializeOwned> Inbox<S> {
    /// Takes what comes until the connection ends.
    pub(super) fn fill_from(&self, stream: TcpStream) {
        let ended = self.fill(stream).err();
        let mut contents = self.contents();
        contents.ended = Some(Arc::new(
            ended.unwrap_or(LinkError::Foreign("the host said goodbye")),
        ));
        contents.send = None;
        drop(contents);
        self.news.notify_all();
    }

    fn fill(&self, mut stream: TcpStream) -> Result<(), LinkError> {
        let mut coming: Option<Receiving> = None;
        loop {
            let (kind, body) = wire::read(&mut stream, TO_STATION)?;
            match kind {
                Kind::State => {
                    let state = wire::value(&body)?;
                    self.contents().state = Some(state);
                    self.news.notify_all();
                }
                Kind::Files => {
                    coming = None;
                    let mut contents = self.contents();
                    contents.offered = Some(wire::value(&body)?);
                    contents.order();
                }
                Kind::Piece => self.keep(&mut coming, &body)?,
                _ => return Err(LinkError::Foreign("a host does not send that")),
            }
        }
    }

    /// Puts a piece of a file where it belongs. A disk that fails loses the file, not the
    /// link.
    fn keep(&self, coming: &mut Option<Receiving>, body: &[u8]) -> Result<(), LinkError> {
        const SHORT: LinkError = LinkError::Foreign("a piece of a file is cut short");
        let (number, rest) = body.split_first_chunk().ok_or(SHORT)?;
        let (place, piece) = rest.split_first_chunk().ok_or(SHORT)?;
        let (number, place) = (u32::from_le_bytes(*number), u64::from_le_bytes(*place));
        let (shelf, owed) = {
            let contents = self.contents();
            (contents.shelf.clone(), contents.owed.front().cloned())
        };
        let (Some(shelf), Some((_, head))) = (shelf, owed.filter(|(owed, _)| *owed == number))
        else {
            // It is of a file that failed here, or of an offer since replaced.
            return Ok(());
        };
        let kept = (|| {
            let mut file = match coming.take().filter(|file| file.head == head) {
                Some(file) => file,
                None => Receiving::begin(&shelf, head)?,
            };
            file.take(place, piece)?;
            if file.have < file.head.bytes {
                *coming = Some(file);
                return Ok(false);
            }
            file.finish(&shelf).map(|()| true)
        })();
        let mut contents = self.contents();
        contents.fetched.bytes += piece.len() as u64;
        match kept {
            Ok(false) => return Ok(()),
            Ok(true) => {}
            Err(error @ LinkError::Foreign(_)) => return Err(error),
            Err(error) => warn!(%error, "a file of the host is not kept"),
        }
        contents.owed.pop_front();
        contents.fetched.complete = contents.owed.is_empty();
        Ok(())
    }
}

impl<S> Contents<S> {
    /// Asks for what is wanted, offered and not here, once all that is known.
    fn order(&mut self) {
        let (Some(shelf), Some(offered)) = (&self.shelf, &self.offered) else {
            return;
        };
        let wanted = || (0_u32..).zip(offered).filter(|(_, head)| shelf.wants(head));
        let of = wanted().map(|(_, head)| head.bytes).sum();
        self.owed = wanted()
            .filter(|(_, head)| head.bytes > 0 && !shelf.has(head))
            .map(|(number, head)| (number, head.clone()))
            .collect();
        let owed: u64 = self.owed.iter().map(|(_, head)| head.bytes).sum();
        self.fetched = Fetched {
            bytes: of - owed,
            of,
            complete: self.owed.is_empty(),
        };
        for (number, _) in &self.owed {
            if let (Some(send), Ok(body)) = (&self.send, postcard::to_stdvec(number)) {
                send.send((Kind::Want, body)).ok();
            }
        }
    }
}
