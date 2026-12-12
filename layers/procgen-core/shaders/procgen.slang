// procgen-core shader module: GPU twin of the stw-procgen-core crate.
// Integer semantics are identical to the Rust code (tests/gpu_*.rs check this).
// Rules: 32-bit integer arithmetic only for keys and seeds (no 64-bit types),
// no tables in memory beyond the constants below, every function total over
// valid keys (no shift by 32 or more).
// Spec: layers/procgen-core/README.md; decision: docs/decisions/0006-cell-keys.md.

// ---------------------------------------------------------------- keys

// Derived from the S2 face frames by key::neighbor_table() in Rust (a test
// fails if this literal goes stale). Entry for face * 4 + dir:
// nface | swap << 3 | flip << 4 | edge_max << 5 | rot << 6.
// Packed four entries per word (entry face * 4 + dir is byte dir of word face) and read
// with selects, not a static const array: a runtime-indexed array becomes a function-scope
// copy at every use, zero-initialised per invocation (render-core-0013).
// NEIGHBOR_WORDS = { 0x74da0925u, 0x280253fdu, 0x70dc0b21u, 0x2a0455f9u, 0x72d80d23u, 0x2c0051fbu }
uint neighbor_entry(uint face, uint dir)
{
    uint w = face == 0u ? 0x74da0925u : (face == 1u ? 0x280253fdu : (face == 2u ? 0x70dc0b21u : (face == 3u ? 0x2a0455f9u : (face == 4u ? 0x72d80d23u : 0x2c0051fbu))));
    return (w >> (8u * dir)) & 0xffu;
}

// Directions, numbered like S2 EdgeNeighbors: S (j-1), E (i+1), N (j+1), W (i-1).
static const uint DIR_S = 0u;
static const uint DIR_E = 1u;
static const uint DIR_N = 2u;
static const uint DIR_W = 3u;

struct CellKey
{
    uint face;
    uint level;
    uint i;
    uint j;
};

CellKey key_unpack(uint3 w)
{
    CellKey k;
    k.face = (w.x >> 8u) & 0xffu;
    k.level = w.x & 0xffu;
    k.i = w.y;
    k.j = w.z;
    return k;
}

uint3 key_pack(CellKey k)
{
    return uint3((k.face << 8u) | k.level, k.i, k.j);
}

// Largest valid i or j at this level, 2^level - 1, without shifting by 32.
uint key_nmax(uint level)
{
    uint m = 0xffffffffu >> ((32u - level) & 31u);
    return level == 0u ? 0u : m;
}

CellKey key_parent(CellKey k)
{
    CellKey p = k;
    if (k.level > 0u)
    {
        p.level = k.level - 1u;
        p.i = k.i >> 1u;
        p.j = k.j >> 1u;
    }
    return p;
}

// q in 0..4: di = q & 1, dj = q >> 1. Level 32 returns the key itself.
CellKey key_child(CellKey k, uint q)
{
    CellKey c = k;
    if (k.level < 32u)
    {
        c.level = k.level + 1u;
        c.i = (k.i << 1u) | (q & 1u);
        c.j = (k.j << 1u) | ((q >> 1u) & 1u);
    }
    return c;
}

// Edge neighbour across face edges. rot: counter-clockwise quarter turns from
// this cell's (i, j) basis to the neighbour's.
CellKey key_neighbor(CellKey k, uint dir, out uint rot)
{
    uint nmax = key_nmax(k.level);
    CellKey r = k;
    rot = 0u;
    bool inside = (dir == DIR_S) ? (k.j > 0u) : (dir == DIR_E) ? (k.i < nmax) : (dir == DIR_N) ? (k.j < nmax) : (k.i > 0u);
    if (inside)
    {
        if (dir == DIR_S) r.j = k.j - 1u;
        else if (dir == DIR_E) r.i = k.i + 1u;
        else if (dir == DIR_N) r.j = k.j + 1u;
        else r.i = k.i - 1u;
        return r;
    }
    uint e = neighbor_entry(k.face, dir);
    uint par = (dir == DIR_E || dir == DIR_W) ? k.j : k.i;
    if (((e >> 4u) & 1u) != 0u) par = nmax - par;
    uint cross = (((e >> 5u) & 1u) != 0u) ? nmax : 0u;
    bool swap = ((e >> 3u) & 1u) != 0u;
    r.face = e & 7u;
    r.i = swap ? cross : par;
    r.j = swap ? par : cross;
    rot = (e >> 6u) & 3u;
    return r;
}

