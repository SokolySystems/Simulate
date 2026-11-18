//! Synthetic C-172 zoom-16 corridor builder and flight recorder for oblique
//! VMC/IMC/spoof/RNP closed-loop tests.

#![cfg(test)]

use std::sync::Arc;

use image::{DynamicImage, GrayImage, ImageFormat, Luma, Rgb, RgbImage};
use navigate_camera::{
    ApertureSpec, ArticulatedMount, CameraMount, CameraRig, DoubleSphere, Equirectangular,
    GimbalState, Intrinsics, ProjectionModel, Shutter, SpectralBand,
};
use navigate_contract::SourceId;
use navigate_data::{
    Accuracy, DEFAULT_CORRELATION_ZOOM, Descriptor, DirectoryStore, Encoding, GeoidModel,
    HorizontalDatum, LayerKey, LayerKind, LayerSpec, PackageWriter, Revision, SourceKey,
    TileAddress, VerticalDatum,
};
use navigate_fusion::FogmBias;
use navigate_onboard::{ErrorBudget, SensorKind, SensorSpec, SensorSuite};
use sim_navigate::NavMeans;
use sim_navigate::trial::{
    CameraBand, CameraMountSpec, GeoidChoice, ImuGradeName, MapsSpec, OnboardMapSpec, PackageRef,
    RadiometrySpec, RecordedTrial, TerrainCameraSpec, TrialRequest, record_trial_blocking,
};

#[path = "../trial_support/requests.rs"]
pub mod requests;

pub const START_LAT_DEG: f64 = 39.0;
pub const START_LON_DEG: f64 = -75.60;
pub const ROUTE_LEN_DEG: f64 = 0.14;
pub const ALTITUDE_M: f64 = 900.0;
pub const GROUND_M: f64 = 10.0;
pub const ZOOM: u32 = 16;

pub const IMU_ID: SourceId = SourceId::new(90);
pub const GNSS_ID: SourceId = SourceId::new(91);
pub const BARO_ID: SourceId = SourceId::new(93);
pub const CAM_ID: SourceId = SourceId::new(95);
pub const DME_A_ID: SourceId = SourceId::new(96);
pub const DME_B_ID: SourceId = SourceId::new(97);
pub const VO_ID: SourceId = SourceId::new(98);

pub struct CorridorWorld {
    pub _dir: tempfile::TempDir,
    pub store: Arc<DirectoryStore>,
    pub package: PackageRef,
}

fn png(image: DynamicImage) -> Vec<u8> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    image.write_to(&mut bytes, ImageFormat::Png).unwrap();
    bytes.into_inner()
}

