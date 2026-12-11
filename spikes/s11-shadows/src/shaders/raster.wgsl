// Main-view G-buffer (normal + material, depth) and depth-only sun cascades.
// Prepended: common.wgsl, frame.wgsl (binds F at group 0 binding 0).

@group(0) @binding(1) var<storage, read> page_rel: array<vec4<f32>>; // per page slot: origin - camera
@group(0) @binding(2) var<storage, read> trees: array<vec4<f32>>;    // 2 per tree slot
@group(0) @binding(3) var<storage, read> lists: array<u32>;          // culled tree slots per (view, lod)

struct LightView {
    vp: mat4x4<f32>,
};
@group(1) @binding(0) var<uniform> L: LightView;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) rel: vec3<f32>,
    @location(1) @interpolate(flat) mat: u32,
};

fn tree_rel(p: vec3<f32>, inst: u32) -> vec3<f32> {
    let t = lists[inst];
    let a = trees[2u * t];
    let b = trees[2u * t + 1u];
    let q = vec3<f32>(p.x * b.x - p.y * b.y, p.x * b.y + p.y * b.x, p.z) * a.w;
    return q + (a.xyz - F.cam_scene.xyz);
}

@vertex
fn vs_terrain(@location(0) p: vec3<f32>, @builtin(instance_index) inst: u32) -> VOut {
    let rel = p + page_rel[inst].xyz;
    return VOut(F.view_proj * vec4<f32>(rel, 1.0), rel, 0u);
}

@vertex
fn vs_tree(@location(0) p: vec3<f32>, @builtin(instance_index) inst: u32) -> VOut {
    let rel = tree_rel(p, inst);
    return VOut(F.view_proj * vec4<f32>(rel, 1.0), rel, 1u);
}

@vertex
fn vs_grass(@location(0) p: vec3<f32>) -> VOut {
    let rel = p + F.grass_rel.xyz;
    return VOut(F.view_proj * vec4<f32>(rel, 1.0), rel, 2u);
}

@fragment
fn fs_gbuf(v: VOut) -> @location(0) vec4<f32> {
    var n = normalize(cross(dpdx(v.rel), dpdy(v.rel)));
    if (dot(n, v.rel) > 0.0) {
        n = -n;
    }
    return vec4<f32>(n * 0.5 + 0.5, f32(v.mat) / 3.0);
}

@vertex
fn vs_shadow_terrain(@location(0) p: vec3<f32>, @builtin(instance_index) inst: u32) -> @builtin(position) vec4<f32> {
    return L.vp * vec4<f32>(p + page_rel[inst].xyz, 1.0);
}

@vertex
fn vs_shadow_tree(@location(0) p: vec3<f32>, @builtin(instance_index) inst: u32) -> @builtin(position) vec4<f32> {
    return L.vp * vec4<f32>(tree_rel(p, inst), 1.0);
}
