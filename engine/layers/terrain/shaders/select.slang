// terrain-0003: GPU-driven cluster selection on the cube-sphere.
// Spec: layers/terrain/README.md ("How heights are produced", point 8; Implementation).
// CPU reference: src/select.rs (same rule in f64; the bench compares the leaf sets).
//
// A cluster is keyed by its footprint cell at level L and holds the 8 x 8 cells of
// level V = L + 3. Per frame, in one compute pass:
//
// cs_reset (1 dispatch): applies the CPU's table edits (child table, page hash table,
//   page records), clears counters and indirect arguments, and writes the 96 virtual
//   level-2 nodes whose children are the 384 pinned level-3 roots.
// cs_expand (one indirect dispatch per three levels, L = 2, 5, 8, ... below this
//   frame's cap): list L holds the visible nodes of level L that split. 84 threads per
//   node, one per descendant down to level L + 3, all evaluated at once (see the
//   kernel). Each descendant finds its data page (deepest resident page <= V holding
//   its centre, walking down from the node's page through the hash table), bounds its
//   height from the
//   page's precomputed min/max tables, builds the CPU's bounding sphere (3 x 3 points
//   at both heights, placed from integers relative to the face's camera anchor,
//   `lattice_diff`), culls against
//   the frustum and the horizon sphere, and applies the screen-space split rule.
//   Residency (the S1b scheme): a parent splits for drawing only if every visible
//   child's cluster is resident (child table); otherwise it draws itself (fallback to
//   the nearest resident ancestor, never a hole) and the children continue as
//   non-drawable nodes, so the whole missing path is requested in one frame.
// cs_page_bounds (separate pass, once per uploaded page): the min/max tables.
//
// Bounds (identical integer ranges on the CPU): a node covering n = 2^(P - L) page
// samples uses the min/max of the samples it covers plus the 2-sample Catmull-Rom
// support on each side: precomputed for n = 8 and n = 4, read directly for n <= 2.
// The interpolant can overshoot the samples by up to 0.28125 of their range (negative
// Catmull-Rom lobes, 2 x 0.125 x 1.125 in 2D), the refinement octaves by `pad`.
// Nodes within 4 samples also bound the interpolant at their 3 x 3 node points with a
// quarter-node margin (S1 near-camera fix, terrain-0002). Nodes at least 4x finer than
// their data cells replace `pad` by an interval of the refinement term itself
// (terrain-0019, `refine_interval`; CPU twin select::refinement_interval).

#include "procgen.slang"
import planet_shape;

static const uint SIDE = 68u;
static const uint PAGE_WORDS = 2312u;
static const uint INVALID = 0xffffffffu;
static const uint LIST_CAP = 65536u;    // nodes per ping-pong list
static const uint BOUNDS_WORDS = 320u;  // per page slot: 8 x 8 (n = 8) then 16 x 16 (n = 4)
static const float OCCLUDER_R = 6345752.3; // polar radius minus 11 km (select.rs)
static const float CR_OVERSHOOT = 0.28125;
static const uint MAX_PAGE_LEVEL = 26u;
static const uint PREQ_SEEN = 16384u;  // must match PREQ_SEEN in src/gpu_select.rs
// refinement octaves (terrain.slang, height.rs)
static const float A0 = 0.047;
static const float LAMBDA0 = 1.41;
static const float BETA_H = 1.07;
static const float LAMBDA_CAP = 256.0;
static const float GNOISE_RMS = 0.305;
static const float SLOPE_REF = 0.7;
static const float NOISE_GRAD_MAX = 3.5; // select::NOISE_GRAD_MAX
// terrain-0020: nodes whose bounding sphere comes within RING_M of the camera are kept
// (requested, split, stamped) also outside the frustum, never drawn there: a turn finds
// the ground around the eye resident instead of falling back to a coarse tile.
// instance slot bit: drawn in place of missing children, or made from a coarser data page
// than exists for the node (not resident yet, or the cluster is older than the page) (at startup the first pages are kilometres coarse: their
// surface near the eye mixes in the Wasatch). The vertex shader keeps such a tile below
// the eye (terrain.slang FALLBACK_BIT).
static const uint FALLBACK_BIT = 0x80000000u;
// Also in the instance's slot word (terrain.slang reads the first two): bits 0 .. 16 the slot,
// 29 and 30 the pair of skirt sides that face the eye, 17 .. 23 the distance bucket.
static const uint SLOT_MASK = 0x1ffffu;
static const uint SIDES_SHIFT = 29u;
static const uint BUCKET_SHIFT = 17u;
static const uint BUCKETS = 128u;  // of the distance to the tile, five per octave from 0.25 m

// counters[] layout (u32). 0 .. 31: list sizes per level.
static const uint C_REQ = 32u;        // cluster requests
static const uint C_LEAF = 33u;       // desired leaves
static const uint C_DRAWN = 34u;      // drawn clusters
static const uint C_FALLBACK = 35u;   // parents drawn because a visible child is not resident
static const uint C_OVERFLOW = 36u;   // bit 0 list, 1 requests, 2 page requests, 3 leaves
static const uint C_VISITED = 37u;    // child evaluations
static const uint C_PAGE_REQ = 38u;   // page requests
static const uint C_STALE = 39u;      // drawn clusters generated from a coarser page than wanted
static const uint C_FRUSTUM = 40u;
static const uint C_HORIZON = 41u;
static const uint C_MISSING = 43u;    // visible nodes without a resident cluster
static const uint C_CAPPED = 44u;     // nodes that would split but sit at this frame's dispatch cap
static const uint C_NEAR_MISSING = 45u;  // terrain-0020: visible missing nodes within NEAR_M of the eye
static const uint C_NEAR_FALLBACK = 46u; // terrain-0020: stand-in tiles (fallback or coarser data) within NEAR_M of the eye
static const uint C_BUCKET = 64u;        // .. 64 + BUCKETS: drawn tiles per distance bucket, then its next free place
static const float NEAR_M = 50.0;

struct SelParams
{
    CameraFacesGpu faces; // per-face camera anchors (core-coords-0004)
    float4 planes[4];     // frustum side planes in the cell basis: inside if dot(xyz, c) + w >= -r
    float4 cam_e;         // camera position (cell basis, from ECEF origin), w = dh (horizon distance to the occluder)
    float4 basis[3];      // cell basis columns in ECEF axes (instance offsets for the draw pass)
    float4 p;             // (px per rad, target px, h_ref of the face anchors, dh^2)
    uint4 q;              // (max level, frame, page table mask, edit count)
    uint4 l6a;            // level-6 page slot of faces 0 .. 3
    uint4 l6b;            // faces 4, 5; z: configured max level (q.x is this frame's cap); w: 1 near tiles first, two skirt sides
    uint4 caps;           // (instance cap, request cap, page request cap, leaf cap)
    uint4 ls;             // terrain LayerSeed state (refinement noise, terrain-0019)
    float4 ring;          // (RING_M, k, g_min, preload splits): terrain-0020 ring radius around the eye, metres; geology-0014 incidence split
};

