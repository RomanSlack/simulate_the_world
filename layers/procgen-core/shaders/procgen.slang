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
static const uint NEIGHBOR_TABLE[24] = { 37u, 9u, 218u, 116u, 253u, 83u, 2u, 40u, 33u, 11u, 220u, 112u, 249u, 85u, 4u, 42u, 35u, 13u, 216u, 114u, 251u, 81u, 0u, 44u };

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
    uint e = NEIGHBOR_TABLE[k.face * 4u + dir];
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
