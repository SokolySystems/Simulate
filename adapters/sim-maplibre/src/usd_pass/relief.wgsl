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

// Fibres share a lay within a lock. Crossfade continuous, elongated
// noise fields instead of rotating a texture around discrete centres.
// The footprint is in mm, including the foreshortening at a rolled edge.
fn brushed_lock(uv: vec2<f32>, axis: vec2<f32>, pixel: f32, spacing: f32) -> vec2<f32> {
    let across = vec2<f32>(-axis.y, axis.x);
    let p = vec2<f32>(dot(uv, across), dot(uv, axis)) / spacing;
    let curl = value_noise(vec3<f32>(p / vec2<f32>(3.2, 2.1), 6.0)) - 0.5;
    let q = vec2<f32>(p.x + 1.65 * curl, p.y);
    let locks = value_noise(vec3<f32>(q / vec2<f32>(2.1, 5.1), 3.0)) - 0.5;
    let yarn = value_noise(vec3<f32>(q / vec2<f32>(0.82, 3.3), 9.0)) - 0.5;
    let hair = value_noise(vec3<f32>(q / vec2<f32>(0.32, 3.1), 2.0)) - 0.5;
    // A bundle curves over the next row, with a short dark root
    // and a longer, split tip. Warp its footprint with the finer curls.
    let bent = q + vec2<f32>(0.62 * yarn, 2.3 * locks);
    let tuft = value_noise(vec3<f32>(bent / vec2<f32>(5.6, 10.2), 8.0));
    let root = value_noise(vec3<f32>((bent + vec2<f32>(0.4, 3.7)) / vec2<f32>(5.6, 10.2), 8.0));
    let lip = tuft - root;
    let height = smoothstep(0.30, 0.69, tuft + lip + 0.15 * locks) - 0.5;
    let broad = 1.0 - smoothstep(1.4, 5.4, pixel);
    let coarse = 1.0 - smoothstep(0.82, 3.7, pixel);
    let medium = 1.0 - smoothstep(0.22, 1.1, pixel);
    let fine = 1.0 - smoothstep(0.065, 0.46, pixel);
    let strands = 0.77 * medium * yarn + 0.66 * fine * hair;
    return vec2<f32>(broad * 0.74 * height + coarse * (0.85 * locks + 0.29 * curl) + strands,
                     broad * 1.24 * lip + coarse * (0.66 * curl - 0.50 * locks) + 0.74 * strands);
}

fn pile_plane(uv: vec2<f32>, lay: vec2<f32>, pixel: f32, spacing: f32) -> vec3<f32> {
    let w = lay.x * lay.x;
    let a = vec2<f32>(0.936, 0.352);
    let b = vec2<f32>(-0.491, 0.871);
    let warp = vec2<f32>(value_noise(vec3<f32>(uv / 5.3, 4.0)),
                         value_noise(vec3<f32>(uv / 4.8, 7.0)));
    let p = uv + 3.4 * warp;
    let u = brushed_lock(p, a, pixel, spacing) * w;
    let v = brushed_lock(p, b, pixel, spacing) * (1.0 - w);
    return vec3<f32>(u.y * vec2<f32>(-a.y, a.x) + v.y * vec2<f32>(-b.y, b.x), u.x + v.x);
}

