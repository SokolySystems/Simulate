//! One display unit's texture and the passes that fill it.

use sim_glass::{Faces, Rect, SHEETS, UnitFrame};
use sim_indicate::{PlacedScene, tessellate_placed_scenes_into};
use sim_render::{
    CompositorPass, CompositorTarget, OverlayQuad, VECTOR_COLOUR_FORMAT, VectorScenePass,
    VectorTarget, VectorVertex, ViewportRect,
};

use crate::GlassViewError;

/// A map the host's engine drew, by the name the frame asked for it with.
#[derive(Clone, Copy, Debug)]
pub struct MapPicture<'a> {
    /// The name of the [`sim_glass::MapView`].
    pub id: &'a str,
    /// The picture: sRGB-encoded colour in a plain `unorm` texture, as the map adapter
    /// renders it.
    pub view: &'a wgpu::TextureView,
}

/// The scenes of one sheet, drawn together.
struct Symbols {
    pass: VectorScenePass,
    target: VectorTarget,
}

impl Symbols {
    async fn new(device: &wgpu::Device, [width, height]: [u32; 2]) -> Result<Self, GlassViewError> {
        Ok(Self {
            pass: VectorScenePass::new(device).await?,
            target: VectorTarget::new(device, "glass unit symbols", width, height)?,
        })
    }
}

/// One display unit's texture and the passes that fill it.
pub struct UnitView {
    faces: Faces,
    symbols: [Symbols; SHEETS],
    compositor: CompositorPass,
    vertices: Vec<VectorVertex>,
    screen: wgpu::Texture,
    screen_view: wgpu::TextureView,
}

fn screen_texture(device: &wgpu::Device, [width, height]: [u32; 2]) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("glass unit screen"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: VECTOR_COLOUR_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

/// The part of the screen `rect` covers, as fractions of its size.
fn fraction(rect: Rect, [width, height]: [u32; 2]) -> ViewportRect {
    ViewportRect {
        x: rect.x / width as f32,
        y: rect.y / height as f32,
        width: rect.w / width as f32,
        height: rect.h / height as f32,
    }
}

impl UnitView {
    /// A view of a unit whose screen is drawn at `size` physical pixels, lettered in
    /// `faces`.
    pub async fn new(
        device: &wgpu::Device,
        faces: Faces,
        size: [u32; 2],
    ) -> Result<Self, GlassViewError> {
        let [width, height] = size;
        if width == 0 || height == 0 {
            return Err(GlassViewError::EmptyFrame { width, height });
        }
        let screen = screen_texture(device, size);
        Ok(Self {
            faces,
            symbols: [
                Symbols::new(device, size).await?,
                Symbols::new(device, size).await?,
            ],
            compositor: CompositorPass::new(device, VECTOR_COLOUR_FORMAT).await?,
            vertices: Vec::new(),
            screen_view: screen.create_view(&wgpu::TextureViewDescriptor::default()),
            screen,
        })
    }

    /// The unit's picture.
    #[must_use]
    pub const fn screen(&self) -> &wgpu::TextureView {
        &self.screen_view
    }

    /// The texture behind [`Self::screen`], for copies.
    #[must_use]
    pub const fn texture(&self) -> &wgpu::Texture {
        &self.screen
    }

    /// Physical size of the picture, pixels.
    #[must_use]
    pub fn size(&self) -> [u32; 2] {
        [self.screen.width(), self.screen.height()]
    }

    /// Draws the picture at `size` physical pixels from the next frame on.
    pub fn resize(&mut self, device: &wgpu::Device, size: [u32; 2]) -> Result<(), GlassViewError> {
        let [width, height] = size;
        if self.size() == size {
            return Ok(());
        }
        if width == 0 || height == 0 {
            return Err(GlassViewError::EmptyFrame { width, height });
        }
        for symbols in &mut self.symbols {
            symbols.target.ensure_size(device, width, height)?;
        }
        self.screen = screen_texture(device, size);
        self.screen_view = self
            .screen
            .create_view(&wgpu::TextureViewDescriptor::default());
        Ok(())
    }

    /// Records the drawing of `frame` over the pictures of `maps`. A map the frame asks
    /// for and `maps` lacks stays black: the unit shows what it has, and nothing stands in
    /// for ground it cannot draw.
    pub fn encode(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        frame: &UnitFrame,
        maps: &[MapPicture<'_>],
    ) -> Result<(), GlassViewError> {
        let [width, height] = frame.size;
        if width == 0 || height == 0 {
            return Err(GlassViewError::EmptyFrame { width, height });
        }
        for (sheet, symbols) in frame.sheets.iter().zip(&mut self.symbols) {
            if sheet.scenes.is_empty() {
                continue;
            }
            let scenes = sheet.scenes.iter().map(|slot| PlacedScene {
                scene: &slot.scene,
                rect: [slot.rect.x, slot.rect.y, slot.rect.w, slot.rect.h],
            });
            tessellate_placed_scenes_into(
                scenes,
                [width as f32, height as f32],
                [self.screen.width(), self.screen.height()],
                &self.faces.table(),
                &mut self.vertices,
            )
            .map_err(GlassViewError::Scene)?;
            let Symbols { pass, target } = symbols;
            pass.encode(device, queue, encoder, target, &self.vertices)?;
        }
        let brightness = frame.brightness.clamp(0.0, 1.0);
        let mut quads: Vec<OverlayQuad<'_>> = Vec::new();
        for (sheet, symbols) in frame.sheets.iter().zip(&self.symbols) {
            for asked in &sheet.maps {
                let Some(drawn) = maps.iter().find(|drawn| drawn.id == asked.id) else {
                    continue;
                };
                let place = fraction(asked.rect, frame.size);
                let mut quad = OverlayQuad::inset_map(place, drawn.view, false);
                quad.opacity = brightness;
                quad.opaque = false;
                quads.push(quad);
            }
            if !sheet.scenes.is_empty() {
                let view = symbols.target.view();
                let mut quad = OverlayQuad::vector_overlay(ViewportRect::FULL, view);
                quad.opacity = brightness;
                quads.push(quad);
            }
        }
        self.compositor.encode(
            device,
            queue,
            encoder,
            CompositorTarget {
                view: &self.screen_view,
                clear: Some(wgpu::Color::BLACK),
                size_px: self.size(),
            },
            &quads,
        );
        Ok(())
    }
}
