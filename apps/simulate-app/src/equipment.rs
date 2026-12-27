//! What a program that runs the simulator installs in its aircraft.

use std::path::PathBuf;
use std::rc::Rc;

use sim_aircraft_systems::SystemsMaker;
use sim_avionics_bay::AvionicsMaker;

use crate::avionics_panel::AvionicsPanel;

/// The makers of a program's avionics, the first the preferred.
pub(crate) type Makers = Vec<Rc<dyn AvionicsMaker>>;
/// The panels of the makers, in the same order.
pub(crate) type Panels = Vec<Box<dyn AvionicsPanel>>;
/// The makers of a program's aircraft systems, the first the preferred.
pub(crate) type SystemsMakers = Vec<Rc<dyn SystemsMaker>>;

/// The avionics, the aircraft systems and the aircraft a program adds to the simulator.
/// With none, every aircraft has the instruments and the switches it comes with.
#[derive(Default)]
pub struct Equipment {
    makers: Makers,
    panels: Panels,
    systems: SystemsMakers,
    package_dirs: Vec<PathBuf>,
    options: Vec<&'static str>,
    missing: Vec<String>,
}

/// What a program installs, taken apart for those who install it.
pub(crate) struct Parts {
    /// The makers of the avionics.
    pub(crate) makers: Makers,
    /// Their panels, in the same order.
    pub(crate) panels: Panels,
    /// The makers of aircraft systems.
    pub(crate) systems: SystemsMakers,
    /// The folders of aircraft packages the program brings.
    pub(crate) package_dirs: Vec<PathBuf>,
    /// Which aircraft the program could not bring, and why.
    pub(crate) missing: Vec<String>,
}

impl Equipment {
    /// Adds the avionics of `maker` with the `panel` that shows them. The first maker that
    /// fits an aircraft equips it.
    #[must_use]
    pub fn with(mut self, maker: Rc<dyn AvionicsMaker>, panel: Box<dyn AvionicsPanel>) -> Self {
        self.makers.push(maker);
        self.panels.push(panel);
        self
    }

    /// Adds the systems `maker` builds: everything between the cockpit and the flight model
    /// of the aircraft it knows. The first maker that builds an aircraft equips it.
    #[must_use]
    pub fn with_systems(mut self, maker: Rc<dyn SystemsMaker>) -> Self {
        self.systems.push(maker);
        self
    }

    /// Adds the aircraft packages in `dir`, a folder the program brings with it: `dir`
    /// itself when it is one package, else every package directly in it. They are imported
    /// as the folders named in `SIMULATE_IMPORT_VARIANT` are, and the program needs no
    /// environment variable for them. A browser has no folders to read and passes them over.
    #[must_use]
    pub fn with_package_dir(mut self, dir: PathBuf) -> Self {
        self.package_dirs.push(dir);
        self
    }

    /// Has the hangar say `what`: which aircraft the program was to bring but could not, and
    /// why.
    #[must_use]
    pub fn with_missing_aircraft(mut self, what: String) -> Self {
        self.missing.push(what);
        self
    }

    /// Has the simulator pass over the command-line option `name`, such as `--volume`, and
    /// the value after it: the program reads them itself.
    #[must_use]
    pub fn with_own_option(mut self, name: &'static str) -> Self {
        self.options.push(name);
        self
    }

    /// The makers, the panels and the package folders.
    pub(crate) fn into_parts(self) -> Parts {
        Parts {
            makers: self.makers,
            panels: self.panels,
            systems: self.systems,
            package_dirs: self.package_dirs,
            missing: self.missing,
        }
    }

    /// `arguments` without the options the program reads itself, each of which has a value
    /// after it or behind an equals sign.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn without_own_options(
        &self,
        arguments: impl IntoIterator<Item = String>,
    ) -> Vec<String> {
        let mut left = Vec::new();
        let mut arguments = arguments.into_iter();
        while let Some(argument) = arguments.next() {
            let (name, value) = argument
                .split_once('=')
                .map_or((argument.as_str(), None), |(name, value)| {
                    (name, Some(value))
                });
            if !self.options.contains(&name) {
                left.push(argument);
            } else if value.is_none() {
                arguments.next();
            }
        }
        left
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::Equipment;

    #[test]
    fn the_simulator_does_not_see_the_options_of_the_program() {
        let given = [
            "--sky",
            "dusk",
            "--volume",
            "35",
            "--volume=70",
            "--demo=vz",
        ];
        let left = Equipment::default()
            .with_own_option("--volume")
            .without_own_options(given.map(str::to_owned));
        assert_eq!(left, ["--sky", "dusk", "--demo=vz"]);
    }
}
