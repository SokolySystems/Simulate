// Fine relief of cloth, fleece, leather, tread and handled paint (see `Relief`), drawn from the
// part-local position in units of the pattern's pitch. It bends the shading normal and
// shades the gaps, and fades out before a pixel spans the pattern, so it cannot shimmer.

const RELIEF_RIBBED: i32 = 1;
const RELIEF_WAFFLE: i32 = 2;
const RELIEF_FLEECE: i32 = 3;
const RELIEF_WEBBING: i32 = 4;
const RELIEF_TREAD: i32 = 5;
const RELIEF_HANDLED: i32 = 6;
const RELIEF_WRINKLED: i32 = 7;
const RELIEF_CELLULAR: i32 = 8;
const RELIEF_LEATHER: i32 = 9;
const RELIEF_TWEED: i32 = 10;
const RELIEF_SHEARLING: i32 = 11;
const RELIEF_CRACKLE: i32 = 12;
// Exact f32 grain pitches reserved within the corresponding relief family.
// The C172 author rejects other users of these pairs (surfaces.py).
const POLISHED_SLEEVE_M: f32 = 0.006;
const PLATED_M: f32 = 0.00043;
const BOOT_WEAR_M: f32 = 0.00145;
const POCKET_GRAIN_M: f32 = 0.00196;
const COVER_FILM_M: f32 = 0.00316;
const COVER_PRINT_M: f32 = 0.00317;
const PHENOLIC_M: f32 = 0.00232;
const GUIDE_RUB_M: f32 = 0.00172;
const WHEEL_HIDE_M: f32 = 0.00104;
const WHEEL_ENAMEL_M: f32 = 0.0065;
const COAMING_HIDE_M: f32 = 0.00102;
const FOLDED_VINYL_M: f32 = 0.00118;
const BENCH_HIDE_M: f32 = 0.0038;
const WRINKLE_PAINT_M: f32 = 0.00092;
const ANODIZED_M: f32 = 0.000105;

// Pitch of leather's pores as a share of that of its dimples (assumed).
const PORE_SHARE: f32 = 0.045;

// The two coordinates along a surface that faces mostly along one local axis.
fn relief_plane(p: vec3<f32>, facing: vec3<f32>) -> vec2<f32> {
    let a = abs(facing);
    if (a.x > a.y && a.x > a.z) {
        return p.yz;
    }
    if (a.y > a.z) {
        return p.xz;
    }
    return p.xy;
}

// The yarn on top at `uv` of a plain weave: x across it in yarns, y along it.
fn yarn_at(uv: vec2<f32>) -> vec2<f32> {
    let cell = floor(uv);
    let weft = fract(0.5 * (cell.x + cell.y)) > 0.25;
    return select(uv.yx + vec2<f32>(57.0, 0.0), uv, weft);
}

// How much lighter a tweed's flecked yarns make it at `uv`, about 0. The flecks are several
// yarns long and each size fades before a pixel spans it.
fn tweed_fleck(uv: vec2<f32>, pixel: f32) -> f32 {
    let yarn = yarn_at(uv);
    let strand = value_noise(vec3<f32>(floor(yarn.x) * 3.7, yarn.y * 0.35, 1.0)) - 0.5;
    let slub = value_noise(vec3<f32>(uv.x * 0.16, uv.y * 0.5, 7.0)) + value_noise(vec3<f32>(uv.x * 0.5, uv.y * 0.16, 11.0)) - 1.0;
    return strand * (1.0 - smoothstep(0.3, 1.0, pixel)) + 0.8 * slub * (1.0 - smoothstep(1.0, 3.0, pixel));
}

// A soft cosine lobe for light scattered among the fibres. Integrating
// the smoothed positive part of mu + 0.36 over the sphere gives 1.873 pi.
fn pile_cosine(mu: f32) -> f32 {
    let u = mu + 0.36;
    return (u + sqrt(u * u + 0.0064)) * (0.5 / 1.873);
}

// Sample independent volumes at three orientations. Each layer has a
// fixed pitch in millimetres. Filter its variance continuously with the
// projected footprint, without a transition at a particular view angle.
fn pile_layer(p: vec3<f32>, spacing: f32, footprint: f32) -> vec3<f32> {
    let spin = mat3x3<f32>(vec3<f32>(2., 2., -1.), vec3<f32>(-1., 2., 2.), vec3<f32>(2., -1., 2.)) * (1.0 / 3.0);
    let q = p / spacing;
    let fibres = vec3<f32>(value_noise(q), value_noise(spin * q + vec3<f32>(7.1)),
                            value_noise(transpose(spin) * q - vec3<f32>(19.3)));
    let ratio = footprint / spacing;
    return (fibres - vec3<f32>(0.5)) / (1.0 + 0.58 * ratio * ratio);
}

// One tipped lock per staggered site in the fleece volume. Slicing the
// volume keeps the same scale as the cushion turns under at the apron.
fn lock_pair(p: vec3<f32>) -> mat2x3<f32> {
    let cell = floor(p);
    var a = vec3<f32>(4.0);
    var b = a;
    for (var i = 0; i < 27; i++) {
        let k = cell + vec3<f32>(f32(i % 3), f32(i / 3 % 3), f32(i / 9)) - 1.0;
        let q = fract(k * vec3<f32>(0.1031, 0.1030, 0.0973));
        let s = q + vec3<f32>(dot(q, q.yxz + 33.33));
        let site = k + 0.13 + 0.74 * fract((s.xxy + s.yzz) * s.zyx);
        let d = p - site;
        if (dot(d, d) < dot(a, a)) {
            b = a;
            a = d;
        } else if (dot(d, d) < dot(b, b)) {
            b = d;
        }
    }
    return mat2x3<f32>(a, b);
}

