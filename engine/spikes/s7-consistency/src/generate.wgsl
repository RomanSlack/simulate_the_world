// S7: S1's terrain generator (same lattice, hash, octaves, LOD rule), plus
// (a) the zero-mean ridged variant and (b) the parent-level surface at every
// vertex, for CDLOD-style geomorphing in the vertex shader.
//
// Coordinates: integer "finest units" of 1/64 m. Root tile 131,072 m, 20 levels,
// 8x8 quads per node. Octave o has wavelength 2^(23-o) finest units.

const MAX_LEVEL: u32 = 20u;
const N_OCT: u32 = 23u;
const FINEST_M: f32 = 0.015625;

struct Job { level: u32, ix: u32, iy: u32, slot: u32, anchor_z: f32, _p0: f32, _p1: f32, _p2: f32 };
// a = (z, z_parent, pn.x, pn.y), b = (n.x, n.y, n.z, pn.z); z relative to the node anchor.
struct PoolVertex { a: vec4<f32>, b: vec4<f32> };
struct GenP { mu_lo: vec4<f32>, mu_hi: vec4<f32>, offset: f32, zero_mean: u32, _p0: u32, _p1: u32 };

@group(0) @binding(0) var<storage, read> jobs: array<Job>;
@group(0) @binding(1) var<storage, read_write> pool: array<PoolVertex>;
@group(0) @binding(2) var<uniform> gp: GenP;

fn hash(x: u32, y: u32, o: u32) -> u32 {
    var h = (x * 0x8da6b343u) ^ (y * 0xd8163841u) ^ (o * 0xcb1ab31fu);
    h = (h ^ (h >> 16u)) * 0x7feb352du;
    h = (h ^ (h >> 15u)) * 0x846ca68bu;
    return h ^ (h >> 16u);
}

fn grad(h: u32, f: vec2<f32>) -> f32 {
    switch (h & 7u) {
        case 0u: { return f.x + f.y; }
        case 1u: { return f.x - f.y; }
        case 2u: { return -f.x + f.y; }
        case 3u: { return -f.x - f.y; }
        case 4u: { return f.x * 1.4142; }
        case 5u: { return -f.x * 1.4142; }
        case 6u: { return f.y * 1.4142; }
        default: { return -f.y * 1.4142; }
    }
}

fn fade(t: vec2<f32>) -> vec2<f32> { return t * t * t * (t * (t * 6.0 - 15.0) + 10.0); }

fn noise(X: u32, Y: u32, o: u32) -> f32 {
    let s = 23u - o;
    let ix = X >> s;
    let iy = Y >> s;
    let mask = (1u << s) - 1u;
    let inv = 1.0 / f32(1u << s);
    let f = vec2<f32>(f32(X & mask) * inv, f32(Y & mask) * inv);
    let u = fade(f);
    let a = grad(hash(ix, iy, o), f);
    let b = grad(hash(ix + 1u, iy, o), f - vec2<f32>(1.0, 0.0));
    let c = grad(hash(ix, iy + 1u, o), f - vec2<f32>(0.0, 1.0));
    let d = grad(hash(ix + 1u, iy + 1u, o), f - vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn amp(o: u32) -> f32 { return 900.0 * exp2(-abs(f32(o) - 3.0)); }

fn mu(o: u32) -> f32 {
    if (o < 4u) { return gp.mu_lo[o]; }
    return gp.mu_hi[o - 4u];
}

fn height(X: u32, Y: u32, level: u32) -> f32 {
    let n_oct = min(level + 3u, N_OCT);
    var h = gp.offset;
    for (var o = 0u; o < n_oct; o++) {
        var n = noise(X, Y, o);
        if (o >= 2u && o <= 7u) {
            if (gp.zero_mean == 1u) { n = mu(o) - abs(n); } else { n = 0.55 - abs(n); }
        }
        h += amp(o) * n;
    }
    return h;
}

var<workgroup> hs: array<f32, 121>; // 11 x 11 at the node's level: 9 x 9 vertices plus a border
var<workgroup> hp: array<f32, 49>;  // 7 x 7 at the parent level: even local indices -2..10
var<workgroup> pn: array<vec3<f32>, 25>; // parent unit normals at the 5 x 5 even vertices

fn unit_normal(dx: f32, dy: f32) -> vec3<f32> { return normalize(vec3<f32>(-dx, -dy, 1.0)); }

@compute @workgroup_size(128)
fn generate(@builtin(workgroup_id) wg: vec3<u32>, @builtin(local_invocation_index) li: u32) {
    let job = jobs[wg.x];
    let shift = MAX_LEVEL - job.level;
    let cell_units = 1u << shift;
    let plevel = max(job.level, 1u) - 1u;
    if (li < 121u) {
        let gx = i32(li % 11u) - 1;
        let gy = i32(li / 11u) - 1;
        let X = u32(i32(job.ix * 8u) + gx) * cell_units;
        let Y = u32(i32(job.iy * 8u) + gy) * cell_units;
        hs[li] = height(X, Y, job.level);
    }
    if (li < 49u) {
        let gx = 2 * (i32(li % 7u) - 1);
        let gy = 2 * (i32(li / 7u) - 1);
        let X = u32(i32(job.ix * 8u) + gx) * cell_units;
        let Y = u32(i32(job.iy * 8u) + gy) * cell_units;
        hp[li] = height(X, Y, plevel);
    }
    workgroupBarrier();
    let cell_m = f32(cell_units) * FINEST_M;
    if (li < 25u) {
        let k = (li / 5u + 1u) * 7u + (li % 5u + 1u);
        let dx = (hp[k + 1u] - hp[k - 1u]) / (4.0 * cell_m);
        let dy = (hp[k + 7u] - hp[k - 7u]) / (4.0 * cell_m);
        pn[li] = unit_normal(dx, dy);
    }
    workgroupBarrier();
    if (li < 81u) {
        let i = li % 9u;
        let j = li / 9u;
        let k = (j + 1u) * 11u + (i + 1u);
        let dx = (hs[k + 1u] - hs[k - 1u]) / (2.0 * cell_m);
        let dy = (hs[k + 11u] - hs[k - 11u]) / (2.0 * cell_m);
        let n = unit_normal(dx, dy);
        // Parent mesh at this vertex: S1's triangulation has the diagonal (i,j)-(i+1,j+1).
        let pi0 = i / 2u; let pj0 = j / 2u;
        let pi1 = (i + 1u) / 2u; let pj1 = (j + 1u) / 2u;
        let za = hp[(pj0 + 1u) * 7u + pi0 + 1u];
        let zb = hp[(pj1 + 1u) * 7u + pi1 + 1u];
        let zp = 0.5 * (za + zb);
        let np = 0.5 * (pn[pj0 * 5u + pi0] + pn[pj1 * 5u + pi1]); // not renormalized (exact barycentric)
        var v: PoolVertex;
        if (job.level == 0u) {
            v.a = vec4<f32>(hs[k] - job.anchor_z, hs[k] - job.anchor_z, n.x, n.y);
            v.b = vec4<f32>(n, n.z);
        } else {
            v.a = vec4<f32>(hs[k] - job.anchor_z, zp - job.anchor_z, np.x, np.y);
            v.b = vec4<f32>(n, np.z);
        }
        pool[job.slot * 81u + li] = v;
    }
}
