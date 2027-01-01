//! The avionics, and the aircraft that comes with one of them.

use std::error::Error;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use sim3x_simulate::{Options, OptionsError};
use simulate_app::Equipment;

#[cfg(test)]
mod tests;

/// The avionics of both projects. Those of Sim3X read their options from `arguments`. The
/// aircraft of Sim1000 is written into `folder`.
///
/// Without that aircraft the other still flies, so the hangar only tells what is wrong with it.
pub(crate) fn installed(
    arguments: impl Iterator<Item = String>,
    folder: &Path,
) -> Result<Equipment, OptionsError> {
    installed_with_maker(
        arguments,
        folder,
        sim1000_simulate::Maker::of_this_computer_blocking,
    )
}

fn installed_with_maker(
    arguments: impl Iterator<Item = String>,
    folder: &Path,
    make_sim1000: impl FnOnce(Option<PathBuf>) -> sim1000_simulate::Maker,
) -> Result<Equipment, OptionsError> {
    let options = Options::given(arguments, |name| std::env::var_os(name))?;
    let navdata_dir = options.data.first().cloned();
    let mut equipment = sim3x_simulate::install(Equipment::default(), options);
    match light_single(folder) {
        Ok((panel, package)) => {
            equipment = equipment
                .with(Rc::new(make_sim1000(navdata_dir)), Box::new(panel))
                .with_package_dir(package);
        }
        Err(error) => {
            let told = format!("The aircraft with Sim1000 is missing: {error}");
            writeln!(std::io::stderr(), "simulate: {told}").ok();
            equipment = equipment.with_missing_aircraft(told);
        }
    }
    Ok(equipment)
}

/// The panel of Sim1000 and the package of its aircraft in `folder`.
fn light_single(folder: &Path) -> Result<(sim1000_simulate::Panel, PathBuf), Box<dyn Error>> {
    let aircraft = sim1000_aircraft::Aircraft::of_the_simulator()?;
    Ok((
        sim1000_simulate::Panel::new()?,
        aircraft.write_into(folder)?,
    ))
}

/// Where the aircraft is written anew at each start: among the user's files that a program can
/// make again.
pub(crate) fn aircraft_folder() -> PathBuf {
    let of_user = |name| std::env::var_os(name).filter(|value| !value.is_empty());
    let cache = if cfg!(windows) {
        of_user("LOCALAPPDATA").map(PathBuf::from)
    } else {
        of_user("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .or_else(|| of_user("HOME").map(|home| Path::new(&home).join(".cache")))
    };
    cache
        .unwrap_or_else(std::env::temp_dir)
        .join("simulate/aircraft")
}
