// OpenUSD aircraft parts over maplibre terrain: UsdPreviewSurface-style PBR for opaque
// parts with ownship's sun shadow (shadow.wgsl), Fresnel glass, and a shutter-blurred
// propeller disc. Positions and
// lighting are in the view slot's camera-anchored ENU frame (camera at the origin), and
// clip depth is reversed-Z so terrain occludes aircraft with GreaterEqual testing.

struct Draw {
    clip_from_part: mat4x4<f32>,
    enu_from_part: mat4x4<f32>,
    // rgb diffuse reflectance, a opacity
    base_color: vec4<f32>,
    // rgb emissive radiance (already scaled), w metallic
    emissive: vec4<f32>,
    // x roughness or disc pitch (rad), y propeller phase (rad) or for a cabin part how far the
    // eye sits inside with it (0 outside, 1 seated), z grain pitch (m) or disc shutter blur (rad),
    // w kind (0 opaque, 1 glass, 2 two-blade disc, 3 three-blade disc, 3.8 four-blade disc,
    // 4 printed from the display atlas, 4.25 lit screen showing its square of the atlas,
    // 5 baked skin, 6 radio readout, 7 gunsight combiner, 8 wire)
    params: vec4<f32>,
    // xyz unit direction to the sun in ENU, w seated daylight adaptation for an enclosed cabin
    sun: vec4<f32>,
    // xyz panel seam pitch along part-local x, y, z (0 = none), or x minus the number of the
    // fine relief (relief.wgsl); w weathering
    detail: vec4<f32>,
    // For glyphs, RGB ink and signed cell count (negative for reflected ink).
    // Otherwise x soot source |x|, y start station, z fade length, w strength.
    soot: vec4<f32>,
    // where a display part's uv 0..1 lands in the atlas: xy origin, zw extent; x the radius
    // of a wire (m). On an unprinted cabin part, w >= 2 selects a
    // reflection column plus two, xyz holds the ENU-to-aircraft quaternion.
    display: vec4<f32>,
    // xyz the ultraviolet flood lamp in ENU, w its level; w < 0 for a part
    // whose emission it does not drive. In survey captures w = -2
    // encodes a coaxial pulse with the squared unit range in x.
    lamp: vec4<f32>,
};

// Distance from the UV flood lamp at which luminous paint shows its rated glow.
const LAMP_REFERENCE_M: f32 = 0.35;

@group(0) @binding(0) var<uniform> draw: Draw;
// The asset's baked skin (see `surface_finish`).
@group(2) @binding(0) var skin_albedo: texture_2d<f32>;
@group(2) @binding(1) var skin_normal: texture_2d<f32>;
@group(2) @binding(2) var skin_orm: texture_2d<f32>;
@group(2) @binding(3) var skin_sampler: sampler;
// Dial faces printed once: sRGB colour, and in alpha the glow of luminous paint.
@group(2) @binding(4) var display_atlas: texture_2d<f32>;
@group(2) @binding(5) var display_sampler: sampler;
@group(2) @binding(6) var cabin_gloss: texture_2d<f32>;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) occlusion: f32,
    @location(4) tangent: vec4<f32>,
    // Daylight through the windows of an enclosed cabin (`cabin_light.rs`): x and y square
    // roots of the open and the bounced share, z of the lamps' share, w 1 once traced.
    // Outdoors, w 0: x square root of the share of the sky the airframe hides (`occlusion.rs`)
    @location(5) window: vec4<f32>,
    // xyz prim-local direction of the opening, w its concentration
    @location(6) toward: vec4<f32>,
};

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) occlusion: f32,
    @location(4) local: vec3<f32>,
    @location(5) local_normal: vec3<f32>,
    @location(6) tangent: vec4<f32>,
    // x open share, y bounced share, z the lamps' share, w 1 once traced; or x hidden sky, w 0
    @location(7) window: vec4<f32>,
    // xyz direction of the opening, w its concentration
    @location(8) toward: vec4<f32>,
};

// Lines down a picture whose spacing a wire always fills, and its half width there in lines.
const STRAND_LINES: f32 = 1080.0;
const STRAND_HALF_LINES: f32 = 0.65;

// The radius a wire is drawn with `depth` metres ahead of the eye.
fn strand_radius(depth: f32) -> f32 {
    let m = draw.clip_from_part;
    let focal = length(vec3<f32>(m[0].y, m[1].y, m[2].y));
    return max(draw.display.x, STRAND_HALF_LINES * 2.0 * depth / (max(focal, 0.01) * STRAND_LINES));
}

// A wheel has no display UV rectangle. Negative w gives the local plane
// offset, xyz its normal. Clip the rolling tread to the road in every pass.
fn tread_position(p: vec3<f32>) -> vec3<f32> {
    if (draw.display.w < 0.0) {
        return p + draw.display.xyz * max(0.0, draw.display.w - dot(p, draw.display.xyz));
    }
    return p;
}

fn aircraft_vertex(in: VertexIn) -> VertexOut {
    var out: VertexOut;
    var position = tread_position(in.position);
    out.clip = draw.clip_from_part * vec4<f32>(position, 1.0);
    out.uv = in.uv;
    if (draw.params.w > 7.5) {
        let drawn = strand_radius(max(out.clip.w, 0.0));
        position += in.normal * (drawn - draw.display.x);
        out.clip = draw.clip_from_part * vec4<f32>(position, 1.0);
        out.uv = vec2<f32>(draw.display.x / drawn, 0.0);
    }
    out.world = (draw.enu_from_part * vec4<f32>(position, 1.0)).xyz;
    out.normal = (draw.enu_from_part * vec4<f32>(in.normal, 0.0)).xyz;
    out.occlusion = in.occlusion;
    out.local = in.position;
    out.local_normal = in.normal;
    out.tangent = vec4<f32>((draw.enu_from_part * vec4<f32>(in.tangent.xyz, 0.0)).xyz, in.tangent.w);
    out.window = vec4<f32>(in.window.xyz * in.window.xyz, in.window.w);
    out.toward = vec4<f32>((draw.enu_from_part * vec4<f32>(in.toward.xyz, 0.0)).xyz, in.toward.w);
    return out;
}

