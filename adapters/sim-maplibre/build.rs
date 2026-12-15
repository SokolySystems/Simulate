//! Bake immutable atmospheric textures for native hosts without a runtime asset path.
#[path = "src/atmosphere/noise_gen/dimensions.rs"]
mod dimensions;
#[path = "src/atmosphere/noise_gen/synthesis.rs"]
mod synthesis;

use dimensions::{BASE_NOISE_SIZE, DETAIL_NOISE_SIZE, WEATHER_TEX_SIZE};
use std::{
    env, fs,
    io::{self, Write},
    path::PathBuf,
};

fn main() -> io::Result<()> {
    {
        let mut cargo = io::stdout().lock();
        writeln!(cargo, "cargo:rerun-if-changed=build.rs")?;
        writeln!(
            cargo,
            "cargo:rerun-if-changed=src/atmosphere/noise_gen/dimensions.rs"
        )?;
        writeln!(
            cargo,
            "cargo:rerun-if-changed=src/atmosphere/noise_gen/synthesis.rs"
        )?;
    }
    if env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32") {
        return Ok(());
    }
    let out = PathBuf::from(
        env::var_os("OUT_DIR")
            .ok_or_else(|| io::Error::other("missing Cargo OUT_DIR for atmosphere fields"))?,
    );
    fs::write(
        out.join("base.rgba"),
        synthesis::generate_base_3d_rgba8(BASE_NOISE_SIZE),
    )?;
    fs::write(
        out.join("detail.rgba"),
        synthesis::generate_detail_3d_rgba8(DETAIL_NOISE_SIZE),
    )?;
    fs::write(
        out.join("weather.rgba"),
        synthesis::generate_weather_2d_rgba8(WEATHER_TEX_SIZE),
    )
}