// The touching flanks follow the difference of the two nearest distances.
// Their shallow channel runs out at each rounded cap. Dimensions in mm.
fn shearling(finish: Finish, local: vec3<f32>, n: vec3<f32>, pixel: f32) -> Finish {
    var out = finish;
    let pos = (draw.enu_from_part * vec4<f32>(local, 1.0)).xyz;
    let range = length(pos);
    let facing = dot(normalize(-pos), finish.normal);
    let p = 1000.0 * local;
    let curl = pile_layer(p, 28.0, pixel);
    let pad = 1.0 - smoothstep(-233.0, -170.0, p.z);
    // Integrate the change of pitch along the nap. The derivative
    // of t below ranges from 1/3 to 1, without a change of phase at
    // the boundary of a tuft. The locks hang longer over the waist.
    let drop = mix(p.z, p.y, pad);
    let phase = 0.039 * drop + 0.008 * p.x;
    let wave = 0.052 * drop + 0.024 * p.x;
    let waist = mix(1.0 - smoothstep(-137.0, 160.0, p.z), 0.84, pad);
    let lean = 0.33 * cos(wave) + 0.27 * sin(phase);
    let axis = normalize(vec3<f32>(lean, pad, 1.0 - pad));
    let lay = normalize(axis + 0.74 * curl);
    // Matted fibres on the rubbed outer bolster of the pilot cover.
    let centre = -418.0 + 0.22 * (p.z - 74.0) + 8.0 * curl.z;
    let zone = (p.xz - vec2<f32>(centre, 74.0)) / vec2<f32>(34.0, 125.0);
    let wear = exp(-dot(zone, zone)) * smoothstep(-0.54, 0.53, n.y);
    let broad = 0.12 * tanh(2.2 * curl.y + 1.3 * curl.z + 0.44 * cos(phase));
    let resolve = (1.0 - smoothstep(0.78, 1.63, range)) / (1.0 + 0.41 * pixel * pixel);
    let rim = 1.0 - facing * facing;
    out.albedo *= (1.0 + broad) * (1.0 + 0.31 * rim * rim);
    out.albedo *= vec3<f32>(1.0) - wear * vec3<f32>(0.24, 0.30, 0.36);
    out.beam_access = 0.93;
    out.roughness = 0.94;
    if (resolve > 0.0) {
        let pitch = 4.78;
        let fold = pile_layer(p, 3.3, pixel);
        let fuzz = pile_layer(p, 0.88, pixel);
        let t = (sin(phase) / 0.039 - drop) / 3.0;
        let bend = 5.9 * sin(wave) - 6.2 * cos(phase);
        let flow = vec3<f32>(bend, pad*t, (1.0-pad)*t);
        let grain = 1.0 - 0.39 * waist;
        let q = p + flow + 7.0 * curl + grain *
              (3.26 * fold + 2.40 * fuzz + 1.86 * pile_layer(p, 0.42, pixel));
        // Seen across the turn and from the back, the laid tips hide
        // the partings. Keep the fine strands across the whole surface.
        let face = max(pad, smoothstep(-0.06, 0.56, n.y));
        let relief = (0.22 + 0.78 * face) * (1.0 - 0.32 * wear);
        let pair = lock_pair(q / pitch);
        let a = pair[0];
        let b = pair[1];
        let da = sqrt(dot(a, a) + 0.0025);
        let db = sqrt(dot(b, b) + 0.0025);
        let gap = db - da;
        // Where locks lean across one another, loose tips bridge the
        // divide. Keep the full crease where they part.
        let normal = normalize(a - b);
        let lean = dot(lay, normal);
        let parting = (1.0 - 0.97 * lean * lean) * (0.56 + 0.43 * sin(5.6 * fold.y + 2.1 * curl.z));
        let width = 0.35;
        let groove = exp(-gap * gap / (width * width));
        let cap = exp(-2.5 * dot(a, a));
        // h = 0.54 * cap - 0.28 * parting * groove. Project its gradient into the cloth.
        let slope = (-2.7 * cap * a + (0.56 * parting * gap * groove / (width * width))
                    * (b / db - a / da)) / pitch;
        // Millimetre wisps leave the crest at a slight angle, then lie
        // along the nap. Keep the natural variation of the cap normals.
        let tips = fuzz - dot(fuzz, lay) * lay;
        let g = relief * (slope - (1.0 - cos(phase)) / 3.0 * dot(slope, axis) * axis)
              + (0.26 + 0.14 * face) * tips;
        let tilt = (draw.enu_from_part * vec4<f32>(g - dot(g, n) * n, 0.0)).xyz;
        out.normal = normalize(finish.normal - resolve * tilt);
        // A 5% streak along the tuft interior. The free ends scatter
        // more diffusely than the flanks. Preserve the spatial mean.
        let fibre = a * pitch - 1.98 * fuzz + 1.2 * fold;
        let strand = value_noise((fibre - 0.77 * dot(fibre, lay) * lay) / 0.48) - 0.5;
        let hair = 0.05 * sin(7.0 * strand) * (1.0 - groove) / (1.0 + pixel * pixel);
        let body = 0.22 * (cap - 0.54) - 0.116 * parting * (groove - 0.60);
        out.albedo *= 1.0 + resolve * (relief * body + hair);
        // At opposition exposed tips return more light than the fibre
        // ends tucked between locks. This varies the area within the
        // scattering lobe, separately from visibility of the source.
        out.fibre_return = resolve * relief * (0.75 + 0.25 * facing * facing)
                         * (1.23 * (cap - 0.54) - 0.74 * parting * (groove - 0.60) + 2.36 * hair);
        out.beam_access = 0.93 - 0.11 * resolve * relief * (parting * groove - 0.30);
    }
    return out;
}

