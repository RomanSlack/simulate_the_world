// S1 spike: GPU generation of terrain clusters from integer node addresses,
// and rendering them with vertex pulling.
//
// Coordinates: integer "finest units" of 1/64 m (level 20 cell = 16384 / 2^20 m).
// Root tile = 8 cells of 16384 m = 131,072 m. A node at level L has 8x8 quads
// with cell size 2^(20-L) finest units. Noise octave o has wavelength
// 2^(23-o) finest units, so lattice coordinates are exact integer shifts.

const FINEST_M: f32 = 0.015625;
const MAX_LEVEL: u32 = 20u;
const N_OCT: u32 = 23u;

struct Job { level: u32, ix: u32, iy: u32, slot: u32, anchor_z: f32, _p0: f32, _p1: f32, _p2: f32 };
struct PoolVertex { p: vec4<f32>, n: vec4<f32> };

@group(0) @binding(0) var<storage, read> jobs: array<Job>;
@group(0) @binding(1) var<storage, read_write> pool: array<PoolVertex>;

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

// Gradient noise at integer position (X, Y) for octave o, exact lattice split.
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

fn amp(o: u32) -> f32 {
    // Peak at 16 km wavelength (o = 3), halving per octave either side.
    return 900.0 * exp2(-abs(f32(o) - 3.0));
}

// Height in metres. Only octaves the node's grid can represent (wavelength
// >= 2 cells) are summed: o <= level + 2. This is the generator-side LOD.
fn height(X: u32, Y: u32, level: u32) -> f32 {
    let n_oct = min(level + 3u, N_OCT);
    var h = 0.0;
    for (var o = 0u; o < n_oct; o++) {
        var n = noise(X, Y, o);
        if (o >= 2u && o <= 7u) { n = 0.55 - abs(n); } // ridges in the mountain band
        h += amp(o) * n;
    }
    return h;
}

var<workgroup> hs: array<f32, 121>; // 11 x 11: 9 x 9 vertices plus a 1-cell border

@compute @workgroup_size(128)
fn generate(@builtin(workgroup_id) wg: vec3<u32>, @builtin(local_invocation_index) li: u32) {
    let job = jobs[wg.x];
    let shift = MAX_LEVEL - job.level;
    let cell_units = 1u << shift;
    if (li < 121u) {
        let gx = i32(li % 11u) - 1;
        let gy = i32(li / 11u) - 1;
        // Border samples may fall outside the root at its edges: wrap is fine for a spike.
        let X = u32(i32(job.ix * 8u) + gx) * cell_units;
        let Y = u32(i32(job.iy * 8u) + gy) * cell_units;
        hs[li] = height(X, Y, job.level);
    }
    workgroupBarrier();
    if (li < 81u) {
        let i = li % 9u;
        let j = li / 9u;
        let k = (j + 1u) * 11u + (i + 1u);
        let cell_m = f32(cell_units) * FINEST_M;
        let dx = (hs[k + 1u] - hs[k - 1u]) / (2.0 * cell_m);
        let dy = (hs[k + 11u] - hs[k - 11u]) / (2.0 * cell_m);
        var v: PoolVertex;
        v.p = vec4<f32>((f32(i) - 4.0) * cell_m, (f32(j) - 4.0) * cell_m, hs[k] - job.anchor_z, 0.0);
        v.n = vec4<f32>(normalize(vec3<f32>(-dx, -dy, 1.0)), 0.0);
        pool[job.slot * 81u + li] = v;
    }
}

