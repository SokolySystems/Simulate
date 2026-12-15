//! Deterministic tileable 3D Perlin-Worley / Worley noise and 2D cloud weather/curl
//! texture generation, uploaded once at GPU initialization for zero-stall cloud rendering.

use wgpu::util::DeviceExt;

use super::RegionalWeatherMap;

mod dimensions;
#[cfg(any(target_arch = "wasm32", test))]
mod synthesis;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;

use dimensions::{BASE_NOISE_SIZE, DETAIL_NOISE_SIZE, WEATHER_TEX_SIZE};
use std::borrow::Cow;

// Native builds trade a fixed asset for the first frame's CPU cost. Keep
// the web download small by synthesizing the same fields in the browser.
fn base_field() -> Cow<'static, [u8]> {
    #[cfg(not(target_arch = "wasm32"))]
    return Cow::Borrowed(include_bytes!(concat!(env!("OUT_DIR"), "/base.rgba")));

    #[cfg(target_arch = "wasm32")]
    return Cow::Owned(synthesis::generate_base_3d_rgba8(BASE_NOISE_SIZE));
}

fn detail_field() -> Cow<'static, [u8]> {
    #[cfg(not(target_arch = "wasm32"))]
    return Cow::Borrowed(include_bytes!(concat!(env!("OUT_DIR"), "/detail.rgba")));

    #[cfg(target_arch = "wasm32")]
    return Cow::Owned(synthesis::generate_detail_3d_rgba8(DETAIL_NOISE_SIZE));
}

fn default_weather() -> Cow<'static, [u8]> {
    #[cfg(not(target_arch = "wasm32"))]
    return Cow::Borrowed(include_bytes!(concat!(env!("OUT_DIR"), "/weather.rgba")));

    #[cfg(target_arch = "wasm32")]
    return Cow::Owned(synthesis::generate_weather_2d_rgba8(WEATHER_TEX_SIZE));
}

/// Static shared cloud noise & weather textures bound by sky, terrain, water, and cloud passes.
pub(crate) struct CloudNoiseTextures {
    pub(crate) base_3d: wgpu::Texture,
    pub(crate) base_3d_view: wgpu::TextureView,
    pub(crate) detail_3d: wgpu::Texture,
    pub(crate) detail_3d_view: wgpu::TextureView,
    pub(crate) weather_2d: wgpu::Texture,
    pub(crate) weather_2d_view: wgpu::TextureView,
}

impl Drop for CloudNoiseTextures {
    fn drop(&mut self) {
        self.base_3d.destroy();
        self.detail_3d.destroy();
        self.weather_2d.destroy();
    }
}

impl CloudNoiseTextures {
    /// Uploads the 3D base/detail cloud noise volumes and 2D weather map.
    pub(crate) fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let base_bytes = base_field();
        let detail_bytes = detail_field();
        let weather_bytes = default_weather();

        let base_3d =
            create_3d_texture(device, queue, "cloud base 3d", BASE_NOISE_SIZE, &base_bytes);
        let detail_3d = create_3d_texture(
            device,
            queue,
            "cloud detail 3d",
            DETAIL_NOISE_SIZE,
            &detail_bytes,
        );
        let weather_2d = device.create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("cloud weather 2d"),
                size: wgpu::Extent3d {
                    width: WEATHER_TEX_SIZE,
                    height: WEATHER_TEX_SIZE,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &weather_bytes,
        );
        let base_3d_view = base_3d.create_view(&wgpu::TextureViewDescriptor::default());
        let detail_3d_view = detail_3d.create_view(&wgpu::TextureViewDescriptor::default());
        let weather_2d_view = weather_2d.create_view(&wgpu::TextureViewDescriptor::default());
        Self {
            base_3d,
            base_3d_view,
            detail_3d,
            detail_3d_view,
            weather_2d,
            weather_2d_view,
        }
    }

    /// Generations are local to a region. Two rigs, or switching through
    /// clear weather, can yield the same revision for different cloud maps.
    pub(super) fn sync_weather(
        &self,
        queue: &wgpu::Queue,
        current: Option<&RegionalWeatherMap>,
        uploaded: &mut Option<RegionalWeatherMap>,
    ) -> bool {
        match (current, uploaded.as_ref()) {
            (Some(map), Some(old))
                if map.generation == old.generation
                    && std::sync::Arc::ptr_eq(&map.rgba8_256, &old.rgba8_256) =>
            {
                return false;
            }
            (Some(map), _) => self.upload_weather_2d(queue, &map.rgba8_256),
            (None, Some(_)) => self.reset_default_weather_2d(queue),
            (None, None) => return false,
        }
        *uploaded = current.cloned();
        true
    }

    /// Uploads a custom `256x256` RGBA8 regional weather/NEXRAD texture to `weather_2d`.
    pub(crate) fn upload_weather_2d(&self, queue: &wgpu::Queue, rgba8: &[u8]) {
        let expected = (WEATHER_TEX_SIZE * WEATHER_TEX_SIZE * 4) as usize;
        if rgba8.len() != expected {
            return;
        }
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.weather_2d,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            rgba8,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(WEATHER_TEX_SIZE * 4),
                rows_per_image: Some(WEATHER_TEX_SIZE),
            },
            wgpu::Extent3d {
                width: WEATHER_TEX_SIZE,
                height: WEATHER_TEX_SIZE,
                depth_or_array_layers: 1,
            },
        );
    }

    /// Restores the default procedural 2D cloud & precipitation texture into `weather_2d`.
    pub(crate) fn reset_default_weather_2d(&self, queue: &wgpu::Queue) {
        let default_bytes = default_weather();
        self.upload_weather_2d(queue, &default_bytes);
    }
}

fn create_3d_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    label: &str,
    size: u32,
    bytes: &[u8],
) -> wgpu::Texture {
    device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: size,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        bytes,
    )
}
