//! Waiting for the description of the vector tiles without holding up a frame.

use std::time::Duration;

use sim_maplibre::{SharedMapRuntime, is_tile_json_cached};

/// Time between two requests while the server does not answer.
const ASK_AGAIN: Duration = Duration::from_secs(15);

/// The vector tiles' description document. The maps draw terrain alone until it arrives.
#[derive(Debug)]
pub(crate) struct Vectors {
    url: Option<String>,
    ready: bool,
    ask_at: Duration,
}

impl Vectors {
    pub(crate) fn new(url: Option<String>) -> Self {
        Self {
            url,
            ready: false,
            ask_at: Duration::ZERO,
        }
    }

    /// Whether the description has arrived.
    pub(crate) const fn ready(&self) -> bool {
        self.ready
    }

    /// Whether the description may yet arrive.
    pub(crate) const fn awaited(&self) -> bool {
        self.url.is_some() && !self.ready
    }

    /// Looks for the description at `now`, and asks for it when it is time to.
    pub(crate) fn poll(&mut self, runtime: &SharedMapRuntime, now: Duration) {
        let Some(url) = self.url.as_deref().filter(|_| !self.ready) else {
            return;
        };
        self.ready = is_tile_json_cached(url);
        if !self.ready && now >= self.ask_at {
            runtime.request_tile_json(url);
            self.ask_at = now.saturating_add(ASK_AGAIN);
        }
    }
}