fn hash_cell(x: i64, y: i64, salt: u64) -> f64 {
    let mut h = (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        ^ salt;
    h ^= h >> 31;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 29;
    (h & 0xFF) as f64
}

fn value_noise(gx: f64, gy: f64, cell: f64, salt: u64) -> f64 {
    let (u, v) = (gx / cell, gy / cell);
    let (x0, y0) = (u.floor(), v.floor());
    let (fx, fy) = (u - x0, v - y0);
    let at = |dx: f64, dy: f64| hash_cell((x0 + dx) as i64, (y0 + dy) as i64, salt);
    let top = at(0.0, 0.0) * (1.0 - fx) + at(1.0, 0.0) * fx;
    let bottom = at(0.0, 1.0) * (1.0 - fx) + at(1.0, 1.0) * fx;
    top * (1.0 - fy) + bottom * fy
}

fn luma_at(tile_x: u32, tile_y: u32, px: u32, py: u32) -> u8 {
    let gx = f64::from(tile_x) * 256.0 + f64::from(px);
    let gy = f64::from(tile_y) * 256.0 + f64::from(py);
    let v = 0.55 * value_noise(gx, gy, 24.0, 1)
        + 0.30 * value_noise(gx, gy, 8.0, 2)
        + 0.15 * value_noise(gx, gy, 3.0, 3);
    v.round().clamp(5.0, 245.0) as u8
}

fn make_layer(kind: LayerKind, encoding: Encoding) -> LayerSpec {
    LayerSpec {
        key: LayerKey {
            kind,
            source: SourceKey::Synthetic,
        },
        revision: Revision::Unversioned,
        horizontal_datum: HorizontalDatum::Wgs84,
        vertical_datum: (kind == LayerKind::Elevation).then_some(VerticalDatum::Orthometric {
            geoid: GeoidModel::Egm96,
        }),
        encoding,
        tile_pixels: 256,
        accuracy: Accuracy::unknown(),
        correlation_zoom: DEFAULT_CORRELATION_ZOOM,
    }
}

pub fn build_corridor_world() -> CorridorWorld {
    let dir = tempfile::tempdir().unwrap();
    let mut writer = PackageWriter::new();
    let img = make_layer(LayerKind::Imagery, Encoding::Png);
    let ele = make_layer(LayerKind::Elevation, Encoding::TerrariumPng);
    writer.add_layer(img).unwrap();
    writer.add_layer(ele).unwrap();
    let mut store = DirectoryStore::new(dir.path().to_path_buf());
    let west = TileAddress::containing([START_LAT_DEG, START_LON_DEG], ZOOM).unwrap();
    let east = TileAddress::containing([START_LAT_DEG, START_LON_DEG + ROUTE_LEN_DEG + 0.04], ZOOM)
        .unwrap();
    let enc = GROUND_M + 32_768.0;
    let flat_bytes = png(DynamicImage::ImageRgb8(RgbImage::from_pixel(
        256,
        256,
        Rgb([(enc / 256.0).floor() as u8, (enc % 256.0) as u8, 0]),
    )));
    for x in (west.x - 2)..=(east.x + 3) {
        for y in (west.y - 4)..=(west.y + 4) {
            let addr = TileAddress::new(ZOOM, x, y).unwrap();
            let tile = GrayImage::from_fn(256, 256, |px, py| Luma([luma_at(x, y, px, py)]));
            let img_bytes = png(DynamicImage::ImageLuma8(tile));
            pollster::block_on(writer.add_tile(&mut store, img.key, addr, &img_bytes)).unwrap();
            pollster::block_on(writer.add_tile(&mut store, ele.key, addr, &flat_bytes)).unwrap();
        }
    }
    let id = pollster::block_on(writer.seal(&mut store, &Descriptor::default())).unwrap();
    CorridorWorld {
        store: Arc::new(store),
        package: PackageRef {
            store: dir.path().display().to_string(),
            package: id.to_string(),
        },
        _dir: dir,
    }
}

pub fn build_request(world: &CorridorWorld, fx_px: f64, pitch_deg: f64) -> TrialRequest {
    use NavMeans::{Barometric, DeadReckoning, Gnss, Visual};
    let waypoints = vec![
        requests::waypoint("C0", START_LAT_DEG, START_LON_DEG + 0.005, ALTITUDE_M),
        requests::waypoint(
            "C1",
            START_LAT_DEG,
            START_LON_DEG + ROUTE_LEN_DEG - 0.005,
            ALTITUDE_M,
        ),
    ];
    let sets = vec![requests::set(
        "c172-visual",
        &[DeadReckoning, Barometric, Gnss, Visual],
    )];
    let mut req = requests::request(waypoints, ImuGradeName::Tactical, sets);
    req.epoch_utc = requests::NOON_UTC.into();
    req.terrain_camera = Some(TerrainCameraSpec {
        band: CameraBand::Visible,
        width: 160,
        height: 120,
        fx_px: Some(fx_px),
        horizontal_fov_deg: None,
        fy_px: None,
        cx_px: Some(79.5),
        cy_px: Some(59.5),
        mount: CameraMountSpec {
            offset_body_m: [0.0, 0.0, 0.0],
            roll_deg: 0.0,
            pitch_deg,
            yaw_deg: 0.0,
        },
        period_s: 1.0,
        exposure_s: 0.004,
        radiometry: RadiometrySpec::default(),
        min_sun_elevation_deg: 5.0,
    });
    req.maps = Some(MapsSpec {
        onboard: OnboardMapSpec {
            store: world.package.store.clone(),
            package: world.package.package.clone(),
            assumed_accuracy: Some(sim_navigate::trial::AssumedAccuracy {
                horizontal_m: 3.0,
                vertical_m: 8.0,
            }),
            max_match_pixels: None,
        },
        world: world.package.clone(),
        geoid: Some(GeoidChoice::World),
    });
    req.seeds.terrain_camera = Some(17);
    req.alignment.position_sigma_m = 4.0;
    req
}

pub fn record_oblique_and_drifted(
    world: &CorridorWorld,
    pitch_deg: f64,
    focal_scale: f64,
) -> (TrialRequest, RecordedTrial, RecordedTrial) {
    let req_nom = build_request(world, 120.0, pitch_deg);
    let mut req_true = build_request(world, 120.0 * focal_scale, pitch_deg);
    req_true.terrain_camera.as_mut().unwrap().fy_px = Some(120.0 * focal_scale);
    let rec_nom = record_trial_blocking(&req_nom).unwrap();
    let rec_drift = record_trial_blocking(&req_true).unwrap();
    (req_nom, rec_nom, rec_drift)
}

fn camera_sensor_spec(req: &TrialRequest) -> SensorSpec {
    let cam = req.terrain_camera.unwrap();
    let intr = cam.intrinsics();
    SensorSpec {
        id: CAM_ID,
        kind: SensorKind::TerrainCamera,
        imager: Some(navigate_camera::ImagerModel::pinhole(Intrinsics {
            width: cam.width,
            height: cam.height,
            fx: intr.fx,
            fy: intr.fy,
            cx: intr.cx,
            cy: intr.cy,
        })),
        mount: Some(CameraMount::rotated_forward(
            cam.mount.roll_deg.to_radians(),
            cam.mount.pitch_deg.to_radians(),
            cam.mount.yaw_deg.to_radians(),
        )),
        rate_hz: 1.0,
        budget: ErrorBudget::TerrainCamera {
            calibration_sigma_rad: 2e-4,
        },
    }
}

fn obs_spec(id: SourceId) -> SensorSpec {
    SensorSpec {
        id,
        kind: SensorKind::ObservationSource,
        imager: None,
        mount: None,
        rate_hz: 1.0,
        budget: ErrorBudget::Declared,
    }
}

pub fn onboard_suite(
    req: &TrialRequest,
    with_baro: bool,
    with_cam: bool,
    with_dme: bool,
    with_vo: bool,
    unaided_v_sigma_m: Option<f64>,
) -> SensorSuite {
    let imu = sim_navigate::inertial_config(&req.imu_grade.grade().spec());
    let gnss_correlated =
        unaided_v_sigma_m
            .is_none()
            .then_some(navigate_onboard::GnssCorrelatedError {
                tau_s: 60.0,
                horizontal_sigma_m: 1.5,
                vertical_sigma_m: 2.0,
            });
    let mut specs = vec![
        SensorSpec {
            id: IMU_ID,
            kind: SensorKind::Imu,
            imager: None,
            mount: None,
            rate_hz: 120.0,
            budget: ErrorBudget::Imu {
                accel_noise_mps2_sqrt_hz: imu.accel_noise_sigma_mps2_sqrt_hz,
                gyro_noise_rad_s_sqrt_hz: imu.gyro_noise_sigma_rad_s_sqrt_hz,
                accel_bias: imu.accel_bias,
                gyro_bias: imu.gyro_bias,
            },
        },
        SensorSpec {
            id: GNSS_ID,
            kind: SensorKind::Gnss,
            imager: None,
            mount: None,
            rate_hz: req.gnss.rate_hz,
            budget: ErrorBudget::Gnss {
                horizontal_sigma_m: 3.0,
                vertical_sigma_m: unaided_v_sigma_m.unwrap_or(5.0),
                velocity_sigma_m_s: 0.1,
                correlated: gnss_correlated,
            },
        },
    ];
    if with_baro {
        specs.push(SensorSpec {
            id: BARO_ID,
            kind: SensorKind::Barometer,
            imager: None,
            mount: None,
            rate_hz: 10.0,
            budget: ErrorBudget::Barometer {
                white_sigma_m: 1.2,
                bias: FogmBias::new(3_600.0, 1.0),
            },
        });
    }
    if with_cam {
        specs.push(camera_sensor_spec(req));
    }
    if with_dme {
        specs.push(obs_spec(DME_A_ID));
        specs.push(obs_spec(DME_B_ID));
    }
    if with_vo {
        specs.push(obs_spec(VO_ID));
    }
    SensorSuite::new(specs).unwrap()
}

fn build_two_head_rig() -> CameraRig<2> {
    let ds = DoubleSphere {
        width: 800,
        height: 800,
        fx: 175.0,
        fy: 175.0,
        cx: 400.0,
        cy: 400.0,
        xi: -0.25,
        alpha: 0.62,
    };
    let eq = Equirectangular::full_sphere(1024, 512).unwrap();
    let mut rig: CameraRig<2> = CameraRig::new();
    let m0 = ArticulatedMount::Fixed(CameraMount::rotated_forward(
        0.0,
        -25.0_f64.to_radians(),
        0.0,
    ));
    let m1 = ArticulatedMount::Gimbal {
        base_on_body: CameraMount::nadir().with_lever_arm(nalgebra::Vector3::new(0.15, 0.0, 0.12)),
        head_on_gimbal: CameraMount::forward(),
    };
    for (id, projection, mount, band, dt_s) in [
        (
            0,
            ProjectionModel::DoubleSphere(ds),
            m0,
            SpectralBand::Visible,
            0.0,
        ),
        (
            1,
            ProjectionModel::Equirectangular(eq),
            m1,
            SpectralBand::LongWaveInfrared,
            0.0005,
        ),
    ] {
        rig.push(ApertureSpec {
            id,
            projection,
            mount,
            band,
            shutter: Shutter::Global,
            calibration_sigma_rad: 0.001,
            time_offset_sigma_s: dt_s,
        })
        .unwrap();
    }
    rig
}

pub fn verify_multi_aperture_rig() {
    let rig = build_two_head_rig();
    let gimbal = GimbalState {
        yaw_rad: 0.1,
        pitch_rad: -0.35,
        roll_rad: 0.0,
        encoder_sigma_rad: [0.001, 0.001, 0.002],
    };
    let r = rig
        .ray_in_body(
            0,
            &nalgebra::Vector2::new(720.0, 400.0),
            [0.5, 0.5],
            None,
            None,
        )
        .unwrap();
    assert!((r.unit_body.norm() - 1.0).abs() < 1e-12);
    let r_left = rig
        .ray_in_body(
            0,
            &nalgebra::Vector2::new(80.0, 400.0),
            [0.5, 0.5],
            None,
            None,
        )
        .unwrap();
    let off = r
        .unit_body
        .dot(&r_left.unit_body)
        .clamp(-1.0, 1.0)
        .acos()
        .to_degrees();
    assert!(
        off > 175.0,
        "expected wide-FOV ray span > 175 deg, got {off:.1}"
    );
    let lwir = rig
        .ray_in_body(
            1,
            &nalgebra::Vector2::new(512.0, 256.0),
            [0.5, 0.5],
            Some(&gimbal),
            Some([0.05, 0.0, 0.0]),
        )
        .unwrap();
    assert!((lwir.unit_body.norm() - 1.0).abs() < 1e-12);
}