@vertex
fn vs_cabin(in: VertexIn) -> @builtin(position) vec4<f32> {
    return draw.clip_from_part * vec4<f32>(in.position, 1.0);
}

@fragment
fn fs_occlude_dials() -> @location(0) vec4<f32> {
    return vec4<f32>(0.0);
}

@fragment
fn fs_cabin(@builtin(position) screen: vec4<f32>) -> @location(0) vec2<f32> {
    return vec2<f32>(screen.w, 1.0);
}

@vertex
fn vs(in: VertexIn) -> VertexOut {
    return aircraft_vertex(in);
}

@group(3) @binding(0) var<uniform> mirror: MirrorView;

@vertex
fn vs_reflected(in: VertexIn) -> VertexOut {
    var out = aircraft_vertex(in);
    out.clip = mirror.clip_from_enu * vec4<f32>(out.world, 1.0);
    return out;
}

// Exposure at a clear noon, metered as a photographer meters full Sun: an 18 % grey card
// lit by beam and sky (radiance about 0.2 here) lands on the tone curve where it comes
// out display mid-grey.
const EXPOSURE: f32 = 1.5;
// An eye looking into a shaded cabin opens up about two stops to indirect
// light (assumed). Pale seats, headliner and door cards return some of the
// sky light that the local AO bake treats as lost. Direct beams and the
// emissive layer retain their exposure, including instruments after dusk.
const CABIN_FILL_GAIN: f32 = 4.0;
const BOUNCE_FILL: f32 = 0.35;
// Share of an enclosed cabin's shade light that has already bounced off its lining, and so
// arrives evenly and without the blue of the sky (assumed).
const LINING_BOUNCE: f32 = 0.6;
// Colour a pale lining gives the light it returns (assumed).
const LINING_TINT: vec3<f32> = vec3<f32>(1.04, 1.0, 0.93);
// An eye adapted to a traced cabin: the windows leave a panel under a tenth of the light
// outdoors, and a pilot reads both at once (assumed, from flight-deck photographs).
const TRACED_CABIN_GAIN: f32 = 23.0;
// Eyes and cameras compress a cabin's range: dim corners read lighter, and sills by a window
// darker, than their share of daylight (assumed). The middle share keeps its level.
const CABIN_RANGE: f32 = 0.66;
// The same for what is brighter than the middle: a sill or a pale cloth under the glass may
// come near the sky that lights it, never outshine it (assumed).
const BRIGHT_RANGE: f32 = 0.22;
// Under cloud the exposure opens for the lost beam, which never lit the cabin, and the sky
// that does light it brightens; this share of the gain is left (assumed).
const OVERCAST_CABIN: f32 = 0.12;
// Exposed luminance of the light that keeps its level, and the dimmest that is still lifted.
const MIDDLE_LIGHT: f32 = 0.035;
const DIMMEST_LIFT: f32 = 0.03;
// Gain once the eye has adapted to a dark cabin, and the sine of the Sun's elevation over
// which it goes from there to `TRACED_CABIN_GAIN` (nautical dusk to a low Sun; assumed).
const NIGHT_CABIN_GAIN: f32 = 2.0;
const ADAPTATION: vec2<f32> = vec2<f32>(-0.17, 0.10);
// Daylight share that reaches even a face turned from every window, from the cabin behind
// and its lamps (assumed).
const LEAST_SHARE: f32 = 0.008;
// Radiance of the cabin's lamps: fluorescent tubes behind a diffuser, far past the white the
// lamp itself is drawn in (assumed).
const LAMP_RADIANCE: vec3<f32> = vec3<f32>(3.3, 3.0, 2.4);
// Share of the lamps' light on a surface that it also mirrors back to the eye (assumed).
const LAMP_MIRRORED: f32 = 0.25;
// How far white balance takes the blue out of the sky's light indoors (assumed).
const INDOOR_BALANCE: f32 = 0.8;
// Share of the beam falling on the windows that sunlit seats and floor scatter back into
// the cabin (assumed).
const BEAM_SCATTER: f32 = 0.25;
// Sine of the elevation up to which a seated eye's reflections still find a window.
const WINDOW_BAND: f32 = 0.4;

// A display part's printed colour and glow; other parts keep their material.
struct Surface {
    albedo: vec3<f32>,
    emissive: vec3<f32>,
    bare: bool,
};

