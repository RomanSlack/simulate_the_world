// stw-ecology community field on the GPU: the twin of src/field.rs with identical integer
// semantics (tests/gpu_parity.rs). No floats, no 64-bit types.
//
// Bindings (set ECO_SET, default 0; layout in src/gpu.rs):
//   0 eco_tables       per (kind, level): face, pi0, pj0, npi, npj, slot_base (kind 0 state, 1 cover)
//   1 eco_slots        page slot or 0xFFFFFFFF
//   2 eco_state        4096 words per page: id0 | id1 << 10 | w0 << 20 (1022 water, 1023 no data)
//   3 eco_cover        16384 words per page: 4 words per cell, stratum 2k | stratum 2k+1 << 16
//   4 eco_cover_table  4 words per community, same packing
#ifndef ECO_SET
#define ECO_SET 0
#endif

[[vk::binding(0, ECO_SET)]] StructuredBuffer<uint> eco_tables;
[[vk::binding(1, ECO_SET)]] StructuredBuffer<uint> eco_slots;
[[vk::binding(2, ECO_SET)]] StructuredBuffer<uint> eco_state;
[[vk::binding(3, ECO_SET)]] StructuredBuffer<uint> eco_cover;
[[vk::binding(4, ECO_SET)]] StructuredBuffer<uint> eco_cover_table;

static const uint ECO_LEAF = 21u;
static const uint ECO_COARSEST = 12u;
static const uint ECO_W_WATER = 1022u;
static const uint ECO_W_NODATA = 1023u;
static const uint ECO_NODATA_WORD = 1023u | (1023u << 10u);
static const uint ECO_NO_SLOT = 0xFFFFFFFFu;

// Page slot of cell (face, i, j) at `level` for kind 0 (state) or 1 (cover); writes the cell's
// offset inside the page.
uint eco_slot(uint kind, uint level, uint face, uint i, uint j, out uint cell)
{
    uint t = (kind * 33u + level) * 6u;
    cell = (j & 63u) * 64u + (i & 63u);
    uint npi = eco_tables[t + 3u];
    if (npi == 0u || eco_tables[t] != face) return ECO_NO_SLOT;
    uint pi = i >> 6u, pj = j >> 6u;
    uint pi0 = eco_tables[t + 1u], pj0 = eco_tables[t + 2u];
    if (pi < pi0 || pj < pj0) return ECO_NO_SLOT;
    uint di = pi - pi0, dj = pj - pj0;
    if (di >= npi || dj >= eco_tables[t + 4u]) return ECO_NO_SLOT;
    return eco_slots[eco_tables[t + 5u] + dj * npi + di];
}

uint eco_stored_state(uint level, uint face, uint i, uint j)
{
    uint cell;
    uint s = eco_slot(0u, level, face, i, j, cell);
    if (s == ECO_NO_SLOT) return ECO_NODATA_WORD;
    return eco_state[s * 4096u + cell];
}

uint eco_leaf(uint face, int k, int l)
{
    int n = 1 << int(ECO_LEAF);
    if (k < 0 || l < 0 || k >= n || l >= n) return ECO_NODATA_WORD;
    return eco_stored_state(ECO_LEAF, face, uint(k), uint(l));
}

uint eco_pack(uint id0, uint id1, uint w0) { return id0 | (id1 << 10u) | (w0 << 20u); }

