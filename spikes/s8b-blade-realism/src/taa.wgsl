// S8b temporal accumulation (TAA), between the main pass and post.
// Current frame rendered with a sub-pixel jitter; history reprojected through
// the linear depth (distance from the camera, m) and the camera motion, clamped
// to the 3x3 neighbourhood of the current frame (variance clip), blended.

struct Taa {
    prev_vp: mat4x4<f32>,     // previous frame, unjittered, camera-relative
    inv_vp: mat4x4<f32>,      // this frame, unjittered, camera-relative
    cam_delta: vec4<f32>,     // xyz: camera position now - previous (m)
    params: vec4<f32>,        // x blend weight of the new frame, y history valid, zw jitter (px)
};
@group(0) @binding(0) var<uniform> T: Taa;
@group(0) @binding(1) var cur: texture_2d<f32>;
@group(0) @binding(2) var dep: texture_2d<f32>;
@group(0) @binding(3) var hist: texture_2d<f32>;

@vertex
fn vs_full(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
    let x = f32((vi << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(vi & 2u) * 2.0 - 1.0;
    return vec4<f32>(x, y, 0.0, 1.0);
}

fn load_hist(px: vec2<f32>, dims: vec2<i32>) -> vec3<f32> {
    // manual bilinear (the HDR target is not filterable here)
    let q = px - 0.5;
    let i = vec2<i32>(floor(q));
    let f = q - floor(q);
    let a = textureLoad(hist, clamp(i, vec2<i32>(0), dims - 1), 0).rgb;
    let b = textureLoad(hist, clamp(i + vec2<i32>(1, 0), vec2<i32>(0), dims - 1), 0).rgb;
    let c = textureLoad(hist, clamp(i + vec2<i32>(0, 1), vec2<i32>(0), dims - 1), 0).rgb;
    let d = textureLoad(hist, clamp(i + vec2<i32>(1, 1), vec2<i32>(0), dims - 1), 0).rgb;
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

@fragment
fn fs_taa(@builtin(position) fc: vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<i32>(fc.xy);
    let dims = vec2<i32>(textureDimensions(cur));
    let c0 = textureLoad(cur, p, 0).rgb;
    if (T.params.y < 0.5) { return vec4<f32>(c0, 1.0); }
    // neighbourhood statistics (log space keeps bright highlights from dominating)
    var m1 = vec3<f32>(0.0);
    var m2 = vec3<f32>(0.0);
    for (var dy = -1; dy <= 1; dy++) {
        for (var dx = -1; dx <= 1; dx++) {
            let s = log(1.0 + textureLoad(cur, clamp(p + vec2<i32>(dx, dy), vec2<i32>(0), dims - 1), 0).rgb);
            m1 += s;
            m2 += s * s;
        }
    }
    m1 /= 9.0;
    let sd = sqrt(max(m2 / 9.0 - m1 * m1, vec3<f32>(0.0)));
    // reproject: pixel centre (unjittered) -> camera-relative point -> previous frame
    let res = vec2<f32>(dims);
    let ndc = vec2<f32>((fc.x - T.params.z) / res.x * 2.0 - 1.0, 1.0 - (fc.y + T.params.w) / res.y * 2.0);
    let w = T.inv_vp * vec4<f32>(ndc, 1.0, 1.0);
    let dir = normalize(w.xyz / w.w);
    let z = textureLoad(dep, p, 0).x;
    let pos_prev = dir * min(z, 1e5) + T.cam_delta.xyz;
    let cp = T.prev_vp * vec4<f32>(pos_prev, 1.0);
    let uvp = vec2<f32>(cp.x / cp.w * 0.5 + 0.5, 0.5 - cp.y / cp.w * 0.5) * res;
    if (cp.w <= 0.0 || any(uvp < vec2<f32>(0.0)) || any(uvp > res)) { return vec4<f32>(c0, 1.0); }
    let h = log(1.0 + load_hist(uvp, dims));
    let gam = select(1.25, T.cam_delta.w, T.cam_delta.w > 0.0);
    let hc = clamp(h, m1 - gam * sd, m1 + gam * sd);
    let o = mix(hc, log(1.0 + c0), T.params.x);
    return vec4<f32>(exp(o) - 1.0, 1.0);
}
