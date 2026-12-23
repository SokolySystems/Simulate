//! From what a view asks to the engine's cameras.

use glam::{DMat3, DQuat, DVec3, EulerRot};
use sim_core::{CameraPoseEcef, SimInstant};
use sim_geo::{BodyEllipsoid, Geodetic, LocalFrame, SensorIntrinsics, geodetic_to_ecef};
use sim_glass::{ConformalView, Rect, TopDownView};
use sim_maplibre::{
    ChartCameraSpec, ConformalFrameStamp, DEFAULT_FAR_CLIP_M, DEFAULT_NEAR_CLIP_M, MapAdapterError,
    RenderBody, conformal_stamp_from_pose, frustum_from_intrinsics,
};

/// Ground beyond the horizon that high terrain still shows above it, metres.
const BEYOND_HORIZON_M: f64 = 150_000.0;

/// The camera's axes (right, up, backward) in the aircraft's (forward, right, down).
const BODY_FROM_CAMERA: DMat3 = DMat3::from_cols(
    DVec3::new(0.0, 1.0, 0.0),
    DVec3::new(0.0, 0.0, -1.0),
    DVec3::new(-1.0, 0.0, 0.0),
);

/// Size of a picture `rect` shows at `scale` physical pixels a pixel.
pub(crate) fn picture_size(rect: Rect, scale: f64) -> [u32; 2] {
    [rect.w, rect.h].map(|side| (f64::from(side) * scale).round().clamp(0.0, 16_384.0) as u32)
}

/// The camera above the ground `view` shows in the middle of `rect`.
pub(crate) fn above(view: &TopDownView, rect: Rect) -> Option<ChartCameraSpec> {
    let map = view.projection;
    let [lat, lon] = map.unproject(rect.centre());
    let camera = ChartCameraSpec {
        center_lat_deg: lat,
        center_lon_deg: lon,
        zoom: map.zoom,
        bearing_deg: map.up_true_deg,
        pitch_deg: 0.0,
        surveillance_revision: 0,
        notices_revision: 0,
        symbology_revision: 0,
    };
    [lat, lon, map.zoom, map.up_true_deg]
        .iter()
        .all(|value| value.is_finite())
        .then_some(camera)
}

/// The eye behind the windscreen, for a picture of `size` physical pixels shown in `rect`.
///
/// The aircraft symbol is where the camera's axis meets the picture, wherever in the
/// picture that is, and the focal length gives the scale the view asks for there.
pub(crate) fn ahead(
    view: &ConformalView,
    rect: Rect,
    size: [u32; 2],
) -> Result<ConformalFrameStamp, MapAdapterError> {
    let [width, height] = size;
    let across = f64::from(width) / f64::from(rect.w);
    let down = f64::from(height) / f64::from(rect.h);
    let focal = view.pixels_per_degree * 1.0_f64.to_degrees();
    let [x, y] = view.boresight;
    let horizon_m = horizon_distance_m(view.height_msl_m);
    let frustum = frustum_from_intrinsics(
        &SensorIntrinsics {
            width,
            height,
            fx: focal * across,
            fy: focal * down,
            cx: x * across,
            cy: y * down,
        },
        DEFAULT_NEAR_CLIP_M,
        DEFAULT_FAR_CLIP_M.max(horizon_m + BEYOND_HORIZON_M),
    )?;
    conformal_stamp_from_pose(SimInstant::START, &eye(view), frustum, 0.0)
}

/// The heading on the engine's round Earth of what lies `heading_deg` from the aircraft,
/// radians.
///
/// Latitudes and longitudes keep their numbers there while a degree of each is another
/// length, which turns the way between two places by up to a fifth of a degree.
fn heading_on_sphere(place: &Geodetic, heading_deg: f64) -> f64 {
    let (meridian_m, prime_vertical_m) = BodyEllipsoid::WGS84.radii_of_curvature_m(place.lat_rad);
    let (east, north) = heading_deg.to_radians().sin_cos();
    (east / (prime_vertical_m + place.height_m)).atan2(north / (meridian_m + place.height_m))
}

/// The eye's place and attitude. Its height is above mean sea level, as the terrain's is,
/// so no undulation of the geoid comes between them.
fn eye(view: &ConformalView) -> CameraPoseEcef {
    let place = Geodetic::from_degrees(view.lat_deg, view.lon_deg, view.height_msl_m);
    let north_east_down = DQuat::from_mat3(&LocalFrame::at(&place).ned_to_ecef());
    let attitude = DQuat::from_euler(
        EulerRot::ZYX,
        heading_on_sphere(&place, view.heading_true_deg),
        view.pitch_deg.to_radians(),
        view.bank_deg.to_radians(),
    );
    CameraPoseEcef {
        position_ecef: geodetic_to_ecef(&place),
        orientation: north_east_down * attitude * DQuat::from_mat3(&BODY_FROM_CAMERA),
    }
}

/// How far the sea's horizon is from `height_m` above it.
fn horizon_distance_m(height_m: f64) -> f64 {
    let height = height_m.max(0.0);
    (height * (2.0 * RenderBody::EARTH.radius_meters + height)).sqrt()
}
