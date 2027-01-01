//! An airframe's textures on the GPU, one bind group per asset: the albedo,
//! normal and occlusion/roughness/metallic maps of its baked skin, the
//! display atlas and the optional cabin reflection field. An asset without a skin or an
//! atlas binds one-texel blanks in their place, so every part draws through
//! the same layout; only parts of the skin and display draw kinds sample them.

use maplibre::render::upload_queue::UploadQueue;
use wgpu::util::DeviceExt;

use crate::usd_aircraft::{DisplayAtlas, SkinFormat, SkinMap, SkinTextures, gloss};

/// Anisotropic taps for skin seen along a wing or boom, where texels are
/// foreshortened many times over.
const SKIN_ANISOTROPY: u16 = 16;
/// Anisotropic taps for a dial seen at a glancing angle.
const DISPLAY_ANISOTROPY: u16 = 8;
/// What every texture of an asset is for: it is filled once and sampled.
const TEXTURE_USAGE: wgpu::TextureUsages =
    wgpu::TextureUsages::TEXTURE_BINDING.union(wgpu::TextureUsages::COPY_DST);

/// An asset's textures once uploaded.
pub(crate) struct UploadedTextures {
    pub(crate) group: wgpu::BindGroup,
    /// The display atlas, when the asset has one.
    pub(crate) atlas: Option<wgpu::Texture>,
}

/// The bind-group layout, its samplers, and the blank textures bound for an
/// asset with neither skin nor atlas.
pub(crate) struct AssetTexturesGpu {
    pub(crate) layout: wgpu::BindGroupLayout,
    skin_sampler: wgpu::Sampler,
    display_sampler: wgpu::Sampler,
    pub(crate) blank: wgpu::BindGroup,
    blank_maps: [wgpu::Texture; 4],
    uploaded: Vec<wgpu::Texture>,
}

impl Drop for AssetTexturesGpu {
    fn drop(&mut self) {
        for texture in &self.uploaded {
            texture.destroy();
        }
        for texture in &self.blank_maps {
            texture.destroy();
        }
    }
}

impl AssetTexturesGpu {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("usd asset textures"),
            entries: &[
                texture_entry(0),
                texture_entry(1),
                texture_entry(2),
                sampler_entry(3),
                texture_entry(4),
                sampler_entry(5),
                texture_entry(6),
            ],
        });
        let skin_sampler = sampler(device, "usd skin", SKIN_ANISOTROPY);
        let display_sampler = sampler(device, "usd display atlas", DISPLAY_ANISOTROPY);
        // Never sampled by a part that draws from them, so wgpu's zeroed
        // contents serve.
        let blank = |format| device.create_texture(&descriptor((format, TEXTURE_USAGE), 1, 1, 1));
        let blank_maps = [
            blank(SkinFormat::Srgba8),
            blank(SkinFormat::Normal8),
            blank(SkinFormat::Rgba8),
            blank(SkinFormat::Srgba8),
        ];
        let [albedo, normal, orm, atlas] = &blank_maps;
        let blank = bind(
            device,
            &layout,
            [&skin_sampler, &display_sampler],
            [albedo, normal, orm, atlas, orm],
        );
        Self {
            layout,
            skin_sampler,
            display_sampler,
            blank,
            blank_maps,
            uploaded: Vec::new(),
        }
    }

    /// Uploads `skin` and `atlas`, each map with its mip chain, and binds
    /// them, with a blank where the asset has none; a skin map wider than the
    /// device allows starts at the first mip that fits.
    pub(crate) fn upload(
        &mut self,
        device: &wgpu::Device,
        queue: &impl TextureUpload,
        skin: Option<&SkinTextures>,
        atlas: Option<&DisplayAtlas>,
        reflections: Option<&gloss::Atlas>,
    ) -> UploadedTextures {
        let limit = device.limits().max_texture_dimension_2d;
        let skin = skin.map(|skin| {
            [&skin.albedo, &skin.normal, &skin.orm].map(|map| upload(device, queue, map, limit))
        });
        let atlas = atlas.map(|atlas| {
            // A live face is copied over its baked one, and its coarser levels are drawn.
            let usage = TEXTURE_USAGE | wgpu::TextureUsages::RENDER_ATTACHMENT;
            let kind = (SkinFormat::Srgba8, usage);
            upload_levels(device, queue, kind, atlas.size(), atlas.levels(), limit)
        });
        let [blank_albedo, blank_normal, blank_orm, blank_atlas] = &self.blank_maps;
        let [albedo, normal, orm] = skin
            .as_ref()
            .map_or([blank_albedo, blank_normal, blank_orm], |[a, n, o]| {
                [a, n, o]
            });
        let field = reflections.map(|data| {
            let desc = descriptor(
                (SkinFormat::Rgba8, TEXTURE_USAGE),
                gloss::WIDTH as u32,
                gloss::HEIGHT as u32,
                1,
            );
            queue.texture_with_data(device, &desc, data)
        });
        let group = bind(
            device,
            &self.layout,
            [&self.skin_sampler, &self.display_sampler],
            [
                albedo,
                normal,
                orm,
                atlas.as_ref().unwrap_or(blank_atlas),
                field.as_ref().unwrap_or(blank_orm),
            ],
        );
        if let Some(maps) = skin {
            self.uploaded.extend(maps);
        }
        self.uploaded.extend(atlas.clone());
        self.uploaded.extend(field);
        UploadedTextures { group, atlas }
    }
}

