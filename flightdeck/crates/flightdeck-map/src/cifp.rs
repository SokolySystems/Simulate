//! Zero-copy `FBCIFP01` (`cifp_procedures.bin`) binary parser, enroute airway expansion/GeoJSON,
//! terminal procedure assembly (`SID`/`STAR`/`IAP`), and flight-plan procedure splicing.

pub mod airways;
pub mod assemble;
pub mod models;
pub mod parser;
pub mod procedures;
pub mod splice;

pub use models::{
    AssembleProcedureRequest, CifpAirwaySummary, CifpAltitudeConstraint, CifpAssembledProcedure,
    CifpLegSummary, CifpMetadata, CifpProcedureSummary, CifpTransitionSummary,
    SpliceProcedureRequest, SpliceProcedureResult,
};
pub use parser::CifpDatabase;
pub use splice::{splice_procedure_waypoints, tokenize_route_tokens};
