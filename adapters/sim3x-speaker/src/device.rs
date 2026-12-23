//! The system's output device.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, FromSample, SampleFormat, SizedSample, Stream, SupportedStreamConfig};
use sim3x_sound::Bank;

use crate::line::{Fault, Filler, Health, Line, line};

/// Why nothing can be heard.
#[derive(Debug, thiserror::Error)]
pub(crate) enum DeviceError {
    #[error("the system has no device to play sound on")]
    None,
    #[error("the sound device does not say what it plays")]
    Unknown(#[source] cpal::Error),
    #[error("the sound device takes samples as {0}, which are not made here")]
    Format(SampleFormat),
    #[error("the sound device cannot be opened")]
    Closed(#[source] cpal::Error),
    #[error("the sound device does not play")]
    Still(#[source] cpal::Error),
}

/// A device, and how it wants its samples.
pub(crate) struct Found {
    device: cpal::Device,
    config: SupportedStreamConfig,
}

/// A device that plays.
pub(crate) struct Playing {
    stream: Stream,
    pub(crate) line: Line,
}

/// The device the system plays sound on now.
pub(crate) fn find() -> Result<Found, DeviceError> {
    let device = cpal::default_host()
        .default_output_device()
        .ok_or(DeviceError::None)?;
    let config = device
        .default_output_config()
        .map_err(DeviceError::Unknown)?;
    Ok(Found { device, config })
}

impl Found {
    /// Samples it takes in a second.
    pub(crate) fn rate_hz(&self) -> u32 {
        self.config.sample_rate()
    }

    /// Begins to play the sounds in `bank`, which must have the device's rate.
    pub(crate) fn play(self, bank: Bank) -> Result<Playing, DeviceError> {
        let channels = usize::from(self.config.channels());
        let (line, filler, fault) = line(bank, channels);
        let stream = match self.config.sample_format() {
            SampleFormat::F32 => self.open::<f32>(filler, fault),
            SampleFormat::F64 => self.open::<f64>(filler, fault),
            SampleFormat::I16 => self.open::<i16>(filler, fault),
            SampleFormat::I32 => self.open::<i32>(filler, fault),
            SampleFormat::U16 => self.open::<u16>(filler, fault),
            other => return Err(DeviceError::Format(other)),
        }?;
        stream.play().map_err(DeviceError::Still)?;
        Ok(Playing { stream, line })
    }

    fn open<T: SizedSample + FromSample<f32>>(
        &self,
        mut filler: Filler,
        fault: Fault,
    ) -> Result<Stream, DeviceError> {
        let failed = move |error: cpal::Error| match error.kind() {
            // It goes on playing after these.
            ErrorKind::DeviceChanged | ErrorKind::Xrun | ErrorKind::RealtimeDenied => {}
            _ => fault.tell(),
        };
        self.device
            .build_output_stream(
                self.config.config(),
                move |data: &mut [T], _: &_| filler.fill(data),
                failed,
                None,
            )
            .map_err(DeviceError::Closed)
    }
}

impl Playing {
    /// Looks after the device, once for every frame, and asks it to play when it sleeps.
    pub(crate) fn look(&mut self) -> Health {
        let health = self.line.look();
        if health == (Health::Asleep { knock: true }) && self.stream.play().is_err() {
            return Health::Lost;
        }
        health
    }
}
