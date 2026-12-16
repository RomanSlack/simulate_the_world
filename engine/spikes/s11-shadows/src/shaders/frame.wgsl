// S11 frame uniforms and helpers that read them. Prepended after common.wgsl.

struct Cascade {
    light_vp: mat4x4<f32>, // camera-relative position -> light clip (ortho)
    info: vec4<f32>,       // x: texel size (m), y: depth range (m), z: split far (view depth, m), w: enabled
};

struct Frame {
    view_proj: mat4x4<f32>,     // camera-relative, reversed-Z infinite
    inv_view_proj: mat4x4<f32>,
    cam_scene: vec4<f32>,       // camera position in scene space (TLAS space), w: near plane (m)
    cam_fwd: vec4<f32>,         // view forward, w: unused
    sun: vec4<f32>,             // unit direction to the sun, w: tan(sun angular radius)
    sun_u: vec4<f32>,           // sun basis u, w: r_m, max shadow distance for the mid segment (m)
    sun_v: vec4<f32>,           // sun basis v, w: contact length cap (m)
    grass_rel: vec4<f32>,       // grass origin relative to camera, w: wind time (s)
    res: vec4<u32>,             // width, height, frame index, unused
    params: vec4<f32>,          // x: pixel footprint (rad per px), y: rt bias const (m), z: rt bias per m, w: unused
    cascade: array<Cascade, 2>,
};

@group(0) @binding(0) var<uniform> F: Frame;

// Screen-space contact shadow: 16 steps toward the sun in the depth buffer, length
// r_c = min(cap, 40 px of footprint). Returns 0 (occluded) or 1.
fn contact_shadow(rel: vec3<f32>, n: vec3<f32>, px: vec2<u32>, depth_tex: texture_depth_2d) -> f32 {
    let dist = length(rel);
    let rc = min(F.sun_v.w, f32(F.res.w) * F.params.x * dist); // res.w: contact range cap in pixels
    let j = u01(pcg3d(vec3<u32>(px, F.res.z * 7u + 3u)).x);
    let start = rel + n * (0.0005 + 0.0005 * dist);
    let near = F.cam_scene.w;
    let res = vec2<f32>(F.res.xy);
    for (var i = 0u; i < 16u; i++) {
        let q = start + F.sun.xyz * (rc * (f32(i) + j) / 16.0);
        let clip = F.view_proj * vec4<f32>(q, 1.0);
        if (clip.w <= near) {
            break;
        }
        let ndc = clip.xyz / clip.w;
        let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
        if (any(uv < vec2<f32>(0.0)) || any(uv >= vec2<f32>(1.0))) {
            break;
        }
        let ds = textureLoad(depth_tex, vec2<i32>(uv * res), 0);
        if (ds <= 0.0) {
            continue;
        }
        let zq = clip.w;
        let zs = near / ds;
        let eps = max(0.002 * zq, 0.002);
        let thick = clamp(0.04 * zq, 0.05, 0.5);
        if (zs < zq - eps && zq - zs < thick) {
            return 0.0;
        }
    }
    return 1.0;
}

fn reconstruct(px: vec2<u32>, depth: f32) -> vec3<f32> {
    let uv = (vec2<f32>(px) + 0.5) / vec2<f32>(F.res.xy);
    let ndc = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, depth, 1.0);
    let h = F.inv_view_proj * ndc;
    return h.xyz / h.w;
}

// Normals face the camera. Foliage (material > 0) is two-sided for visibility (spec Decision 3:
// transmission is the material's), so its normal is flipped to the sun side; otherwise a backlit
// blade or needle card shadows itself.
fn decode_normal(e: vec4<f32>) -> vec3<f32> {
    var n = normalize(e.xyz * 2.0 - 1.0);
    if (e.w > 0.1 && dot(n, F.sun.xyz) < 0.0) {
        n = -n;
    }
    return n;
}
