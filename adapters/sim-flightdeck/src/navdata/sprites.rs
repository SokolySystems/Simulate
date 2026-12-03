//! Pure-Rust analytical SDF vector rasterizer for FAA Chart Users' Guide, IAC 1, and
//! ForeFlight Aeronautical Map symbols.

/// Airport & landing facility SDF glyphs (solid/hollow, fuel ticks, beacon star, `R`/`H`/anchor).
pub mod airport;
mod airport_sdf;
/// VOR, VOR/DME, VORTAC, TACAN, DME, NDB, and NDB/DME navaid SDF glyphs.
pub mod navaid;
/// Reporting fixes, RNAV stars, VFR waypoints/checkpoints, CNF crosses, and planetary markers.
pub mod waypoint;

/// Straight-alpha RGBA bitmap rasterized in pure Rust for native MapLibre hosts.
#[derive(Clone, Debug, PartialEq)]
pub struct RenderedAeroSprite {
    /// Bitmap width in pixels.
    pub width: u32,
    /// Bitmap height in pixels.
    pub height: u32,
    /// Backing density scale (`1.0..=3.0`).
    pub pixel_ratio: f32,
    /// Horizontal anchor offset in pixels (`width * 0.5`).
    pub anchor_x: f32,
    /// Vertical anchor offset in pixels (`height * 0.5`).
    pub anchor_y: f32,
    /// Straight-alpha RGBA8 pixel buffer (`width * height * 4`).
    pub rgba: Vec<u8>,
}

/// Normalized linear/sRGB color tuple `[0..1]` for analytical SDF compositing.
#[derive(Clone, Copy)]
pub(crate) struct Rgba(pub f32, pub f32, pub f32, pub f32);

/// Transparent zero-width halo so cartographic vectors render without white sticker outlines.
pub(crate) const NO_HALO: Rgba = Rgba(0.0, 0.0, 0.0, 0.0);

/// Returns `(halo_color, halo_stroke_width_pt)` — disabled (`alpha = 0`) for clean vector ink.
pub(crate) const fn halo_for(_light_chart: bool) -> (Rgba, f32) {
    (NO_HALO, 0.0)
}

/// Rasterizes any canonical FAA vector symbol spec (e.g. `"apt_h_m_f_b_r060"`, `"nav_vortac"`,
/// `"fix_wp_compulsory"`, optionally suffixed with `"_lh"` for light paper charts) at `pixel_ratio`.
#[must_use]
pub fn render_aero_sprite_rgba(symbol_spec: &str, pixel_ratio: f32) -> Option<RenderedAeroSprite> {
    let spec = symbol_spec.trim();
    let (base_spec, light_chart) = match spec.strip_suffix("_lh") {
        Some(s) => (s, true),
        None => (spec, false),
    };
    let kind = SpriteProgram::parse(base_spec)?;
    let scale = pixel_ratio.clamp(1.0, 3.0);
    let side_pt = kind.canvas_points();
    let dim = (side_pt * scale).round().max(16.0) as u32;
    let center = (dim as f32) * 0.5;
    let total = (dim as usize).checked_mul(dim as usize)?.checked_mul(4)?;
    let mut rgba = vec![0_u8; total];

    for y in 0..dim {
        for x in 0..dim {
            let px = (x as f32 + 0.5 - center) / scale;
            let py = (y as f32 + 0.5 - center) / scale;
            let mut acc = [0.0_f32; 4];
            kind.sample(px, py, 0.85 / scale, light_chart, &mut acc);
            let straight = to_straight_rgba(acc);
            let off = ((y as usize) * (dim as usize) + (x as usize)) * 4;
            if let Some(slot) = rgba.get_mut(off..off + 4) {
                slot.copy_from_slice(&straight);
            }
        }
    }

    Some(RenderedAeroSprite {
        width: dim,
        height: dim,
        pixel_ratio: scale,
        anchor_x: center,
        anchor_y: center,
        rgba,
    })
}

#[derive(Clone, Copy)]
enum SpriteProgram {
    Airport(airport::AirportSpriteSpec),
    Navaid(navaid::NavaidSpriteSpec),
    Waypoint(waypoint::WaypointSpriteSpec),
}

impl SpriteProgram {
    fn parse(spec: &str) -> Option<Self> {
        if let Some(a) = airport::AirportSpriteSpec::parse(spec) {
            return Some(Self::Airport(a));
        }
        if let Some(n) = navaid::NavaidSpriteSpec::parse(spec) {
            return Some(Self::Navaid(n));
        }
        waypoint::WaypointSpriteSpec::parse(spec).map(Self::Waypoint)
    }

    const fn canvas_points(self) -> f32 {
        match self {
            Self::Airport(a) => a.canvas_points(),
            Self::Navaid(n) => n.canvas_points(),
            Self::Waypoint(w) => w.canvas_points(),
        }
    }

    fn sample(self, x: f32, y: f32, aa: f32, light_chart: bool, acc: &mut [f32; 4]) {
        match self {
            Self::Airport(a) => a.sample(x, y, aa, light_chart, acc),
            Self::Navaid(n) => n.sample(x, y, aa, light_chart, acc),
            Self::Waypoint(w) => w.sample(x, y, aa, light_chart, acc),
        }
    }
}

pub(crate) fn sd_circle(x: f32, y: f32, r: f32) -> f32 {
    x.hypot(y) - r
}

pub(crate) fn sd_box(x: f32, y: f32, hx: f32, hy: f32) -> f32 {
    let dx = x.abs() - hx;
    let dy = y.abs() - hy;
    dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0)
}

pub(crate) fn sd_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let pax = px - ax;
    let pay = py - ay;
    let bax = bx - ax;
    let bay = by - ay;
    let denom = bax * bax + bay * bay;
    let h = if denom > 1e-6 {
        ((pax * bax + pay * bay) / denom).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (pax - bax * h).hypot(pay - bay * h)
}

pub(crate) fn blend_sdf(acc: &mut [f32; 4], sdf: f32, aa: f32, color: Rgba) {
    let t = (0.5 - sdf / aa).clamp(0.0, 1.0);
    let cov = t * t * (3.0 - 2.0 * t) * color.3;
    if cov <= 0.0 {
        return;
    }
    let inv = 1.0 - cov;
    let [ar, ag, ab, aa_acc] = *acc;
    *acc = [
        color.0 * cov + ar * inv,
        color.1 * cov + ag * inv,
        color.2 * cov + ab * inv,
        cov + aa_acc * inv,
    ];
}

fn to_straight_rgba(p: [f32; 4]) -> [u8; 4] {
    let [pr, pg, pb, pa] = p;
    let a = pa.clamp(0.0, 1.0);
    if a <= 1e-4 {
        return [0, 0, 0, 0];
    }
    let inv_a = 1.0 / a;
    [
        (pr * inv_a * 255.0).round().clamp(0.0, 255.0) as u8,
        (pg * inv_a * 255.0).round().clamp(0.0, 255.0) as u8,
        (pb * inv_a * 255.0).round().clamp(0.0, 255.0) as u8,
        (a * 255.0).round().clamp(0.0, 255.0) as u8,
    ]
}
