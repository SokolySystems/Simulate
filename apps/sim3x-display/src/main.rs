//! Runs the Sim3X display: `sim3x-display`, or `sim3x-display --pictures <folder>` for
//! pictures of its pages.

use std::path::PathBuf;

use sim3x_display::{DisplayError, run, write_pictures};

fn main() -> Result<(), DisplayError> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::new(
            "info,wgpu_hal=error,maplibre=warn",
        ))
        .init();
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|first| first == "--pictures") {
        let folder = args
            .next()
            .map_or_else(|| PathBuf::from("."), PathBuf::from);
        return write_pictures(&folder);
    }
    run()
}
