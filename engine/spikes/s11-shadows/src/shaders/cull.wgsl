// Tree instance culling per view (camera, cascade 0, cascade 1): bounding sphere against six
// camera-relative planes; LOD comes from the CPU per tile (f64 camera distance to the tile centre).
// Appends to per-(view, lod) lists and bumps instance counts of indexed-indirect arguments.

struct CullParams {
    cam_scene: vec4<f32>,
    first_view: u32,
    n_views: u32,
    n_slots: u32,
    per_tile: u32,
};

struct CullView {
    planes: array<vec4<f32>, 6>, // inside when dot(n, p) + d >= -radius for all six
};

@group(0) @binding(0) var<uniform> P: CullParams;
@group(0) @binding(1) var<uniform> V: array<CullView, 3>;
@group(0) @binding(2) var<storage, read> trees: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read> tile_lod: array<u32>;
@group(0) @binding(4) var<storage, read_write> args: array<atomic<u32>>; // 9 x 5
@group(0) @binding(5) var<storage, read_write> lists: array<u32>;

const CAP: u32 = 663552u; // 2048 tiles x 324 slots

@compute @workgroup_size(256)
fn cull(@builtin(global_invocation_id) gid: vec3<u32>) {
    let s = gid.x;
    if (s >= P.n_slots) {
        return;
    }
    let lod = tile_lod[s / P.per_tile];
    let a = trees[2u * s];
    if (lod > 2u || a.w <= 0.0) {
        return;
    }
    let c = a.xyz - P.cam_scene.xyz + vec3<f32>(0.0, 0.0, 0.5 * a.w);
    let r = 0.6 * a.w;
    for (var vi = P.first_view; vi < P.first_view + P.n_views; vi++) {
        var inside = true;
        for (var k = 0u; k < 6u; k++) {
            let pl = V[vi].planes[k];
            if (dot(pl.xyz, c) + pl.w < -r) {
                inside = false;
            }
        }
        if (inside) {
            let slot = vi * 3u + lod;
            let i = atomicAdd(&args[slot * 5u + 1u], 1u);
            lists[slot * CAP + i] = s;
        }
    }
}