// See interp_state in src/field.rs: the ids of the four corners, their weights summed per id, the
// two heaviest kept (equal weight: the smaller id first). Every entry gets the sum of its own id,
// so nothing is listed in an indexed array: those live in slow memory on a GPU, and this runs per
// pixel. No break or continue (they hung the L40S, docs/STATUS.md).
uint eco_interp(uint4 corners, uint4 weights)
{
    uint4 a = corners & 1023u, b = (corners >> 10u) & 1023u, w0 = (corners >> 20u) & 255u;
    uint4 w = select(a != ECO_W_NODATA, weights, uint4(0u, 0u, 0u, 0u));
    uint4 ma = w * w0, mb = w * (255u - w0);
    uint4 ta = uint4(0u, 0u, 0u, 0u), tb = uint4(0u, 0u, 0u, 0u);
    [unroll]
    for (uint k = 0u; k < 4u; k++)
    {
        ta += select(a == a[k], ma[k], 0u) + select(a == b[k], mb[k], 0u);
        tb += select(b == a[k], ma[k], 0u) + select(b == b[k], mb[k], 0u);
    }
    uint i0 = 1024u, m0 = 0u;
    [unroll]
    for (uint k = 0u; k < 8u; k++)
    {
        uint id = k < 4u ? a[k & 3u] : b[k & 3u], m = k < 4u ? ta[k & 3u] : tb[k & 3u];
        bool more = m > m0 || (m == m0 && m != 0u && id < i0);
        i0 = more ? id : i0;
        m0 = more ? m : m0;
    }
    if (m0 == 0u) return ECO_NODATA_WORD;
    uint i1 = 1024u, m1 = 0u;
    [unroll]
    for (uint k = 0u; k < 8u; k++)
    {
        uint id = k < 4u ? a[k & 3u] : b[k & 3u], m = k < 4u ? ta[k & 3u] : tb[k & 3u];
        bool more = id != i0 && (m > m1 || (m == m1 && m != 0u && id < i1));
        i1 = more ? id : i1;
        m1 = more ? m : m1;
    }
    if (m1 == 0u) return eco_pack(i0, i0, 255u);
    return eco_pack(i0, i1, (255u * m0 + (m0 + m1) / 2u) / (m0 + m1));
}

uint eco_cell_centre(uint c, uint level)
{
    uint s = 32u - level;
    if (s == 0u) return c;
    return ((c >> s) << s) + (1u << (s - 1u));
}

// Leaf index and 8-bit fraction between leaf centres k and k + 1.
int eco_leaf_coord(uint c, out uint f)
{
    int k = int(c >> 11u);
    uint r = c & 2047u;
    if (r >= 1024u) { f = (r - 1024u) >> 3u; return k; }
    f = (r + 1024u) >> 3u;
    return k - 1;
}

// State word of the level-`level` cell containing (face, i, j), finest units (community_at).
uint eco_state_word(uint face, uint i, uint j, uint level)
{
    if (level < ECO_COARSEST || level > 32u) return ECO_NODATA_WORD;
    if (level <= ECO_LEAF)
    {
        uint s = 32u - level;
        return eco_stored_state(level, face, i >> s, j >> s);
    }
    uint fx, fy;
    int kx = eco_leaf_coord(eco_cell_centre(i, level), fx);
    int ky = eco_leaf_coord(eco_cell_centre(j, level), fy);
    uint4 corners = uint4(eco_leaf(face, kx, ky), eco_leaf(face, kx + 1, ky), eco_leaf(face, kx, ky + 1), eco_leaf(face, kx + 1, ky + 1));
    uint4 weights = uint4((256u - fx) * (256u - fy), fx * (256u - fy), (256u - fx) * fy, fx * fy);
    return eco_interp(corners, weights);
}

// Stratum cover (Q16, 8 strata packed in 4 words) of the level-`level` cell; false without data.
bool eco_cover_words(uint face, uint i, uint j, uint level, out uint4 cover)
{
    cover = uint4(0u, 0u, 0u, 0u);
    if (level < ECO_COARSEST || level > 32u) return false;
    if (level >= ECO_LEAF)
    {
        uint w = eco_state_word(face, i, j, level);
        uint a = w & 1023u, b = (w >> 10u) & 1023u, w0 = (w >> 20u) & 255u;
        if (a == ECO_W_NODATA) return false;
        for (uint k = 0u; k < 4u; k++)
        {
            uint ta = a >= ECO_W_WATER ? 0u : eco_cover_table[a * 4u + k];
            uint tb = b >= ECO_W_WATER ? 0u : eco_cover_table[b * 4u + k];
            uint lo = (w0 * (ta & 0xFFFFu) + (255u - w0) * (tb & 0xFFFFu) + 127u) / 255u;
            uint hi = (w0 * (ta >> 16u) + (255u - w0) * (tb >> 16u) + 127u) / 255u;
            cover[k] = lo | (hi << 16u);
        }
        return true;
    }
    uint s = 32u - level;
    if (eco_stored_state(level, face, i >> s, j >> s) == ECO_NODATA_WORD) return false;
    uint cell;
    uint slot = eco_slot(1u, level, face, i >> s, j >> s, cell);
    if (slot == ECO_NO_SLOT) return false;
    uint o = slot * 16384u + cell * 4u;
    cover = uint4(eco_cover[o], eco_cover[o + 1u], eco_cover[o + 2u], eco_cover[o + 3u]);
    return true;
}