// Footprint origin in finest units (always fits in u32); size is 2^(32 - level).
uint2 key_footprint_origin(CellKey k)
{
    uint sh = (32u - k.level) & 31u; // level 0 has i = j = 0, so the masked shift is exact
    return uint2(k.i << sh, k.j << sh);
}

// ---------------------------------------------------------------- seeds
// Mirrors src/seed.rs. seed4 = absorb [key words..., stream] in 4-word chunks
// into a per-layer state with pcg4d (Jarzynski and Olano 2020, JCGT 9(3)),
// then one finalization pcg4d (without it, Morton-ordered cell seeds fail
// PractRand by 256 MB).

uint4 pcg4d(uint4 v)
{
    v = v * 1664525u + 1013904223u;
    v.x += v.y * v.w;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    v.w += v.y * v.z;
    v = v ^ (v >> 16u);
    v.x += v.y * v.w;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    v.w += v.y * v.z;
    return v;
}

// Per (world, layer, version, key length); usually computed once on the CPU
// (LayerSeed) and uploaded, but cheap enough to compute here.
uint4 seed_layer_state(uint2 world, uint layer, uint version, uint n_words)
{
    return pcg4d(uint4(world.x, world.y, version, (layer & 0xffffu) | (n_words << 16u)));
}

uint4 seed_absorb(uint4 s, uint4 chunk)
{
    return pcg4d(s ^ chunk);
}

uint4 seed_finalize(uint4 s)
{
    return pcg4d(s);
}

// CellKey (3 words) + stream: one chunk plus finalization. ls from seed_layer_state(.., 3).
uint4 seed4_cell(uint4 ls, uint3 key_words, uint stream)
{
    return pcg4d(pcg4d(ls ^ uint4(key_words, stream)));
}

// ObjectKey words (cell w0, i, j, layer, index) + stream: two chunks.
// ls from seed_layer_state(.., 5).
uint4 seed4_object(uint4 ls, uint3 cell_words, uint obj_layer, uint index, uint stream)
{
    uint4 s = pcg4d(ls ^ uint4(cell_words, obj_layer));
    return pcg4d(pcg4d(s ^ uint4(index, stream, 0u, 0u)));
}

// Uniform in [0, 1) with 24 bits, exact.
float rand01(uint s)
{
    return float(s >> 8u) * (1.0 / 16777216.0);
}

// ---------------------------------------------------------------- noise
// Mirrors src/noise.rs (gnoise, fbm). Octave w has wavelength S = 2^w finest
// units, w in 1..32. Dual lattice: lattice points are the centres of the
// level-(32 - w) cells, so corners one step off the face are CellKeys found by
// key_neighbor, hashed on their owner face and rotated back (procgen-core-0007).
// The cell around a cube corner has 3 lattice points; the missing diagonal
// gets the virtual gradient (-g_x.x, -g_y.y) anchored at the cube corner.

// Gradient k of src/noise.rs GRAD16: (cos, sin) of k x 22.5 deg, the same f32 values as
// the Rust table, built with selects (render-core-0013: no runtime-indexed static const
// arrays). Quarter j = k & 3 in the first quadrant, rotated by (k >> 2) x 90 deg; the zero
// component of j = 0 stays +0.0 as in the table.
float2 grad16(uint k)
{
    uint j = k & 3u;
    float bx = j == 0u ? 1.0 : (j == 1u ? 0.9238795 : (j == 2u ? 0.70710677 : 0.38268343));
    float by = j == 0u ? 0.0 : (j == 1u ? 0.38268343 : (j == 2u ? 0.70710677 : 0.9238795));
    float nby = j == 0u ? 0.0 : -by;
    uint q = (k >> 2u) & 3u;
    return q == 0u ? float2(bx, by) : (q == 1u ? float2(nby, bx) : (q == 2u ? float2(-bx, nby) : float2(by, -bx)));
}
static const float NOISE_NORM = 1.4142135;
static const uint NOISE_TAG = 65536u; // reserved upper bits of key word 0
static const float E_ABS = 0.249008;
static const float E_ONE_MINUS_ABS_SQ = 0.594931;