fn surface(in: VertexOut) -> Surface {
    // Part type is constant across the draw. Only printed parts touch the atlas.
    if (draw.params.w > 5.5) {
        let cells = select(abs(draw.soot.w), 16.0, draw.soot.w == 0.0);
        let row = clamp(in.uv, vec2<f32>(0.0), vec2<f32>(0.99999)) * vec2<f32>(cells, 1.0);
        let col = u32(row.x);
        let code = (u32(draw.detail[col / 4u]) >> ((col % 4u) * 6u)) & 63u;
        let cell = vec2<f32>(f32(code % 8u), f32(code / 8u));
        let step_uv = draw.display.zw * 0.125;
        let uv = draw.display.xy + (cell + fract(row)) * step_uv;
        // Differentiate before cell selection so neighbouring letters
        // do not force the atlas to its coarsest mip.
        let lamp = textureSampleGrad(display_atlas, display_sampler, uv,
            dpdx(row) * step_uv, dpdy(row) * step_uv).r;
        if (draw.soot.w < 0.0) {
            return Surface(mix(draw.base_color.rgb, draw.soot.rgb, lamp), vec3<f32>(0.0), false);
        }
        let ink = select(draw.soot.rgb, vec3<f32>(1.12,0.26,0.026), draw.soot.w == 0.0);
        return Surface(vec3<f32>(0.007), ink * lamp, false);
    }
    var bare = false;
    var printed = vec4<f32>(draw.base_color.rgb, 1.0);
    if (abs(draw.params.w - 4.0) < 0.5) {
        let uv = draw.display.xy + clamp(in.uv, vec2<f32>(0.0), vec2<f32>(1.0)) * draw.display.zw;
        printed = textureSample(display_atlas, display_sampler, uv);
        // The printed sliver and the panel below it have different window
        // probes. Leave the substrate visible through counters and spaces.
        // Keep the filtered partial strokes, including the atlas mip levels.
        if (draw.detail.x == -f32(RELIEF_CRACKLE)) {
            // White sRGB 222 on a 14 field, or sRGB 19 on the ivory arc.
            let dark = draw.base_color.r > 0.45 && draw.params.z == ANODIZED_M;
            let field = select(0.00439, draw.base_color.r, dark);
            let pigment = select(vec3<f32>(0.73046, 0.71569, 0.64448),
                                 vec3<f32>(0.00651, 0.00605, 0.00518), dark);
            let ink = clamp((printed.r - field) / (pigment.r - field), 0.0, 1.0);
            bare = ink <= 0.016;
            printed = vec4<f32>(mix(draw.base_color.rgb, pigment, ink), printed.a);
        }
        if (draw.params.w > 4.1) {
            // Dark glass giving off its picture's own colours.
            return Surface(vec3<f32>(0.007), printed.rgb * draw.emissive.rgb, false);
        }
    }
    var out: Surface;
    out.albedo = printed.rgb;
    out.bare = bare;
    // Luminous paint glows as the UV lamp's irradiance falls on it.
    let to_lamp = draw.lamp.xyz - in.world;
    let lamp_d = max(length(to_lamp), 0.05);
    let irradiance = max(dot(normalize(in.normal), to_lamp / lamp_d), 0.0)
        * (LAMP_REFERENCE_M * LAMP_REFERENCE_M) / (lamp_d * lamp_d);
    let flood = select(1.0, draw.lamp.w * irradiance, draw.lamp.w >= 0.0);
    out.emissive = draw.emissive.rgb * printed.a * flood;
    return out;
}

// Eight station probes. The rim texels coincide across octahedral folds.
// The four rows integrate GGX lobes at perceptual roughness 0.10 to 0.46.
// RGB is unit-world light returned from cabin surfaces, alpha the share
// leaving through windows. The latter sees the current exterior lighting.
fn gloss_field(ray: vec3<f32>, roughness: f32) -> vec4<f32> {
    let q = draw.display.xyz;
    let w = sqrt(max(0.0, 1.0 - dot(q, q)));
    let local = ray + 2.0 * cross(q, cross(q, ray) + w * ray);
    let p = local.xy / max(dot(abs(local), vec3<f32>(1.0)), 1e-5);
    let folded = (1.0 - abs(p.yx)) * select(vec2<f32>(-1.0), vec2<f32>(1.0), p >= vec2<f32>(0.0));
    let uv = select(p, folded, local.z < 0.0) * 0.5 + 0.5;
    let row = clamp((roughness - 0.10) / 0.12, 0.0, 3.0);
    let first = min(floor(row), 2.0);
    let cell = vec2<f32>(draw.display.w - 2.0, first);
    let unit = vec2<f32>(1.0 / 8.0, 1.0 / 4.0);
    let a = unit * (cell + (0.5 + uv * 63.0) / 64.0);
    let lo = textureSampleLevel(cabin_gloss, display_sampler, a, 0.0);
    let hi = textureSampleLevel(cabin_gloss, display_sampler, a + vec2<f32>(0.0, unit.y), 0.0);
    return mix(lo * lo, hi * hi, row - first);
}

// Reflectance of the airframe's undersides (assumed: weathered pale paint).
const UNDERSIDE_ALBEDO: f32 = 0.45;