struct LevelU
{
    uint4 v; // (level, 0, 0, 0); one per 256-byte stride
};

struct PageInfo
{
    float4 f; // (offset, scale, finest-unit length m, refinement pad m)
    uint4 u;  // (level, face, pi, pj)
    uint4 m;  // (child mask: bit (cj & 1) * 2 + (ci & 1) set if that level P + 1 page exists, 0, 0, 0)
};

struct Edit
{
    uint4 h; // (kind, index, 0, 0): 0 child entry, 1 page table entry, 2 page record
    uint4 a;
    uint4 b;
    uint4 c;
};

[[vk::binding(0, 0)]] ConstantBuffer<SelParams> sp;
[[vk::binding(1, 0)]] ConstantBuffer<LevelU> lv;
[[vk::binding(2, 0)]] StructuredBuffer<uint> pages;
[[vk::binding(3, 0)]] RWStructuredBuffer<uint4> page_table;
[[vk::binding(4, 0)]] RWStructuredBuffer<PageInfo> page_info;
[[vk::binding(5, 0)]] RWStructuredBuffer<uint> page_bounds;
[[vk::binding(6, 0)]] RWStructuredBuffer<uint> child;
[[vk::binding(7, 0)]] StructuredBuffer<uint2> slot_meta; // (h_ref bits, page level), written by cs_generate
[[vk::binding(8, 0)]] RWStructuredBuffer<uint4> lists;
[[vk::binding(9, 0)]] RWStructuredBuffer<uint> counters;
[[vk::binding(10, 0)]] RWStructuredBuffer<uint> args_w;  // expand: next level's parity; reset: even levels
[[vk::binding(11, 0)]] RWStructuredBuffer<uint> args_w2; // reset only: odd levels
[[vk::binding(12, 0)]] RWStructuredBuffer<float4> instances;
[[vk::binding(13, 0)]] RWStructuredBuffer<uint> draw_args;
[[vk::binding(14, 0)]] RWStructuredBuffer<uint4> requests;
[[vk::binding(15, 0)]] RWStructuredBuffer<uint4> page_requests;
[[vk::binding(16, 0)]] RWStructuredBuffer<uint4> leaves;
[[vk::binding(17, 0)]] RWStructuredBuffer<uint> slot_used;
[[vk::binding(18, 0)]] RWStructuredBuffer<uint> page_used;
[[vk::binding(19, 0)]] StructuredBuffer<Edit> edits;
[[vk::binding(20, 0)]] StructuredBuffer<uint> root_slots; // 384 level-3 cluster slots, face-major, j-major
[[vk::binding(21, 0)]] StructuredBuffer<uint> bounds_list; // page slots whose tables to build
[[vk::binding(22, 0)]] RWStructuredBuffer<uint> preq_seen; // frame stamp per hashed wanted page (PREQ_SEEN entries)
[[vk::binding(23, 0)]] RWStructuredBuffer<float4> sorted;    // `instances`, near buckets first

// ---------------------------------------------------------------- pages

uint page_q(uint slot, int x, int y)
{
    uint idx = uint(clamp(y, 0, 67)) * SIDE + uint(clamp(x, 0, 67));
    uint w = pages[slot * PAGE_WORDS + (idx >> 1u)];
    return ((idx & 1u) != 0u) ? (w >> 16u) : (w & 0xffffu);
}

// Must match `page_hash` in src/gpu_select.rs.
uint page_hash(uint k0, uint k1)
{
    uint h = k0 * 0x9E3779B1u ^ (k1 * 0x85EBCA77u + 0x632BE5ABu);
    h ^= h >> 15u;
    h *= 0x2C1B3C6Du;
    h ^= h >> 12u;
    return h;
}

uint page_probe(uint level, uint face, uint pi, uint pj)
{
    uint k0 = level | (face << 5u) | (pi << 8u);
    uint mask = sp.q.z;
    uint h = page_hash(k0, pj) & mask;
    for (uint t = 0u; t <= mask; t++)
    {
        uint4 e = page_table[h];
        if (e.x == k0 && e.y == pj)
            return e.z;
        if (e.x == INVALID)
            return INVALID;
        h = (h + 1u) & mask;
    }
    return INVALID;
}

// Catmull-Rom weights at t in [0, 1).
float4 cr_w(float t)
{
    float t2 = t * t, t3 = t2 * t;
    return 0.5 * float4(-t3 + 2.0 * t2 - t, 3.0 * t3 - 5.0 * t2 + 2.0, -3.0 * t3 + 4.0 * t2 + t, t3 - t2);
}

// Page-sample coordinate of finest unit i0 + off: floor x0 and fraction t of
// x = (I - origin) / 2^sh - 1/2 (origin = (p * 64 - 2) << sh), with I = 2^32 allowed.
void sample_coord(uint i0, uint off, uint sh, uint p, out int x0, out float t)
{
    uint I = i0 + off;
    uint cell;
    float frac;
    if (I < i0) { cell = 1u << (32u - sh); frac = 0.0; }
    else { cell = I >> sh; frac = float(I & ((1u << sh) - 1u)) * asfloat((127u - sh) << 23u); }
    int c = int(cell) - (int(p) * 64 - 2);
    if (frac >= 0.5) { x0 = c; t = frac - 0.5; }
    else { x0 = c - 1; t = frac + 0.5; }
}

// Data interpolant (q units) at finest point (i0 + oi, j0 + oj) on page slot `ps`.
float cr_q(uint ps, uint i0, uint j0, uint oi, uint oj, uint sh, uint ppi, uint ppj)
{
    int x0, y0;
    float tx, ty;
    sample_coord(i0, oi, sh, ppi, x0, tx);
    sample_coord(j0, oj, sh, ppj, y0, ty);
    float4 wx = cr_w(tx), wy = cr_w(ty);
    float hq = 0.0;
    for (int j = 0; j < 4; j++)
    {
        float r = 0.0;
        for (int i = 0; i < 4; i++)
            r += wx[i] * float(page_q(ps, x0 - 1 + i, y0 - 1 + j));
        hq += wy[j] * r;
    }
    return hq;
}

// ---------------------------------------------------------------- reset