static const uint T_PLAIN = 0u;
static const uint T_RIDGED = 1u;
static const uint T_BILLOW = 2u;
static const uint T_RIDGED_SQUARED = 3u;
static const uint T_S1_RIDGED = 4u; // negative control only, not zero-mean

struct LatticePoint
{
    uint face;
    uint i;
    uint j;
    float2 sub; // sub-unit offset in [0, 1), finest units
};

uint3 pcg3d(uint3 v)
{
    v = v * 1664525u + 1013904223u;
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    v = v ^ (v >> 16u);
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    return v;
}

// Per-octave seed, the same on every face; ls = seed_layer_state(.., 3).
uint3 noise_octave_seed(uint4 ls, uint w, uint stream)
{
    return seed4_cell(ls, uint3(NOISE_TAG | w, 0u, 0u), stream).xyz;
}

// Gradient index of lattice point (face, ix, iy) in that face's axes.
uint noise_grad_index(uint face, uint ix, uint iy, uint3 s)
{
    return pcg3d(uint3(ix ^ s.x, iy ^ s.y, face ^ s.z)).x >> 28u;
}

// High corner index of the dual-lattice cell containing c: (c >> w) + bit (w - 1).
uint noise_high_index(uint c, uint w)
{
    uint base = (w >= 32u) ? 0u : (c >> (w & 31u));
    return base + ((c >> (w - 1u)) & 1u);
}

// Gradient index of corner (a, b) of the level-`level` lattice in `face`'s
// axes. offx: 0 on the face, 1 one step west (a = -1), 2 one step east
// (a = 2^level); offy likewise (1 south, 2 north). Not both off.
uint noise_corner_grad(uint face, uint level, uint a, uint b, uint offx, uint offy, uint3 s)
{
    if (offx == 0u && offy == 0u) return noise_grad_index(face, a, b, s);
    uint nmax = key_nmax(level);
    CellKey k;
    k.face = face;
    k.level = level;
    uint dir;
    if (offx != 0u)
    {
        k.i = (offx == 1u) ? 0u : nmax;
        k.j = b;
        dir = (offx == 1u) ? DIR_W : DIR_E;
    }
    else
    {
        k.i = a;
        k.j = (offy == 1u) ? 0u : nmax;
        dir = (offy == 1u) ? DIR_S : DIR_N;
    }
    uint rot;
    CellKey nb = key_neighbor(k, dir, rot);
    return (noise_grad_index(nb.face, nb.i, nb.j, s) + 16u - 4u * rot) & 15u;
}

// 2^-w, exact.
float noise_inv_size(uint w)
{
    return asfloat((127u - w) << 23u);
}

// In-cell fraction on the dual lattice: ((c mod 2^w) xor 2^(w-1)) / 2^w;
// exact for w <= 24, top 24 bits of the remainder above.
float noise_fraction(uint c, uint w, float sub)
{
    float inv = noise_inv_size(w);
    uint rem = (c & (0xffffffffu >> ((32u - w) & 31u))) ^ (1u << ((w - 1u) & 31u));
    float base = (w <= 24u) ? float(rem) * inv : float(rem >> ((w - 24u) & 31u)) * (1.0 / 16777216.0);
    return base + sub * inv;
}