// The local frame is shared by the two front seats. Compressed pile
// along each seat centre holds more dirt than the rolled hems.
fn shearling(finish: Finish, local: vec3<f32>, n: vec3<f32>, pixel: f32, spacing: f32) -> Finish {
    var out = finish;
    let mm = local * 1000.0;
    let brush = 5.5 * value_noise(mm / 8.6) + 3.5 * value_noise(mm / 24.0);
    let lay = vec2<f32>(cos(brush), sin(brush));
    let power = n * n * n * n;
    let w = power / max(0.001, power.x + power.y + power.z);
    var x = vec3<f32>(0.0);
    var y = vec3<f32>(0.0);
    var z = vec3<f32>(0.0);
    if (w.x > 0.001) { x = w.x * pile_plane(mm.yz, lay, pixel, spacing); }
    if (w.y > 0.001) { y = w.y * pile_plane(mm.xz, lay, pixel, spacing); }
    if (w.z > 0.001) { z = w.z * pile_plane(mm.xy, lay, pixel, spacing); }
    let grain = value_noise(mm / 49.0) - 0.5;
    let wear = 1.0 - smoothstep(36.0, 186.0, abs(abs(mm.x) - 246.0 + 42.0 * grain));
    // Darker roots are visible on the hanging skirt. The flattened
    // centre of the seat has less loft and a broader grey stain.
    let skirt = 1.0 - smoothstep(-323.0, -258.0, mm.z);
    let back = smoothstep(-242.0, -160.0, mm.z);
    // The hanging inner corners run into the gap between seats.
    // Their nap is pressed flat against the other cover.
    let crease = (1.0 - smoothstep(19.0, 119.0, abs(mm.x))) * skirt;
    // The pilot's inner skirt has a heavier rub mark on the return.
    let rub = smoothstep(25.0, 43.0, -mm.x + 6.0 * grain) * crease;
    let tint = 0.27 * grain - 0.31 * wear - 0.76 * skirt - 0.71 * crease - 1.14 * rub
        + skirt * (0.50 * grain + 0.32 * crease * smoothstep(0.0, 12.0, -mm.x) * (1.0 - rub))
        - 0.14 * back + 0.024
        + 0.24 * (value_noise(mm / 15.0) - 0.5);
    // Fine curls split a bundle into overlapping tips. The short
    // scale is filtered out before the longer, visible pile.
    let curl = mm + 1.6 * vec3<f32>(value_noise(mm / 1.75),
        value_noise(mm.zxy / 2.6), value_noise(mm.yzx / 1.95));
    let halo = value_noise(curl / 2.05) - value_noise(curl / 2.05 + vec3<f32>(0.62));
    let tips = value_noise(curl / 0.68) - 0.5;
    let nap = 0.96 * halo * (1.0 - smoothstep(0.52, 1.85, pixel))
        + 1.18 * tips * (1.0 - smoothstep(0.14, 0.79, pixel));
    let loft = 0.60 + 0.59 * back + 0.10 * skirt - 0.44 * rub;
    let cover = loft * (x.z + y.z + z.z) + (0.60 + 0.89 * back + 0.21 * skirt - 0.35 * rub) * nap;
    out.albedo *= exp(tint + 1.05 * tanh(cover));
    let v = vec3<f32>(y.x + z.x, x.x + z.y, x.y + y.y);
    let bend = (draw.enu_from_part * vec4<f32>(v - dot(v, n) * n, 0.0)).xyz;
    out.normal = normalize(out.normal + bend * loft);
    return out;
}

// Height of the pattern in 0..1 at `p`.
fn relief_height(kind: i32, p: vec3<f32>, facing: vec3<f32>) -> f32 {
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
        let enamel = value_noise(p * 1.45 + 0.35 * value_noise(p * 2.6));
        return 0.25 + 0.52 * smoothstep(0.29, 0.66, enamel) + 0.23 * value_noise(p * 3.1);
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

// Wears `finish` with relief `kind` at `pitch` metres.
fn relieved(finish: Finish, kind: i32, pitch: f32, local: vec3<f32>, local_normal: vec3<f32>, uv: vec2<f32>) -> Finish {
    if (kind == RELIEF_RIBBED || kind == RELIEF_CELLULAR) {
        return clothed(finish, kind, pitch, local, local_normal, uv);
    }
    var out = finish;
    let p = local / max(pitch, 1e-4);
    let dx = dpdx(p);
    let dy = dpdy(p);
    let pixel = max(length(dx), length(dy));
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
    }
    let facing = normalize(local_normal);
    if (kind == RELIEF_TWEED) {
        out.albedo *= 1.0 + 0.32 * tweed_fleck(relief_plane(p, facing), pixel);
    }
    if (kind == RELIEF_SHEARLING) {
        return shearling(finish, local, facing, pixel * pitch * 1000.0, pitch * 1000.0);
    }
    let near = 1.0 - smoothstep(0.22, 0.75, pixel);
    if (near <= 0.0) {
        return out;
    }
    let strength = relief_strength(kind);
    let step = 0.06;
    let h = relief_height(kind, p, facing);
    let slope = vec3<f32>(
        relief_height(kind, p + vec3<f32>(step, 0.0, 0.0), facing) - h,
        relief_height(kind, p + vec3<f32>(0.0, step, 0.0), facing) - h,
        relief_height(kind, p + vec3<f32>(0.0, 0.0, step), facing) - h,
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
