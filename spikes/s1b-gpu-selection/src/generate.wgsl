// S1b: GPU generation of terrain clusters (as S1) plus the child-table scatter.
// Prepended with noise.wgsl.

struct Job { level: u32, ix: u32, iy: u32, slot: u32 };
struct PoolVertex { p: vec4<f32>, n: vec4<f32> };

@group(0) @binding(0) var<storage, read> jobs: array<Job>;
@group(0) @binding(1) var<storage, read_write> pool: array<PoolVertex>;
@group(0) @binding(2) var<storage, read_write> slot_anchor: array<f32>;

var<workgroup> hs: array<f32, 121>; // 11 x 11: 9 x 9 vertices plus a 1-cell border

@compute @workgroup_size(128)
fn generate(@builtin(workgroup_id) wg: vec3<u32>, @builtin(local_invocation_index) li: u32) {
    let job = jobs[wg.x];
    let shift = MAX_LEVEL - job.level;
    let cell_units = 1u << shift;
    if (li < 121u) {
        let gx = i32(li % 11u) - 1;
        let gy = i32(li / 11u) - 1;
        let X = u32(i32(job.ix * 8u) + gx) * cell_units;
        let Y = u32(i32(job.iy * 8u) + gy) * cell_units;
        hs[li] = height(X, Y, job.level);
    }
    workgroupBarrier();
    // Anchor = height at the node centre at its own level (S1 computed this on the CPU).
    let anchor = hs[60];
    if (li == 0u) { slot_anchor[job.slot] = anchor; }
    if (li < 81u) {
        let i = li % 9u;
        let j = li / 9u;
        let k = (j + 1u) * 11u + (i + 1u);
        let cell_m = f32(cell_units) * FINEST_M;
        let dx = (hs[k + 1u] - hs[k - 1u]) / (2.0 * cell_m);
        let dy = (hs[k + 11u] - hs[k - 11u]) / (2.0 * cell_m);
        var v: PoolVertex;
        v.p = vec4<f32>((f32(i) - 4.0) * cell_m, (f32(j) - 4.0) * cell_m, hs[k] - anchor, 0.0);
        v.n = vec4<f32>(normalize(vec3<f32>(-dx, -dy, 1.0)), 0.0);
        pool[job.slot * 81u + li] = v;
    }
}
