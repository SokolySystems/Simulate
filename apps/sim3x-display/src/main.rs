//! Runs the Sim3X display.

use sim3x_display::{DisplayError, run};

fn main() -> Result<(), DisplayError> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::new(
            "info,wgpu_hal=error,maplibre=warn",
        ))
        .init();
    run()
}
