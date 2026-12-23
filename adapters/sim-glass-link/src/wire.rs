//! Messages on the wire: a length, a kind and a body.

use std::io::{Read, Write};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::error::LinkError;
use crate::schema::Schema;

/// The first words of a station.
const MAGIC: [u8; 8] = *b"GLASSLK1";
/// The longest body a station takes: a state, or a piece of a file.
pub(crate) const TO_STATION: usize = 8 << 20;
/// The longest body a host takes from the other devices of the network.
pub(crate) const TO_HOST: usize = 256 << 10;
/// How much of a file goes in one message, which is how long a state waits behind it.
pub(crate) const PIECE: usize = 128 << 10;

/// What a message is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Kind {
    /// A station's [`Hello`].
    Hello = 1,
    /// The host's [`Welcome`].
    Welcome = 2,
    /// The state of the avionics.
    State = 3,
    /// The files the host offers.
    Files = 4,
    /// A piece of one: its number, where the piece begins, and the piece.
    Piece = 5,
    /// Something the crew did.
    Action = 6,
    /// The number of a file a station wants.
    Want = 7,
    /// The station is still there.
    Here = 8,
}

impl Kind {
    fn of(byte: u8) -> Option<Self> {
        [
            Self::Hello,
            Self::Welcome,
            Self::State,
            Self::Files,
            Self::Piece,
            Self::Action,
            Self::Want,
            Self::Here,
        ]
        .into_iter()
        .find(|kind| *kind as u8 == byte)
    }
}

/// How a station greets a host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Hello {
    magic: [u8; 8],
    /// What it was built to read.
    pub schema: Schema,
    /// It only looks who is there, and leaves.
    pub looking: bool,
}

impl Hello {
    pub(crate) const fn new(schema: Schema, looking: bool) -> Self {
        Self {
            magic: MAGIC,
            schema,
            looking,
        }
    }

    pub(crate) fn is_ours(&self) -> bool {
        self.magic == MAGIC
    }
}

/// How a host answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Welcome {
    /// What the host calls itself.
    pub name: String,
    /// What it was built to write.
    pub schema: Schema,
}

/// Writes a message whose body is `parts`, one after the other.
pub(crate) fn write(out: &mut impl Write, kind: Kind, parts: &[&[u8]]) -> std::io::Result<()> {
    let length: usize = parts.iter().map(|part| part.len()).sum();
    let mut message = Vec::with_capacity(length + 5);
    message.extend_from_slice(&(length as u32).to_le_bytes());
    message.push(kind as u8);
    for part in parts {
        message.extend_from_slice(part);
    }
    out.write_all(&message)
}

/// Writes `value` as the body of a message.
pub(crate) fn write_value(
    out: &mut impl Write,
    kind: Kind,
    value: &impl Serialize,
) -> Result<(), LinkError> {
    let body = postcard::to_stdvec(value).map_err(LinkError::Write)?;
    Ok(write(out, kind, &[&body])?)
}

/// Reads a message with a body of at most `longest` bytes.
pub(crate) fn read(from: &mut impl Read, longest: usize) -> Result<(Kind, Vec<u8>), LinkError> {
    let mut head = [0_u8; 5];
    from.read_exact(&mut head)?;
    let [a, b, c, d, kind] = head;
    let length = u32::from_le_bytes([a, b, c, d]) as usize;
    if length > longest {
        return Err(LinkError::Foreign("a message is too long"));
    }
    let kind = Kind::of(kind).ok_or(LinkError::Foreign("a message is of no known kind"))?;
    let mut body = vec![0; length];
    from.read_exact(&mut body)?;
    Ok((kind, body))
}

/// Reads the message that must come now, and what it says.
pub(crate) fn read_value<T: DeserializeOwned>(
    from: &mut impl Read,
    kind: Kind,
    longest: usize,
) -> Result<T, LinkError> {
    let (came, body) = read(from, longest)?;
    if came != kind {
        return Err(LinkError::Foreign("a message came out of turn"));
    }
    value(&body)
}

/// What the body of a message says.
pub(crate) fn value<T: DeserializeOwned>(body: &[u8]) -> Result<T, LinkError> {
    postcard::from_bytes(body).map_err(LinkError::Read)
}
