//! What goes wrong on the link.

use std::io;
use std::net::SocketAddr;
use std::path::PathBuf;

/// Why the link could not be made or used.
#[derive(Debug, thiserror::Error)]
pub enum LinkError {
    /// The host cannot listen.
    #[error("cannot listen on {address}")]
    Listen {
        /// Where it should have.
        address: SocketAddr,
        /// Why.
        #[source]
        source: io::Error,
    },
    /// The host does not answer.
    #[error("no simulator answers at {address}")]
    Connect {
        /// Where it should have been.
        address: SocketAddr,
        /// Why.
        #[source]
        source: io::Error,
    },
    /// The connection broke.
    #[error("the connection broke")]
    Broken(#[from] io::Error),
    /// The other end is not one of these links, or sent what no such link sends.
    #[error("the other end does not speak this link's language: {0}")]
    Foreign(&'static str),
    /// The host has another panel.
    #[error("the simulator has another panel, {panel}")]
    OtherPanel {
        /// Its name.
        panel: String,
    },
    /// The other end has the same panel in another form.
    #[error("the simulator and this panel are of different versions, {other} and {own}")]
    OtherVersion {
        /// The version of this end.
        own: u32,
        /// The version of the other.
        other: u32,
    },
    /// A state or an action could not be written.
    #[error("a message could not be written")]
    Write(#[source] postcard::Error),
    /// A message could not be read.
    #[error("a message could not be read")]
    Read(#[source] postcard::Error),
    /// A file could not be offered or kept.
    #[error("cannot use the file {path}")]
    File {
        /// The file.
        path: PathBuf,
        /// Why.
        #[source]
        source: io::Error,
    },
    /// A thread could not be started.
    #[error("cannot start a thread for the link")]
    Thread(#[source] io::Error),
}
