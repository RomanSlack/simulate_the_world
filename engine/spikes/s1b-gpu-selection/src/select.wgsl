// S1b: GPU quadtree selection. Level-by-level traversal with ping-pong node
// lists and indirect dispatch. Prepended with noise.wgsl.
//
// Per node: screen-space-error split test (same rule as S1's CPU code),
// frustum culling of children at the parent, residency lookup through a
// child table (slot -> 4 child slots), draw emission into an indirect draw,
// and requests for missing nodes (read back by the CPU one frame later).
//
// A node splits for drawing only if every visible child is resident;
// otherwise it draws itself and its children continue as "virtual" nodes
// (not drawn, but still traversed so the whole missing path is requested in
// one frame). The root is always resident, so there are never holes.

const INVALID: u32 = 0xFFFFFFFFu;
const DRAWABLE: u32 = 0x80000000u;
const CAP: u32 = 262144u;      // nodes per ping-pong half
const MAX_INST: u32 = 262144u;
const REQ_CAP: u32 = 65536u;
const REQ_COUNTER: u32 = 32u;  // index in counts[]

struct Sel {
    cam_u: vec4<u32>,   // cam x units, cam y units, root slot, frame
    cam_f: vec4<f32>,   // frac x m, frac y m, cam z m, k_proj
    params: vec4<f32>,  // target px, sw px (0 = off), near, unused
    planes: array<vec4<f32>, 5>, // plane 4 is NaN for reversed-Z infinite (as in S1: never culls)
    fwd: vec4<f32>,              // camera forward, for the software-raster near test
};
struct Level { level: u32, _p0: u32, _p1: u32, _p2: u32 };
struct Inst { offset: vec4<f32>, info: vec4<f32> };

@group(0) @binding(0) var<uniform> sel: Sel;
@group(0) @binding(1) var<uniform> lvl: Level;
@group(0) @binding(2) var<storage, read_write> nodes: array<vec4<u32>>;
@group(0) @binding(3) var<storage, read_write> counts: array<atomic<u32>, 64>;
@group(0) @binding(4) var<storage, read_write> args_out: array<atomic<u32>>;
@group(0) @binding(5) var<storage, read> child: array<u32>;
@group(0) @binding(6) var<storage, read> slot_anchor: array<f32>;
@group(0) @binding(7) var<storage, read_write> last_used: array<u32>;
@group(0) @binding(8) var<storage, read_write> inst: array<Inst>;
@group(0) @binding(9) var<storage, read_write> draw_args: array<atomic<u32>, 8>;
@group(0) @binding(10) var<storage, read_write> requests: array<vec4<u32>>;
@group(0) @binding(13) var<storage, read_write> sw_args: array<atomic<u32>, 4>;
@group(0) @binding(14) var<storage, read_write> sw_inst: array<Inst>;

// Reset-only bindings.
@group(0) @binding(11) var<storage, read_write> args_a: array<u32>;
@group(0) @binding(12) var<storage, read_write> args_b: array<u32>;

fn cell_m(level: u32) -> f32 { return 16384.0 / f32(1u << level); }

fn center_units(level: u32, i: u32) -> u32 { return (i * 8u + 4u) << (MAX_LEVEL - level); }

fn rel_pos(level: u32, ix: u32, iy: u32, cz: f32) -> vec3<f32> {
    let dx = f32(i32(center_units(level, ix)) - i32(sel.cam_u.x)) * FINEST_M - sel.cam_f.x;
    let dy = f32(i32(center_units(level, iy)) - i32(sel.cam_u.y)) * FINEST_M - sel.cam_f.y;
    return vec3<f32>(dx, dy, cz - sel.cam_f.z);
}

fn radius(level: u32) -> f32 {
    let half = 4.0 * cell_m(level);
    return half * 1.41421356 + min(half, 2000.0) + slack(level);
}

fn culled(rel: vec3<f32>, r: f32) -> bool {
    for (var i = 0u; i < 5u; i++) {
        let p = sel.planes[i];
        if (dot(p.xyz, rel) + p.w < -r) { return true; }
    }
    return false;
}

