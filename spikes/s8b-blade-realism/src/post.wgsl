// S8 post: depth of field (gather) and tone mapping.

struct Globals {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    sun: vec4<f32>,
    cam: vec4<f32>,
    lat: vec4<i32>,
    fx: vec4<f32>,       // x DOF strength (px of blur per unit relative defocus), y focus distance (m), z exposure
    res: vec4<f32>,
    ext: vec4<f32>,      // x SEM look blend
};
@group(0) @binding(0) var<uniform> G: Globals;
@group(0) @binding(1) var hdr: texture_2d<f32>;
@group(0) @binding(2) var dep: texture_2d<f32>;

@vertex
fn vs_full(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
    let x = f32((vi << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(vi & 2u) * 2.0 - 1.0;
    return vec4<f32>(x, y, 0.0, 1.0);
}

fn coc(z: f32) -> f32 {
    let zf = G.fx.y;
    return min(G.fx.x * abs(z - zf) / max(z, 1e-12), 20.0);
}

fn aces(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51; let b = 0.03; let c = 2.43; let d = 0.59; let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

@fragment
fn fs_post(@builtin(position) fc: vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<i32>(fc.xy);
    let dims = vec2<i32>(textureDimensions(hdr));
    var col = textureLoad(hdr, p, 0).rgb;
    if (G.fx.x > 0.25) {
        let z0 = textureLoad(dep, p, 0).x;
        let c0 = coc(z0);
        if (c0 > 0.5) {
            var acc = col;
            var wsum = 1.0;
            let n = 40;
            for (var k = 0; k < n; k++) {
                let rr = c0 * sqrt((f32(k) + 0.5) / f32(n));
                let a = f32(k) * 2.39996;
                let q = clamp(p + vec2<i32>(vec2<f32>(cos(a), sin(a)) * rr), vec2<i32>(0), dims - 1);
                let zs = textureLoad(dep, q, 0).x;
                var cs = coc(zs);
                if (zs > z0) { cs = min(cs, c0); }
                let w = clamp(cs - rr + 1.0, 0.0, 1.0);
                acc += textureLoad(hdr, q, 0).rgb * w;
                wsum += w;
            }
            col = acc / wsum;
        }
    }
    return vec4<f32>(aces(col * G.fx.z), 1.0);
}