[shader("compute")]
[numthreads(64, 1, 1)]
void cs_reset(uint3 gid : SV_DispatchThreadID)
{
    uint t = gid.x;
    if (t < sp.q.w)
    {
        Edit e = edits[t];
        if (e.h.x == 0u) child[e.h.y] = e.a.x;
        else if (e.h.x == 1u) page_table[e.h.y] = e.a;
        else
        {
            PageInfo pi;
            pi.f = asfloat(e.a);
            pi.u = e.b;
            pi.m = e.c;
            page_info[e.h.y] = pi;
        }
    }
    if (t < 64u)
        counters[t] = (t == 2u) ? 96u : ((t == 63u) ? sp.q.x : 0u); // 63: this frame's cap
    if (t < 32u)
    {
        // indirect args per level: even levels in args_w, odd in args_w2
        args_w[t * 4u] = (t == 2u) ? 32u : 0u; // 96 nodes, 3 per workgroup
        args_w[t * 4u + 1u] = 1u;
        args_w[t * 4u + 2u] = 1u;
        args_w[t * 4u + 3u] = 0u;
        args_w2[t * 4u] = 0u;
        args_w2[t * 4u + 1u] = 1u;
        args_w2[t * 4u + 2u] = 1u;
        args_w2[t * 4u + 3u] = 0u;
    }
    if (t >= C_BUCKET && t < C_BUCKET + BUCKETS)
        counters[t] = 0u;
    // index count and first index: the grid with all four skirt sides, or with the two that
    // face the eye (gpu.rs cluster_indices, near_indices)
    if (t < 5u)
        draw_args[t] = (t == 0u) ? (sp.l6b.w != 0u ? 480u : 576u) : ((t == 2u && sp.l6b.w != 0u) ? 576u : 0u);
    if (t < 96u)
    {
        // virtual level-2 nodes (4 x 4 per face): not drawable, cluster slot unused
        uint face = t / 16u;
        uint k = t % 16u;
        uint ps = (face < 4u) ? sp.l6a[face] : sp.l6b[face - 4u];
        lists[t] = uint4(face | (ps << 4u), k % 4u, k / 4u, INVALID);
    }
}

// ---------------------------------------------------------------- page bounds

[shader("compute")]
[numthreads(64, 1, 1)]
void cs_page_bounds(uint3 gid : SV_GroupID, uint li : SV_GroupIndex)
{
    uint ps = bounds_list[gid.x];
    for (uint e = li; e < BOUNDS_WORDS; e += 64u)
    {
        int x0, y0, n;
        if (e < 64u) { x0 = int(e % 8u) * 8; y0 = int(e / 8u) * 8; n = 12; }
        else { uint f = e - 64u; x0 = int(f % 16u) * 4; y0 = int(f / 16u) * 4; n = 8; }
        uint lo = 0xffffu, hi = 0u;
        for (int y = 0; y < n; y++)
            for (int x = 0; x < n; x++)
            {
                uint q = page_q(ps, x0 + x, y0 + y);
                lo = min(lo, q);
                hi = max(hi, q);
            }
        page_bounds[ps * BOUNDS_WORDS + e] = lo | (hi << 16u);
    }
}

// ---------------------------------------------------------------- traversal

// Side-effect free (grandchildren are evaluated speculatively): statistics, the page
// request and the page stamp are applied by `apply_eval` for nodes that exist.
struct ChildEval
{
    bool visible;
    bool split;
    uint ps;     // page slot
    uint P;      // page level
    float cell_m;
    uint stat;   // 0 visible, 2 frustum, 3 horizon
    bool capped; // would split but sits at the cap
    bool preq;   // a finer page exists but is not resident
    bool fpreq;  // terrain-0026: a shading page (level V + 1 or V + 2) exists but is not resident
    uint4 preq_rec;
    uint fs1, fs2; // terrain-0026: resident shading pages at levels V + 1, V + 2 (INVALID: none)
    uint nb_res;   // terrain-0026: shading levels resident (consecutive from V + 1)
    uint nb_want;  //   and known to exist
    bool anticipate;
    bool preload; // terrain-0047: near the split threshold
    bool fine_ok;  //   its cells may be over FINE_SEL_PX on screen (a normal tile helps)
    bool ring;   // outside the frustum but within RING_M of the camera (terrain-0020)
    float near_d; // distance from the camera to the bounding sphere (terrain-0020 counters)
};

// terrain-0019: interval (lo, hi) of the refinement term f(x) sum_w amp_w n_w(x) over a node
// of 2 half finest units centred on (ic, jc), page level P, finest-unit length fm, from the
// data heights h3 at its 3 x 3 points (row-major, j then i). Octaves of wavelength >= 4
// nodes are evaluated at the centre plus their gradient bound over the half diagonal;
// finer ones count their whole amplitude; f takes the quadrant slopes widened by their
// spread. CPU twin: select::refinement_interval.
float2 refine_interval(uint face, uint ic, uint jc, uint half, uint C, uint P, float fm, float h3[9])
{
    float half_m = float(half) * fm;
    float smin = 1e30, smax = 0.0;
    for (uint qb = 0u; qb < 2u; qb++)
        for (uint qa = 0u; qa < 2u; qa++)
        {
            uint o = qb * 3u + qa;
            float gx = 0.5 * ((h3[o + 1u] - h3[o]) + (h3[o + 4u] - h3[o + 3u])) / half_m;
            float gy = 0.5 * ((h3[o + 3u] - h3[o]) + (h3[o + 4u] - h3[o + 1u])) / half_m;
            float sl = length(float2(gx, gy));
            smin = min(smin, sl);
            smax = max(smax, sl);
        }
    float spread = smax - smin;
    float f_lo = clamp(max(smin - spread, 0.0) / SLOPE_REF, 0.1, 1.0);
    float f_hi = clamp((smax + spread) / SLOPE_REF, 0.1, 1.0);
    uint w_coarse = max(int(34) - int(C), 1);
    float r_units = 0.70710678 * float(2u * half);
    LatticePoint p;
    p.face = face;
    p.i = ic;
    p.j = jc;
    p.sub = float2(0.0, 0.0);
    float nc = 0.0, e = 0.0;
    for (uint w = 1u; w <= 32u - P; w++)
    {
        float lam = fm * asfloat((127u + w) << 23u);
        float amp = A0 * pow(min(lam, LAMBDA_CAP) / LAMBDA0, BETA_H) / GNOISE_RMS;
        if (w >= w_coarse)
        {
            nc += amp * gnoise(p, w, noise_octave_seed(sp.ls, w, 0u)).x;
            e += amp * min(NOISE_GRAD_MAX * r_units * asfloat((127u - w) << 23u), 2.0);
        }
        else
            e += amp;
    }
    float n_lo = nc - e, n_hi = nc + e;
    return float2(min(f_lo * n_lo, f_hi * n_lo), max(f_lo * n_hi, f_hi * n_hi));
}