// Height of the pattern in 0..1 at `p`.
// A pressed skin has rounded islands, with a short shoulder down to the
// shared valley. Compute the slope together with the two nearest sites,
// so a glint doesn't depend on the direction of a finite difference.
fn pebble(finish: Finish, p: vec3<f32>, facing: vec3<f32>, near: f32, roll: bool) -> Finish {
    let a = abs(facing);
    let turn = select(0.0, 0.36, roll && a.y > a.z);
    let ratio = vec2<f32>(1.39 - turn, 1.29 + 0.63 * turn);
    let pore = value_noise(p * 2.4);
    let q = relief_plane(p, facing) * ratio + vec2<f32>(0.23 * pore, 0.21 * value_noise(p.zxy * 1.87));
    let cell = floor(q);
    var first = vec3<f32>(0., 0., 8.);
    var other = first;
    for (var i = 0; i < 9; i++) {
        let k = cell + vec2<f32>(f32(i % 3), f32(i / 3)) - 1.0;
        let seed = fract(k.xyx * vec3<f32>(0.1031, 0.1137, 0.0973));
        let s = seed + vec3<f32>(dot(seed, seed.yzx + vec3<f32>(34.11)));
        let d = q - k - 0.056 - 0.888 * fract((s.xx + s.yz) * s.zy);
        let site = vec3<f32>(d, dot(d,d));
        if (site.z < first.z) {
            other = first;
            first = site;
        } else if (site.z < other.z) {
            other = site;
        }
    }
    let axis = other.xy - first.xy;
    let inv = inverseSqrt(max(dot(axis, axis), 0.01));
    let t = clamp((other.z - first.z) * inv * 2.3, 0.0, 1.0);
    let top = t * t * (3.0 - 2.0 * t);
    let slope = ratio * (axis * inv * (0.76 * t * (1.0 - t)) - (0.41 + 0.29 * pore) * first.xy * top);
    var g = vec3<f32>(slope, 0.0);
    if (a.x > max(a.y, a.z)) {
        g = g.zxy;
    } else if (a.y > a.z) {
        g = g.xzy;
    }
    let tilt = (draw.enu_from_part * vec4<f32>(g, 0.0)).xyz;
    var out = finish;
    out.normal = normalize(out.normal - near * (tilt - out.normal * dot(out.normal, tilt)));
    out.albedo *= 1.0 + near * (0.32 * (top - 0.62) + 0.12 * (pore - 0.5) - 0.08 * (first.z - 0.2));
    out.roughness = clamp(out.roughness + near * (0.108 - 0.142 * top), 0.16, 1.0);
    return out;
}

fn relief_height(kind: i32, pitch: f32, p: vec3<f32>, facing: vec3<f32>) -> f32 {
    let uv = relief_plane(p, facing);
    if (kind == RELIEF_WAFFLE) {
        // Holes at the corners and centres of a square net.
        let net = cos(2.0 * PI * uv.x) * cos(2.0 * PI * uv.y);
        return 1.0 - smoothstep(0.1, 0.8, net);
    }
    if (kind == RELIEF_FLEECE) {
        let curl = p + 1.6 * vec3<f32>(value_noise(p * 0.5), value_noise(p.yzx * 0.5), 0.0);
        return 0.65 * value_noise(curl) + 0.35 * value_noise(curl * 2.3);
    }
    if (kind == RELIEF_WEBBING) {
        let zigzag = 8.0 * abs(fract(uv.x / 16.0) - 0.5);
        return 0.5 + 0.5 * sin(2.0 * PI * (uv.y + 2.0 * zigzag));
    }
    if (kind == RELIEF_TREAD) {
        // Three raised bars to a cell, turned a quarter in every other cell.
        let q = vec2<f32>(uv.x + uv.y, uv.x - uv.y) * 0.7071 / 3.0;
        let cell = floor(q);
        let turned = fract(0.5 * (cell.x + cell.y)) > 0.25;
        let f = select(fract(q), fract(q).yx, turned);
        let bar = smoothstep(0.18, 0.32, 0.5 - abs(fract(f.x * 3.0) - 0.5));
        return bar * smoothstep(0.03, 0.12, 0.5 - abs(f.y - 0.5));
    }
    if (kind == RELIEF_CRACKLE) {
        if (pitch > 0.001) {
            let enamel = value_noise(p * 1.72 + 0.28 * value_noise(p * 3.2));
            return 0.25 + 0.41 * smoothstep(0.25, 0.69, enamel) + 0.34 * value_noise(p * 3.1);
        }
        // Granules in the baked finish break up the specular lobe.
        let coarse = value_noise(1.84 * p);
        let grit = value_noise(3.28 * p + vec3<f32>(coarse * 0.43));
        return 0.2 + 0.49 * coarse + 0.31 * grit;
    }
    if (kind == RELIEF_WRINKLED) {
        let ridge = abs(value_noise(p + 1.5 * value_noise(p * 0.6)) - 0.5);
        return smoothstep(0.0, 0.22, ridge);
    }
    if (kind == RELIEF_LEATHER) {
        // The hide lies smooth over its padding, but for soft dimples.
        return 0.6 + 0.7 * (value_noise(p * 0.45) - 0.5) + 0.3 * (value_noise(p * 1.1) - 0.5);
    }
    if (kind == RELIEF_TWEED) {
        // Round yarns, over and under each other.
        let yarn = yarn_at(uv);
        let across = 2.0 * fract(yarn.x) - 1.0;
        return 1.0 - across * across;
    }
    return 0.5;
}

// Height of a cloth laid by the surface's own coordinates, at `q` in pitches along and round it.
fn cloth_height(kind: i32, q: vec2<f32>) -> f32 {
    if (kind == RELIEF_RIBBED) {
        // Worn wool: the ribs wander a little and their nap breaks them up.
        let wander = 0.5 * value_noise(vec3<f32>(q.x * 0.05, q.y * 0.3, 0.0));
        let nap = value_noise(vec3<f32>(q.x * 0.7, q.y * 1.9, 3.0));
        return sqrt(abs(sin(PI * (q.y + wander)))) * (0.70 + 0.45 * nap);
    }
    let net = (0.5 + 0.5 * cos(2.0 * PI * q.x)) * (0.5 + 0.5 * cos(2.0 * PI * q.y));
    return 1.0 - smoothstep(0.25, 0.85, net);
}

// x slope of the relief, y how much darker its gaps are than its crowns
fn relief_strength(kind: i32) -> vec2<f32> {
    switch kind {
        case RELIEF_RIBBED: { return vec2<f32>(0.20, 0.55); }
        case RELIEF_WAFFLE: { return vec2<f32>(0.14, 0.75); }
        case RELIEF_FLEECE: { return vec2<f32>(0.75, 0.70); }
        case RELIEF_CRACKLE: { return vec2<f32>(0.052, 0.095); }
        case RELIEF_WEBBING: { return vec2<f32>(0.07, 0.30); }
        case RELIEF_TREAD: { return vec2<f32>(0.10, 0.40); }
        case RELIEF_WRINKLED: { return vec2<f32>(0.10, 0.12); }
        case RELIEF_CELLULAR: { return vec2<f32>(0.14, 0.75); }
        case RELIEF_LEATHER: { return vec2<f32>(0.06, 0.04); }
        case RELIEF_TWEED: { return vec2<f32>(0.10, 0.28); }
        default: { return vec2<f32>(0.0, 0.0); }
    }
}

