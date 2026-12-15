use super::*;
use crate::{
    CockpitDeviceTier, HybridTileLoader, SceneryEndpoints, SharedMapRuntime, TruthSceneConfig,
    TruthSceneFrame, TruthSceneMap, UsdAircraftAsset, conformal_stamp_from_vehicle,
    symmetric_frustum,
    tests::{gpu::try_host_gpu, sample_vehicle_at},
    truth_real_world_style,
};
use glam::{DQuat, DVec3, EulerRot};
use maplibre::{io::source_client::HttpClient, render::host_gpu::HostGpu};
use sim_core::{CameraMount, SimInstant};
use sim_scenery::{CatalogScenery, ImageryRaster, TerrariumTile, TileId};
use std::{path::PathBuf, time::Duration};

#[test]
fn no_subscription_keeps_local_addresses_off_http() {
    let loader = HybridTileLoader::new(None, None);
    let url = format!("{PREFIX}private/buildings.pmtiles");
    let range = ByteRange {
        offset: 0,
        length: 127,
    };
    assert!(
        pollster::block_on(loader.fetch(&url))
            .unwrap_err()
            .is_not_found()
    );
    assert!(
        pollster::block_on(loader.fetch_range(&url, range))
            .unwrap_err()
            .is_not_found()
    );
}

type Slots = [Vec<u8>; 3];

fn render(gpu: &HostGpu, buildings: Option<EarthBuildings>) -> [Slots; 3] {
    let mut scenery = CatalogScenery::new();
    let tile = TileId {
        zoom: 0,
        x: 0,
        y: 0,
    };
    let dem = TerrariumTile::from_heights(16, 16, vec![0.; 256]).unwrap();
    let ortho = ImageryRaster::new(16, 16, vec![120; 1024]).unwrap();
    scenery.insert_elevation(tile, dem).unwrap();
    scenery.insert_imagery(tile, ortho).unwrap();
    let mut style = truth_real_world_style(&SceneryEndpoints::catalog(0, 0)).unwrap();
    if let Some(layer) = &buildings {
        layer.apply(&mut style).unwrap();
    }
    let loader = HybridTileLoader::new(Some(Arc::new(scenery.clone())), None)
        .with_earth_buildings(buildings);
    let runtime = SharedMapRuntime::new(
        gpu.clone(),
        CockpitDeviceTier::Desktop,
        wgpu::TextureFormat::Rgba8Unorm,
        Some(loader.into_shared_loader()),
    )
    .unwrap();
    let mut truth = TruthSceneMap::new(
        &runtime,
        style,
        TruthSceneConfig {
            otw_size: [640, 360],
            sensor_size: [320, 180],
            otw_depth_readout: true,
            stereo_otw: false,
            request_overscan: 1.22,
        },
        Arc::new(UsdAircraftAsset::embedded_c172().unwrap()),
    )
    .unwrap();
    truth.supply_dem_synchronously(&scenery).unwrap();
    truth.supply_ortho_synchronously(&scenery).unwrap();
    truth.set_atmosphere(false);
    draw(gpu, truth)
}

fn draw(gpu: &HostGpu, mut truth: TruthSceneMap) -> [Slots; 3] {
    let aux = truth.register_virtual_camera(320, 180, true).unwrap();
    let pose = DQuat::from_euler(
        EulerRot::ZYX,
        29.8_f64.to_radians(),
        (-34_f64).to_radians(),
        0.,
    );
    let vehicle = sample_vehicle_at(40.746, -73.994, 365., pose);
    let stamp = conformal_stamp_from_vehicle(
        SimInstant::START,
        &vehicle,
        &CameraMount::forward_nose(DVec3::ZERO),
        DVec3::ZERO,
        symmetric_frustum(1., 640, 360, 0.5, 250000.).unwrap(),
        0.,
    )
    .unwrap();
    let sun = DVec3::new(0.2, -0.8, 0.65).normalize();
    [(0, sun), (60, -sun), (120, sun)].map(|(start, dir)| {
        truth.set_sun_direction_ecef(dir).unwrap();
        for i in start..start + 60 {
            truth
                .render_frame(TruthSceneFrame {
                    timestamp: Duration::from_millis(i * 17),
                    otw_stamp: Some(stamp),
                    stereo_right_stamp: None,
                    sensor_stamp: Some(stamp),
                    extra_camera_slots: &[(aux, stamp)],
                    entities: &[],
                    aircraft: &[],
                    ownship_camera_roles: &[],
                    polar_runway: None,
                })
                .unwrap();
            gpu.device
                .poll(wgpu::PollType::wait_indefinitely())
                .unwrap();
        }
        [truth.otw_slot(), truth.sensor_slot(), aux].map(|id| truth.read_slot_rgba(id).unwrap())
    })
}

