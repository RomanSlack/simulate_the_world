// Arm A evaluation: two sun cascades with PCSS-style penumbrae (blocker search, then PCF
// sized by 0.0093 x blocker distance) and screen-space contact shadows; V = min(contact, cascade).
// Prepended: common.wgsl, frame.wgsl.

@group(0) @binding(1) var depth_tex: texture_depth_2d;
@group(0) @binding(2) var normal_tex: texture_2d<f32>;
@group(0) @binding(3) var sm0: texture_depth_2d;
@group(0) @binding(4) var sm1: texture_depth_2d;
@group(0) @binding(5) var cmp: sampler_comparison;
@group(0) @binding(6) var<storage, read_write> out_v: array<f32>;

const SM: f32 = 2048.0;
const POISSON = array<vec2<f32>, 16>(
    vec2<f32>(-0.94201624, -0.39906216), vec2<f32>(0.94558609, -0.76890725),
    vec2<f32>(-0.09418410, -0.92938870), vec2<f32>(0.34495938, 0.29387760),
    vec2<f32>(-0.91588581, 0.45771432), vec2<f32>(-0.81544232, -0.87912464),
    vec2<f32>(-0.38277543, 0.27676845), vec2<f32>(0.97484398, 0.75648379),
    vec2<f32>(0.44323325, -0.97511554), vec2<f32>(0.53742981, -0.47373420),
    vec2<f32>(-0.26496911, -0.41893023), vec2<f32>(0.79197514, 0.19090188),
    vec2<f32>(-0.24188840, 0.99706507), vec2<f32>(-0.81409955, 0.91437590),
    vec2<f32>(0.19984126, 0.78641367), vec2<f32>(0.14383161, -0.14100790)
);

fn cascade_vis(ci: u32, rel: vec3<f32>, n: vec3<f32>, rot: vec2<f32>) -> f32 {
    let c = F.cascade[ci];
    let texel = c.info.x;
    let range = c.info.y;
    let p = rel + n * (1.5 * texel) + F.sun.xyz * (0.5 * texel);
    let lp = c.light_vp * vec4<f32>(p, 1.0);
    let uv = vec2<f32>(lp.x * 0.5 + 0.5, 0.5 - lp.y * 0.5);
    let zr = lp.z;
    if (any(uv <= vec2<f32>(0.0)) || any(uv >= vec2<f32>(1.0)) || zr >= 1.0) {
        return 1.0;
    }
    let bias = 1.0 * texel / range;
    // Blocker search over the penumbra a 200 m distant occluder would make, capped at 16 texels.
    let rs = clamp(0.5 * 0.0093 * 200.0 / texel, 2.0, 16.0);
    var sum = 0.0;
    var cnt = 0.0;
    for (var i = 0u; i < 16u; i++) {
        let o = POISSON[i];
        let off = vec2<f32>(o.x * rot.x - o.y * rot.y, o.x * rot.y + o.y * rot.x) * rs;
        let q = clamp(vec2<i32>(uv * SM + off), vec2<i32>(0), vec2<i32>(2047));
        var d: f32;
        if (ci == 0u) {
            d = textureLoad(sm0, q, 0);
        } else {
            d = textureLoad(sm1, q, 0);
        }
        if (d < zr - bias) {
            sum += d;
            cnt += 1.0;
        }
    }
    if (cnt == 0.0) {
        return 1.0;
    }
    let zb = sum / cnt;
    let w_m = 0.0093 * (zr - zb) * range;
    let rf = clamp(0.5 * w_m / texel, 1.0, 16.0);
    var v = 0.0;
    for (var i = 0u; i < 16u; i++) {
        let o = POISSON[i];
        let off = vec2<f32>(o.x * rot.x - o.y * rot.y, o.x * rot.y + o.y * rot.x) * (rf / SM);
        if (ci == 0u) {
            v += textureSampleCompareLevel(sm0, cmp, uv + off, zr - bias);
        } else {
            v += textureSampleCompareLevel(sm1, cmp, uv + off, zr - bias);
        }
    }
    return v / 16.0;
}

@compute @workgroup_size(8, 8)
fn eval_a(@builtin(global_invocation_id) gid: vec3<u32>) {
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
    let n = decode_normal(textureLoad(normal_tex, vec2<i32>(px), 0));
    let ang = 6.2831853 * u01(pcg3d(vec3<u32>(px, F.res.z * 7u + 1u)).x);
    let rot = vec2<f32>(cos(ang), sin(ang));
    let vd = dot(rel, F.cam_fwd.xyz);
    var v = 1.0;
    if (vd < F.cascade[0].info.z) {
        v = cascade_vis(0u, rel, n, rot);
    } else if (F.cascade[1].info.w > 0.0 && vd < F.cascade[1].info.z) {
        v = cascade_vis(1u, rel, n, rot);
    }
    if (v > 0.0) {
        v = min(v, contact_shadow(rel, n, px, depth_tex));
    }
    out_v[idx] = v;
}
