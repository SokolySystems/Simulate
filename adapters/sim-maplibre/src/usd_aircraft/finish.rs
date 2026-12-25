//! Procedural paint finish of a part: station-aligned panel seams and rivet rows drawn in
//! the shader from part-local position, uneven fading and chalking of upper surfaces, and
//! exhaust soot streaks. Parts that keep the default draw exactly as their material says.

/// Exhaust soot laid down aft of a source, mirrored across the aircraft's `X = 0` plane.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SootStreak {
    /// Lateral distance of the source from the centreline, in metres (`|x|`).
    pub lateral_m: f32,
    /// Fuselage station (`y`) where the streak starts; it runs toward `-y`.
    pub station_m: f32,
    /// Length over which the deposit fades to a third, in metres.
    pub length_m: f32,
    /// Darkening at the source in `[0, 1]`.
    pub strength: f32,
}

/// Fine relief of a part's surface, drawn in the shader (`relief.wgsl`) at
/// [`SurfaceDetail::grain_pitch_m`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Relief {
    /// None; the pitch is that of a fine stipple.
    #[default]
    Plain,
    /// Ribbed wool, its ribs along the surface's `u` and one pitch of `v` apart.
    Ribbed,
    /// Open waffle-knit upholstery.
    Waffle,
    /// Curled sheepskin.
    Fleece,
    /// Woven harness webbing.
    Webbing,
    /// Raised anti-slip bars, turned in alternate cells.
    Tread,
    /// Paint polished and dulled by hands and boots; the pitch is that of the smudges.
    Handled,
    /// Loose cloth or vinyl creased by hand.
    Wrinkled,
    /// Open cellular cloth: holes in square rows along the surface's `u` and `v`.
    Cellular,
    /// Upholstery leather or vinyl, polished by use; the pitch is that of its dimples.
    Leather,
    /// Plain-woven tweed of uneven, flecked yarns; the pitch is that of the yarns.
    Tweed,
    /// Locks of wool with recessed roots. Pitch is the mean spacing of the curls.
    Shearling,
    /// Powder coat with fine raised islands and glossy high points.
    Crackle,
}

impl Relief {
    /// The relief a mesh asks for by name in `sim:relief`.
    pub(crate) fn from_token(name: &str) -> Option<Self> {
        Some(match name {
            "plain" => Self::Plain,
            "ribbed" => Self::Ribbed,
            "waffle" => Self::Waffle,
            "fleece" => Self::Fleece,
            "webbing" => Self::Webbing,
            "tread" => Self::Tread,
            "handled" => Self::Handled,
            "wrinkled" => Self::Wrinkled,
            "cellular" => Self::Cellular,
            "leather" => Self::Leather,
            "tweed" => Self::Tweed,
            "shearling" => Self::Shearling,
            "crackle" => Self::Crackle,
            _ => return None,
        })
    }

    /// The number `relief.wgsl` knows the relief by.
    const fn code(self) -> f32 {
        match self {
            Self::Plain => 0.0,
            Self::Ribbed => 1.0,
            Self::Waffle => 2.0,
            Self::Fleece => 3.0,
            Self::Webbing => 4.0,
            Self::Tread => 5.0,
            Self::Handled => 6.0,
            Self::Wrinkled => 7.0,
            Self::Cellular => 8.0,
            Self::Leather => 9.0,
            Self::Tweed => 10.0,
            Self::Shearling => 11.0,
            Self::Crackle => 12.0,
        }
    }
}

/// Paint finish parameters for one part, in the part's local metres.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SurfaceDetail {
    /// Panel seam pitch along local `x`, `y`, `z` (ribs, frames, waterlines); `0.0` draws no
    /// seams across that axis. All zero leaves the part without seams or rivets.
    pub panel_pitch_m: [f32; 3],
    /// Fading, chalking and grime in `[0, 1]`; upper surfaces fade most.
    pub weathering: f32,
    /// Pitch in metres of the relief, or of a fine stippled finish. Zero disables both.
    pub grain_pitch_m: f32,
    /// Fine relief; a part that has one draws no panel seams.
    pub relief: Relief,
    /// Omit fine hardware from the cabin light receivers. It still casts shadows.
    pub omit_cabin_light: bool,
    /// Exhaust soot over the part, if any.
    pub soot: Option<SootStreak>,
    /// The model shares baked light across nearby vertices with similar normals.
    pub share_light_probes: bool,
    /// Fine hardware that casts shadows without receiving baked occlusion.
    pub omit_occlusion: bool,
}

impl SurfaceDetail {
    /// The two `vec4` rows of the shaders' `Draw.detail` and `Draw.soot`.
    pub(crate) fn uniform_rows(&self) -> [[f32; 4]; 2] {
        let [px, py, pz] = self.panel_pitch_m;
        let soot = self.soot.unwrap_or_default();
        let [px, py, pz] = if self.relief == Relief::Plain {
            [px, py, pz]
        } else {
            [-self.relief.code(), 0.0, 0.0]
        };
        [
            [px, py, pz, self.weathering],
            [soot.lateral_m, soot.station_m, soot.length_m, soot.strength],
        ]
    }
}

#[test]
fn relief_tokens_select_the_cabin_patterns() {
    for (token, code) in [("fleece", 3.), ("shearling", 11.), ("crackle", 12.)] {
        assert_eq!(Relief::from_token(token).map(Relief::code), Some(code));
    }
}