// terrain-0010: offset (finest units, as f32) of the lattice coordinate `base + off`
// from the anchor coordinate `a0`, valid over the whole face. planet_shape.camera_rel
// forms int(I - I0), exact only while |I - I0| < 2^31 (half a face), so nodes beyond
// that were dropped and from orbit most of the globe was missing. Here the difference
// is formed by sign, so it is exact as an integer up to 2^32 and rounded once to f32:
// bit-identical to int(I - I0) where that is exact. `base` < 2^32; `base + off` may
// reach 2^32 (the far face edge), seen as a carry.
float lattice_diff(uint base, uint off, uint a0)
{
    uint lo = base + off;
    uint u = lo - a0;
    if (lo < base)
        return float(u) + (lo >= a0 ? 4294967296.0 : 0.0);
    return lo >= a0 ? float(u) : -float(a0 - lo);
}

// Camera-relative position (cell basis) of the lattice point (face, I, J) at h_ref + hr:
// planet_shape.camera_rel with the offset from the face anchor passed whole as `sub`
// (rel_offset forms (float(dI) + sub) * 2^-32, so with dI = 0 this is the same value).
float3 place(uint face, uint I, uint J, float hr)
{
    AnchorGpu a = sp.faces.anchor[face];
    float2 d = float2(lattice_diff(I, 0u, a.ij.x), lattice_diff(J, 0u, a.ij.y));
    return rel_offset(a, 0, 0, d, hr) - sp.faces.in_cell[face].xyz;
}

// camera_rel at two heights of one lattice point: planet_shape's rel_offset is
// linear in h_rel (l = dp + dn (h_ref + h) + n0 h), so the mapping runs once.
// Same algebra as planet_shape.slang rel_offset (keep in step).
float du_axis2(float x0, float dx)
{
    float x = x0 + dx;
    if ((x >= 0.0) == (x0 >= 0.0))
        return (4.0 / 3.0) * dx * (1.0 + abs(x) + abs(x0));
    return (4.0 / 3.0) * (dx + x * abs(x) - x0 * abs(x0));
}

void place2(uint face, uint I, uint oi, uint J, uint oj, float h0, float h1, out float3 p0, out float3 p1)
{
    AnchorGpu a = sp.faces.anchor[face];
    float dx = lattice_diff(I, oi, a.ij.x) * 2.3283064365386963e-10;
    float dy = lattice_diff(J, oj, a.ij.y) * 2.3283064365386963e-10;
    float x0 = a.xy0.x, y0 = a.xy0.y, u0 = a.xy0.z, v0 = a.xy0.w;
    float3 zrow = a.zrow.xyz;
    float z0 = a.zrow.w, r0 = a.misc.x, h_ref = a.misc.y, sw0 = a.misc.z;
    float du = du_axis2(x0, dx);
    float dv = du_axis2(y0, dy);
    float3 c0 = float3(1.0, u0, v0);
    float3 dc = float3(0.0, du, dv);
    float delta = du * (2.0 * u0 + du) + dv * (2.0 * v0 + dv);
    float r = sqrt(r0 * r0 + delta);
    float k = -delta / (r * r0 * (r + r0));
    float3 dn = dc / r + c0 * k;
    float3 n0 = c0 / r0;
    float dz = dot(zrow, dn);
    float dw = -0.00669437999014132 * dz * (2.0 * z0 + dz);
    float sw = sqrt(sw0 * sw0 + dw);
    float dg = -(dw / (sw + sw0)) / (sw * sw0);
    float g = 1.0 / sw;
    float3 dir = dn * g + n0 * dg;
    float3 dp = (dir - zrow * (0.00669437999014132 * dot(zrow, dir))) * 6378137.0;
    float3 lb = dp + dn * h_ref;
    float3 lh = dn + n0;
    float3 base = a.m[0].xyz * lb.x + a.m[1].xyz * lb.y + a.m[2].xyz * lb.z - sp.faces.in_cell[face].xyz;
    float3 up = a.m[0].xyz * lh.x + a.m[1].xyz * lh.y + a.m[2].xyz * lh.z;
    p0 = base + up * h0;
    p1 = base + up * h1;
}