// Wears `finish` with a cloth laid by the surface's own coordinates `uv`, metres. The slope
// follows from how height and place change from pixel to pixel, as the coordinates carry no
// frame of their own.
fn clothed(finish: Finish, kind: i32, pitch: f32, local: vec3<f32>, local_normal: vec3<f32>, uv: vec2<f32>) -> Finish {
    var out = finish;
    let q = uv / max(pitch, 1e-4);
    let qx = dpdx(q);
    let qy = dpdy(q);
    let px = dpdx(local) / max(pitch, 1e-4);
    let py = dpdy(local) / max(pitch, 1e-4);
    let pixel = max(length(qx), length(qy));
    let near = 1.0 - smoothstep(0.22, 0.75, pixel);
    // The flat ends of a cushion carry no coordinates, and so no cloth to draw.
    if (near <= 0.0 || pixel <= 0.0) {
        return out;
    }
    let strength = relief_strength(kind);
    let step = 0.06;
    let h = cloth_height(kind, q);
    let rise = vec2<f32>(
        cloth_height(kind, q + vec2<f32>(step, 0.0)) - h,
        cloth_height(kind, q + vec2<f32>(0.0, step)) - h,
    ) / step;
    let n = normalize(local_normal);
    let across_y = cross(py, n);
    let across_x = cross(n, px);
    let area = dot(px, across_y);
    let slope = (dot(rise, qx) * across_y + dot(rise, qy) * across_x) * sign(area) / max(abs(area), 1e-6);
    let bend = (draw.enu_from_part * vec4<f32>(slope, 0.0)).xyz * strength.x * near;
    out.normal = normalize(out.normal - (bend - out.normal * dot(out.normal, bend)));
    let shade = 1.0 + strength.y * (h - 0.6) * near;
    out.albedo *= shade;
    out.occlusion *= min(shade, 1.0);
    return out;
}

// Two scales of powder coat. Resolved ridges turn the normal. Above
// the Nyquist limit their spread becomes part of the roughness instead.
// Sample in part space, including the returns around instrument cut-outs.
fn powder_coat(finish: Finish, p: vec3<f32>, footprint: f32) -> Finish {
    var out = finish;
    let wide = 1.0 - smoothstep(0.45, 1.45, footprint);
    if (wide <= 0.0) {
        return out;
    }
    let fine = 1.0 - smoothstep(0.14, 0.50, footprint);
    let fold = value_noise(p * 0.79) - 0.5;
    let islands = value_noise(p * 1.76 + vec3<f32>(0.63 * fold)) - 0.5;
    let peaks = value_noise(p.yzx * 2.17 + vec3<f32>(0.41 * islands, 0.0, 5.3)) - 0.5;
    let rise = 0.38 * fold * wide + (0.55 * islands + 0.36 * peaks) * fine;
    let slope = vec3<f32>(islands - 0.44 * peaks, peaks, -peaks - 0.23 * islands);
    let bend = (draw.enu_from_part * vec4<f32>(slope, 0.0)).xyz * (0.57 * fine);
    out.normal = normalize(out.normal + bend - out.normal * dot(out.normal, bend));
    out.roughness = clamp(out.roughness - 0.067 * fine - 0.284 * rise, 0.22, 0.82);
    out.albedo *= 1.0 + rise;
    return out;
}

// A vertical lay left under the flap plate's tinted anodizing. Both
// scales average away at the pilot eye, first across then along the lay.
fn brushed_plate(finish: Finish, local: vec3<f32>, metres: f32) -> Finish {
    var out = finish;
    let fine = 1.0 - smoothstep(0.000065, 0.00027, metres);
    let haze = 1.0 - smoothstep(0.00033, 0.0015, metres);
    if (haze <= 0.0) {
        return out;
    }
    let streak = value_noise(local * vec3<f32>(8850.0, 552.0, 296.0)) - 0.5;
    let bloom = value_noise(local * vec3<f32>(608.0, 121.0, 186.0)) - 0.5;
    let mark = streak * fine + 0.42 * bloom * haze;
    out.albedo *= 1.0 + 0.37 * mark;
    out.roughness = clamp(out.roughness - 0.21 * mark, 0.16, 0.65);
    return out;
}

// Dull oxide in the recesses of plated hardware and the finer circumferential
// tracks left on machined stock. The long runs are nearly along local Y.
// Filter each scale in part space before the pilot can resolve individual pits.
fn plating(finish: Finish, p: vec3<f32>, pixel: f32) -> Finish {
    var out = finish;
    let broad = 1.0 - smoothstep(1.8, 5.4, pixel);
    if (broad <= 0.0) {
        return out;
    }
    let fine = 1.0 - smoothstep(0.19, 0.89, pixel);
    let ox = value_noise(p * vec3<f32>(0.52, 0.14, 0.49)) - 0.5;
    let satin = value_noise(p.yxz * vec3<f32>(1.53, 0.17, 0.23)) - 0.5;
    let speck = value_noise(p * 1.32) - 0.5;
    let stain = ox * broad;
    let lathe = (satin + 0.67 * speck) * fine;
    let grain = vec3<f32>(speck, 1.42 * satin, ox - speck);
    let bend = (draw.enu_from_part * vec4<f32>(grain, 0.0)).xyz * (0.118 * fine);
    out.normal = normalize(out.normal + bend - out.normal * dot(out.normal, bend));
    out.albedo *= (1.0 + 0.38 * stain + 0.32 * lathe);
    out.albedo.b *= 1.0 - 0.36 * max(0.0, -stain);
    out.roughness = clamp(out.roughness - 0.23 * stain - 0.127 * lathe, 0.13, 0.58);
    return out;
}