fn shade(in: VertexOut, front: bool, printed: Surface, eye: vec3<f32>) -> vec3<f32> {
    if (draw.params.w > 5.5 && draw.soot.w >= 0.0) {
        return printed.albedo + printed.emissive;
    }
    let world = in.world;
    var geometric = normalize(in.normal);
    if (!front) {
        geometric = -geometric;
    }
    var finish = surface_finish(printed.albedo, geometric, in.local, in.local_normal, in.occlusion, in.uv, in.tangent);
    // A cap bends its reflection considerably more than the light reaching
    // the substrate. Leave enamel visible even under a steep meniscus.
    let wet = draw.lamp.w < 0.0 && draw.lamp.y > 0.0;
    var substrate = finish.normal;
    if (wet) {
        finish = rain_finish(finish, in.local, in.local_normal, draw.lamp.y);
        substrate = normalize(mix(substrate, finish.normal, 0.38));
    }
    let n = finish.normal;
    let v = normalize(eye - world);
    let l = normalize(draw.sun.xyz);
    let h = normalize(l + v);
    let metallic = finish.metallic;
    let roughness = finish.roughness;
    let albedo = finish.albedo;
    var n_dot_l = max(dot(n, l), 0.0);
    var n_dot_v = clamp(dot(n, v), 0.001, 1.0);
    if (draw.detail.x == -f32(RELIEF_SHEARLING)) {
        // Condition on the visible fibres. A beam along the view ray
        // traverses the same gaps and cannot cast a cavity shadow.
        let separation = l - v;
        let hot = exp(-50.0 * dot(separation, separation));
        let visible = mix(finish.beam_access, 1.0, hot);
        // At opposition exposed tips present a larger scattering
        // area than the curled flanks of a lock.
        let mu = dot(n, v);
        let projected = 0.55 + 0.42 * tanh(0.30 * mu * mu - 0.17 + 1.03 * finish.fibre_return);
        n_dot_l = visible * mix(pile_cosine(dot(n, l)), projected, hot);
        n_dot_v = projected;
    }
    let f0 = mix(vec3<f32>(0.04), albedo, metallic);
    let f = fresnel(f0, dot(h, v));
    let spec = f * ggx(max(dot(n, h), 0.0), roughness) * 0.25 / max(n_dot_v * max(n_dot_l, 0.001), 0.05);
    let diffuse = (vec3<f32>(1.0) - f) * (1.0 - metallic) * albedo / PI;
    let sun = beam_on(in.window.w) * sun_visibility(world, geometric, in.clip.xy);
    // The sky dome and the sunlit ground fill the shade; their balance against the beam
    // sets how dark a shaded side reads. Ground light comes mostly from sunlit ground;
    // under the airframe that ground lies in its own shadow, so wells and bellies see
    // less of it.
    let ground_lit = ground_bounce(world, in.clip.xy);
    let mirrored = reflect(-v, n);
    // Where a wing or the hull stands before the sky, its underside shows instead, lit from
    // the ground: warmer and dimmer than the blue it hides.
    let hidden = in.window.x * (1.0 - step(0.5, in.window.w));
    let underside = UNDERSIDE_ALBEDO * sky.ground.rgb * ground_lit;
    let above = mix(sky_irradiance(substrate), underside * PI * (0.5 + 0.5 * substrate.z), hidden);
    var fill = above + ground_irradiance(substrate, ground_lit);
    var reflected = sky_reflection(mirrored, l, roughness, ground_lit);
    reflected = mix(reflected, underside, hidden * smoothstep(0.0, 0.4, mirrored.z));
    var shelter = finish.occlusion;
    var gain = mix(1.0, CABIN_FILL_GAIN, draw.sun.w);
    var glow = printed.emissive;
    if (in.window.w > 0.5) {
        let seated = draw.params.y;
        gain = mix(NIGHT_CABIN_GAIN, TRACED_CABIN_GAIN, smoothstep(ADAPTATION.x, ADAPTATION.y, l.z));
        gain *= cabin_under_cloud();
        gain = mix(1.0, gain, seated);
        let cabin = window_light(in, n, mirrored, reflected, l, ground_lit, gain);
        fill = cabin.fill;
        reflected = cabin.reflected;
        // The trace already carries what the cabin hides.
        shelter = 1.0;
        if (draw.params.w < 0.5) {
            // An indicator keeps its colour for an eye adapted to the dark.
            glow /= mix(1.0, max(sky.sun.w, 1.0), seated);
        }
    } else if (draw.sun.w > 0.0) {
        let lining = lining_irradiance(ground_lit);
        fill = mix(fill, cabin_irradiance(n, lining, ground_lit), draw.sun.w);
        let window = (1.0 - smoothstep(0.5 * WINDOW_BAND, WINDOW_BAND, abs(mirrored.z)))
            * (1.0 - roughness);
        reflected = mix(reflected, mix(0.5 * lining / PI, reflected, 0.6 * window), draw.sun.w);
    }
    // Polished control sleeves resolve the dark floor, fascia and
    // upper trim separately. The baked irradiance averages these into
    // one pale lining. Restrict the directional occlusion to the turned
    // metal finish and soften the sill reflection with the surface lobe.
    if (draw.params.w == 0.0 && draw.display.w >= 2.0 && roughness < 0.56) {
        let field = gloss_field(mirrored, roughness);
        let exterior = sky_reflection(mirrored, l, roughness, ground_lit);
        let lining = lining_irradiance(ground_lit) / PI + beam_on(in.window.w) * BEAM_SCATTER * length(l.xy) / PI;
        let day = cabin_under_cloud();
        let pane = exterior * mix(1.0, day * day / (0.17 * gain), draw.params.y);
        let response = field.rgb * lining + field.a * pane;
        let sharp = 1.0 - smoothstep(0.34, 0.56, roughness);
        let strength = sharp * mix(0.46, 0.96, smoothstep(0.06, 0.50, metallic));
        reflected = mix(reflected, response, strength);
    } else if (draw.detail.x == -f32(RELIEF_HANDLED) && draw.params.z == POLISHED_SLEEVE_M && metallic > 0.45) {
        let up = normalize(draw.enu_from_part[2].xyz);
        let fore = normalize(draw.enu_from_part[1].xyz);
        let elevation = dot(up, mirrored);
        let spread = 0.04 + 0.76 * roughness;
        let sill = smoothstep(-0.14 - spread, -0.14 + spread, elevation);
        let brow = smoothstep(0.48 - spread, 0.48 + spread, elevation);
        let wall = 1.0 - smoothstep(0.18, 0.54, dot(fore, mirrored));
        reflected *= 0.19 + wall * (0.18 * sill + 0.75 * (sill - brow));
    }
    // Fresnel of a rough surface's reflection of its surroundings (Fdez-Aguera's fit).
    let env_f = f0 + (max(vec3<f32>(1.0 - roughness), f0) - f0) * pow(1.0 - n_dot_v, 5.0);
    // Baked occlusion shuts out sky and ground light, less in a pale recess than a dark
    // one; reflections go with it except at a glancing view of a smooth finish.
    let ao = mix(shelter, 1.0, draw.sun.w * BOUNCE_FILL);
    let diffuse_ao = multi_bounce(ao, albedo * (1.0 - metallic));
    let specular_ao = specular_occlusion(n_dot_v, ao, roughness);
    let ambient = fill * (vec3<f32>(1.0) - env_f) * (1.0 - metallic) * albedo / PI * diffuse_ao + reflected * env_f * specular_ao;
    var pulse = vec3<f32>(0.0);
    if (SURVEY_LIGHT && draw.lamp.w == -2.0 && draw.params.w <= 4.1) {
        // A point flash at the optical centre lights exactly what the
        // camera sees. Its half vector is v. Use the same GGX material
        // and keep the ambient adaptation, shadow and display paths.
        let r2 = max(dot(world, world), 0.0036);
        let axial = ggx(n_dot_v, roughness) * 0.25 / max(n_dot_v * n_dot_v, 0.05);
        let matte = (vec3<f32>(1.0) - f0) * (1.0 - metallic) * albedo / PI;
        let lobe = f0 * axial * min(n_dot_v * 4.0, 1.0);
        let ndv = select(n_dot_v, clamp(dot(substrate, v), 0.001, 1.0), wet);
        pulse = vec3<f32>(0.91, 0.96, 1.0) * (draw.lamp.x / r2) * (ndv * matte + n_dot_v * lobe);
    }
    let direct = (diffuse + spec * min(n_dot_l * 4.0, 1.0)) * sun * n_dot_l;
    if (wet) {
        let turn = max(dot(substrate, l), 0.0) - n_dot_l;
        return pulse + direct + diffuse * sun * turn + ambient * gain + glow;
    }
    return pulse + direct + ambient * gain + glow;
}

