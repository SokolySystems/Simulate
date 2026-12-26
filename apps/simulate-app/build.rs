//! Stack reservation for the browser and Windows, and optional FlightDeck NASR manifest.

use std::io::{self, Write};

fn main() -> io::Result<()> {
    let mut cargo = io::stdout().lock();
    writeln!(cargo, "cargo:rerun-if-changed=build.rs")?;
    if std::env::var("TARGET").as_deref() == Ok("wasm32-unknown-unknown") {
        let root = std::path::Path::new("../../target/ipad-bundle-resources");
        copy_manifest_blocking(&mut cargo, root, "airspace.json")?;
        copy_manifest_blocking(&mut cargo, &root.join("nasr-next"), "airspace-next.json")?;
    }
    // In debug builds the browser startup future retains multiple copies of
    // the flight and map state across WebGPU initialization. The default 1 MiB
    // stack can underflow before the first canvas is attached.
    if std::env::var("TARGET").as_deref() == Ok("wasm32-unknown-unknown")
        && std::env::var("OPT_LEVEL").as_deref() == Ok("0")
    {
        writeln!(
            cargo,
            "cargo:rustc-link-arg-bin=simulate-app=-zstack-size=8388608"
        )?;
    }
    // Windows gives the main thread 1 MiB, which a debug build overflows at start. Linux and
    // macOS give it 8 MiB.
    let windows_stack = match std::env::var("TARGET") {
        Ok(target) if target.ends_with("windows-msvc") => Some("/STACK:8388608"),
        Ok(target) if target.contains("windows-gnu") => Some("-Wl,--stack,8388608"),
        _ => None,
    };
    if let Some(argument) = windows_stack {
        writeln!(cargo, "cargo:rustc-link-arg-bin=simulate-app={argument}")?;
    }
    Ok(())
}

fn copy_manifest_blocking(
    cargo: &mut impl Write,
    directory: &std::path::Path,
    name: &str,
) -> io::Result<()> {
    let path = directory.join("flightbag_nasr_manifest.json");
    let tiles = directory.join("airspace.pmtiles");
    writeln!(cargo, "cargo:rerun-if-changed={}", path.display())?;
    writeln!(cargo, "cargo:rerun-if-changed={}", tiles.display())?;
    let output = std::env::var_os("OUT_DIR")
        .map(std::path::PathBuf::from)
        .ok_or_else(|| io::Error::other("Cargo OUT_DIR missing"))?
        .join(name);
    if path.is_file() && tiles.is_file() {
        std::fs::copy(path, output)?;
    } else {
        std::fs::write(output, "null")?;
    }
    Ok(())
}
