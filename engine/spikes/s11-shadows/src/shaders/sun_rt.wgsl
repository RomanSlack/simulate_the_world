enable wgpu_ray_query;

// Arm B: ray-query sun visibility. trace: spp cone-sampled rays per traced pixel against the
// static TLAS (terrain pages, trees) and optionally the grass TLAS. filter: depth-aware spatial
// filter (5 x 5 at full resolution, 4 x 4 low-res taps at half resolution), optional contact
// shadows. The ground truth is trace with spp = 256, unfiltered.
// Prepended: common.wgsl, frame.wgsl.

struct RtParams {
    spp: u32,
    half: u32,
    grass: u32,
    contact: u32,
    raw_w: u32,
    raw_h: u32,
    grass_tmax: f32,
    pad: u32,
};

@group(0) @binding(1) var depth_tex: texture_depth_2d;
@group(0) @binding(2) var normal_tex: texture_2d<f32>;
@group(0) @binding(3) var tlas_s: acceleration_structure;
@group(0) @binding(4) var tlas_g: acceleration_structure;
@group(0) @binding(5) var<storage, read_write> raw: array<vec2<f32>>; // (visibility, view depth)
@group(0) @binding(6) var<uniform> R: RtParams;
@group(0) @binding(7) var<storage, read_write> out_v: array<f32>;

fn occluded_s(org: vec3<f32>, dir: vec3<f32>, tmax: f32) -> bool {
    var rq: ray_query;
    // 0x1 force opaque, 0x4 accept first hit and end search.
    rayQueryInitialize(&rq, tlas_s, RayDesc(0x5u, 0xFFu, 0.0, tmax, org, dir));
    rayQueryProceed(&rq);
    return rayQueryGetCommittedIntersection(&rq).kind != 0u;
}

fn occluded_g(org: vec3<f32>, dir: vec3<f32>, tmax: f32) -> bool {
    var rq: ray_query;
    rayQueryInitialize(&rq, tlas_g, RayDesc(0x5u, 0xFFu, 0.0, tmax, org, dir));
    rayQueryProceed(&rq);
    return rayQueryGetCommittedIntersection(&rq).kind != 0u;
}

fn traced_pixel(id: vec2<u32>) -> vec2<u32> {
    if (R.half == 0u) {
        return id;
    }
    let f = F.res.z;
    return id * 2u + vec2<u32>(f & 1u, (f >> 1u) & 1u);
}

@compute @workgroup_size(8, 8)
fn trace(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= R.raw_w || gid.y >= R.raw_h) {
        return;
    }
    let ridx = gid.y * R.raw_w + gid.x;
    let px = min(traced_pixel(gid.xy), F.res.xy - 1u);
    let depth = textureLoad(depth_tex, vec2<i32>(px), 0);
    if (depth <= 0.0) {
        raw[ridx] = vec2<f32>(1.0, 0.0);
        return;
    }
    let rel = reconstruct(px, depth);
    let vd = dot(rel, F.cam_fwd.xyz);
    if (vd > F.params.w) {
        // Beyond the mid segment (the horizon term's job in both arms).
        raw[ridx] = vec2<f32>(1.0, vd);
        return;
    }
    let n = decode_normal(textureLoad(normal_tex, vec2<i32>(px), 0));
    let dist = length(rel);
    let org = rel + n * (F.params.y + F.params.z * dist) + F.cam_scene.xyz;
    let g = u32(round(sqrt(f32(R.spp))));
    let h = pcg3d(vec3<u32>(px, F.res.z * 7u + 2u));
    let cp = vec2<f32>(u01(h.x), u01(h.y));
    var lit = 0.0;
    for (var s = 0u; s < R.spp; s++) {
        let u = fract((vec2<f32>(f32(s % g), f32(s / g)) + 0.5) / f32(g) + cp);
        let r = F.sun.w * sqrt(u.x);
        let phi = 6.2831853 * u.y;
        let dir = normalize(F.sun.xyz + r * (cos(phi) * F.sun_u.xyz + sin(phi) * F.sun_v.xyz));
        var hit = occluded_s(org, dir, F.sun_u.w);
        if (!hit && R.grass != 0u) {
            hit = occluded_g(org, dir, R.grass_tmax);
        }
        if (!hit) {
            lit += 1.0;
        }
    }
    raw[ridx] = vec2<f32>(lit / f32(R.spp), dot(rel, F.cam_fwd.xyz));
}

@compute @workgroup_size(8, 8)
fn filter_v(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= F.res.x || gid.y >= F.res.y) {
        return;
    }
    let px = gid.xy;
    let idx = gid.y * F.res.x + gid.x;
    let depth = textureLoad(depth_tex, vec2<i32>(px), 0);
    if (depth <= 0.0) {
        out_v[idx] = 1.0;
        return;
    }
    let rel = reconstruct(px, depth);
    let vd0 = dot(rel, F.cam_fwd.xyz);
    let tol = 0.02 * vd0;
    var sw = 0.0;
    var sv = 0.0;
    if (R.half == 0u) {
        for (var dy = -2; dy <= 2; dy++) {
            for (var dx = -2; dx <= 2; dx++) {
                let q = vec2<i32>(px) + vec2<i32>(dx, dy);
                if (any(q < vec2<i32>(0)) || q.x >= i32(R.raw_w) || q.y >= i32(R.raw_h)) {
                    continue;
                }
                let s = raw[u32(q.y) * R.raw_w + u32(q.x)];
                let w = exp(-abs(s.y - vd0) / tol);
                sw += w;
                sv += w * s.x;
            }
        }
    } else {
        let base = vec2<i32>(px / 2u) - vec2<i32>(1);
        for (var dy = 0; dy < 4; dy++) {
            for (var dx = 0; dx < 4; dx++) {
                let q = base + vec2<i32>(dx, dy);
                if (any(q < vec2<i32>(0)) || q.x >= i32(R.raw_w) || q.y >= i32(R.raw_h)) {
                    continue;
                }
                let s = raw[u32(q.y) * R.raw_w + u32(q.x)];
                let w = exp(-abs(s.y - vd0) / tol);
                sw += w;
                sv += w * s.x;
            }
        }
    }
    var v = 1.0;
    if (sw > 1e-6) {
        v = sv / sw;
    } else {
        // No neighbour on this surface: fall back to the nearest traced sample.
        let q = min(px / (1u + R.half), vec2<u32>(R.raw_w - 1u, R.raw_h - 1u));
        v = raw[q.y * R.raw_w + q.x].x;
    }
    if (R.contact != 0u && v > 0.0) {
        let n = decode_normal(textureLoad(normal_tex, vec2<i32>(px), 0));
        v = min(v, contact_shadow(rel, n, px, depth_tex));
    }
    out_v[idx] = v;
}