ChildEval eval_child(uint face, uint C, uint ci, uint cj, uint parent_ps)
{
    ChildEval r;
    r.visible = false;
    r.split = false;
    r.ps = parent_ps;
    r.P = 0u;
    r.cell_m = 0.0;
    r.stat = 0u;
    r.capped = false;
    r.preq = false;
    r.fpreq = false;
    r.preq_rec = uint4(0u, 0u, 0u, 0u);
    r.fs1 = INVALID;
    r.fs2 = INVALID;
    r.nb_res = 0u;
    r.nb_want = 0u;
    r.anticipate = false;
    r.preload = false;
    r.fine_ok = false;
    r.ring = false;
    r.near_d = 1e30;
    uint s = 32u - C;
    // terrain-0010: every node of every face is placed from its face's camera anchor
    // (`lattice_diff`), also beyond 2^31 finest units; faces core-coords-0004 marks not
    // valid come anchored at their centre (`whole_globe_faces` in gpu_select.rs). The
    // f32 error grows with the offset from the anchor (a few metres at 10^4 km), far below a
    // node's bounding radius wherever such nodes are visible (orbit).
    uint i0 = ci << s, j0 = cj << s;
    uint half = 1u << (s - 1u);
    uint ic = i0 + half, jc = j0 + half;
    uint V = C + 3u;

    // data page: walk down from the parent's page while a finer page exists. terrain-0026:
    // the walk goes on to level V + 2 for the cluster's normal tile (a cluster lies in one
    // page per level up to V + 3); the cluster's own data page stays the one at <= V.
    uint ps = parent_ps;
    PageInfo pg = page_info[ps];
    uint P = pg.u.x;
    uint fps = ps, fP = P;
    PageInfo fpg = pg;
    uint T = min(V + 2u, MAX_PAGE_LEVEL);
    while (fP < T)
    {
        // (fps, fP, fpg) walk; (ps, P, pg) follow while at or above level V
        uint shc = 37u - fP; // 32 - (P + 1) + 6
        uint cpi = ic >> shc, cpj = jc >> shc;
        uint bit = (cpi & 1u) | ((cpj & 1u) << 1u);
        if (((fpg.m.x >> bit) & 1u) == 0u)
            break;
        if (fP >= V) r.nb_want += 1u;
        uint s2 = page_probe(fP + 1u, face, cpi, cpj);
        if (s2 == INVALID)
        {
            // a missing data page asks for its chain to V (first); a missing shading page
            // for the chain to V + 2, only while the cluster's tile lacks it (visible_node)
            if (fP < V) r.preq = true; else r.fpreq = true;
            r.preq_rec = uint4(face | ((fP < V ? V : T) << 8u) | (fP << 16u), ic, jc, 0u);
            break;
        }
        fps = s2;
        fpg = page_info[fps];
        fP += 1u;
        if (fP <= V) { ps = fps; pg = fpg; P = fP; }
        else if (fP == V + 1u) { r.fs1 = fps; r.nb_res = 1u; }
        else { r.fs2 = fps; r.nb_res = 2u; }
    }
    r.ps = ps;
    r.P = P;

    // height bounds (metres, ellipsoidal)
    uint sh = 32u - P;
    int ppi = int(pg.u.z), ppj = int(pg.u.w);
    int pxa = int(i0 >> sh) - ppi * 64 + 2;
    int pya = int(j0 >> sh) - ppj * 64 + 2;
    int d = int(P) - int(C);
    uint qlo, qhi;
    if (d == 3)
    {
        uint w = page_bounds[ps * BOUNDS_WORDS + uint((pxa - 2) >> 3) + 8u * uint((pya - 2) >> 3)];
        qlo = w & 0xffffu;
        qhi = w >> 16u;
    }
    else if (d == 2)
    {
        uint w = page_bounds[ps * BOUNDS_WORDS + 64u + uint((pxa - 2) >> 2) + 16u * uint((pya - 2) >> 2)];
        qlo = w & 0xffffu;
        qhi = w >> 16u;
    }
    else
    {
        int pxb = int((i0 + (2u * half - 1u)) >> sh) - ppi * 64 + 2;
        int pyb = int((j0 + (2u * half - 1u)) >> sh) - ppj * 64 + 2;
        qlo = 0xffffu;
        qhi = 0u;
        // at most 6 x 6 samples (node <= 2 samples plus 2 each side): fixed trip
        // count so the 36 loads issue back to back instead of one latency each
        int xs = max(pxa - 2, 0), xe = min(pxb + 2, 67);
        int ys = max(pya - 2, 0), ye = min(pyb + 2, 67);
        [unroll]
        for (int y = 0; y < 6; y++)
            [unroll]
            for (int x = 0; x < 6; x++)
            {
                uint q = page_q(ps, xs + x, ys + y);
                bool in_range = xs + x <= xe && ys + y <= ye;
                qlo = in_range ? min(qlo, q) : qlo;
                qhi = in_range ? max(qhi, q) : qhi;
            }
    }
    float off = pg.f.x, scale = pg.f.y, fm = pg.f.z, pad = pg.f.w;
    float hmin = off + scale * float(qlo);
    float hmax = off + scale * float(qhi);
    // geology-0014: the data's own rise over the stencil (no pads: those grow with the node
    // and made every deep node look steep), for the incidence-aware split
    float rise_data = scale * float(qhi - qlo) / max(max(float(2u * half) * fm, 5.0 * fm * float(1u << sh)), 1e-3);
    float over = CR_OVERSHOOT * (hmax - hmin);
    hmin -= over + pad;
    hmax += over + pad;
    if (d <= 2)
    {
        float lo = 1e30, hi = -1e30;
        float h3[9];
        for (uint b = 0u; b < 3u; b++)
            for (uint a2 = 0u; a2 < 3u; a2++)
            {
                float h = off + scale * cr_q(ps, i0, j0, a2 * half, b * half, sh, uint(ppi), uint(ppj));
                h3[b * 3u + a2] = h;
                lo = min(lo, h);
                hi = max(hi, h);
            }
        float node_m = float(2u * half) * fm;
        float2 rr = (C >= P + 2u) ? refine_interval(face, ic, jc, half, C, P, fm, h3) : float2(-pad, pad);
        hmin = max(hmin, lo + rr.x - 0.25 * node_m);
        hmax = min(hmax, hi + rr.y + 0.25 * node_m);
    }

    // bounding sphere: 3 x 3 node points at both heights, plus the sagitta
    float hr0 = hmin - sp.p.z, hr1 = hmax - sp.p.z;
    float3 pts[18];
    float3 csum = float3(0.0, 0.0, 0.0);
    for (uint b = 0u; b < 3u; b++)
        for (uint a2 = 0u; a2 < 3u; a2++)
        {
            uint n = 2u * (b * 3u + a2);
            place2(face, i0, a2 * half, j0, b * half, hr0, hr1, pts[n], pts[n + 1u]);
            csum += pts[n] + pts[n + 1u];
        }
    float3 c = csum / 18.0;
    float edge = max(length(pts[4] - pts[0]), length(pts[12] - pts[0]));
    r.cell_m = edge / 8.0;
    float rad = 0.0;
    for (uint k = 0u; k < 18u; k++)
        rad = max(rad, length(pts[k] - c));
    rad += edge * edge / (4.0 * 6.3e6);

    for (uint k = 0u; k < 4u; k++)
    {
        float4 pl = sp.planes[k];
        if (dot(pl.xyz, c) + pl.w < -rad)
            r.ring = true;
    }
    r.near_d = length(c) - rad;
    if (r.ring && r.near_d > sp.ring.x)
    {
        r.ring = false;
        r.stat = 2u;
        return r;
    }
    // horizon: |c_ecef|^2 - R^2 from the camera's (dh^2 + 2 e.c + |c|^2), no absolute f32 radius
    float dist = length(c);
    float g = sp.p.w + 2.0 * dot(sp.cam_e.xyz, c) + dist * dist; // |c_ecef|^2 - R^2
    float cl = sqrt(OCCLUDER_R * OCCLUDER_R + g);
    float x_r = g / (cl + OCCLUDER_R) + rad; // (cl + rad) - R
    float beyond = (x_r > 0.0) ? sqrt(x_r * (x_r + 2.0 * OCCLUDER_R)) : 0.0;
    if (dist - rad > sp.cam_e.w + beyond)
    {
        r.stat = 3u;
        return r;
    }
    // terrain-0004: also the distance to the vertical cylinder around the same 18 points.
    // Where the refinement pad dwarfs the node (coarse data: 240 m at level 11 data) the
    // sphere swallows a camera flying 150 m above ground and every node near it splits to
    // the cap (10^7 nodes, list overflow, holes). Both shapes contain the node, so the
    // larger distance is still a lower bound.
    float3 up = normalize(sp.cam_e.xyz + c);
    float hv = 0.0, hh = 0.0;
    for (uint k = 0u; k < 18u; k++)
    {
        float3 q = pts[k] - c;
        float v = dot(q, up);
        hv = max(hv, abs(v));
        hh = max(hh, length(q - v * up));
    }
    float sag = edge * edge / (4.0 * 6.3e6);
    float qv = -dot(c, up);
    float qh = length(-c - qv * up);
    float2 cyl = max(float2(qh - hh - sag, abs(qv) - hv - sag), float2(0.0, 0.0));
    float dd = max(max(dist - rad, length(cyl)), 1e-3);
    // terrain-0026: the draw blends in the normal tile where a cell spans over a pixel in
    // both screen directions; the compressed one is the cell times the cosine of the
    // incidence, bounded above by the radial one plus the node's steepest slope (its
    // height range over its width)
    float s_up = (hmax - hmin) / max(float(2u * half) * pg.f.z, 1e-3);
    float c_inc = min(1.0, abs(dot(c, up)) / dist + s_up * rsqrt(1.0 + s_up * s_up));
    // geology-0014: incidence-aware split, g = clamp(k c_inc, g_min, 1) (ring.y = k, 0: off;
    // ring.z = g_min). CPU twin: select::incidence_factor.
    float c_split = min(1.0, abs(dot(c, up)) / dist + rise_data * rsqrt(1.0 + rise_data * rise_data));
    float g_inc = sp.ring.y > 0.0 ? clamp(sp.ring.y * c_split, sp.ring.z, 1.0) : 1.0;
    bool want = r.cell_m / dd * sp.p.x * g_inc > sp.p.y;
    r.fine_ok = r.cell_m / dd * sp.p.x * c_inc > FINE_SEL_PX;
    r.split = C < sp.q.x && want;
    // Reserve the next walking LOD before crossing its split distance.
    // Below page resolution all four children use this same source page.
    r.anticipate = V >= MAX_PAGE_LEVEL && C < sp.q.x && dd < 16.0
        && r.cell_m * sp.p.x * g_inc > .91 * sp.p.y * dd;
    r.preload = sp.ring.w > 0.0 && C < sp.q.x && dd < NEAR_M
        && r.cell_m * sp.p.x * g_inc > 0.90 * sp.p.y * dd;
    r.capped = want && C >= sp.q.x && C < sp.l6b.z;
    r.stat = 0u;
    r.visible = true;
    return r;
}

