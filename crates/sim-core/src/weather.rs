//! Airframe, propeller, induction/carburetor, pitot-static, and windshield icing physics
//! stepping on the simulation master clock.

mod icing;
#[cfg(test)]
mod tests;

pub use icing::{
    AntiIceControls, IcingBlock, IcingConfig, IcingEffects, IcingInput, IcingSeed, IcingSnapshot,
};