struct CabinLight {
    fill: vec3<f32>,
    reflected: vec3<f32>,
};

// Share of a seated eye's gain that is left under the cloud overhead.
fn cabin_under_cloud() -> f32 {
    return mix(1.0, OVERCAST_CABIN, clamp(sky.horizon.w, 0.0, 1.0));
}

// The Sun's beam on a surface, `traced` 1 in a traced cabin. Under full cloud the sky's
// `sun` is only what still gives an airframe outdoors its shape; none comes in by a window.
fn beam_on(traced: f32) -> vec3<f32> {
    let cloud = clamp(sky.horizon.w, 0.0, 1.0);
    return sky.sun.rgb * mix(1.0, 1.0 - cloud * cloud, step(0.5, traced));
}

// Light on a traced cabin surface: the sky and ground its windows leave open, in the
// direction they lie, and what the lining returns of all that comes in.
fn window_light(in: VertexOut, n: vec3<f32>, mirrored: vec3<f32>, outdoors: vec3<f32>, l: vec3<f32>, ground_lit: f32, gain: f32) -> CabinLight {
    let toward = normalize(in.toward.xyz + vec3<f32>(0.0, 0.0, 1e-4));
    let seen = (sky_irradiance(toward) + ground_irradiance(toward, ground_lit)) / PI;
    let grey = vec3<f32>(dot(seen, vec3<f32>(0.2126, 0.7152, 0.0722)));
    let through = mix(seen, grey, INDOOR_BALANCE);
    let beam = beam_on(in.window.w) * BEAM_SCATTER * length(l.xy) / PI;
    let lining = lining_irradiance(ground_lit) / PI + beam * LINING_TINT;
    // The trace took the vertex normal; a dented or grained one turns to or from the window.
    var turn = dot(n - normalize(in.normal), toward);
    if (draw.detail.x == -f32(RELIEF_SHEARLING)) {
        turn = pile_cosine(dot(n, toward)) - pile_cosine(dot(normalize(in.normal), toward));
    }
    let turned = clamp(1.0 + turn, 0.4, 1.6);
    var out: CabinLight;
    // To the eye inside, the lamps are as bright whatever the daylight and its exposure.
    let seated = draw.params.y;
    let lamps = LAMP_RADIANCE * in.window.z * mix(1.0, TRACED_CABIN_GAIN / (gain * sky.sun.w), seated);
    let light = through * in.window.x * turned + lining * (in.window.y + LEAST_SHARE) + lamps;
    // Compressed only for an eye that sits in the cabin and has adapted to it.
    let level = dot(light, vec3<f32>(0.2126, 0.7152, 0.0722)) * gain * sky.sun.w / (TRACED_CABIN_GAIN * MIDDLE_LIGHT);
    let range = select(CABIN_RANGE, BRIGHT_RANGE, level > 1.0);
    let read = pow(max(level, DIMMEST_LIFT), (range - 1.0) * seated);
    out.fill = PI * light * read;
    // Von Mises-Fisher lobe of the opening, scaled to the open share it was traced from.
    let spread = clamp(in.toward.w, 0.05, 0.98);
    let k = spread * (3.0 - spread * spread) / (1.0 - spread * spread);
    let facing = max(dot(normalize(in.normal), toward), 0.1);
    let peak = clamp(0.5 * in.window.x * k / facing, 0.0, 1.0);
    let window = peak * exp(k * (dot(mirrored, toward) - 1.0));
    // A gloss face mirrors the window at the level the eye reads outdoors, not in shade.
    // What faces a surface by a lamp is mostly lining, not the lamp that lights the surface.
    let shade = (lining * (in.window.y + 2.0 * LEAST_SHARE) + LAMP_MIRRORED * lamps) * min(read, 1.0);
    let pane = mix(outdoors, vec3<f32>(dot(outdoors, vec3<f32>(0.2126, 0.7152, 0.0722))), INDOOR_BALANCE);
    let clouded = cabin_under_cloud();
    out.reflected = mix(shade, pane * mix(1.0, clouded * clouded / (0.17 * gain), seated), window);
    return out;
}

