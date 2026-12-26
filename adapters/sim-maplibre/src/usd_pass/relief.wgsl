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

// Millimetres along and across the comb. Bend the whole lay around the
// compressed centre before parting individual locks. Neighbours in a
// flattened patch lean together and their lower edges run into one wave.
fn pile_plane(uv: vec2<f32>, pixel: f32, pressure: f32) -> vec3<f32> {
    let sweep = value_noise(vec3<f32>(uv / vec2<f32>(33.0, 42.0), 5.0)) - 0.5;
    let roll = value_noise(vec3<f32>(uv / vec2<f32>(39.0, 24.0), 7.0)) - 0.5;
    let mat = pressure * smoothstep(-0.39, 0.22, roll + 0.41 * sweep);
    let lay = uv + vec2<f32>(15.0 * sweep, 9.0 * roll);
    let bend = value_noise(vec3<f32>(lay / vec2<f32>(4.1, 6.5), 1.0)) - 0.5;
    let curl = value_noise(vec3<f32>(lay / vec2<f32>(2.3, 2.9), 2.0)) - 0.5;
    let p = lay + vec2<f32>(3.1 * bend + 1.2 * curl, 2.4 * curl - 1.1 * bend);
    // Centre spacing is smaller than the lock width. Broader, flatter
    // tips meet over the worn centre of the cushion.
    let pitch = vec2<f32>(7.3, 8.35);
    let row = floor(p.y / pitch.y);
    var high = -100.0;
    var overlap = 0.0;
    var slope = vec2<f32>(0.0);
    for (var j = -1; j <= 1; j++) {
        let y = row + f32(j);
        let stagger = fract(0.5 * y);
        let col = floor(p.x / pitch.x - stagger);
        for (var i = -1; i <= 1; i++) {
            let key = vec2<f32>(col + f32(i), y);
            let seed = fract(key.xyx * vec3<f32>(0.1031, 0.1137, 0.0973));
            let s = seed + vec3<f32>(dot(seed, seed.yzx + vec3<f32>(34.11)));
            let r = fract((s.xxyz + s.yzzy) * s.zyxz) - vec4<f32>(0.5);
            let centre = (key + vec2<f32>(0.5 + stagger, 0.5) + 0.84 * r.xy) * pitch;
            let q = p - centre;
            // Some neighbouring crowns are combed out together.
            let length_mm = 15.5 + 13.6 * r.z + 2.2 * mat;
            let k = q.y * (2.0 / length_mm);
            let lean = 0.87 * r.w + 0.37 * r.x * k + 0.73 * sweep;
            let x = (q.x - lean * q.y) / (6.75 + 3.6 * r.y + 1.8 * mat);
            let tip = max(0.0, k - 0.33);
            let h = 0.28 * r.w + 0.28 * k - (x * x + k * k + 1.9 * tip * tip);
            // Smooth union of locks. The soft maximum's derivative
            // blends their normals through the parting as well.
            let d = vec2<f32>(x, (k + 1.9 * tip - 0.14) * 0.82 - x * lean);
            let a = clamp(0.5 + (h - high) * 0.9, 0.0, 1.0);
            let crossfade = a * (1.0 - a);
            slope = mix(slope, d, a);
            overlap = overlap * (1.0 - a) + crossfade;
            high = mix(high, h, a) + crossfade * (0.5 / 0.9);
        }
    }
    // Only a low meeting of crowns exposes roots. Sub-lock fibres
    // perturb their slope and soften the parting, never stain the tips.
    let near = 1.0 - smoothstep(0.24, 0.92, pixel);
    let tufts = 1.0 - smoothstep(1.17, 2.68, pixel);
    let fibre = vec2<f32>(value_noise(vec3<f32>(p / vec2<f32>(0.54, 1.21), 4.0)),
                          value_noise(vec3<f32>(p / vec2<f32>(0.92, 0.75), 6.0))) - vec2<f32>(0.5);
    // Follow the splay of the comb, splitting into finer sprays along a
    // lock. The split peters out where the two sprays pack back together.
    let spray = p + vec2<f32>(curl, bend) + near * 1.3 * fibre;
    let fork = value_noise(vec3<f32>(spray / vec2<f32>(1.55, 3.2), 8.0)) - 0.5;
    let lip = value_noise(vec3<f32>(spray / vec2<f32>(2.5, 1.38), 9.0)) - 0.5;
    let depth = 1.0 - smoothstep(-0.89, 0.15, high + tufts * (0.46 * fork + 0.27 * lip));
    let parting = depth * (0.71 + 0.66 * overlap);
    let gap = parting * (1.0 - 0.28 * mat);
    // Follow the curl of the fibres around the soft centre of each tuft.
    let fan = vec2<f32>(fork + 0.32 * bend, lip + 0.32 * curl);
    let twist = vec2<f32>(-slope.y, slope.x) * (curl + 0.44 * bend);
    let nap = (0.32 * slope + 0.21 * twist + 0.34 * fan) * tufts + 0.49 * near * fibre;
    let comb = (1.0 - 0.31 * mat) * nap + vec2<f32>(sweep, roll) * (0.030 + 0.075 * mat);
    return vec3<f32>(comb * inverseSqrt(1.0 + 9.0 * dot(comb, comb)), gap);
}