@compute @workgroup_size(64)
fn reset(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = gid.x;
    if (i < 64u) { atomicStore(&counts[i], 0u); }
    if (i < 24u) {
        // Indirect dispatch args per level: (x, 1, 1, 0). Level 0 lives in args_a.
        args_a[i * 4u] = select(0u, 1u, i == 0u);
        args_a[i * 4u + 1u] = 1u;
        args_a[i * 4u + 2u] = 1u;
        args_b[i * 4u] = 0u;
        args_b[i * 4u + 1u] = 1u;
        args_b[i * 4u + 2u] = 1u;
    }
    if (i < 8u) {
        // DrawIndexedIndirect: index_count 384, instances 0.
        atomicStore(&draw_args[i], select(0u, 384u, i == 0u));
    }
    if (i < 4u) {
        atomicStore(&sw_args[i], select(0u, 1u, i == 1u || i == 2u));
    }
    if (i == 0u) {
        atomicStore(&counts[0], 1u);
        let cz = height(center_units(0u, 0u), center_units(0u, 0u), 0u);
        nodes[0] = vec4<u32>(DRAWABLE, 0u, sel.cam_u.z, bitcast<u32>(cz));
    }
}

fn emit_draw(level: u32, ix: u32, iy: u32, slot: u32, rel: vec3<f32>, d: f32, r: f32) {
    let anchor = slot_anchor[slot];
    var it: Inst;
    it.offset = vec4<f32>(rel.xy, anchor - sel.cam_f.z, 0.0);
    it.info = vec4<f32>(anchor, bitcast<f32>(slot), 0.0, 0.0);
    // Software-raster classification (part 2): tiny cells, entirely in front of the near plane.
    let cell_px = cell_m(level) / d * sel.cam_f.w;
    if (sel.params.y > 0.0 && cell_px <= sel.params.y && dot(sel.fwd.xyz, rel) - r > sel.params.z) {
        let k = atomicAdd(&sw_args[0], 1u);
        if (k < MAX_INST) { sw_inst[k] = it; }
        return;
    }
    let k = atomicAdd(&draw_args[1], 1u);
    if (k < MAX_INST) { inst[k] = it; }
}

fn push_child(level: u32, ix: u32, iy: u32, slot: u32, cz: f32, drawable: bool) {
    let i = atomicAdd(&counts[level], 1u);
    if (i >= CAP) { return; }
    nodes[(level & 1u) * CAP + i] = vec4<u32>(ix | select(0u, DRAWABLE, drawable), iy, slot, bitcast<u32>(cz));
    if ((i & 63u) == 0u) { atomicMax(&args_out[level * 4u], i / 64u + 1u); }
}

@compute @workgroup_size(64)
fn traverse(@builtin(global_invocation_id) gid: vec3<u32>) {
    let L = lvl.level;
    if (gid.x >= min(atomicLoad(&counts[L]), CAP)) { return; }
    let rec = nodes[(L & 1u) * CAP + gid.x];
    let drawable = (rec.x & DRAWABLE) != 0u;
    let ix = rec.x & ~DRAWABLE;
    let iy = rec.y;
    let slot = rec.z;
    let cz = bitcast<f32>(rec.w);

    let r = radius(L);
    let rel = rel_pos(L, ix, iy, cz);
    let d = max(length(rel) - r, 0.01);
    let split = L < MAX_LEVEL && cell_m(L) / d * sel.cam_f.w > sel.params.x;

    if (slot != INVALID) {
        last_used[slot] = sel.cam_u.w;
    } else {
        let q = atomicAdd(&counts[REQ_COUNTER], 1u);
        if (q < REQ_CAP) { requests[q] = vec4<u32>(L, ix, iy, 0u); }
    }

    if (!split) {
        if (drawable) { emit_draw(L, ix, iy, slot, rel, d, r); }
        return;
    }

    // Cull children here so that culled children never block a split.
    let cl = L + 1u;
    let cr = radius(cl);
    var vis: array<bool, 4>;
    var czs: array<f32, 4>;
    var slots: array<u32, 4>;
    var all_ok = drawable;
    for (var c = 0u; c < 4u; c++) {
        let cx = ix * 2u + (c & 1u);
        let cy = iy * 2u + (c >> 1u);
        let h = height(center_units(cl, cx), center_units(cl, cy), cl);
        czs[c] = h;
        vis[c] = !culled(rel_pos(cl, cx, cy, h), cr);
        slots[c] = INVALID;
        if (slot != INVALID) { slots[c] = child[slot * 4u + c]; }
        if (vis[c] && slots[c] == INVALID) { all_ok = false; }
    }
    if (drawable && !all_ok) { emit_draw(L, ix, iy, slot, rel, d, r); }
    for (var c = 0u; c < 4u; c++) {
        if (vis[c]) {
            push_child(cl, ix * 2u + (c & 1u), iy * 2u + (c >> 1u), slots[c], czs[c], all_ok);
        }
    }
}