// Daylight through the windows all round, evened out and tinted by the lining it strikes.
fn lining_irradiance(ground_lit: f32) -> vec3<f32> {
    let around = 0.25 * (sky_irradiance(vec3<f32>(1.0, 0.0, 0.0)) + sky_irradiance(vec3<f32>(-1.0, 0.0, 0.0))
        + sky_irradiance(vec3<f32>(0.0, 1.0, 0.0)) + sky_irradiance(vec3<f32>(0.0, -1.0, 0.0)))
        + ground_irradiance(vec3<f32>(1.0, 0.0, 0.0), ground_lit);
    let grey = vec3<f32>(dot(around, vec3<f32>(0.2126, 0.7152, 0.0722)));
    return mix(around, grey, 0.75) * LINING_TINT;
}

// Shade light on a surface inside an enclosed cabin: windows stand round the horizon, so an
// upward face sees the headliner rather than the zenith.
fn cabin_irradiance(n: vec3<f32>, lining: vec3<f32>, ground_lit: f32) -> vec3<f32> {
    let level = normalize(vec3<f32>(n.xy, 0.35 * n.z) + vec3<f32>(1e-4, 0.0, 0.0));
    let direct = sky_irradiance(level) + ground_irradiance(level, ground_lit);
    return mix(direct, lining, LINING_BOUNCE) * (1.0 + 0.18 * n.z);
}

// A diffuse receiver sees a wider patch of ground as it rises. Weight the ground near it by the
// Lambertian view factor of a disc below the receiver. Its radius matches the blocker search,
// with sunlit fill outside that disc. How much of the ground is sunlit fades in over a patch
// that grows with the height, or the edge of the shadow would show as a line on the skin above.
fn ground_bounce(world: vec3<f32>, pixel: vec2<f32>) -> f32 {
    if (shadow.ground_centre.w <= 0.0) {
        return 1.0;
    }
    let below = vec3<f32>(world.xy, shadow.ground_centre.z);
    let height = max(0.0, world.z - below.z);
    let lit = sunlit_share(below, BLOCKER_SEARCH_M + height, pixel);
    let radius_squared = BLOCKER_SEARCH_M * BLOCKER_SEARCH_M;
    let local = radius_squared / (radius_squared + height * height);
    return mix(1.0, mix(sky.ground.w, 1.0, lit), local * shadow.ground_centre.w);
}

@fragment
fn fs_opaque(in: VertexOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let paint = surface(in);
    let color = shade(in, front, paint, vec3<f32>(0.0));
    if (paint.bare) { discard; }
    return vec4<f32>(display(color, EXPOSURE * sky.sun.w), 1.0);
}

// Filter the same exposure as the direct view, in linear colour. The
// receiver supplies the water Fresnel response and final display encoding.
@fragment
fn fs_reflected(in: VertexOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let eye = vec3<f32>(0.0, 0.0, 2.0 * mirror.axis_level.w);
    let paint = surface(in);
    let color = shade(in, front, paint, eye);
    if (paint.bare || in.world.z < mirror.axis_level.w) { discard; }
    return vec4<f32>(filmic(color, EXPOSURE * sky.sun.w), 1.0);
}

// Share of the light crossing a pane that its material's opacity absorbs: clean acrylic
// passes about 92 %, and the opacity an airframe gives its glazing (0.3 for a canopy)
// scales the tint of thicker or laminated panes (assumed).
const GLASS_ABSORPTION: f32 = 0.4;
// Share of the absorbed light dust, crazing and scratches scatter back (assumed).
const GLASS_HAZE: f32 = 0.5;

// A pane of glazing over whatever is drawn behind it: what it mirrors and scatters is
// added, what it reflects away or absorbs is taken from the background.
fn glass(in: VertexOut, front: bool) -> vec4<f32> {
    var n = normalize(in.normal);
    if (!front) {
        n = -n;
    }
    let v = normalize(-in.world);
    let l = normalize(draw.sun.xyz);
    let n_dot_v = clamp(abs(dot(n, v)), 0.0, 1.0);
    // One air-glass surface (n = 1.5), then the pane's two with the bounces between.
    let surface = 0.04 + 0.96 * pow(1.0 - n_dot_v, 5.0);
    let pane = 2.0 * surface / (1.0 + surface);
    // At the high-opacity end the pane acts as a sun filter. Preserve the
    // clear canopy response and let dense tints reach full absorption.
    let filter_density = smoothstep(0.70, 0.95, draw.base_color.a);
    let absorbed = draw.base_color.a * mix(GLASS_ABSORPTION, 1.0, filter_density);
    var radiance = draw.base_color.rgb * absorbed * GLASS_HAZE * (sky_irradiance(n) + ground_irradiance(n, 1.0)) / PI;
    var reflected = 0.0;
    // Seen from outside the pane mirrors the sky and glints in the Sun; seen from inside,
    // through the far side of a canopy, it mirrors the dark cockpit.
    if (front) {
        // A sun filter in the cabin reflects the dark interior.
        reflected = pane * (1.0 - filter_density * draw.params.y);
        radiance += sky_reflection(reflect(-v, n), l, draw.params.x, 1.0) * reflected;
        let h = normalize(l + v);
        let n_dot_l = max(dot(n, l), 0.0);
        let glint = ggx(max(dot(n, h), 0.0), max(draw.params.x, 0.05)) * 0.25 / max(n_dot_v * max(n_dot_l, 0.001), 0.05);
        let f_h = 0.04 + 0.96 * pow(1.0 - clamp(dot(h, v), 0.0, 1.0), 5.0);
        radiance += sky.sun.rgb * sun_visibility(in.world, n, in.clip.xy) * glint * f_h * n_dot_l;
    }
    let alpha = 1.0 - (1.0 - reflected) * (1.0 - absorbed);
    return vec4<f32>(display(radiance, EXPOSURE * sky.sun.w), alpha);
}

