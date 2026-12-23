//! The window with the panel in it.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use sim_glass::{Faces, TouchPhase};
use sim_glass_maps::{Charts, GlassMaps, MapSources};
use sim_maplibre::{CockpitDeviceTier, HostGpu, HybridTileLoader, SharedMapRuntime};
use sim_render::Renderer;
use sim3x_panel::{GlassSize, Panel, standard_margin_px};
use tracing::warn;
use winit::window::Window;

use crate::error::DisplayError;
use crate::notice::{Ask, Notice};
use crate::screenshot;
use crate::session::Session;

/// How bright the panel stays behind the card while it shows nothing live.
const DIMMED: f32 = 0.25;

/// The window, and all that is drawn in it.
pub(crate) struct Stage {
    window: Arc<Window>,
    renderer: Renderer,
    panel: Panel,
    notice: Notice,
    folders: Folders,
    /// The panel has been drawn, so there is a last picture.
    drawn: bool,
}

/// Where the display keeps what it draws from and what it draws.
pub(crate) struct Folders {
    /// Map tiles.
    pub(crate) tiles: PathBuf,
    /// Pictures of the screen.
    pub(crate) pictures: PathBuf,
}

/// How much of the device the map engine may use.
const TIER: CockpitDeviceTier = if cfg!(target_os = "ios") {
    CockpitDeviceTier::Handheld
} else {
    CockpitDeviceTier::Desktop
};

impl Stage {
    /// The panel in `window`, without maps until it is given charts.
    pub(crate) fn new(window: Arc<Window>, folders: Folders) -> Result<Self, DisplayError> {
        let [width, height] = whole(&window);
        let mut renderer = pollster::block_on(Renderer::new(Arc::clone(&window), width, height))?;
        renderer.set_backdrop(wgpu::Color::BLACK);
        let mut panel = pollster::block_on(Panel::new(renderer.device()))?;
        panel.set_size(GlassSize::Whole);
        let notice = pollster::block_on(Notice::new(renderer.device(), Faces::load()?))?;
        Ok(Self {
            window,
            renderer,
            panel,
            notice,
            folders,
            drawn: false,
        })
    }

    /// Draws the maps anew, with `charts` among them.
    pub(crate) fn use_charts(&mut self, charts: Charts) {
        let maps = maps(&self.renderer, &self.folders.tiles, charts);
        if let Err(error) = &maps {
            warn!(
                error = error as &dyn std::error::Error,
                "the panel has no maps"
            );
        }
        self.panel.use_maps(maps.ok());
    }

    /// Asks the system for the next frame.
    pub(crate) fn go_on(&self) {
        self.window.request_redraw();
    }

    /// Draws the avionics `session` has, and what it is doing.
    pub(crate) fn draw(&mut self, session: &Session) -> Result<(), DisplayError> {
        let window = whole(&self.window);
        if self.renderer.surface_size() != window {
            self.renderer.resize(window[0], window[1]);
        }
        let margins = margins(&self.window, window);
        self.panel.stand_in(window, margins);
        let gpu = (self.renderer.device(), self.renderer.queue());
        self.notice.stand_in(gpu.0, window, margins[0])?;
        let shown = session.shown();
        if let Some(shown) = shown {
            self.panel.draw(gpu, shown);
            screenshot::serve_blocking(&mut self.panel, gpu, &self.folders.pictures);
            self.drawn = true;
        } else {
            self.notice.show(true);
        }
        self.notice.draw(gpu, &session.status())?;
        let live = shown.is_some();
        let panel = self.panel.quads().map(|quad| sim_render::OverlayQuad {
            opacity: if live { 1.0 } else { DIMMED },
            ..quad
        });
        let mut quads: Vec<_> = panel.into_iter().filter(|_| self.drawn).collect();
        quads.push(self.notice.quad());
        self.renderer.render_composite(None, &quads)?;
        Ok(())
    }

    /// Gives a finger, or the mouse with its button down, to what is under it.
    pub(crate) fn finger(
        &mut self,
        session: &mut Session,
        (id, phase, at_px): (u32, TouchPhase, [f64; 2]),
        now: Duration,
    ) {
        if !self.panel.takes(id, phase, at_px) || self.notice.covers(at_px) {
            if let Some(ask) = self.notice.finger(id, phase, at_px, now) {
                self.answer(session, ask);
            }
            // A finger that went down on the panel is still the panel's.
            if !self.panel.takes(id, phase, at_px) || phase == TouchPhase::Down {
                return;
            }
        }
        let Some(shown) = session.shown() else {
            return;
        };
        for action in self.panel.finger(id, phase, at_px, shown) {
            session.work(action);
        }
    }

    /// Turns what is under a pixel by the mouse wheel.
    pub(crate) fn scroll(&mut self, session: &mut Session, at_px: [f64; 2], rows: f64) {
        let actions = match session.shown() {
            Some(shown) if !self.notice.covers(at_px) => self.panel.scroll(at_px, rows, shown),
            _ => return,
        };
        for action in actions {
            session.work(action);
        }
    }

    /// Lets keys that are held count as held.
    pub(crate) fn hold(&mut self, session: &mut Session) {
        let actions = session.shown().map(|shown| self.panel.held(shown));
        for action in actions.into_iter().flatten() {
            session.work(action);
        }
    }

    fn answer(&mut self, session: &mut Session, ask: Ask) {
        match ask {
            Ask::Open => self.notice.show(true),
            Ask::Close => self.notice.show(false),
            Ask::Look => session.look(),
            Ask::Demonstrate => {
                session.demonstrate();
                self.notice.show(false);
            }
            Ask::Call(address) => session.call(&address),
            Ask::Write(sign) => self.notice.write(sign),
        }
    }

    /// Puts the card away, for a simulator that was just reached.
    pub(crate) const fn show_panel(&mut self) {
        self.notice.show(false);
    }
}

fn maps(renderer: &Renderer, tiles: &Path, charts: Charts) -> Result<GlassMaps, DisplayError> {
    let gpu = HostGpu {
        instance: renderer.instance().clone(),
        adapter: renderer.adapter().clone(),
        device: renderer.device().clone(),
        queue: renderer.queue().clone(),
    };
    let loader = HybridTileLoader::new(None, Some(tiles.to_owned())).into_shared_loader();
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let runtime = SharedMapRuntime::new(gpu, TIER, format, Some(loader))?;
    let sources = MapSources::real_world().with_charts(charts);
    Ok(GlassMaps::new(runtime, sources)?)
}

/// The size of all of the window, pixels. A tablet counts only what its system leaves free
/// as the inside.
fn whole(window: &Window) -> [u32; 2] {
    let size = if cfg!(target_os = "ios") {
        window.outer_size()
    } else {
        window.inner_size()
    };
    [size.width.max(1), size.height.max(1)]
}

/// The left, top, right and bottom margins: the panel's own, or what the system keeps for
/// itself where that is more.
fn margins(window: &Window, [width, height]: [u32; 2]) -> [f32; 4] {
    let own = standard_margin_px([width, height]);
    let free = window.inner_size();
    let (Ok(inner), Ok(outer)) = (window.inner_position(), window.outer_position()) else {
        return [own; 4];
    };
    if cfg!(not(target_os = "ios")) {
        return [own; 4];
    }
    let (left, top) = (inner.x - outer.x, inner.y - outer.y);
    let right = width as i32 - left - free.width as i32;
    let bottom = height as i32 - top - free.height as i32;
    [left, top, right, bottom].map(|kept| own.max(kept as f32))
}