// Quintic fade, evaluated on the half nearer its own endpoint: near t = 1 the
// direct form cancels (-9 + 10) and loses 1e-6; 1 - t is exact for t >= 0.5.
float fade_poly(float s) { return s * s * s * (s * (s * 6.0 - 15.0) + 10.0); }
float fade(float t) { return (t <= 0.5) ? fade_poly(t) : 1.0 - fade_poly(1.0 - t); }
float dfade(float t) { float q = t * (1.0 - t); return 30.0 * q * q; }

// Gradient noise: (value in about [-1, 1], d/dI, d/dJ per finest unit).
float3 gnoise(LatticePoint p, uint w, uint3 s)
{
    uint level = 32u - w;
    uint n = 1u << (level & 31u); // level <= 31
    uint ixp = noise_high_index(p.i, w);
    uint iyp = noise_high_index(p.j, w);
    uint ox0 = (ixp == 0u) ? 1u : 0u; // low x corners one step west
    uint ox1 = (ixp == n) ? 2u : 0u;  // high x corners one step east
    uint oy0 = (iyp == 0u) ? 1u : 0u;
    uint oy1 = (iyp == n) ? 2u : 0u;
    bool ma = ox0 != 0u && oy0 != 0u;
    bool mb = ox1 != 0u && oy0 != 0u;
    bool mc = ox0 != 0u && oy1 != 0u;
    bool md = ox1 != 0u && oy1 != 0u;
    uint ia = ma ? 0u : noise_corner_grad(p.face, level, ixp - 1u, iyp - 1u, ox0, oy0, s);
    uint ib = mb ? 0u : noise_corner_grad(p.face, level, ixp, iyp - 1u, ox1, oy0, s);
    uint ic = mc ? 0u : noise_corner_grad(p.face, level, ixp - 1u, iyp, ox0, oy1, s);
    uint id = md ? 0u : noise_corner_grad(p.face, level, ixp, iyp, ox1, oy1, s);
    float2 ga = grad16(ia);
    float2 gb = grad16(ib);
    float2 gc = grad16(ic);
    float2 gd = grad16(id);
    float2 aa = float2(0.0, 0.0);
    float2 ab = float2(1.0, 0.0);
    float2 ac = float2(0.0, 1.0);
    float2 ad = float2(1.0, 1.0);
    if (ma) { ga = float2(-gc.x, -gb.y); aa = float2(0.5, 0.5); }
    if (mb) { gb = float2(-gd.x, -ga.y); ab = float2(0.5, 0.5); }
    if (mc) { gc = float2(-ga.x, -gd.y); ac = float2(0.5, 0.5); }
    if (md) { gd = float2(-gb.x, -gc.y); ad = float2(0.5, 0.5); }
    float fx = noise_fraction(p.i, w, p.sub.x);
    float fy = noise_fraction(p.j, w, p.sub.y);
    float va = ga.x * (fx - aa.x) + ga.y * (fy - aa.y);
    float vb = gb.x * (fx - ab.x) + gb.y * (fy - ab.y);
    float vc = gc.x * (fx - ac.x) + gc.y * (fy - ac.y);
    float vd = gd.x * (fx - ad.x) + gd.y * (fy - ad.y);
    float ux = fade(fx);
    float uy = fade(fy);
    float dux = dfade(fx);
    float duy = dfade(fy);
    float k1 = vb - va;
    float k2 = vc - va;
    float k3 = va - vb - vc + vd;
    float x0 = va + (vb - va) * ux;
    float x1 = vc + (vd - vc) * ux;
    float v = x0 + (x1 - x0) * uy; // nested lerps
    float dx = ga.x + (gb.x - ga.x) * ux + (gc.x - ga.x) * uy + (ga.x - gb.x - gc.x + gd.x) * ux * uy + dux * (k1 + k3 * uy);
    float dy = ga.y + (gb.y - ga.y) * ux + (gc.y - ga.y) * uy + (ga.y - gb.y - gc.y + gd.y) * ux * uy + duy * (k2 + k3 * ux);
    float inv = noise_inv_size(w);
    return float3(v * NOISE_NORM, dx * NOISE_NORM * inv, dy * NOISE_NORM * inv);
}