/// Bind the baked skin, the display atlas and the optional directional light field.
fn bind(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    [skin_sampler, display_sampler]: [&wgpu::Sampler; 2],
    textures: [&wgpu::Texture; 5],
) -> wgpu::BindGroup {
    let [albedo, normal, orm, atlas, field] =
        textures.map(|t| t.create_view(&wgpu::TextureViewDescriptor::default()));
    let texture = |binding, view| wgpu::BindGroupEntry {
        binding,
        resource: wgpu::BindingResource::TextureView(view),
    };
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("usd asset textures"),
        layout,
        entries: &[
            texture(0, &albedo),
            texture(1, &normal),
            texture(2, &orm),
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::Sampler(skin_sampler),
            },
            texture(4, &atlas),
            texture(6, &field),
            wgpu::BindGroupEntry {
                binding: 5,
                resource: wgpu::BindingResource::Sampler(display_sampler),
            },
        ],
    })
}

fn texture_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn sampler_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    }
}

fn sampler(device: &wgpu::Device, label: &str, anisotropy: u16) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some(label),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        anisotropy_clamp: anisotropy,
        ..Default::default()
    })
}

fn upload(
    device: &wgpu::Device,
    queue: &impl TextureUpload,
    map: &SkinMap,
    limit: u32,
) -> wgpu::Texture {
    let kind = (map.format(), TEXTURE_USAGE);
    upload_levels(device, queue, kind, map.size(), map.levels(), limit)
}

/// Uploads `levels` from the first one no wider or taller than `limit`.
fn upload_levels(
    device: &wgpu::Device,
    queue: &impl TextureUpload,
    kind: (SkinFormat, wgpu::TextureUsages),
    (width, height): (u32, u32),
    levels: &[Vec<u8>],
    limit: u32,
) -> wgpu::Texture {
    let skip = first_fitting_level(width, height, limit);
    let kept = levels.get(skip as usize..).unwrap_or(&[]);
    let bytes: Vec<u8> = kept.iter().flatten().copied().collect();
    let mips = u32::try_from(kept.len()).unwrap_or(1).max(1);
    let desc = descriptor(kind, (width >> skip).max(1), (height >> skip).max(1), mips);
    queue.texture_with_data(device, &desc, &bytes)
}

/// The finest mip level of a `width` x `height` map no side of which
/// exceeds `limit`.
pub(crate) fn first_fitting_level(width: u32, height: u32, limit: u32) -> u32 {
    let mut skip = 0_u32;
    while skip < 31 && (width >> skip).max(height >> skip) > limit.max(1) {
        skip = skip.wrapping_add(1);
    }
    skip
}