void emit_draw(uint face, uint level, uint i, uint j, uint slot, bool fallback)
{
    uint s = 32u - level;
    uint half = 1u << (s - 1u);
    float href = asfloat(slot_meta[slot].x);
    float3 v, v1;
    place2(face, i << s, half, j << s, half, href - sp.p.z, href - sp.p.z + 1000.0, v, v1);
    float3 e = sp.basis[0].xyz * v.x + sp.basis[1].xyz * v.y + sp.basis[2].xyz * v.z;
    // terrain-0020: a stand-in tile reaching within NEAR_M of the eye is flagged; the
    // vertex shader keeps it below the eye
    bool near = false;
    if (fallback)
    {
        float3 corner = place(face, i << s, j << s, href - sp.p.z);
        near = length(v) - length(corner - v) < NEAR_M;
    }
    // The skirt side at i faces the eye if the eye lies beyond the upright plane through that
    // edge, so of two opposite sides at most one does: the one on the eye's half of the tile.
    // Sides in the order of terrain.slang edge_vertex: j = 0, i = 8, j = 8, i = 0.
    float3 to_i = place(face, i << s, (j << s) + half, href - sp.p.z) - v;
    float3 to_j = place(face, (i << s) + half, j << s, href - sp.p.z) - v;
    float3 ni = cross(to_j, v1 - v), nj = cross(to_i, v1 - v);
    bool eye_i = (dot(ni, to_i) > 0.0) == (dot(ni, v) < 0.0);
    bool eye_j = (dot(nj, to_j) > 0.0) == (dot(nj, v) < 0.0);
    uint sides = eye_j ? (eye_i ? 3u : 0u) : (eye_i ? 2u : 1u);
    float d = max(length(v) - length(to_i) - length(to_j), 0.0);
    uint bucket = uint(clamp(5.0 * log2(4.0 * d + 1.0), 0.0, float(BUCKETS - 1u)));
    uint k;
    InterlockedAdd(draw_args[1], 1u, k);
    if (k < sp.caps.x)
    {
        instances[k] = float4(e, asfloat(slot | (bucket << BUCKET_SHIFT) | (sides << SIDES_SHIFT) | (near ? FALLBACK_BIT : 0u)));
        InterlockedAdd(counters[C_BUCKET + bucket], 1u);
    }
    InterlockedAdd(counters[C_DRAWN], 1u);
    if (near)
        InterlockedAdd(counters[C_NEAR_FALLBACK], 1u);
}

// `nb`: shading levels the cluster's normal tile should have (terrain-0026; bits 25, 26).
void request(uint face, uint level, uint i, uint j, uint P, uint stale, float cell_m, uint nb = 0u)
{
    uint k;
    InterlockedAdd(counters[C_REQ], 1u, k);
    if (k < sp.caps.y)
        requests[k] = uint4(face << 8u | level | (P << 16u) | (stale << 24u) | (nb << 25u), i, j, asuint(cell_m));
    else
        InterlockedOr(counters[C_OVERFLOW], 2u);
}

void page_request(uint4 rec)
{
    uint V = (rec.x >> 8u) & 255u;
    uint lw = clamp(V, 7u, MAX_PAGE_LEVEL);
    uint shw = 38u - lw;
    uint h = page_hash(page_hash(rec.x & 255u | (lw << 8u), rec.y >> shw) ^ sp.q.y, rec.z >> shw) & (PREQ_SEEN - 1u);
    uint old;
    InterlockedExchange(preq_seen[h], sp.q.y, old);
    if (old != sp.q.y)
    {
        uint k;
        InterlockedAdd(counters[C_PAGE_REQ], 1u, k);
        if (k < sp.caps.z) page_requests[k] = rec;
        else InterlockedOr(counters[C_OVERFLOW], 4u);
    }
}

// terrain-0026: screen size of a cell (px, compressed direction) above which a drawn cluster
// gets a normal tile (the draw's FINE_PX, 1 px: level V + 1 then has half-pixel cells)
static const float FINE_SEL_PX = 1.0;

// Statistics, page request and page stamp of a node that exists.
void apply_eval(ChildEval ev)
{
    InterlockedAdd(counters[C_VISITED], 1u);
    page_used[ev.ps] = sp.q.y;
    // One page request per wanted page per frame (terrain-0014): thousands of nodes miss
    // the same few pages, and before this the list (PREQ_CAP) filled with duplicates, so
    // each readback round trip uploaded only a few dozen pages. Keyed by the deepest page
    // the node wants (its chain is what the CPU uploads); the frame salts the hash, so a
    // collision only delays a request by a frame.
    if (ev.preq)
        page_request(ev.preq_rec);
    if (ev.stat == 2u) InterlockedAdd(counters[C_FRUSTUM], 1u);
    if (ev.stat == 3u) InterlockedAdd(counters[C_HORIZON], 1u);
    if (ev.capped) InterlockedAdd(counters[C_CAPPED], 1u);
}