// Transformed value and derivative factor (see Transform in src/noise.rs).
float2 noise_transform(uint t, float n)
{
    float sgn = (n < 0.0) ? -1.0 : 1.0;
    if (t == T_RIDGED) return float2(E_ABS - abs(n), -sgn);
    if (t == T_BILLOW) return float2(abs(n) - E_ABS, sgn);
    if (t == T_RIDGED_SQUARED)
    {
        float a = 1.0 - abs(n);
        return float2(a * a - E_ONE_MINUS_ABS_SQ, -2.0 * a * sgn);
    }
    if (t == T_S1_RIDGED) return float2(0.55 - abs(n), -sgn);
    return float2(n, 1.0);
}

// One fbm term: amp * weight * transform(gnoise), with the fbm band-limit rule
// (skip w < vertex_spacing_w + 1, weight the shortest included octave by morph).
float3 fbm_term(uint4 ls, LatticePoint p, uint w, float amp, uint transform, uint vertex_spacing_w, float morph, uint stream)
{
    if (w < vertex_spacing_w + 1u) return float3(0.0, 0.0, 0.0);
    float weight = (w == vertex_spacing_w + 1u) ? morph : 1.0;
    float3 n = gnoise(p, w, noise_octave_seed(ls, w, stream));
    float2 t = noise_transform(transform, n.x);
    float a = amp * weight;
    return float3(a * t.x, a * t.y * n.y, a * t.y * n.z);
}

// ---------------------------------------------------------------- noise3
// Mirrors src/noise3.rs (procgen-core-0009): 3D gradient noise at a point in
// planet-fixed (ECEF) axes, integer units of 2^-8 m plus a sub-unit offset.
// No cube-face seams by construction (the surface noise). Coordinates are
// offset binary (x + 2^31) plus a per-octave random integer offset, wrapping;
// then the 2D dual-lattice arithmetic per axis, indices mod 2^(32 - w).

// Gradient k of src/noise3.rs GRAD12: the 12 cube-edge directions, built with selects
// (render-core-0013: no runtime-indexed static const arrays). Bit 0 of k is the sign of the
// first non-zero axis, bit 1 the second; k / 4 picks the zero axis (z, y, x).
float3 grad12(uint k)
{
    float s1 = (k & 1u) != 0u ? -0.70710677 : 0.70710677;
    float s2 = (k & 2u) != 0u ? -0.70710677 : 0.70710677;
    return k < 4u ? float3(s1, s2, 0.0) : (k < 8u ? float3(s1, 0.0, s2) : float3(0.0, s1, s2));
}
static const float NOISE3_NORM = 1.597;
static const uint NOISE3_TAG = 131072u; // bit 17 of key word 0
static const float E3_ABS = 0.248626;
static const float E3_ONE_MINUS_ABS_SQ = 0.595734;

struct LatticePoint3
{
    int3 p;     // planet-fixed position, units of 2^-8 m
    float3 sub; // sub-unit offset in [0, 1)
};

struct OctaveSeed3
{
    uint3 s;   // hash seed
    uint3 off; // lattice offset
};

// Per-octave seed and lattice offset; ls = seed_layer_state(.., 3).
OctaveSeed3 noise3_octave_seed(uint4 ls, uint w, uint stream)
{
    uint4 s = seed4_cell(ls, uint3(NOISE3_TAG | w, 0u, 0u), stream);
    OctaveSeed3 o;
    o.s = s.xyz;
    o.off = pcg3d(uint3(s.w, s.w ^ 0x9e3779b9u, s.w ^ 0x7f4a7c15u));
    return o;
}

// Gradient index (0..12) of lattice point i: exact integer selection.
uint noise3_grad_index(uint3 i, OctaveSeed3 s)
{
    uint h = pcg3d(i ^ s.s).x;
    return ((h >> 8u) * 12u) >> 24u;
}

float noise3_dot(float3 g, float3 f, float cx, float cy, float cz)
{
    return g.x * (f.x - cx) + g.y * (f.y - cy) + g.z * (f.z - cz);
}

