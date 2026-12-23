//! Runs the Sim3X display.

use std::path::PathBuf;

use sim3x_display::{DisplayError, write_pictures};

fn main() -> Result<(), DisplayError> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::new("info,wgpu_hal=error"))
        .init();
    let folder = std::env::args_os()
        .nth(1)
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
    write_pictures(&folder)
}