// Down the back and apron, forward over the seat. The three projections
// share one linear reflectance even as the wool turns under the hem.
fn shearling(finish: Finish, local: vec3<f32>, n: vec3<f32>, footprint: f32) -> Finish {
    let eye = -(draw.enu_from_part * vec4<f32>(local, 1.0)).xyz;
    let range = length(eye);
    let pixel = max(footprint, min(range, 2.0 * footprint));
    var out = finish;
    let mm = local * 1000.0;
    // The untouched return has a longer, lighter nap. Soil and pressure
    // are strongest on the inboard skirt, between the two seat pans.
    let back = smoothstep(-286.0, -181.0, mm.z);
    let return_nap = back * (1.0 - smoothstep(0.18, 0.62, n.y));
    let wear = (1.0 - back) * (1.0 - smoothstep(24.0, 155.0, abs(mm.x)));
    // Compression on the cushion and longer fibres on the return
    // alter the amount of diffuse light, with one dye throughout.
    let lay = mix(0.53, 1.0, back) + 1.52 * return_nap;
    out.albedo *= lay * (1.0 - 0.38 * wear);
    // At the rolled edge, the near sides of the fibres still face the
    // viewer even when the footprint is too large to resolve a lock.
    let view = eye / max(range, 0.0001);
    let wrap = max(0.0, 0.29 - dot(out.normal, view));
    out.normal = normalize(out.normal + wrap * smoothstep(0.0, 0.23, wrap) * view);
    if (pixel >= 3.6) { return out; }
    let power = n * n * n * n;
    let w = power / (power.x + power.y + power.z);
    let pan = smoothstep(0.3, 0.8, abs(n.z));
    let centre = abs(mm.x) - mix(225.0, 254.0, pan);
    let pressure = (1.0 - smoothstep(47.0, 166.0, abs(centre))) *
        mix(1.0 - smoothstep(85.0, 267.0, abs(mm.z + 35.0)), 1.0, pan);
    var x = vec3<f32>(0.0);
    var y = vec3<f32>(0.0);
    var z = vec3<f32>(0.0);
    if (w.x > 0.03) { x = w.x * pile_plane(vec2<f32>(mm.y, -mm.z), pixel, pressure); }
    if (w.y > 0.03) { y = w.y * pile_plane(vec2<f32>(mm.x, -mm.z), pixel, pressure); }
    if (w.z > 0.03) { z = w.z * pile_plane(mm.xy, pixel, pressure); }
    let gap = x.z + y.z + z.z;
    // The same wool extends into the gaps. Limit root shading
    // in diffuse light and filter back to the area mean at distance.
    let resolve = 1.0 - smoothstep(1.37, 3.25, pixel);
    out.albedo *= mix(1.0, 1.0 + (0.058 - 0.270 * min(gap, 1.0)) * (1.0 - 0.24 * return_nap), resolve);
    out.roughness = mix(finish.roughness, 0.89 + 0.060 * gap, resolve);
    let v = vec3<f32>(y.x + z.x, x.x + z.y, -x.y - y.y);
    // The unsupported apron hangs in longer, less compressed locks.
    // Tilt the tips down along the return. In raking light their normals
    // turn away from the beam, while diffuse fill still reaches them.
    let loose = (1.0 - smoothstep(-325.0, -263.0, mm.z)) * (1.0 - pan);
    let down = n.z * n - vec3<f32>(0.0, 0.0, 1.0);
    let nap = (2.16 + loose * 0.88 + 1.52 * (back - return_nap)) * (v - dot(v, n) * n) + (0.11 + 0.39 * gap) * loose * down;
    let tilt = (draw.enu_from_part * vec4<f32>(nap, 0.0)).xyz;
    // Viewed edge-on, the near tips screen those turning away. Soften
    // the slope before a grazing lock can present a back face to the eye.
    let facing = max(0.0001, dot(out.normal, eye));
    let away = max(0.0, -dot(tilt, eye));
    let visible = facing * inverseSqrt(facing * facing + 4.0 * away * away + 0.040 * range * range);
    out.normal = normalize(out.normal + (1.0 - smoothstep(1.7, 3.6, pixel)) * visible * tilt);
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
    // The floor's 2.4 mm loop yarn carries dye variation even where the
    // smaller normal detail averages away. Sample in metres on the installed
    // fabric, including the rolled edges. Each frequency fades independently.
    if (kind == RELIEF_FLEECE && pitch > 0.002) {
        let footprint = sqrt(0.5 * (dot(dx, dx) + dot(dy, dy)));
        let drift = value_noise(p * 0.19) - 0.5;
        let yarn = p + vec3<f32>(0.45 * drift, 0.63 * drift, 0.0);
        let wool = value_noise(yarn * 2.14);
        let tuft = smoothstep(0.28, 0.73, wool) - 0.5;
        let tips = value_noise(yarn.yzx * 3.62 + vec3<f32>(9.5)) - 0.5;
        let fine = 1.0 - smoothstep(0.10, 0.36, footprint);
        let coarse = 1.0 - smoothstep(0.24, 0.72, footprint);
        let ground = 1.0 - smoothstep(0.94, 2.8, footprint);
        let heel = (abs(local.xy) - vec2<f32>(0.247, 0.572)) / vec2<f32>(0.132, 0.096);
        let wear = (1.0 - smoothstep(0.25, 1.45, length(heel))) * step(0.0, local.y);
        let shade = (0.52 * tuft * coarse + 0.93 * tips * fine) * (1.0 - 0.38 * wear);
        out.albedo *= 1.0 + 0.12 * drift * ground + shade + wear * 0.13;
        out.roughness -= wear * 0.096;
        let grain = vec3<f32>(tips, tuft, drift);
        let lift = (draw.enu_from_part * vec4<f32>(grain, 0.0)).xyz;
        out.normal = normalize(out.normal + (lift - dot(lift, out.normal) * out.normal) * 0.21 * fine);
        return out;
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
    if (kind == RELIEF_SHEARLING) {
        return shearling(finish, local, facing, pixel * pitch * 1000.0);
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