// Wears `finish` with relief `kind` at `pitch` metres.
// The casting carries its own wear map. S measures rubbing on each
// land and T the intensity of use. Filter the pits separately from the
// chipped paint and leave a continuous worn rim at normal eye distances.
fn rubbed_metal(finish: Finish, p: vec3<f32>, pixel: f32, st: vec2<f32>) -> Finish {
    let fine = 1.0 - smoothstep(0.11, 0.42, pixel);
    let medium = 1.0 - smoothstep(0.38, 1.2, pixel);
    let rub_area = (value_noise(p * 0.179) - 0.5) * (1.0 - smoothstep(2.0, 5.0, pixel));
    let broken = (value_noise(p * 0.879) - 0.5) * medium;
    let nicks = (value_noise(p.zxy * 3.40) - 0.5) * fine;
    let abrasion = (value_noise(p * vec3<f32>(5.18, 1.21, 0.68)) - 0.5) * fine;
    let exposure = st.x * st.y + 0.362 * rub_area + 0.225 * broken + 0.236 * nicks + 0.137 * abrasion;
    let aa = 0.146 + 0.13 * (1.0 - medium);
    let alloy = smoothstep(0.709 - aa, 0.709 + aa, exposure);
    let buff = smoothstep(0.29, 0.65, exposure) * (1.0 - alloy);
    var out = finish;
    let scuffed = finish.albedo * (1.0 + 0.4 * rub_area + 0.72 * nicks) + 0.021 * buff;
    let bright = vec3<f32>(0.789, 0.624, 0.477) * (1.0 + 0.29 * broken + 0.43 * nicks);
    out.albedo = mix(scuffed, bright, alloy);
    out.metallic = mix(out.metallic, 0.286, alloy);
    out.roughness = clamp(mix(out.roughness, 0.303, alloy) - 0.060 * buff + 0.16 * abrasion, 0.21, 0.59);
    let slope = vec3<f32>(abrasion, nicks, broken);
    let bend = (draw.enu_from_part * vec4<f32>(slope, 0.0)).xyz;
    out.normal = normalize(out.normal + 0.17 * bend);
    return out;
}

// The optically thin cover shares the underlying paper's colour. A
// single opaque receiver keeps the film and print in the same depth
// order even at the very oblique angles from the other seat.
fn covered_sheet(finish: Finish, local: vec3<f32>, uv: vec2<f32>, pitch: f32, pixel: f32) -> Finish {
    let p = local * 315.0;
    let near = 1.0 - smoothstep(0.13, 0.61, pixel);
    let crease = value_noise(p * vec3<f32>(0.26,0.34,0.086)) - 0.5;
    let cloud = value_noise(p * 0.19) - 0.5;
    let mark = (value_noise(p * vec3<f32>(1.8, 2.5, 7.1)) - 0.5) * near;
    let grain = (value_noise(p.zxy * 6.34) - 0.5) * near;
    var out = finish;
    if (pitch == COVER_PRINT_M) {
        let rear = 1.0 - smoothstep(0.70, 0.74, local.y);
        let stain = smoothstep(0.31, 0.94, uv.y + cloud * 0.36 + mark * 0.09) * rear;
        let edge = smoothstep(0.86, 0.997, abs(2.0 * uv.x - 1.0));
        let stock = mix(vec3<f32>(1.02,1.0,0.965), vec3<f32>(0.92,0.783,0.585),
                        clamp(stain + 0.17 * edge + grain * 0.058, 0.0, 1.0));
        // Retain the soft carbon impression under the film.
        out.albedo = mix(out.albedo, vec3<f32>(0.385,0.33,0.286), 0.138 + 0.18 * grain) * stock;
    } else {
        let smudge = smoothstep(0.64, 0.93, cloud + mark + 0.23);
        out.albedo *= 1.0 + 0.41 * crease + 0.32 * grain - 0.55 * smudge;
    }
    let slope = (draw.enu_from_part * vec4<f32>(grain, crease, 0.58 * cloud + 0.4 * mark, 0.0)).xyz;
    out.normal = normalize(out.normal + (0.13 + 0.24 * near) * slope);
    out.roughness = clamp(0.225 + 0.19 * mark + 0.11 * cloud, 0.11, 0.34);
    return out;
}

// Small scratches in enamel widen and fade as the pixel footprint grows.
// Coordinates here are millimetres on the aft face of the casting.
fn paint_cut(q: vec2<f32>, a: vec2<f32>, b: vec2<f32>, mm: f32) -> f32 {
    let v = b - a;
    let u = clamp(dot(q - a, v) / dot(v, v), 0.0, 1.0);
    let d = length(q - a - v * u);
    let w = (0.18 + 0.14 * sin(PI * u)) * (1.0 - abs(u - 0.51));
    let width = max(w, 0.73 * mm);
    return (w / width) * (1.0 - smoothstep(0.0, 1.5 * width, d));
}

fn wheel_paint(finish: Finish, local: vec3<f32>, p: vec3<f32>, pixel: f32) -> Finish {
    let mm = pixel * WHEEL_ENAMEL_M * 1000.0;
    let near = 1.0 - smoothstep(0.48, 2.5, mm);
    let palm = value_noise(p * 0.83) - 0.5;
    let fleck = value_noise(p * 6.4) - 0.5;
    var out = finish;
    out.roughness = clamp(out.roughness + 0.09 * palm + 0.062 * near * fleck, 0.15, 0.37);
    out.albedo *= 1.0 + 0.19 * palm + 0.48 * near * fleck;
    // Scuffed heel of the pilot's right grip in the 1831 close-up.
    let q = 1000.0 * local.xz + vec2<f32>(120.0, -180.0);
    if (local.y < 0.437 && abs(q.x) < 48.0 && abs(q.y) < 22.0) {
        let cut = paint_cut(q, vec2<f32>(1.4, -6.6), vec2<f32>(5.7, 8.2), mm)
            + 0.67 * paint_cut(q, vec2<f32>(4.6, -3.6), vec2<f32>(7.8, 8.2), mm)
            + 0.61 * paint_cut(q, vec2<f32>(10.7, 3.5), vec2<f32>(15.4, -4.6), mm)
            + 0.45 * paint_cut(q, vec2<f32>(-23.8, -1.1), vec2<f32>(-15.9, 3.3), mm)
            + 0.32 * paint_cut(q, vec2<f32>(-38.3, -3.0), vec2<f32>(-27.7, -8.9), mm);
        let smear = vec2<f32>((q.x - 2.0) / 26.0, q.y / 7.5);
        let dull = exp(-dot(smear, smear)) * (0.77 + 0.53 * fleck * near + 0.28 * palm);
        out.albedo += vec3<f32>(0.86, 0.91, 1.0) * (0.149 * cut * near + 0.027 * dull);
        out.roughness += 0.138 * cut * near + 0.058 * dull;
    }
    return out;
}

