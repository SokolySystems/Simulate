//! Reusable docking port envelopes (`54" LIDS Active`, `54" LIDS Passive / SCM`, `APAS-95`)
//! and procedural OpenUSD (`.usda`) geometry generators.

mod apas95;
mod cdt_target;
mod lids54;
mod lids54_scm;
mod mesh;
mod spec;
mod usda_geom;

pub use apas95::{generate_apas95_articulated_usda, generate_apas95_usda};
pub use cdt_target::generate_cdt_standoff_target_usda;
pub use lids54::{
    generate_lids54_active_articulated_usda, generate_lids54_active_usda,
    generate_lids54_passive_scm_usda,
};
pub use spec::{DockingPortEnvelope, DockingPortKind, DockingPortMount, PortContactCheck};
