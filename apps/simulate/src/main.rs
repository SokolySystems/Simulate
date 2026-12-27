//! The Simulate program with its sister projects' avionics: Sim1000 in a light single, Sim3X in
//! N642SP and Sim5000 in the Citation Longitude. Whoever picks one of these aircraft in the
//! hangar has its avionics. Everything else is as in `simulate-app`.

#[cfg(not(target_arch = "wasm32"))]
mod decks;

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::process::ExitCode {
    use std::io::Write;

    match decks::installed(std::env::args().skip(1), &decks::aircraft_folder()) {
        Ok(equipment) => simulate_app::run(equipment),
        Err(error) => {
            writeln!(std::io::stderr(), "simulate: {error}").ok();
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn main() {
    simulate_app::run(simulate_app::Equipment::default());
}