fn changed(before: &[u8], after: &[u8]) -> usize {
    assert_eq!(before.len(), after.len());
    before
        .as_chunks::<4>()
        .0
        .iter()
        .zip(after.as_chunks::<4>().0)
        .filter(|(a, b)| a != b)
        .count()
}

#[test]
#[ignore = "requires a signed NYC Midtown simulate subscription and real GPU"]
fn signed_midtown_only_changes_the_window() {
    let root = PathBuf::from(std::env::var_os("SIMULATE_EARTH3D_ROOT").unwrap());
    let trust = PathBuf::from(std::env::var_os("SIMULATE_EARTH3D_TRUST").unwrap());
    let layer = EarthBuildings::open_blocking(&root, &trust, "nyc-midtown").unwrap();
    assert!(!layer.attribution().is_empty());
    let loader = HybridTileLoader::new(None, None).with_earth_buildings(Some(layer.clone()));
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let range = ByteRange {
        offset: 0,
        length: 127,
    };
    let header = rt.block_on(loader.fetch_range(&layer.url, range)).unwrap();
    assert!(header.starts_with(b"PMTiles\x03"));
    for (url, r) in [
        (format!("{}?x", layer.url), range),
        (
            layer.url.clone(),
            ByteRange {
                offset: 0,
                length: MAX_RANGE + 1,
            },
        ),
        (
            layer.url.clone(),
            ByteRange {
                offset: u64::MAX,
                length: 1,
            },
        ),
    ] {
        assert!(
            rt.block_on(loader.fetch_range(&url, r))
                .unwrap_err()
                .is_not_found()
        );
    }
    assert!(layer.windows && layer.curbs);
    let gpu = try_host_gpu().unwrap();
    let base = render(&gpu, None);
    let local = render(&gpu, Some(layer));
    if let Some(dir) = std::env::var_os("SIMULATE_VISUAL_OUT_DIR") {
        for (name, rgba) in [
            ("base", &base[0][0]),
            ("midtown", &local[0][0]),
            ("base-night", &base[1][0]),
            ("midtown-night", &local[1][0]),
        ] {
            image::save_buffer(
                Path::new(&dir).join(format!("{name}.png")),
                rgba,
                640,
                360,
                image::ColorType::Rgba8,
            )
            .unwrap();
        }
    }
    verify_slots(&base, &local);
}

fn verify_slots(base: &[Slots; 3], local: &[Slots; 3]) {
    for (a, b) in base.iter().zip(local) {
        let delta = [0, 1, 2].map(|i| changed(&a[i], &b[i]));
        assert!(
            delta[0] > 1000,
            "window / sensor / auxiliary pixel changes {delta:?}"
        );
        assert_eq!(&delta[1..], &[0, 0]);
    }
    let windows = local[1][0]
        .as_chunks::<4>()
        .0
        .iter()
        .zip(local[0][0].as_chunks::<4>().0)
        .filter(|(night, day)| night[0].saturating_sub(day[0]) > 40)
        .count();
    assert!(
        windows > 100,
        "only {windows} brighter samples after nightfall"
    );
    assert_eq!(changed(&local[0][0], &local[2][0]), 0);
}

#[test]
fn translucent_layers_preserve_their_color_and_alpha() {
    let original =
        json!({"paint":{"fill-extrusion-opacity":0.65,"fill-extrusion-color":"#4090ff"}});
    let mut layer = original.as_object().unwrap().clone();
    assert!(!apply_opaque_windows(&mut layer));
    assert_eq!(Value::Object(layer), original);
}