// S crosses the mould split at 0.5 and T measures radius. Both and the
// fine grain remain in the spinning part's frame. Average the narrow seam
// across a pixel before lighting so it never becomes a chain of glints.
fn moulded_rim(finish: Finish, p: vec3<f32>, pixel: f32, uv: vec2<f32>) -> Finish {
    var out = finish;
    let mm = pixel * PHENOLIC_M * 1000.0;
    let broad = 1.0 - smoothstep(0.82, 3.4, mm);
    let near = 1.0 - smoothstep(0.16, 0.73, mm);
    let touch = smoothstep(0.868, 0.967, uv.y);
    let spread = max(0.109, 0.71 * mm);
    let line = (0.109 / spread) * (1.0 - smoothstep(0.0, 1.66 * spread, abs(uv.x - 0.5) * 12.0));
    let cloudy = broad * (value_noise(p * 0.51) - 0.5);
    let grain = near * (value_noise(p * 3.86) - 0.5);
    let fleck = near * (value_noise(p.zyx * 4.31 + vec3<f32>(19.0)) - 0.5);
    let rubbing = near * (value_noise(p * vec3<f32>(4.81, 1.66, 1.73)) - 0.5);
    let frost = vec3<f32>(rubbing - 0.24 * grain, fleck, grain - 0.42 * fleck);
    let lift = (draw.enu_from_part * vec4<f32>(frost * 0.098, 0.0)).xyz;
    out.normal = normalize(out.normal + lift - out.normal * dot(lift, out.normal));
    out.albedo *= 1.0 + 0.137 * cloudy + 0.29 * grain + 0.163 * rubbing + 0.72 * line;
    out.roughness = clamp(out.roughness + 0.049 * cloudy + 0.054 * grain
        + 0.074 * (1.0 - touch) - 0.014 * touch + 0.071 * line, 0.20, 0.56);
    return out;
}

// Wear on the cadmium-coloured return and the guide behind the bent index.
// Their different wear fields share a scale. No transfer to the adjacent ink.
fn guide_finish(finish: Finish, p: vec3<f32>, pixel: f32, uv: vec2<f32>) -> Finish {
    var out = finish;
    let close = 1.0 - smoothstep(0.09, 0.44, pixel);
    let broad = 1.0 - smoothstep(0.68, 1.9, pixel);
    let stain = (value_noise(p * 0.64) - 0.5) * broad;
    let pits = (value_noise(p * 2.35) - 0.5) * close;
    let bloom = (value_noise(p.zyx * 3.3) - 0.5) * close;
    let patina = 0.58 * stain + 0.51 * pits + 0.32 * bloom;
    let face = uv.y > 0.5;
    let loss = smoothstep(0.19, 0.78, uv.x + patina * select(1.0, 0.55, face));
    let shade = select(vec3<f32>(0.030, 0.026, 0.022), vec3<f32>(0.098, 0.096, 0.104), face);
    let pits_scale = select(1.0, 0.92 - 0.35 * loss, face);
    out.albedo = mix(out.albedo, shade, loss) * (1.0 + 1.29 * pits_scale * patina);
    out.roughness = clamp(out.roughness + (0.22 * pits - 0.30 * bloom) * pits_scale, 0.28, 0.86);
    let bevel = vec3<f32>(bloom, -pits, pits - 0.37 * stain);
    let lift = (draw.enu_from_part * vec4<f32>(bevel * 0.38 * pits_scale, 0.0)).xyz;
    out.normal = normalize(out.normal + lift - out.normal * dot(lift, out.normal));
    return out;
}