// 3D gradient noise: (value, d/dx, d/dy, d/dz per finest unit, ECEF axes).
float4 gnoise3(LatticePoint3 p, uint w, OctaveSeed3 s)
{
    uint3 c = (asuint(p.p) ^ 0x80000000u) + s.off;
    uint mask = (0xffffffffu >> ((w - 1u) & 31u)) >> 1u; // 2^(32 - w) - 1
    uint3 hi = uint3(noise_high_index(c.x, w), noise_high_index(c.y, w), noise_high_index(c.z, w));
    uint3 i0 = (hi - 1u) & mask;
    uint3 i1 = hi & mask;
    float3 g0 = grad12(noise3_grad_index(uint3(i0.x, i0.y, i0.z), s));
    float3 g1 = grad12(noise3_grad_index(uint3(i1.x, i0.y, i0.z), s));
    float3 g2 = grad12(noise3_grad_index(uint3(i0.x, i1.y, i0.z), s));
    float3 g3 = grad12(noise3_grad_index(uint3(i1.x, i1.y, i0.z), s));
    float3 g4 = grad12(noise3_grad_index(uint3(i0.x, i0.y, i1.z), s));
    float3 g5 = grad12(noise3_grad_index(uint3(i1.x, i0.y, i1.z), s));
    float3 g6 = grad12(noise3_grad_index(uint3(i0.x, i1.y, i1.z), s));
    float3 g7 = grad12(noise3_grad_index(uint3(i1.x, i1.y, i1.z), s));
    float3 f = float3(noise_fraction(c.x, w, p.sub.x), noise_fraction(c.y, w, p.sub.y), noise_fraction(c.z, w, p.sub.z));
    float v0 = noise3_dot(g0, f, 0.0, 0.0, 0.0);
    float v1 = noise3_dot(g1, f, 1.0, 0.0, 0.0);
    float v2 = noise3_dot(g2, f, 0.0, 1.0, 0.0);
    float v3 = noise3_dot(g3, f, 1.0, 1.0, 0.0);
    float v4 = noise3_dot(g4, f, 0.0, 0.0, 1.0);
    float v5 = noise3_dot(g5, f, 1.0, 0.0, 1.0);
    float v6 = noise3_dot(g6, f, 0.0, 1.0, 1.0);
    float v7 = noise3_dot(g7, f, 1.0, 1.0, 1.0);
    float3 u = float3(fade(f.x), fade(f.y), fade(f.z));
    float3 du = float3(dfade(f.x), dfade(f.y), dfade(f.z));
    float x00 = v0 + (v1 - v0) * u.x;
    float x10 = v2 + (v3 - v2) * u.x;
    float x01 = v4 + (v5 - v4) * u.x;
    float x11 = v6 + (v7 - v6) * u.x;
    float y0 = x00 + (x10 - x00) * u.y;
    float y1 = x01 + (x11 - x01) * u.y;
    float v = y0 + (y1 - y0) * u.z;
    // Trilinear interpolation of the gradients, then the fade-derivative terms.
    float3 a00 = g0 + (g1 - g0) * u.x;
    float3 a10 = g2 + (g3 - g2) * u.x;
    float3 a01 = g4 + (g5 - g4) * u.x;
    float3 a11 = g6 + (g7 - g6) * u.x;
    float3 b0 = a00 + (a10 - a00) * u.y;
    float3 b1 = a01 + (a11 - a01) * u.y;
    float3 gi = b0 + (b1 - b0) * u.z;
    float ex0 = (v1 - v0) + ((v3 - v2) - (v1 - v0)) * u.y;
    float ex1 = (v5 - v4) + ((v7 - v6) - (v5 - v4)) * u.y;
    float dx = gi.x + du.x * (ex0 + (ex1 - ex0) * u.z);
    float ey0 = x10 - x00;
    float ey1 = x11 - x01;
    float dy = gi.y + du.y * (ey0 + (ey1 - ey0) * u.z);
    float dz = gi.z + du.z * (y1 - y0);
    float inv = noise_inv_size(w);
    return float4(v * NOISE3_NORM, dx * NOISE3_NORM * inv, dy * NOISE3_NORM * inv, dz * NOISE3_NORM * inv);
}

