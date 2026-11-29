//! Headless `HangarPreviewPass` OpenUSD screenshot verification for upgraded post-SM4 `HST`
//! (open/closed aperture door, high-detail STS-125 `SCM`) and mated `Raketa + HST`.

use std::error::Error;
use std::f64::consts::{PI, TAU};
use std::path::{Path, PathBuf};

use image::ImageFormat;
use openusd::ar::AssetBuffer;
use sim_core::AirframeArticulation;
use sim_maplibre::{HangarOrbit, HangarPreviewPass, UsdAircraftAsset};

const SHOT_SIZE: [u32; 2] = [1280, 800];
const HST_USDA_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../vehicles/hst/assets/hst_sm4.usda"
);
const RAKETA_USD_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../vehicles/raketa/assets/retro_rocket_v4.usd"
);

fn try_device() -> Option<(wgpu::Device, wgpu::Queue)> {
    pollster::block_on(async {
        let instance = wgpu::Instance::default();
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions::default())
            .await
            .ok()?;
        adapter
            .request_device(&wgpu::DeviceDescriptor::default())
            .await
            .ok()
    })
}

fn read_rgba(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
) -> Result<Vec<u8>, Box<dyn Error>> {
    let size = texture.size();
    let row = size.width * 4;
    let padded =
        row.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let staging = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("hst visual readback"),
        size: u64::from(padded * size.height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &staging,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: None,
            },
        },
        size,
    );
    queue.submit([encoder.finish()]);
    staging.map_async(wgpu::MapMode::Read, .., |_| {});
    device.poll(wgpu::PollType::wait_indefinitely())?;
    let raw = staging.get_mapped_range(..)?.to_vec();
    Ok(raw
        .chunks(padded as usize)
        .take(size.height as usize)
        .flat_map(|r| {
            r.get(..row as usize)
                .map_or_else(Vec::new, |slice| slice.to_vec())
        })
        .collect())
}

fn render_shot(
    pass: &mut HangarPreviewPass,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    orbit: &HangarOrbit,
) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut encoder = device.create_command_encoder(&Default::default());
    let art = AirframeArticulation::default();
    pass.render(device, queue, &mut encoder, &art, orbit)?;
    queue.submit([encoder.finish()]);
    read_rgba(device, queue, pass.texture())
}

fn save_png(path: &Path, size: [u32; 2], rgba: &[u8]) -> Result<(), Box<dyn Error>> {
    image::save_buffer_with_format(
        path,
        rgba,
        size[0],
        size[1],
        image::ColorType::Rgba8,
        ImageFormat::Png,
    )?;
    Ok(())
}

fn backdrop_diff_pct(backdrop: &[u8], frame: &[u8]) -> usize {
    let total = (SHOT_SIZE[0] * SHOT_SIZE[1]) as usize;
    let changed = backdrop
        .as_chunks::<4>()
        .0
        .iter()
        .zip(frame.as_chunks::<4>().0.iter())
        .filter(|(a, b)| {
            a.iter()
                .take(3)
                .zip(b.iter().take(3))
                .any(|(x, y)| x.abs_diff(*y) > 4)
        })
        .count();
    (changed * 100) / total.max(1)
}

fn build_open_door_hst_asset(hst_bytes: Vec<u8>) -> Result<UsdAircraftAsset, Box<dyn Error>> {
    // Rotate /HST/ApertureDoor +85 deg about its +Z rim hinge so OTA baffle & mirrors are visible.
    let wrapper = r#"#usda 1.0
(
    defaultPrim = "HST"
    metersPerUnit = 1
    upAxis = "Y"
)

def Xform "HST" (
    references = @hst_sm4.usda@
)
{
    over "ApertureDoor"
    {
        float xformOp:rotateX:angle = 85
    }
}
"#;
    Ok(UsdAircraftAsset::from_usd_layers_owned(
        "hst_open_door.usda",
        [
            (
                "hst_open_door.usda".to_owned(),
                AssetBuffer::from(wrapper.as_bytes().to_vec()),
            ),
            ("hst_sm4.usda".to_owned(), AssetBuffer::from(hst_bytes)),
        ],
    )?)
}

