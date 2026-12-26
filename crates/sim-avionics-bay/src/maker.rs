//! Who equips an aircraft, and what a set of avionics is given with its power.

use std::fmt;
use std::sync::Arc;

use sim_geo::Geodetic;

use crate::{InstalledAvionics, PanelControl, Signal};

/// The aircraft flown, as far as it decides what is installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tail<'a> {
    /// Id of the aircraft's package, such as `c172s`.
    pub aircraft: &'a str,
    /// Id of the livery it wears; two aeroplanes of one type can be equipped apart.
    pub livery: &'a str,
    /// The registration painted on it.
    pub registration: &'a str,
}

/// Installs avionics of one make.
///
/// What outlives the power, such as stored routes, is the maker's to keep: it has each set
/// it switched off, and gives the next one what that is to remember.
pub trait AvionicsMaker {
    /// Whether the avionics belong in the aircraft `tail`.
    fn fits(&self, tail: &Tail<'_>) -> bool;

    /// The keys and knobs that a set brings into the aircraft `tail`, which it
    /// [`fits`](Self::fits), each under a name of its own. The set finds how they stand among
    /// [`PowerOn::signals`]: all of them in this order, whatever the model of the aircraft has
    /// a place for. A name that stands twice, here or in the aircraft, leaves the set without
    /// any. It is asked just before a set is switched on. None in a set that
    /// is worked in a window of its own, or by [`PanelKey`](crate::PanelKey) alone.
    fn controls(&self, _tail: &Tail<'_>) -> Vec<PanelControl> {
        Vec::new()
    }

    /// Switches a set on in the aircraft `tail`, which it [`fits`](Self::fits).
    fn switch_on(&self, tail: &Tail<'_>, power: PowerOn) -> Box<dyn InstalledAvionics>;
}

/// What a set is given when it is switched on.
#[derive(Debug, Clone)]
pub struct PowerOn {
    /// Seconds the power has been on already: none on the ground, and long enough to have
    /// started in a flight that begins in the air.
    pub on_for_s: f64,
    /// The ground of the simulated world.
    pub ground: Ground,
    /// What the aircraft's systems tell by names of their own, and after it one signal for
    /// each of the set's own [`controls`](AvionicsMaker::controls), in the order of
    /// [`Readings::signals`](crate::Readings::signals). It stays as it is for as long as
    /// the set has power. Empty in an aircraft without systems for a set without controls.
    pub signals: Arc<[Signal]>,
    /// What the aircraft's systems take by name, in the order of
    /// [`Asks::values`](crate::Asks::values). It stays as it is for as long as the set has
    /// power. Empty in an aircraft without systems.
    pub takes: Arc<[Signal]>,
}

/// Height of the ground above mean sea level, metres, where it is known.
type HeightAt = dyn Fn(&Geodetic) -> Option<f64> + Send + Sync;

/// The ground the wheels stand on, to look heights up in. It is the terrain model's and
/// never a display's imagery.
#[derive(Clone)]
pub struct Ground(Arc<HeightAt>);

impl Ground {
    /// Ground whose height above mean sea level in metres `height_msl_m` tells. Unknown
    /// ground is `None` and never sea level: a terrain alert would go quiet over it.
    pub fn new(height_msl_m: impl Fn(&Geodetic) -> Option<f64> + Send + Sync + 'static) -> Self {
        Self(Arc::new(height_msl_m))
    }

    /// Height of the ground at `place` above mean sea level, metres, where it is known.
    #[must_use]
    pub fn height_msl_m(&self, place: &Geodetic) -> Option<f64> {
        (self.0)(place)
    }
}

impl fmt::Debug for Ground {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Ground")
    }
}
