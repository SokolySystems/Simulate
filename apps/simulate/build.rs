//! Stack reservation on Windows, as in `simulate-app`.

use std::io::{self, Write};

fn main() -> io::Result<()> {
    let mut cargo = io::stdout().lock();
    writeln!(cargo, "cargo:rerun-if-changed=build.rs")?;
    // Windows gives the main thread 1 MiB, which a debug build overflows at start. Linux and
    // macOS give it 8 MiB.
    let argument = match std::env::var("TARGET") {
        Ok(target) if target.ends_with("windows-msvc") => "/STACK:8388608",
        Ok(target) if target.contains("windows-gnu") => "-Wl,--stack,8388608",
        _ => return Ok(()),
    };
    writeln!(cargo, "cargo:rustc-link-arg-bins={argument}")
}
