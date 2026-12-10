// GPU 3-cascade directional JONSWAP wave spectrum baker (Rgba16Float seamless periodic map).
// Outputs:
//   r = dh/dx (wave slope X)
//   g = dh/dy (wave slope Y)
//   b = normalized wave elevation [-1 .. 1]
//   a = analytical Gerstner Jacobian crest-folding whitecap factor [0 .. 2]

struct SpectrumUniform {
    // x: wind_speed_m_s, y: wind_from_rad, z: elapsed_s, w: cascade_size_m
    params: vec4<f32>,
    // x: chop_scale, y: amplitude_scale, z: cascade_idx (0, 1, 2), w: pad
    flags: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u_spec: SpectrumUniform;

struct FullscreenOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) idx: u32) -> FullscreenOut {
    let uv = vec2<f32>(f32((idx << 1u) & 2u), f32(idx & 2u));
    var out: FullscreenOut;
    out.clip = vec4<f32>(uv * 2.0 - vec2<f32>(1.0), 0.0, 1.0);
    out.uv = vec2<f32>(uv.x, 1.0 - uv.y);
    return out;
}

const PI: f32 = 3.14159265359;
const TAU: f32 = 6.28318530718;

fn hash2(idx: f32, seed: f32) -> f32 {
    return fract(sin(idx * 12.9898 + seed * 78.233) * 43758.5453);
}

// 24 non-commensurate integer lattice modes guaranteeing exact seamless tiling on [0, L]^2.
fn lattice_mode(i: u32, cascade: f32) -> vec2<f32> {
    switch (i) {
        case 0u:  { return vec2<f32>( 1.0,  0.0); }
        case 1u:  { return vec2<f32>( 1.0,  1.0); }
        case 2u:  { return vec2<f32>( 2.0, -1.0); }
        case 3u:  { return vec2<f32>( 2.0,  1.0); }
        case 4u:  { return vec2<f32>( 3.0,  1.0); }
        case 5u:  { return vec2<f32>( 1.0, -3.0); }
        case 6u:  { return vec2<f32>( 3.0, -2.0); }
        case 7u:  { return vec2<f32>( 4.0,  1.0); }
        case 8u:  { return vec2<f32>( 2.0,  4.0); }
        case 9u:  { return vec2<f32>( 5.0, -1.0); }
        case 10u: { return vec2<f32>( 4.0,  3.0); }
        case 11u: { return vec2<f32>( 5.0,  2.0); }
        case 12u: { return vec2<f32>( 3.0, -5.0); }
        case 13u: { return vec2<f32>( 6.0, -1.0); }
        case 14u: { return vec2<f32>( 6.0,  2.0); }
        case 15u: { return vec2<f32>( 5.0, -4.0); }
        case 16u: { return vec2<f32>( 7.0,  1.0); }
        case 17u: { return vec2<f32>( 6.0,  4.0); }
        case 18u: { return vec2<f32>( 7.0, -3.0); }
        case 19u: { return vec2<f32>( 8.0,  2.0); }
        case 20u: { return vec2<f32>( 4.0, -7.0); }
        case 21u: { return vec2<f32>( 9.0, -2.0); }
        case 22u: { return vec2<f32>( 7.0,  6.0); }
        default:  { return vec2<f32>(10.0,  3.0); }
    }
}

@fragment
fn fs_main(in: FullscreenOut) -> @location(0) vec4<f32> {
    let wind_speed = clamp(u_spec.params.x, 0.2, 35.0);
    let w_rad = u_spec.params.y;
    let time_s = u_spec.params.z;
    let L = max(u_spec.params.w, 1.0);
    let chop = clamp(u_spec.flags.x, 0.25, 2.5);
    let amp_scale = u_spec.flags.y;
    let cascade = u_spec.flags.z;

    let downwind = normalize(vec2<f32>(-sin(w_rad), -cos(w_rad)));
    let crosswind = vec2<f32>(-downwind.y, downwind.x);
    let p = in.uv * L;

    // JONSWAP peak wavenumber scaled by inverse wind speed squared (Pierson-Moskowitz peak).
    let g = 9.81;
    let kp = 0.855 * g / max(wind_speed * wind_speed, 2.0);

    var slope = vec2<f32>(0.0, 0.0);
    var height = 0.0;
    var j_xx = 1.0;
    var j_yy = 1.0;
    var j_xy = 0.0;

    for (var i = 0u; i < 24u; i++) {
        let base_m = lattice_mode(i, cascade);
        // Rotate integer lattice approximately by aligning swap/signs while preserving exact integer periodicity on [0, L]^2.
        let sign_x = select(1.0, -1.0, hash2(f32(i), 1.3 + cascade) > 0.68);
        let swap_xy = hash2(f32(i), 7.7 + cascade) > 0.55;
        var nm = vec2<f32>(base_m.x * sign_x, base_m.y);
        if (swap_xy) {
            nm = nm.yx;
        }
        // Align dominant integer modes near the wind vector sign so energy tracks downwind.
        let raw_k = nm * (TAU / L);
        let k_len = max(length(raw_k), 1e-4);
        let k_dir = raw_k / k_len;
        let wind_align = dot(k_dir, downwind);
        let k_signed = select(raw_k, -raw_k, wind_align < -0.15 && hash2(f32(i), 3.1) > 0.22);
        let k_unit = k_signed / k_len;

        // Directional spreading cos^2 + subtle cross-swell + JONSWAP energy envelope.
        let spread = 0.14 + 0.86 * pow(max(dot(k_unit, downwind), 0.0), 1.6);
        let ratio = kp / k_len;
        let jonswap = pow(k_len, -1.65) * exp(-1.25 * min(ratio * ratio, 6.0)) * spread;

        let omega = sqrt(g * k_len);
        let phase_rand = hash2(f32(i), 11.4 + cascade * 5.0) * TAU;
        let phase = dot(k_signed, p) - omega * time_s + phase_rand;

        let amp = amp_scale * chop * min(sqrt(jonswap) * (0.075 + 0.013 * wind_speed), 0.22 / k_len);
        let c = cos(phase);
        let s = sin(phase);

        slope += k_signed * (amp * c);
        height += amp * s;

        // Gerstner horizontal displacement Jacobian (Q_i controls crest pinching without self-intersection).
        let q = clamp(0.45 * chop, 0.0, 0.85) * amp * k_len;
        j_xx -= q * k_unit.x * k_unit.x * s;
        j_yy -= q * k_unit.y * k_unit.y * s;
        j_xy -= q * k_unit.x * k_unit.y * s;
    }

    let det = j_xx * j_yy - j_xy * j_xy;
    let fold = clamp(1.0 - det, 0.0, 2.0);
    return vec4<f32>(slope.x, slope.y, height, fold);
}
