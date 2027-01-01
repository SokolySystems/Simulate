// A plane through a sphere of radius r cuts a circle. Intersect a sparse
// field of spheres with the *actual* skin, including the cylindrical lip.
// Each support ends before the edge of its cell. No UV seams, decals or
// additional triangles. Positions stay in metres in the moving part.
fn water_cap(p: vec3<f32>, n: vec3<f32>, footprint: f32, wet: f32) -> vec4<f32> {
    let cell = floor(p);
    let seed = hash31(cell + vec3<f32>(45.23, 9.17, -1.69));
    let radius = (0.135 + seed * seed * 0.271) * (0.57 + 0.43 * wet);
    let jitter = vec3<f32>(hash31(cell), hash31(cell.yzx + vec3<f32>(3.1)), hash31(cell.zxy - vec3<f32>(7.79)));
    let u = (fract(p) - vec3<f32>(0.5)) - (jitter - vec3<f32>(0.5)) * (0.984 - 2.0 * radius);
    let axial = dot(u, n);
    let tangent = u - n * axial;
    let r2 = radius * radius - axial * axial;
    let r = sqrt(max(0.00001, r2));
    let edge = length(tangent) - r;
    let aa = clamp(0.57 * footprint, 0.002, r * 0.65 + 0.002);
    let filter_width = 1.0 - smoothstep(0.17, 1.37, footprint / r);
    let cover = filter_width * (1.0 - smoothstep(-aa, aa, edge)) * smoothstep(0.0, 0.004, r2);
    return vec4<f32>(tangent / r, cover);
}

fn rain_finish(dry: Finish, position: vec3<f32>, local_n: vec3<f32>, amount: f32) -> Finish {
    // A thin film on varnish narrows the reflection. Resolve discrete
    // drops only when the pixel footprint is small enough to carry them.
    var out = dry;
    let wet = amount * (0.32 + 0.68 * smoothstep(-0.68, 0.56, dry.normal.z));
    let pixel = sqrt(length(cross(dpdx(position), dpdy(position))));
    out.roughness *= 1.0 - 0.19 * wet;
    out.albedo *= 1.0 - 0.041 * wet;
    if (pixel > 0.0035) { return out; }
    let n = normalize(local_n);
    let beads = water_cap(position / 0.00735, n, pixel / 0.00735, wet);
    let mist = water_cap(position / 0.00276 + vec3<f32>(11.5), n, pixel / 0.00276, wet);
    let cap = select(mist, beads, beads.w >= mist.w);
    let t = cap.xyz;
    let cover = wet * cap.w;
    let incline = clamp(dot(t,t), 0.0, 1.0);
    let shoulder = smoothstep(0.42, 0.99, incline);
    let delta = (draw.enu_from_part * vec4<f32>(t, 0.0)).xyz;
    let normal = normalize(dry.normal * sqrt(max(0.04, 1.0 - 0.815 * incline)) + 0.904 * delta);
    out.normal = normalize(mix(out.normal, normal, cover));
    // Broaden a subpixel cap's specular lobe rather than letting a small
    // highlight jump between bright and black as the eye moves.
    let slope = mix(0.158, 0.404, smoothstep(0.000065, 0.00084, pixel));
    out.roughness = max(0.04, mix(out.roughness, slope, cover));
    out.albedo *= 1.0 - (0.052 + 0.158 * shoulder) * cover;
    return out;
}
