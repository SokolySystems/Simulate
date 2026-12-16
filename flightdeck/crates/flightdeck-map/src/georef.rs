//! Official GeoPDF `/VP` affine solver and FAA Airport Diagram (`APD`) georeferencing math.

pub mod apd_graticule;
pub mod apd_thresholds;
pub mod apd_vectors;
pub mod geopdf;
pub mod models;

pub use apd_graticule::solve_apd_from_graticule;
pub use apd_thresholds::solve_apd_from_thresholds;
pub use apd_vectors::{solve_apd_from_vector_runways, wgs84_meters_per_degree};
pub use geopdf::solve_geopdf_viewport;
pub use models::{
    ApdGraticuleSolveInput, ApdThresholdCandidateInput, ApdThresholdSolveInput,
    ApdTokenPointsInput, ApdVectorSolveInput, GeoPdfViewportInput, GeorefBox, GeorefRegistration,
    GraticuleTickSample, PdfPoint, PdfRunwayPolyInput, SurveyedRunwaySegmentInput,
};