// Requests, leaf and draw of a visible node (level C, slot cslot) whose parent's
// children are all resident iff `all_ok`; true if it splits.
bool visible_node(uint face, uint C, uint i, uint j, uint cslot, ChildEval ev, bool all_ok)
{
    bool stale = false;
    if (ev.ring)
    {
        // kept around the eye, not drawn (terrain-0020): stamp or request, no leaf
        if (cslot != INVALID)
        {
            slot_used[cslot] = sp.q.y;
            if ((slot_meta[cslot].y & 255u) < ev.P)
                request(face, C, i, j, ev.P, 1u, ev.cell_m);
        }
        else
            request(face, C, i, j, ev.P, 0u, ev.cell_m);
        return ev.split;
    }
    // terrain-0026: a leaf (drawn) asks for a normal tile with the shading levels resident
    uint nbl = (ev.split || !ev.fine_ok) ? 0u : ev.nb_res;
    if (cslot != INVALID)
    {
        slot_used[cslot] = sp.q.y;
        stale = (slot_meta[cslot].y & 255u) < ev.P;
        if (stale)
            request(face, C, i, j, ev.P, 1u, ev.cell_m, nbl);
    }
    else
    {
        InterlockedAdd(counters[C_MISSING], 1u);
        if (ev.near_d < NEAR_M) InterlockedAdd(counters[C_NEAR_MISSING], 1u);
        request(face, C, i, j, ev.P, 0u, ev.cell_m, nbl);
    }
    if (ev.split)
        return true;
    if (ev.anticipate && !ev.preload && all_ok && !stale && !ev.preq)
    {
        for (uint q = 0u; q < 4u; q++)
        {
            if (child[cslot * 4u + q] == INVALID)
                request(face, C + 1u, i * 2u + (q & 1u), j * 2u + (q >> 1u), ev.P, 0u, ev.cell_m * .5);
        }
    }
    // Preload the four children while still drawing their parent. Each cluster
    // fits in one V+1 page, already probed for the normal tile. Wait for that
    // page if it exists, otherwise the children would be stale on arrival.
    if (ev.preload && all_ok && !stale && !ev.preq && (ev.nb_want == 0u || ev.fs1 != INVALID))
    {
        uint next = ev.fs1 != INVALID ? C + 4u : ev.P;
        if (ev.fs1 != INVALID) page_used[ev.fs1] = sp.q.y;
        for (uint q = 0u; q < 4u; q++)
        {
            if (child[cslot * 4u + q] == INVALID)
                request(face, C + 1u, i * 2u + (q & 1u), j * 2u + (q >> 1u), next, 0u, ev.cell_m * 0.5);
        }
    }
    // terrain-0026: a drawn cluster's normal tile wants the shading levels that exist: keep
    // their pages resident (and fetch the missing one) until the tile has them, then
    // regenerate the cluster in place to bake them
    uint baked = cslot != INVALID ? (slot_meta[cslot].y >> 8u) & 3u : 0u;
    if (ev.fine_ok && baked < ev.nb_want)
    {
        if (ev.fs1 != INVALID) page_used[ev.fs1] = sp.q.y;
        if (ev.fs2 != INVALID) page_used[ev.fs2] = sp.q.y;
        if (ev.fpreq)
            page_request(ev.preq_rec);
        if (cslot != INVALID && !stale && baked < ev.nb_res)
            request(face, C, i, j, ev.P, 1u, ev.cell_m, ev.nb_res);
    }
    uint k;
    InterlockedAdd(counters[C_LEAF], 1u, k);
    if (k < sp.caps.w) leaves[k] = uint4(face << 8u | C | (ev.P << 16u), i, j, 0u);
    else InterlockedOr(counters[C_OVERFLOW], 8u);
    if (all_ok)
    {
        emit_draw(face, C, i, j, cslot, stale || ev.preq); // coarser data than exists: kept below the eye too
        if (stale) InterlockedAdd(counters[C_STALE], 1u);
    }
    return false;
}

// terrain-0020: a child outside the frustum of a node that splits is kept resident (stamped,
// or requested), not drawn and not expanded. A parent is replaced by all four children or
// none, so in a turn a child entering the view without a cluster made the parent stand in
// for all four subtrees: one missing coarse child hid tens of thousands of resident
// clusters (drawn 40k to 2k in a 240 deg/s spin) until it was generated.
void keep_sibling(uint face, uint C, uint i, uint j, uint cslot, ChildEval ev)
{
    if (cslot != INVALID)
    {
        slot_used[cslot] = sp.q.y;
        if ((slot_meta[cslot].y & 255u) < ev.P)
            request(face, C, i, j, ev.P, 1u, ev.cell_m);
    }
    else
        request(face, C, i, j, ev.P, 0u, ev.cell_m);
}

// Lists alternate between two halves of `lists` by dispatch: dispatch d (level
// L = 2 + 3 d) reads half d & 1 and writes list L + 3 to the other half.
uint lslot(uint level)
{
    return ((level - 2u) / 3u) & 1u;
}

static const uint NODES_PER_GROUP = 3u; // 84 threads per node: 4 children, 16 grandchildren, 64 great-grandchildren

groupshared uint g_missing1[3];  // visible children without a cluster, per node
groupshared uint g_missing2[12]; // visible grandchildren without a cluster, per child
groupshared uint g_missing3[48]; // visible great-grandchildren without a cluster, per grandchild
groupshared uint g_split1[12];   // child visible and splits
groupshared uint g_split2[48];   // grandchild visible and splits