fn build_mated_stack_asset(
    hst_bytes: Vec<u8>,
    raketa_bytes: Vec<u8>,
) -> Result<UsdAircraftAsset, Box<dyn Error>> {
    // Open Raketa's conformal nosecone (-100 deg / -80 deg) and mate /Rocket/APAS95Reference
    // (y = +7.56967 m) flush against /HST/SCM/DockingReference (y = 0).
    let wrapper = r#"#usda 1.0
(
    defaultPrim = "MatedStack"
    metersPerUnit = 1
    upAxis = "Y"
)

def Xform "MatedStack"
{
    def Xform "HST" (
        references = @hst_sm4.usda@
    )
    {
    }

    def Xform "Rocket" (
        references = @retro_rocket_v4.usd@
    )
    {
        double3 xformOp:translate = (0, -7.569673864667256, 0)
        uniform token[] xformOpOrder = ["xformOp:translate"]

        over "Head"
        {
            over "Conformal"
            {
                over "Carrier"
                {
                    float xformOp:rotateX:angle = -100
                    over "Wrist"
                    {
                        float xformOp:rotateX:angle = -80
                    }
                }
            }
        }
    }
}
"#;
    Ok(UsdAircraftAsset::from_usd_layers_owned(
        "mated_stack.usda",
        [
            (
                "mated_stack.usda".to_owned(),
                AssetBuffer::from(wrapper.as_bytes().to_vec()),
            ),
            ("hst_sm4.usda".to_owned(), AssetBuffer::from(hst_bytes)),
            (
                "retro_rocket_v4.usd".to_owned(),
                AssetBuffer::from(raketa_bytes),
            ),
        ],
    )?)
}

fn render_and_check(
    pass: &mut HangarPreviewPass,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    backdrop: &[u8],
    dump_dir: Option<&Path>,
    spec: (&str, f64, f64, f64),
) -> Result<(), Box<dyn Error>> {
    let (filename, azimuth_rad, elevation_rad, zoom) = spec;
    let orbit = HangarOrbit {
        azimuth_rad,
        elevation_rad,
        zoom,
        auto_rotate: false,
    };
    let rgba = render_shot(pass, device, queue, &orbit)?;
    let pct = backdrop_diff_pct(backdrop, &rgba);
    assert!(pct >= 4, "{filename} covered only {pct}% of frame");
    if let Some(dir) = dump_dir {
        save_png(&dir.join(filename), SHOT_SIZE, &rgba)?;
    }
    Ok(())
}

#[test]
fn hst_and_mated_stack_visual_verification() -> Result<(), Box<dyn Error>> {
    let Some((device, queue)) = try_device() else {
        return Ok(());
    };
    let hst_bytes = std::fs::read(HST_USDA_PATH)?;
    let raketa_bytes = std::fs::read(RAKETA_USD_PATH)?;
    let hst_closed = UsdAircraftAsset::from_usd_bytes("hst_sm4.usda", hst_bytes.clone())?;
    let hst_open = build_open_door_hst_asset(hst_bytes.clone())?;
    let stack_asset = build_mated_stack_asset(hst_bytes, raketa_bytes)?;

    let mut pass = HangarPreviewPass::new(&device, SHOT_SIZE)?;
    let backdrop = render_shot(
        &mut pass,
        &device,
        &queue,
        &HangarOrbit {
            auto_rotate: false,
            ..HangarOrbit::default()
        },
    )?;

    let dump_dir = std::env::var_os("HST_VISUAL_DUMP_DIR").map(PathBuf::from);
    if let Some(dir) = &dump_dir {
        std::fs::create_dir_all(dir)?;
    }

    pass.set_asset(&device, &queue, &hst_open)?;
    render_and_check(
        &mut pass,
        &device,
        &queue,
        &backdrop,
        dump_dir.as_deref(),
        ("hst_v2_front_three_quarter.png", TAU - 0.68, 0.32, 1.08),
    )?;

    pass.set_asset(&device, &queue, &hst_closed)?;
    for spec in [
        ("hst_v2_aft_three_quarter.png", PI - 0.62, 0.28, 1.15),
        ("hst_v2_scm_closeup.png", PI + 0.44, 0.16, 1.50),
        ("hst_v2_top_plan.png", 0.0, 1.25, 1.05),
    ] {
        render_and_check(
            &mut pass,
            &device,
            &queue,
            &backdrop,
            dump_dir.as_deref(),
            spec,
        )?;
    }

    pass.set_asset(&device, &queue, &stack_asset)?;
    render_and_check(
        &mut pass,
        &device,
        &queue,
        &backdrop,
        dump_dir.as_deref(),
        ("hst_v2_raketa_mated.png", 1.12, 0.22, 1.05),
    )?;
    Ok(())
}
