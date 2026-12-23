//! Makes the sounds ready without holding up a frame: on a thread of its own, or a sound a
//! frame in a browser, which has no threads to give.

use sim3x_sound::Bank;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) struct Making(std::sync::mpsc::Receiver<Bank>);

#[cfg(target_arch = "wasm32")]
pub(crate) struct Making(Bank);

#[cfg(not(target_arch = "wasm32"))]
impl Making {
    /// Begins to make the sounds at `rate_hz`.
    pub(crate) fn begin(rate_hz: u32) -> std::io::Result<Self> {
        let (tell, made) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("voices and tones".to_owned())
            .spawn(move || {
                // Nobody waits for them any more once the speaker is gone.
                tell.send(Bank::full(rate_hz)).ok();
            })?;
        Ok(Self(made))
    }

    /// The sounds, once they are made.
    pub(crate) fn go_on(self) -> Result<Bank, Self> {
        self.0.try_recv().map_err(|_| self)
    }
}

#[cfg(target_arch = "wasm32")]
impl Making {
    /// Begins to make the sounds at `rate_hz`.
    #[expect(
        clippy::unnecessary_wraps,
        reason = "a thread can be refused elsewhere"
    )]
    pub(crate) fn begin(rate_hz: u32) -> std::io::Result<Self> {
        Ok(Self(Bank::empty(rate_hz)))
    }

    /// Makes the next sound, or gives them all once they are made.
    pub(crate) fn go_on(mut self) -> Result<Bank, Self> {
        if self.0.make_next() {
            Err(self)
        } else {
            Ok(self.0)
        }
    }
}