// One dispatch per three levels. Each node of list L gets 84 threads, one per
// descendant down to level L + 3 (4 + 16 + 64), all evaluated at the same time;
// after one barrier a descendant counts only if every ancestor below the node is
// visible and splits. The cost of a level is the latency of one node evaluation
// (the GPU is mostly idle in this pass), so evaluating three levels side by side
// costs about one; the extra speculative evaluations are cheap. The decisions are
// the same as one level at a time: a descendant's page walk from the node's page
// ends on the same page as a walk from its parent's.
[shader("compute")]
[numthreads(256, 1, 1)]
void cs_expand(uint3 grp : SV_GroupID, uint li : SV_GroupIndex)
{
    uint L = lv.v.x;
    uint n = min(counters[L], LIST_CAP);
    uint g = li / 84u;
    uint r = li % 84u;
    uint ni = grp.x * NODES_PER_GROUP + g;
    if (li < 3u)
        g_missing1[li] = 0u;
    if (li < 12u)
        g_missing2[li] = 0u;
    if (li < 48u)
        g_missing3[li] = 0u;
    GroupMemoryBarrierWithGroupSync();
    bool live = g < NODES_PER_GROUP && ni < n;
    uint4 rec = live ? lists[lslot(L) * LIST_CAP + ni] : uint4(0u, 0u, 0u, INVALID);
    uint face = rec.x & 7u;
    bool drawable = (rec.x & 8u) != 0u;
    uint parent_ps = rec.x >> 4u;
    uint pslot = rec.w;
    // depth 1: r = c; depth 2: r = 4 + 4 c + q; depth 3: r = 20 + 16 c + 4 q + q2
    uint depth = (r < 4u) ? 1u : ((r < 20u) ? 2u : 3u);
    uint x = (depth == 1u) ? r * 16u : ((depth == 2u) ? (r - 4u) * 4u : (r - 20u));
    uint c = x >> 4u, q = (x >> 2u) & 3u, q2 = x & 3u;
    uint C = L + 1u;
    uint ci = 2u * rec.y + (c & 1u), cj = 2u * rec.z + (c >> 1u);
    uint gi = 2u * ci + (q & 1u), gj = 2u * cj + (q >> 1u);
    uint hi = 2u * gi + (q2 & 1u), hj = 2u * gj + (q2 >> 1u);
    uint lev = L + depth;
    uint ni_ = (depth == 1u) ? ci : ((depth == 2u) ? gi : hi);
    uint nj_ = (depth == 1u) ? cj : ((depth == 2u) ? gj : hj);
    ChildEval ev;
    ev.visible = false;
    ev.split = false;
    uint cslot = INVALID, gslot = INVALID, hslot = INVALID;
    if (live)
    {
        if (L == 2u) cslot = root_slots[face * 64u + cj * 8u + ci];
        else if (pslot != INVALID) cslot = child[pslot * 4u + c];
        if (depth >= 2u && cslot != INVALID) gslot = child[cslot * 4u + q];
        if (depth == 3u && gslot != INVALID) hslot = child[gslot * 4u + q2];
        ev = eval_child(face, lev, ni_, nj_, parent_ps);
        uint myslot = (depth == 1u) ? cslot : ((depth == 2u) ? gslot : hslot);
        bool miss = ev.visible && !ev.ring && myslot == INVALID;
        bool splits = ev.visible && ev.split;
        if (depth == 1u)
        {
            if (miss) InterlockedAdd(g_missing1[g], 1u);
            g_split1[g * 4u + c] = splits ? 1u : 0u;
        }
        else if (depth == 2u)
        {
            if (miss) InterlockedAdd(g_missing2[g * 4u + c], 1u);
            g_split2[g * 16u + c * 4u + q] = splits ? 1u : 0u;
        }
        else if (miss)
            InterlockedAdd(g_missing3[g * 16u + c * 4u + q], 1u);
    }
    GroupMemoryBarrierWithGroupSync();
    if (!live)
        return;
    bool ok1 = (drawable || L == 2u) && g_missing1[g] == 0u; // node's children all resident
    if (depth == 1u)
    {
        apply_eval(ev);
        if (c == 0u && drawable && !ok1)
        {
            emit_draw(face, L, rec.y, rec.z, pslot, true);
            InterlockedAdd(counters[C_FALLBACK], 1u);
        }
        if (ev.visible && visible_node(face, C, ci, cj, cslot, ev, ok1))
            InterlockedAdd(counters[C], 1u); // statistics only (expanded in this dispatch)
        else if (ev.stat == 2u)
            keep_sibling(face, C, ci, cj, cslot, ev);
        return;
    }
    if (g_split1[g * 4u + c] == 0u)
        return;
    bool ok2 = ok1 && g_missing2[g * 4u + c] == 0u; // child c drawable and its children resident
    if (depth == 2u)
    {
        apply_eval(ev);
        if (q == 0u && ok1 && !ok2)
        {
            emit_draw(face, C, ci, cj, cslot, true);
            InterlockedAdd(counters[C_FALLBACK], 1u);
        }
        if (ev.visible && visible_node(face, C + 1u, gi, gj, gslot, ev, ok2))
            InterlockedAdd(counters[C + 1u], 1u); // statistics only
        else if (ev.stat == 2u)
            keep_sibling(face, C + 1u, gi, gj, gslot, ev);
        return;
    }
    if (g_split2[g * 16u + c * 4u + q] == 0u)
        return;
    bool ok3 = ok2 && g_missing3[g * 16u + c * 4u + q] == 0u;
    apply_eval(ev);
    if (q2 == 0u && ok2 && !ok3)
    {
        emit_draw(face, C + 1u, gi, gj, gslot, true);
        InterlockedAdd(counters[C_FALLBACK], 1u);
    }
    uint H = L + 3u;
    if (ev.stat == 2u)
        keep_sibling(face, H, hi, hj, hslot, ev);
    if (ev.visible && visible_node(face, H, hi, hj, hslot, ev, ok3))
    {
        uint k;
        InterlockedAdd(counters[H], 1u, k);
        if (k >= LIST_CAP)
        {
            InterlockedOr(counters[C_OVERFLOW], 1u);
            return;
        }
        lists[lslot(H) * LIST_CAP + k] = uint4(face | (ok3 ? 8u : 0u) | (ev.ps << 4u), hi, hj, hslot);
        if (k % NODES_PER_GROUP == 0u)
            InterlockedMax(args_w[H * 4u], k / NODES_PER_GROUP + 1u);
    }
}

// ---------------------------------------------------------------- draw order

// The traversal emits coarse, far tiles first: every pixel was shaded once per ridge behind it.
// A counting sort by distance bucket puts near tiles first (order inside a bucket is free, as
// the emission order always was).
groupshared uint g_bucket[BUCKETS];

// One thread per bucket loads and stores: 128 loads in a row on one thread took about 0.03 ms.
[shader("compute")]
[numthreads(128, 1, 1)]
void cs_order(uint b : SV_GroupIndex)
{
    g_bucket[b] = counters[C_BUCKET + b];
    GroupMemoryBarrierWithGroupSync();
    if (b == 0u)
    {
        uint at = 0u;
        for (uint k = 0u; k < BUCKETS; k++)
        {
            uint n = g_bucket[k];
            g_bucket[k] = at;
            at += n;
        }
        draw_args[1] = at;
        draw_args[8] = (at + 63u) / 64u; // cs_scatter's workgroups
        draw_args[9] = 1u;
        draw_args[10] = 1u;
    }
    GroupMemoryBarrierWithGroupSync();
    counters[C_BUCKET + b] = g_bucket[b];
}

[shader("compute")]
[numthreads(64, 1, 1)]
void cs_scatter(uint3 id : SV_DispatchThreadID)
{
    if (id.x >= min(counters[C_DRAWN], sp.caps.x))
        return;
    float4 inst = instances[id.x];
    uint at;
    InterlockedAdd(counters[C_BUCKET + ((asuint(inst.w) >> BUCKET_SHIFT) & (BUCKETS - 1u))], 1u, at);
    sorted[at] = inst;
}