// ---- v2: four threads per node (one per child) ------------------------------
// The child bound needs a full height evaluation (up to 23 octaves); doing the
// four children in parallel cuts the per-thread serial latency, which is what
// dominates the small, latency-bound levels of a level-by-level traversal.

var<workgroup> w_missing: array<atomic<u32>, 16>;

fn push_child4(level: u32, ix: u32, iy: u32, slot: u32, cz: f32, drawable: bool) {
    let i = atomicAdd(&counts[level], 1u);
    if (i >= CAP) { return; }
    nodes[(level & 1u) * CAP + i] = vec4<u32>(ix | select(0u, DRAWABLE, drawable), iy, slot, bitcast<u32>(cz));
    if ((i & 15u) == 0u) { atomicMax(&args_out[level * 4u], i / 16u + 1u); }
}

@compute @workgroup_size(64)
fn traverse4(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(local_invocation_index) li: u32) {
    let L = lvl.level;
    let n = min(atomicLoad(&counts[L]), CAP);
    let ni = gid.x >> 2u;
    let c = gid.x & 3u;
    let ln = li >> 2u;
    if (li < 16u) { atomicStore(&w_missing[li], 0u); }
    workgroupBarrier();
    let live = ni < n;
    var rec = vec4<u32>(0u);
    if (live) { rec = nodes[(L & 1u) * CAP + ni]; }
    let drawable = (rec.x & DRAWABLE) != 0u;
    let ix = rec.x & ~DRAWABLE;
    let iy = rec.y;
    let slot = rec.z;
    let cz = bitcast<f32>(rec.w);
    let r = radius(L);
    let rel = rel_pos(L, ix, iy, cz);
    let d = max(length(rel) - r, 0.01);
    let split = live && L < MAX_LEVEL && cell_m(L) / d * sel.cam_f.w > sel.params.x;

    let cl = L + 1u;
    let cx = ix * 2u + (c & 1u);
    let cy = iy * 2u + (c >> 1u);
    var vis = false;
    var ch = 0.0;
    var cs = INVALID;
    if (split) {
        ch = height(center_units(cl, cx), center_units(cl, cy), cl);
        vis = !culled(rel_pos(cl, cx, cy, ch), radius(cl));
        if (slot != INVALID) { cs = child[slot * 4u + c]; }
        if (vis && cs == INVALID) { atomicAdd(&w_missing[ln], 1u); }
    }
    workgroupBarrier();
    if (!live) { return; }
    let all_ok = drawable && atomicLoad(&w_missing[ln]) == 0u;
    if (c == 0u) {
        if (slot != INVALID) {
            last_used[slot] = sel.cam_u.w;
        } else {
            let q = atomicAdd(&counts[REQ_COUNTER], 1u);
            if (q < REQ_CAP) { requests[q] = vec4<u32>(L, ix, iy, 0u); }
        }
        if (drawable && (!split || !all_ok)) { emit_draw(L, ix, iy, slot, rel, d, r); }
    }
    if (vis) { push_child4(cl, cx, cy, cs, ch, all_ok); }
}