// Peak of the opacity an articulation gives a propeller's blur (`disc_opacity` of
// `sim_core::PropellerVisualState`): its share of that peak is how far the solid blades
// have given way to their blur.
const DISC_PEAK_OPACITY: f32 = 0.34;
// Widest chord of a blade as a share of its radius, and the radius shares its root and
// yellow tip reach (assumed: a paddle blade of the period, 10 in wide on a 5 ft 9 in
// radius, tipped 4 in).
const BLADE_CHORD: f32 = 0.145;
const BLADE_ROOT: f32 = 0.14;
const BLADE_TIP_PAINT: f32 = 0.94;

// Chord of a blade at radius share `x`, as a share of the radius: a shank widening to the
// broadest section near mid-span, then narrowing to a rounded tip.
fn blade_chord(x: f32) -> f32 {
    let shank = smoothstep(BLADE_ROOT, 0.45, x);
    let tip = sqrt(max(1.0 - pow(max(x - 0.55, 0.0) / 0.45, 2.0), 0.0));
    return BLADE_CHORD * (0.45 + 0.55 * shank) * tip;
}

// A turning propeller as a camera records it: each point of the disc is covered by a
// blade for the share of the exposure the blade takes to cross it. A short exposure or a
// slow propeller leaves separate ghost blades; a long one an even disc, denser toward
// the hub where the blades are wide for their circle, thinning to nothing at the tips.
fn propeller_disc(in: VertexOut, front: bool) -> vec4<f32> {
    // The disc's texture coordinates span the unit disc about the hub.
    let uv = in.uv;
    let r = length(uv);
    if (r > 1.0 || r < BLADE_ROOT) {
        discard;
    }
    let blades = select(select(2.0, 3.0, draw.params.w > 2.5), 4.0, draw.params.w > 3.5);
    // Angle a blade's chord spans at this radius, and the angle it sweeps while the
    // shutter is open.
    var width = blade_chord(r) / r;
    if blades == 3.0 {
        // Curtiss Electric planform and helical twist at the shutter's centre.
        let pitch = 2.3 / PI;
        let beta = draw.params.x + atan(pitch / r) - atan(pitch / 0.75);
        let chord = 2.0 * (0.055 + 0.030 * sin(PI * (r - 0.2) / 0.85) - 0.20 * max(r - 0.9, 0.0));
        let thickness = mix(0.30, 0.06, saturate((r - 0.2) / 0.8));
        let projected = chord * length(vec2<f32>(cos(beta), thickness * sin(beta)));
        width = mix(0.063, projected, smoothstep(0.174, 0.241, r)) / r;
    } else if blades == 4.0 {
        // Wide-chord square-tip 4-blade turboprop planform and helical twist (HS 54H60-77).
        let pitch = 2.6 / PI;
        let beta = draw.params.x + atan(pitch / r) - atan(pitch / 0.75);
        let shank = smoothstep(BLADE_ROOT, 0.28, r);
        let tip_round = 1.0 - 0.14 * smoothstep(0.92, 1.0, r);
        let chord = mix(0.085, 0.220 * tip_round, shank);
        let thickness = mix(0.28, 0.055, saturate((r - 0.20) / 0.80));
        let projected = chord * length(vec2<f32>(cos(beta), thickness * sin(beta)));
        width = projected / r;
    }
    let sweep = max(draw.params.z, 0.02);
    let theta = atan2(uv.y, uv.x) - draw.params.y;
    let spacing = 2.0 * PI / blades;
    var covered = 0.0;
    for (var i = -1; i <= 1; i++) {
        // Nearest blade and its neighbours: a sweep wider than the spacing overlaps them.
        let d = abs(theta - spacing * (round(theta / spacing) + f32(i)));
        covered += clamp(0.5 * (width + sweep) - d, 0.0, min(width, sweep));
    }
    let presence = clamp(draw.base_color.a / DISC_PEAK_OPACITY, 0.0, 1.0);
    var alpha = clamp(covered / sweep, 0.0, 1.0) * presence;
    // The blur is lit as the blades' flat faces are: by the Sun, sky and ground on the
    // side of the disc that faces the viewer.
    var n = normalize(in.normal);
    if (!front) {
        n = -n;
    }
    let tip_paint = select(draw.base_color.rgb, draw.emissive.rgb, length(draw.emissive.rgb) > 0.05);
    var paint = mix(draw.base_color.rgb, tip_paint, smoothstep(BLADE_TIP_PAINT - 0.005, BLADE_TIP_PAINT + 0.005, r));
    if blades == 4.0 {
        // Wide-chord turboprop blur: grey sweeps from the blades alone, black near the
        // rubber-booted root, with the narrow tip bands averaged into one faint warm edge.
        // A blade that stays over a point for the whole exposure hides what is behind it.
        alpha *= smoothstep(BLADE_ROOT, BLADE_ROOT + 0.06, r) * smoothstep(1.0, 0.985, r);
        let boot = 1.0 - smoothstep(0.36, 0.46, r);
        let tip = smoothstep(0.86, 0.90, r);
        paint = mix(draw.base_color.rgb, vec3<f32>(0.03), boot * 0.85);
        paint = mix(paint, tip_paint, tip * 0.45);
    }
    let light = sky.sun.rgb * max(dot(n, normalize(draw.sun.xyz)), 0.0) + sky_irradiance(n) + ground_irradiance(n, 1.0);
    let rgb = display(paint * light / PI, EXPOSURE * sky.sun.w);
    return vec4<f32>(rgb * alpha, alpha);
}

