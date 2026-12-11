// S0 spike shader. Positions arrive anchor-relative (f32); the CPU supplies
// (anchor - camera) computed in f64 and cast to f32. The view-projection has
// no translation: the camera sits at the origin of camera-relative space.

struct Uniforms {
    view_proj: mat4x4<f32>,
    offset: vec4<f32>,   // xyz = anchor - camera (metres)
    params: vec4<f32>,   // x = 1.0 draw cell grid lines, 0.0 flat color
};

@group(0) @binding(0) var<uniform> u: Uniforms;

struct VsIn {
    @location(0) pos: vec3<f32>,
    @location(1) color: vec3<f32>,
    @location(2) uv: vec2<f32>,
};

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec3<f32>,
    @location(1) uv: vec2<f32>,
};

@vertex
fn vs(v: VsIn) -> VsOut {
    var o: VsOut;
    o.clip = u.view_proj * vec4<f32>(v.pos + u.offset.xyz, 1.0);
    o.color = v.color;
    o.uv = v.uv;
    return o;
}

@fragment
fn fs(i: VsOut) -> @location(0) vec4<f32> {
    var c = i.color;
    if (u.params.x > 0.5) {
        // Anti-aliased cell border lines: any precision jitter shows up as
        // wobbling or broken lines in the captures.
        let w = max(fwidth(i.uv), vec2<f32>(1e-6));
        let d = min(i.uv, vec2<f32>(1.0) - i.uv) / w;
        let line = 1.0 - smoothstep(0.0, 1.5, min(d.x, d.y));
        c = mix(c, vec3<f32>(0.05, 0.05, 0.05), line * 0.85);
    }
    return vec4<f32>(c, 1.0);
}
