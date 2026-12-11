// S8 determinism check: classify a grid of surface points into cells on the GPU.
// Concatenated after epidermis.wgsl. The CPU (layout.rs) does the same grid.

struct Params {
    ip: vec4<i32>,   // x A_u, y seed, z nx, w ny
    fp: vec4<f32>,   // x r0, y v0, z step
};
@group(0) @binding(0) var<uniform> P: Params;
@group(0) @binding(1) var<storage, read_write> outb: array<vec2<u32>>;

@compute @workgroup_size(16, 16)
fn classify(@builtin(global_invocation_id) id: vec3<u32>) {
    if (i32(id.x) >= P.ip.z || i32(id.y) >= P.ip.w) { return; }
    g_au = P.ip.x;
    set_seed(bitcast<u32>(P.ip.y));
    let r = P.fp.x + f32(id.x) * P.fp.z;
    let v = P.fp.y + f32(id.y) * P.fp.z;
    let c = cell_at(r, v);
    outb[id.y * u32(P.ip.z) + id.x] = vec2<u32>(c.ckey, c.ck | (c.cfile << 4u));
}
