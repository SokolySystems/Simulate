//! Files a host offers and a station keeps.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

use crate::error::LinkError;
use crate::wire::PIECE;

/// A file a host offers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileHead {
    /// Its name, without a folder.
    pub name: String,
    /// Its length, bytes.
    pub bytes: u64,
    /// When it was last written, which tells one edition of it from another.
    pub stamp: u64,
}

/// How far a station is with the files it [fetches](crate::Station::fetch).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Fetched {
    /// Bytes that are here.
    pub bytes: u64,
    /// Bytes there are.
    pub of: u64,
    /// The host has said what it offers and everything wanted of it is here.
    pub complete: bool,
}

fn unusable(path: &Path) -> impl FnOnce(std::io::Error) -> LinkError + use<> {
    let path = path.to_owned();
    move |source| LinkError::File { path, source }
}

/// A file as a host has it.
#[derive(Debug, Clone)]
pub(crate) struct Offered {
    pub(crate) head: FileHead,
    path: PathBuf,
}

impl Offered {
    pub(crate) fn at(path: &Path) -> Result<Self, LinkError> {
        let about = std::fs::metadata(path).map_err(unusable(path))?;
        let written = about.modified().map_err(unusable(path))?;
        let since = written.duration_since(UNIX_EPOCH).unwrap_or_default();
        let name = path.file_name().unwrap_or_default();
        Ok(Self {
            head: FileHead {
                name: name.to_string_lossy().into_owned(),
                bytes: about.len(),
                stamp: since.as_nanos() as u64,
            },
            path: path.to_owned(),
        })
    }
}

/// A piece of a file, after the number of the file and the piece's place in it.
type Piece = ([u8; 12], Vec<u8>);

/// A file on its way to a station.
#[derive(Debug)]
pub(crate) struct Sending {
    number: u32,
    file: File,
    path: PathBuf,
    sent: u64,
    bytes: u64,
}

impl Sending {
    pub(crate) fn begin(number: u32, offered: &Offered) -> Result<Self, LinkError> {
        Ok(Self {
            number,
            file: File::open(&offered.path).map_err(unusable(&offered.path))?,
            path: offered.path.clone(),
            sent: 0,
            bytes: offered.head.bytes,
        })
    }

    /// The next piece with its number and place before it, or `None` at the end.
    pub(crate) fn piece(&mut self) -> Result<Option<Piece>, LinkError> {
        let left = self.bytes.saturating_sub(self.sent).min(PIECE as u64);
        if left == 0 {
            return Ok(None);
        }
        let mut piece = vec![0; left as usize];
        self.file
            .read_exact(&mut piece)
            .map_err(unusable(&self.path))?;
        let mut head = [0; 12];
        let (number, place) = head.split_at_mut(4);
        number.copy_from_slice(&self.number.to_le_bytes());
        place.copy_from_slice(&self.sent.to_le_bytes());
        self.sent += left;
        Ok(Some((head, piece)))
    }
}

/// The folder a station keeps files in, of which it wants some names and no others.
#[derive(Debug)]
pub(crate) struct Shelf {
    folder: PathBuf,
    names: Vec<String>,
}

impl Shelf {
    pub(crate) fn new(folder: PathBuf, names: Vec<String>) -> Result<Self, LinkError> {
        std::fs::create_dir_all(&folder).map_err(unusable(&folder))?;
        Ok(Self { folder, names })
    }

    /// The names wanted are ours, so that no host chooses where a file is written.
    pub(crate) fn wants(&self, head: &FileHead) -> bool {
        self.names.contains(&head.name)
    }

    pub(crate) fn has(&self, head: &FileHead) -> bool {
        let length = std::fs::metadata(self.path(head)).map(|about| about.len());
        let stamp = std::fs::read_to_string(self.stamp(head));
        length.is_ok_and(|length| length == head.bytes)
            && stamp.is_ok_and(|stamp| stamp == head.stamp.to_string())
    }

    fn path(&self, head: &FileHead) -> PathBuf {
        self.folder.join(&head.name)
    }

    fn stamp(&self, head: &FileHead) -> PathBuf {
        self.folder.join(format!("{}.stamp", head.name))
    }
}

/// A file on its way from the host.
#[derive(Debug)]
pub(crate) struct Receiving {
    pub(crate) head: FileHead,
    part: PathBuf,
    file: File,
    pub(crate) have: u64,
}

impl Receiving {
    pub(crate) fn begin(shelf: &Shelf, head: FileHead) -> Result<Self, LinkError> {
        let part = shelf.folder.join(format!("{}.part", head.name));
        Ok(Self {
            file: File::create(&part).map_err(unusable(&part))?,
            head,
            part,
            have: 0,
        })
    }

    pub(crate) fn take(&mut self, place: u64, piece: &[u8]) -> Result<(), LinkError> {
        if place != self.have || self.have + piece.len() as u64 > self.head.bytes {
            return Err(LinkError::Foreign("a piece of a file is out of place"));
        }
        self.file
            .seek(SeekFrom::Start(place))
            .and_then(|_| self.file.write_all(piece))
            .map_err(unusable(&self.part))?;
        self.have += piece.len() as u64;
        Ok(())
    }

    /// Puts the file on the shelf once it is all here.
    pub(crate) fn finish(self, shelf: &Shelf) -> Result<(), LinkError> {
        let (path, stamp) = (shelf.path(&self.head), shelf.stamp(&self.head));
        // Without its stamp a file counts as missing, should this stop halfway.
        std::fs::remove_file(&stamp).ok();
        self.file.sync_all().map_err(unusable(&self.part))?;
        std::fs::rename(&self.part, &path).map_err(unusable(&path))?;
        std::fs::write(&stamp, self.head.stamp.to_string()).map_err(unusable(&stamp))
    }
}