fn relieved(finish: Finish, kind: i32, pitch: f32, local: vec3<f32>, local_normal: vec3<f32>, uv: vec2<f32>) -> Finish {
    if (kind == RELIEF_RIBBED || kind == RELIEF_CELLULAR) {
        return clothed(finish, kind, pitch, local, local_normal, uv);
    }
    var out = finish;
    let p = local / max(pitch, 1e-4);
    let dx = dpdx(p);
    let dy = dpdy(p);
    let pixel = max(length(dx), length(dy));
    if (kind == RELIEF_CRACKLE && pitch == WRINKLE_PAINT_M) {
        return powder_coat(finish, p, pixel);
    }
    if (kind == RELIEF_CRACKLE && pitch == ANODIZED_M) {
        return brushed_plate(finish, local, pixel * pitch);
    }
    // The floor's 2.4 mm loop yarn carries dye variation even where the
    // smaller normal detail averages away. Sample in metres on the installed
    // fabric, including the rolled edges. Each frequency fades independently.
    if (kind == RELIEF_FLEECE && pitch > 0.002) {
        let footprint = sqrt(0.5 * (dot(dx, dx) + dot(dy, dy)));
        let drift = value_noise(p * 0.19) - 0.5;
        let yarn = p + vec3<f32>(0.45 * drift, 0.63 * drift, 0.0);
        let wool = value_noise(yarn * 4.08);
        let tuft = smoothstep(0.28, 0.73, wool) - 0.5;
        let tips = value_noise(yarn.yzx * 6.67 + vec3<f32>(9.5)) - 0.5;
        let fine = 1.0 - smoothstep(0.08, 0.24, footprint);
        let coarse = 1.0 - smoothstep(0.15, 0.45, footprint);
        let ground = 1.0 - smoothstep(0.94, 2.8, footprint);
        let heel = (abs(local.xy) - vec2<f32>(0.247, 0.572)) / vec2<f32>(0.132, 0.096);
        let wear = (1.0 - smoothstep(0.25, 1.45, length(heel))) * step(0.0, local.y);
        let shade = (0.44 * tuft * coarse + 0.90 * tips * fine) * (1.0 - 0.38 * wear);
        out.albedo *= 1.0 + 0.028 * drift * ground + shade + wear * 0.13;
        out.roughness -= wear * 0.096;
        let grain = vec3<f32>(tips, tuft, drift);
        let lift = (draw.enu_from_part * vec4<f32>(grain, 0.0)).xyz;
        out.normal = normalize(out.normal + (lift - dot(lift, out.normal) * out.normal) * 0.21 * fine);
        return out;
    }
    if (kind == RELIEF_HANDLED && pitch == PHENOLIC_M) {
        return moulded_rim(finish, p, pixel, uv);
    }
    if (kind == RELIEF_HANDLED && pitch == GUIDE_RUB_M) {
        return guide_finish(finish, p, pixel, uv);
    }
    if (kind == RELIEF_HANDLED && pitch == WHEEL_ENAMEL_M) {
        return wheel_paint(finish, local, p, pixel);
    }
    if (kind == RELIEF_HANDLED && pitch == BOOT_WEAR_M) {
        return rubbed_metal(out, p, pixel, uv);
    }
    if (kind == RELIEF_HANDLED && (pitch == COVER_FILM_M || pitch == COVER_PRINT_M)) {
        return covered_sheet(out, local, uv, pitch, pixel);
    }
    if (kind == RELIEF_HANDLED && pitch == PLATED_M) {
        return plating(finish, p, pixel);
    }
    if (kind == RELIEF_HANDLED) {
        // Broad painted panels show the slight waviness of the substrate
        // between supports. Filter the fine slope before it can sparkle.
        let broad = smoothstep(0.06, 0.15, pitch);
        if (broad > 0.0) {
            let fine = 1.0 - smoothstep(0.045, 0.18, pixel);
            let ripple = vec3<f32>(value_noise(p.xyz), value_noise(p.yzx + vec3<f32>(4.2)),
                                   value_noise(p.zxy - vec3<f32>(1.9))) - vec3<f32>(0.5);
            let height = value_noise(p * 4.0) - 0.5;
            let slope = (ripple * 0.031 + ripple.yzx * height * 0.042 * fine)
                * broad * (1.0 - smoothstep(0.23, 0.85, pixel));
            let bend = (draw.enu_from_part * vec4<f32>(slope, 0.0)).xyz;
            out.normal = normalize(out.normal - (bend - out.normal * dot(out.normal, bend)));
            out.albedo *= 1.0 + broad * (0.024 * ripple.z + 0.016 * height * fine);
            // Slight deposits along the split and in the slipstream of the
            // starboard exhaust. The broad enamel uses aircraft-local metres.
            let split = 0.002 + 0.031 * (local.y - 1.107);
            let line = 1.0 - smoothstep(0.001, 0.012, abs(local.z - split));
            let side = smoothstep(0.37, 0.42, abs(local.x));
            let cowl = smoothstep(1.09, 1.13, local.y) * (1.0 - smoothstep(1.86, 1.89, local.y));
            let trail = vec2<f32>((local.x - 0.226) / 0.092, (local.y - 1.48) / 0.39);
            let stain = exp(-dot(trail, trail)) * (1.0 - smoothstep(-0.51, -0.39, local.z));
            let dust = (0.11 * line * side * cowl + 0.16 * stain) * (0.84 + 0.32 * height);
            out.albedo *= vec3<f32>(1.0) - dust * vec3<f32>(0.83, 0.94, 1.0);
            out.roughness = clamp(out.roughness + broad * (0.125 * ripple.x + 0.055 * height * fine), 0.09, 1.0);
            return out;
        }
        // Hands and boots polish some places and dull others.
        let near = 1.0 - smoothstep(0.3, 1.0, pixel);
        let smudge = value_noise(p) * 0.6 + value_noise(p * vec3<f32>(3.1, 3.7, 2.9)) * 0.4 * near - 0.5 + 0.2 * (1.0 - near);
        let scuff = smoothstep(0.80, 0.95, value_noise(p * vec3<f32>(9.0, 1.7, 7.0))) * near;
        out.albedo = out.albedo * (1.0 + 0.13 * smudge) + vec3<f32>(0.012) * scuff;
        out.roughness = clamp(out.roughness - 0.38 * smudge - 0.10 * scuff, 0.08, 1.0);
        return out;
    }
    if (kind == RELIEF_LEATHER) {
        // Sitting polishes some places; the pores show only from close up.
        let worn = value_noise(p * 0.23) * 0.65 + value_noise(p * 0.9) * 0.35 - 0.5;
        let pores = (value_noise(p / PORE_SHARE) - 0.5) * (1.0 - smoothstep(0.35, 1.2, pixel / PORE_SHARE));
        out.roughness = clamp(out.roughness - 0.22 * worn + 0.12 * pores, 0.08, 1.0);
        out.albedo *= 1.0 + 0.05 * worn + 0.10 * pores;
        // Rear seat hide. In the deep channel below the lap belt,
        // the two cushions screen one another from diffuse light.
        if (pitch == BENCH_HIDE_M) {
            let tuck = 1.0 - smoothstep(-0.964, -0.888, local.y);
            let foot = 1.0 - smoothstep(-0.262, -0.191, local.z);
            out.albedo *= 1.0 - 0.57 * tuck * foot;
        }
    }
    let facing = normalize(local_normal);
    if (kind == RELIEF_TWEED) {
        // Headcloth has a fine random nap. Stay in part space across the
        // rolled shoulders. Blend out the two fibre scales separately
        // before they can alias, without a dominant-axis or yarn switch.
        if (pitch < 0.0003) {
            let footprint = sqrt(0.5 * (dot(dx, dx) + dot(dy, dy)));
            let nap = value_noise(p * 0.29) - 0.5;
            let lay = value_noise(p * 0.145 + vec3<f32>(5.0)) - 0.5;
            let fine = 1.0 - smoothstep(0.8, 3.9, footprint);
            let soft = 1.0 - smoothstep(1.7, 7.0, footprint);
            out.albedo *= 1.0 + 0.134 * nap * fine + 0.085 * lay * soft;
            return out;
        }
        out.albedo *= 1.0 + 0.32 * tweed_fleck(relief_plane(p, facing), pixel);
    }
    if (kind == RELIEF_WEBBING && pitch < 0.0015) {
        // Short, mixed filaments. Lose the weave before one pick
        // spans two pixels. The woven longitudinal bands remain.
        let near = 1.0 - smoothstep(0.13, 0.44, pixel);
        if (near > 0.0) {
            let yarn = value_noise(p * 1.48) - 0.5;
            let pick = sin(2.0 * PI * (p.z + 0.38 * (p.x + p.y) + 0.31 * yarn));
            out.albedo *= 1.0 + (0.235 * yarn + 0.066 * pick) * near;
        }
        return out;
    }
    if (kind == RELIEF_SHEARLING) {
        let area = length(cross(dx, dy));
        return shearling(finish, local, facing, sqrt(area + 0.025 * pixel * pixel) * pitch * 1000.0);
    }
    // Drawn leather on the hub. Abrasion is concentrated at the
    // middle of the pilot's top fold. Keep it legible beyond pore LOD.
    let pad = kind == RELIEF_LEATHER && pitch == WHEEL_HIDE_M;
    if (pad && local.x < 0.0) {
        let rub = value_noise(p * 0.47) - 0.5;
        let worn = (local.x + 0.228 + 0.0028 * rub) / 0.0043;
        let top = smoothstep(0.268, 0.281, local.z + rub * 0.012);
        let wear = exp(-worn * worn) * top;
        out.albedo = mix(out.albedo, vec3<f32>(0.239, 0.233, 0.214), wear * (0.81 + 0.37 * rub));
        out.roughness += 0.062 * wear;
    }
    let radius = select(pixel, sqrt(length(cross(dx, dy)) + 0.06 * pixel * pixel), pad);
    // Once a pore occupies only a few samples its steep walls
    // contribute a spread of normal directions, not isolated glints.
    let blur = smoothstep(0.036, 0.237, radius);
    var grain_left = 1.0;
    if (pad) {
        let face = dot(facing, vec3<f32>(0.0, -0.9822, 0.18775));
        grain_left = smoothstep(0.89, 0.993, face);
        let broad = mix(0.329, 0.402, blur);
        let folded = mix(0.209, 0.248, blur);
        let polished = max(broad, out.roughness + 0.026);
        out.roughness = mix(folded, polished, grain_left);
    }
    let near = 1.0 - smoothstep(0.22, 0.75, radius);
    if (near <= 0.0) {
        return out;
    }
    if (kind == RELIEF_LEATHER && pitch == POCKET_GRAIN_M) {
        // Drawn vinyl on the card, with fine interrupted folds and
        // larger undulations that follow the pull towards the binding.
        let pull = value_noise(p * 0.092) - 0.5;
        let q = vec3<f32>(p.x, p.y + 1.9 * pull, p.z - 0.56 * p.y + 2.1 * pull);
        let draw_line = value_noise(q * vec3<f32>(0.82, 1.49, 2.81)) - 0.5;
        let wrinkle = value_noise(q * vec3<f32>(1.12, 2.18, 0.86)) - 0.5;
        let fine = 1.0 - smoothstep(0.14, 0.32, pixel);
        let slope = vec3<f32>(wrinkle, pull + 0.71 * wrinkle, draw_line * 0.96);
        let lift = (draw.enu_from_part * vec4<f32>(slope, 0.0)).xyz;
        out.normal = normalize(out.normal + (0.037 + 0.090 * fine) * near * lift);
        out.albedo *= 1.0 + 0.24 * near * ((draw_line + 0.63 * wrinkle) * fine + 0.19 * pull);
        return out;
    }
    let vinyl = kind == RELIEF_LEATHER && pitch == FOLDED_VINYL_M;
    let grain = pad || vinyl || (kind == RELIEF_LEATHER && pitch == COAMING_HIDE_M);
    if (grain) {
        if (pad) {
            // Compression across the leather draw interrupts the tall
            // folds. Retain a fine pore at the crown, under the scuff.
            let warp = value_noise(p * 0.095) - 0.5;
            let q = p + vec3<f32>(warp * 2.7 + 0.33 * p.z, 0.0, warp * 4.2);
            let draw_fold = value_noise(q * vec3<f32>(1.11, 0.75, 0.29));
            let cross_fold = value_noise(q * vec3<f32>(0.22, 0.46, 0.72) + vec3<f32>(18.0));
            let ridge = 0.78 * draw_fold + 0.22 * cross_fold;
            let slope = vec3<f32>(draw_fold - 0.5, warp * 0.5, (cross_fold - 0.5) * 0.58);
            let bend = (draw.enu_from_part * vec4<f32>(slope, 0.0)).xyz;
            // The grain flattens on the stretched returns and in the
            // pressed bevels. These are polished along the fold.
            let strong = near * (0.23 + 0.77 * grain_left);
            let pore = strong * mix(0.94, 0.48, blur);
            out.normal = normalize(out.normal + 0.29 * strong * bend);
            out.albedo *= 1.0 + 1.28 * strong * (ridge - 0.5);
            // Retain the pigment in the crevices after the reflectance
            // has spread across the pixel footprint.
            var relief = pebble(out, q * vec3<f32>(0.88, 0.71, 0.52), facing, pore, false);
            let share = mix(0.61, 0.23, blur);
            relief.normal = normalize(mix(out.normal, relief.normal, share));
            relief.roughness = mix(out.roughness, relief.roughness, share);
            return relief;
        }
        return pebble(out, p, facing, near, vinyl);
    }
    let enamel = kind == RELIEF_CRACKLE && pitch <= 0.001;
    let strength = select(relief_strength(kind), vec2<f32>(0.196, 0.061), enamel);
    let step = 0.06;
    let h = relief_height(kind, pitch, p, facing);
    let slope = vec3<f32>(
        relief_height(kind, pitch, p + vec3<f32>(step, 0.0, 0.0), facing) - h,
        relief_height(kind, pitch, p + vec3<f32>(0.0, step, 0.0), facing) - h,
        relief_height(kind, pitch, p + vec3<f32>(0.0, 0.0, step), facing) - h,
    ) / step;
    if (kind == RELIEF_CRACKLE) {
        out.roughness = clamp(out.roughness - 0.12 * (h - 0.6) * near, 0.12, 1.0);
    }
    let bend = (draw.enu_from_part * vec4<f32>(slope, 0.0)).xyz * strength.x * near;
    out.normal = normalize(out.normal - (bend - out.normal * dot(out.normal, bend)));
    let shade = 1.0 + strength.y * (h - 0.6) * near;
    out.albedo *= shade;
    out.occlusion *= min(shade, 1.0);
    return out;
}