// noise_transform with the 3D expectations.
float2 noise3_transform(uint t, float n)
{
    float sgn = (n < 0.0) ? -1.0 : 1.0;
    if (t == T_RIDGED) return float2(E3_ABS - abs(n), -sgn);
    if (t == T_BILLOW) return float2(abs(n) - E3_ABS, sgn);
    if (t == T_RIDGED_SQUARED)
    {
        float a = 1.0 - abs(n);
        return float2(a * a - E3_ONE_MINUS_ABS_SQ, -2.0 * a * sgn);
    }
    if (t == T_S1_RIDGED) return float2(0.55 - abs(n), -sgn);
    return float2(n, 1.0);
}

// One fbm3 term (band-limit and morph rules of fbm_term; vertex_spacing_w in
// 3D finest units).
float4 fbm3_term(uint4 ls, LatticePoint3 p, uint w, float amp, uint transform, uint vertex_spacing_w, float morph, uint stream)
{
    if (w < vertex_spacing_w + 1u) return float4(0.0, 0.0, 0.0, 0.0);
    float weight = (w == vertex_spacing_w + 1u) ? morph : 1.0;
    float4 n = gnoise3(p, w, noise3_octave_seed(ls, w, stream));
    float2 t = noise3_transform(transform, n.x);
    float a = amp * weight;
    return float4(a * t.x, a * t.y * n.y, a * t.y * n.z, a * t.y * n.w);
}

// ---------------------------------------------------------------- placement
// Mirrors src/placement.rs (procgen-core-0008). Candidate `index` of a cell at
// the layer's fixed placement level is ObjectKey (cell, layer, index); its
// seed is seed4_object over that key with the layer's *placement* state
// (LayerSeed::placement on the CPU: placement_version, domain bit 31), never
// the generator state, so generator changes never move objects.

// (1 << e) - 1 without shifting by 32.
uint place_low_mask(uint e)
{
    return (e >= 32u) ? 0xffffffffu : ((1u << e) - 1u);
}

// Offset inside the cell in finest units: sub-cell (index mod 2^kx,
// index >> kx) of a 2^kx x 2^ky grid (kx = ceil(k/2), ky = floor(k/2)),
// jittered by seed words x and y. Integer only.
uint2 place_offset(uint level, uint log2_count, uint index, uint4 seed)
{
    uint e = 32u - level;
    uint kx = (log2_count + 1u) >> 1u;
    uint ky = log2_count >> 1u;
    uint ex = e - kx;
    uint ey = e - ky;
    uint nx = index & place_low_mask(kx);
    uint ny = index >> (kx & 31u);
    uint di = ((ex >= 32u) ? 0u : (nx << ex)) | (seed.x & place_low_mask(ex));
    uint dj = ((ey >= 32u) ? 0u : (ny << ey)) | (seed.y & place_low_mask(ey));
    return uint2(di, dj);
}

// Absolute position (finest units on cell.face) and seed of a candidate.
uint2 place_candidate(uint4 pls, CellKey cell, uint obj_layer, uint index, uint log2_count, uint stream, out uint4 seed)
{
    seed = seed4_object(pls, key_pack(cell), obj_layer, index, stream);
    return key_footprint_origin(cell) + place_offset(cell.level, log2_count, index, seed);
}

// Existence: rand01(seed.z) < p (p = density x cell area / count).
bool place_survives(uint s, float p)
{
    return rand01(s) < p;
}

// Integer existence: top 24 bits below threshold_24 (bit-identical everywhere).
bool place_survives_q(uint s, uint threshold_24)
{
    return (s >> 8u) < threshold_24;
}

// Coarse-view fade weight from seed.w: shown iff rand01(s) < keep.
float place_lod_weight(uint s, float keep, float band)
{
    float r = rand01(s);
    if (r >= keep) return 0.0;
    if (band <= 0.0) return 1.0;
    return min((keep - r) / band, 1.0);
}