// True 3D infinity-collimated USAAF Type N-3A/N-3B 50-mil optical reflector gunsight.
// Evaluates angular boresight coordinates purely from the camera ray direction in aircraft
// space (`draw.enu_from_part`), invariant to 6-DoF head translation and stereo VR eye offset.
fn reflector_gunsight(in: VertexOut, front: bool) -> vec4<f32> {
    let ray_enu = normalize(in.world);
    let right_enu = normalize(draw.enu_from_part[0].xyz);
    let fwd_enu = normalize(draw.enu_from_part[1].xyz);
    let up_enu = normalize(draw.enu_from_part[2].xyz);
    let rx = dot(ray_enu, right_enu);
    let ry = dot(ray_enu, up_enu);
    let rz = dot(ray_enu, fwd_enu);
    let ang = vec2<f32>(rx, ry) / max(rz, 0.05);
    // Compute derivatives in uniform control flow before per-face beam-splitter gating.
    let px = max(length(fwidth(ang)), 1e-4);
    let local_n = normalize(in.local_normal);
    let is_pilot_face = front && local_n.y < -0.5 && local_n.z < -0.5;
    let is_outer_face = local_n.y > 0.5 && local_n.z > 0.5;
    // Discard the rear back-face and opposite forward face of the 3.2 mm plate so the
    // combiner never double-darkens the background or shows a smoky circle behind clouds.
    if (!front || is_outer_face) {
        discard;
    }
    if (!is_pilot_face) {
        let rim = glass(in, front);
        return vec4<f32>(rim.rgb * 0.55, rim.a * 0.55);
    }
    // High-clarity anti-reflective beam-splitter coating (~91-94% transmission).
    let n_dot_v = clamp(abs(dot(normalize(in.normal), normalize(-in.world))), 0.0, 1.0);
    let coat_fresnel = 0.035 + 0.065 * pow(1.0 - n_dot_v, 4.0);
    let pane_a = clamp(0.055 + coat_fresnel * 0.45, 0.055, 0.11);
    let pane_rgb = display(
        vec3<f32>(0.45, 0.78, 0.68) * coat_fresnel * 0.45 * max(sky.sun.w, 0.15),
        1.0,
    );
    if (rz <= 0.25) {
        return vec4<f32>(pane_rgb, pane_a);
    }
    let r = length(ang);
    let half_stroke = max(0.00075, 0.75 * px);
    let d_pip = r - max(0.0012, 0.9 * px);
    let d_ring = abs(r - 0.025) - half_stroke;
    let hx = clamp(abs(ang.x), 0.006, 0.036);
    let d_h = length(vec2<f32>(abs(ang.x) - hx, ang.y)) - half_stroke;
    let vy = clamp(abs(ang.y), 0.006, 0.036);
    let d_v = length(vec2<f32>(ang.x, abs(ang.y) - vy)) - half_stroke;
    let dist = min(min(d_pip, d_ring), min(d_h, d_v));
    let core = 1.0 - smoothstep(-0.5 * px, 0.5 * px, dist);
    let halo = exp(-max(dist, 0.0) / 0.004) * 0.14;
    let amber = vec3<f32>(1.0, 0.46, 0.03);
    let reticle = display(amber * (core * 2.8 + halo * 1.2), 1.0);
    // Keep amber crisp over bright sunlit cumulus clouds while preserving clear transmission.
    let out_alpha = clamp(pane_a + core * 0.42, 0.0, 0.90);
    return vec4<f32>(pane_rgb + reticle, out_alpha);
}

// A matt wire; its texture coordinate carries the share of the drawn width it fills.
fn strand(in: VertexOut, front: bool) -> vec4<f32> {
    if (!front) {
        discard;
    }
    let n = normalize(in.normal);
    let l = normalize(draw.sun.xyz);
    let light = sky_irradiance(n) + ground_irradiance(n, 1.0) + sky.sun.rgb * max(dot(n, l), 0.0);
    let share = clamp(in.uv.x, 0.0, 1.0);
    return vec4<f32>(display(draw.base_color.rgb * light / PI, EXPOSURE * sky.sun.w) * share, share);
}

@fragment
fn fs_translucent(in: VertexOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    if (draw.params.w > 7.5) {
        return strand(in, front);
    }
    if (draw.params.w > 6.5) {
        return reflector_gunsight(in, front);
    }
    if (draw.params.w > 1.5) {
        return propeller_disc(in, front);
    }
    return glass(in, front);
}