fn descriptor(
    (format, usage): (SkinFormat, wgpu::TextureUsages),
    width: u32,
    height: u32,
    mips: u32,
) -> wgpu::TextureDescriptor<'static> {
    wgpu::TextureDescriptor {
        label: Some("usd asset texture"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: mips,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: match format {
            SkinFormat::Srgba8 => wgpu::TextureFormat::Rgba8UnormSrgb,
            SkinFormat::Normal8 => wgpu::TextureFormat::Rg8Unorm,
            SkinFormat::Rgba8 => wgpu::TextureFormat::Rgba8Unorm,
        },
        usage,
        view_formats: &[],
    }
}

/// A queue a texture and its mip chain can be created through: the map
/// renderer's counting queue, or a plain one.
pub(crate) trait TextureUpload {
    /// A texture of `desc` holding `bytes`, levels finest first.
    fn texture_with_data(
        &self,
        device: &wgpu::Device,
        desc: &wgpu::TextureDescriptor<'_>,
        bytes: &[u8],
    ) -> wgpu::Texture;

    /// Replaces `size` texels of an RGBA8 texture's `mip` level from `at`.
    fn write_rows(
        &self,
        texture: &wgpu::Texture,
        mip: u32,
        at: [u32; 2],
        size: [u32; 2],
        rgba: &[u8],
    );

    /// The queue that commands go to, after what was written before them.
    fn queue(&self) -> &wgpu::Queue;
}

/// The copy target, layout and extent of a [`TextureUpload::write_rows`].
fn rows_copy(
    texture: &wgpu::Texture,
    mip_level: u32,
    [x, y]: [u32; 2],
    [width, height]: [u32; 2],
) -> (
    wgpu::TexelCopyTextureInfo<'_>,
    wgpu::TexelCopyBufferLayout,
    wgpu::Extent3d,
) {
    let target = wgpu::TexelCopyTextureInfo {
        mip_level,
        origin: wgpu::Origin3d { x, y, z: 0 },
        ..texture.as_image_copy()
    };
    let layout = wgpu::TexelCopyBufferLayout {
        offset: 0,
        bytes_per_row: Some(width * 4),
        rows_per_image: None,
    };
    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    (target, layout, size)
}

impl TextureUpload for UploadQueue {
    fn texture_with_data(
        &self,
        device: &wgpu::Device,
        desc: &wgpu::TextureDescriptor<'_>,
        bytes: &[u8],
    ) -> wgpu::Texture {
        self.create_texture_with_data(
            device,
            desc,
            wgpu::util::TextureDataOrder::LayerMajor,
            bytes,
        )
    }

    fn write_rows(
        &self,
        texture: &wgpu::Texture,
        mip: u32,
        at: [u32; 2],
        size: [u32; 2],
        rgba: &[u8],
    ) {
        let (target, layout, size) = rows_copy(texture, mip, at, size);
        self.write_texture(target, rgba, layout, size);
    }

    fn queue(&self) -> &wgpu::Queue {
        self.inner()
    }
}

impl TextureUpload for wgpu::Queue {
    fn texture_with_data(
        &self,
        device: &wgpu::Device,
        desc: &wgpu::TextureDescriptor<'_>,
        bytes: &[u8],
    ) -> wgpu::Texture {
        device.create_texture_with_data(self, desc, wgpu::util::TextureDataOrder::LayerMajor, bytes)
    }

    fn write_rows(
        &self,
        texture: &wgpu::Texture,
        mip: u32,
        at: [u32; 2],
        size: [u32; 2],
        rgba: &[u8],
    ) {
        let (target, layout, size) = rows_copy(texture, mip, at, size);
        self.write_texture(target, rgba, layout, size);
    }

    fn queue(&self) -> &wgpu::Queue {
        self
    }
}
