// STAND-IN, not engine code. bench.standin_terrain: GPU-generated terrain for the
// golden paths until the terrain layer exists (bench README, "Stand-in scene").
//
// Spike S1's integer-lattice heightfield (same hash, gradients, fade, octave
// amplitudes and ridged octaves 2 to 7) on a camera-centred clipmap in a plane
// tangent to the sphere at the path origin, with the sphere's curvature as a
// paraboloid drop. Every frame, one thread per candidate cluster frustum-culls a
// conservative box; the workgroup then generates the visible clusters (81
// vertices, 128 triangles each) straight into render-core's cluster pools and
// writes the instance count of `cull.draw_args`. The CPU does no per-cluster work.
//
// Coordinates: x east, y north, z up, metres. Lattice units of 1/64 m with the
// path origin at (2^31, 2^31); u32 arithmetic wraps on purpose.
// Must match src/standin.rs (`Params`, `Level`, CPU mirror `terrain_height`).

static const uint MAX_LEVELS = 24;
static const uint SPLIT = 11; // octaves below SPLIT: "coarse" (masked near the track); at or above: "fine"
static const uint N_OCT = 23;

struct Level
{
    uint4 a;  // origin_x_units, origin_y_units, shift (cell = 2^shift units), flags (bit 0: has hole)
    uint4 b;  // hole_x, hole_y (clusters), n_oct, 0
    float4 c; // grid corner relative to the camera (x, y), relative to the path origin (x, y), metres
    float4 d; // cell_m, coarse amplitude bound, fine amplitude bound, 0
};

struct Params
{
    float4 planes[5]; // camera-relative frustum planes: left, right, bottom, top, near
    float4 cam;       // camera position relative to the path origin (x, y, z), max distance (m)
    float4 track;     // track segment a.xy, b.xy (relative to the origin, m); both masks use it
    float4 masks;     // coarse r0, r1; fine r0, r1 (m)
    float4 misc;      // unused xy, base height (m), 1 / (2 R)
    uint4 counts;     // level count, clusters per side, max clusters, candidates
    Level levels[MAX_LEVELS];
};

struct Header
{
    uint anchor_slot;
    float center_x;
    float center_y;
    float center_z;
    float radius;
    float lod_error_m;
    float parent_error_m;
    uint vertex_offset;
    uint vertex_count;
    uint index_offset;
    uint triangle_count;
    uint material_layer;
};

[[vk::binding(0, 0)]] ConstantBuffer<Params> P;
[[vk::binding(1, 0)]] RWStructuredBuffer<uint> args; // [384, count, 0, 0, overflow]
[[vk::binding(2, 0)]] RWStructuredBuffer<Header> headers;
[[vk::binding(3, 0)]] RWStructuredBuffer<float4> vertices;
[[vk::binding(4, 0)]] RWStructuredBuffer<float4> anchors;
// Stable node identity per pool slot (bench-0007): (level, ci, cj, shift). The CPU
// turns it into 64-bit lattice coordinates with the level origins it computed (u32
// lattice coordinates wrap at the coarse levels). Slots are claimed with atomics, so
// slot order varies run to run; the identity does not.
[[vk::binding(5, 0)]] RWStructuredBuffer<uint4> node_ids;

uint hash3(uint x, uint y, uint o)
{
    uint h = (x * 0x8da6b343u) ^ (y * 0xd8163841u) ^ (o * 0xcb1ab31fu);
    h = (h ^ (h >> 16u)) * 0x7feb352du;
    h = (h ^ (h >> 15u)) * 0x846ca68bu;
    return h ^ (h >> 16u);
}

float grad(uint h, float2 f)
{
    switch (h & 7u)
    {
    case 0u: return f.x + f.y;
    case 1u: return f.x - f.y;
    case 2u: return -f.x + f.y;
    case 3u: return -f.x - f.y;
    case 4u: return f.x * 1.4142;
    case 5u: return -f.x * 1.4142;
    case 6u: return f.y * 1.4142;
    default: return -f.y * 1.4142;
    }
}

float2 fade(float2 t) { return t * t * t * (t * (t * 6.0 - 15.0) + 10.0); }

float noise(uint X, uint Y, uint o)
{
    uint s = 23u - o;
    uint ix = X >> s;
    uint iy = Y >> s;
    uint mask = (1u << s) - 1u;
    float inv = 1.0 / float(1u << s);
    float2 f = float2(float(X & mask) * inv, float(Y & mask) * inv);
    float2 u = fade(f);
    float a = grad(hash3(ix, iy, o), f);
    float b = grad(hash3(ix + 1u, iy, o), f - float2(1.0, 0.0));
    float c = grad(hash3(ix, iy + 1u, o), f - float2(0.0, 1.0));
    float d = grad(hash3(ix + 1u, iy + 1u, o), f - float2(1.0, 1.0));
    return lerp(lerp(a, b, u.x), lerp(c, d, u.x), u.y);
}

float amp(uint o) { return 900.0 * exp2(-abs(float(o) - 3.0)); }

float smooth_mask(float r0, float r1, float d)
{
    if (r1 <= r0)
        return d >= r0 ? 1.0 : 0.0;
    float t = saturate((d - r0) / (r1 - r0));
    return t * t * (3.0 - 2.0 * t);
}

float seg_dist(float2 p, float2 a, float2 b)
{
    float2 ab = b - a;
    float l2 = dot(ab, ab);
    float t = l2 > 0.0 ? saturate(dot(p - a, ab) / l2) : 0.0;
    return length(p - (a + t * ab));
}

// Height above the sphere at lattice point (X, Y); w = position relative to the origin.
float terrain(uint X, uint Y, uint n_oct, float2 w)
{
    float coarse = 0.0;
    float fine = 0.0;
    for (uint o = 0u; o < n_oct; o++)
    {
        float n = noise(X, Y, o);
        if (o >= 2u && o <= 7u)
            n = 0.55 - abs(n);
        if (o < SPLIT)
            coarse += amp(o) * n;
        else
            fine += amp(o) * n;
    }
    float cm = smooth_mask(P.masks.x, P.masks.y, seg_dist(w, P.track.xy, P.track.zw));
    float fm = smooth_mask(P.masks.z, P.masks.w, seg_dist(w, P.track.xy, P.track.zw));
    return P.misc.z + coarse * cm + fine * fm;
}

void decode(uint cand, out uint level, out uint ci, out uint cj)
{
    uint n = P.counts.y;
    level = cand / (n * n);
    uint r = cand - level * n * n;
    cj = r / n;
    ci = r - cj * n;
}

bool candidate_visible(uint cand)
{
    uint L, ci, cj;
    decode(cand, L, ci, cj);
    Level lv = P.levels[L];
    uint half_n = P.counts.y / 2u;
    if ((lv.a.w & 1u) != 0u && ci >= lv.b.x && ci < lv.b.x + half_n && cj >= lv.b.y && cj < lv.b.y + half_n)
        return false; // covered by the finer level
    float size = 8.0 * lv.d.x;
    float2 lo = lv.c.xy + float2(float(ci), float(cj)) * size;
    float2 hi = lo + size;
    if (length(clamp(float2(0.0, 0.0), lo, hi)) > P.cam.w)
        return false;
    float2 wlo = lv.c.zw + float2(float(ci), float(cj)) * size;
    float2 whi = wlo + size;
    float2 wc = 0.5 * (wlo + whi);
    float half_diag = 0.7072 * size;
    float cm = smooth_mask(P.masks.x, P.masks.y, seg_dist(wc, P.track.xy, P.track.zw) + half_diag);
    float fm = smooth_mask(P.masks.z, P.masks.w, seg_dist(wc, P.track.xy, P.track.zw) + half_diag);
    float bound = 1.25 * (lv.d.y * cm + lv.d.z * fm) + 1.0;
    float2 wn = clamp(float2(0.0, 0.0), wlo, whi);
    float2 wf = max(abs(wlo), abs(whi));
    float zc = P.misc.z - P.cam.z;
    float zlo = zc - bound - dot(wf, wf) * P.misc.w;
    float zhi = zc + bound - dot(wn, wn) * P.misc.w;
    for (uint i = 0u; i < 5u; i++)
    {
        float4 pl = P.planes[i];
        float3 pv = float3(pl.x >= 0.0 ? hi.x : lo.x, pl.y >= 0.0 ? hi.y : lo.y, pl.z >= 0.0 ? zhi : zlo);
        if (dot(pl.xyz, pv) + pl.w < 0.0)
            return false;
    }
    return true;
}

groupshared uint g_list[64];
groupshared uint g_count;
groupshared uint g_base;
groupshared float g_h[81];

[shader("compute")]
[numthreads(64, 1, 1)]
void main(uint3 wg : SV_GroupID, uint li : SV_GroupIndex)
{
    if (li == 0u)
        g_count = 0u;
    GroupMemoryBarrierWithGroupSync();
    uint cand = wg.x * 64u + li;
    if (cand < P.counts.w && candidate_visible(cand))
    {
        uint k;
        InterlockedAdd(g_count, 1u, k);
        g_list[k] = cand;
    }
    GroupMemoryBarrierWithGroupSync();
    if (li == 0u)
    {
        uint n = g_count;
        uint old;
        InterlockedAdd(args[1], n, old);
        uint maxc = P.counts.z;
        uint keep = old >= maxc ? 0u : min(n, maxc - old);
        uint excess = n - keep;
        if (excess > 0u)
        {
            // Give back the slots past the pool so the final count is min(total, max).
            InterlockedAdd(args[1], 0u - excess);
            InterlockedAdd(args[4], excess);
        }
        g_base = old;
        g_count = keep;
    }
    GroupMemoryBarrierWithGroupSync();
    uint count = g_count;
    uint base = g_base;
    for (uint k = 0u; k < count; k++)
    {
        uint L, ci, cj;
        decode(g_list[k], L, ci, cj);
        Level lv = P.levels[L];
        uint shift = lv.a.z;
        float cell = lv.d.x;
        for (uint v = li; v < 81u; v += 64u)
        {
            uint vi = v % 9u;
            uint vj = v / 9u;
            uint X = lv.a.x + ((ci * 8u + vi) << shift);
            uint Y = lv.a.y + ((cj * 8u + vj) << shift);
            float2 w = lv.c.zw + float2(float(ci * 8u + vi), float(cj * 8u + vj)) * cell;
            g_h[v] = terrain(X, Y, lv.b.z, w) - dot(w, w) * P.misc.w - P.cam.z;
        }
        GroupMemoryBarrierWithGroupSync();
        uint slot = base + k;
        float hc = g_h[40];
        for (uint v = li; v < 81u; v += 64u)
        {
            uint vi = v % 9u;
            uint vj = v / 9u;
            vertices[slot * 81u + v] = float4((float(vi) - 4.0) * cell, (float(vj) - 4.0) * cell, g_h[v] - hc, 0.0);
        }
        if (li == 0u)
        {
            float2 c = lv.c.xy + float2(float(ci * 8u + 4u), float(cj * 8u + 4u)) * cell;
            anchors[slot] = float4(c, hc, 0.0);
            Header h;
            h.anchor_slot = slot;
            h.center_x = 0.0;
            h.center_y = 0.0;
            h.center_z = 0.0;
            h.radius = 6.0 * cell;
            h.lod_error_m = cell;
            h.parent_error_m = 2.0 * cell;
            h.vertex_offset = slot * 81u;
            h.vertex_count = 81u;
            h.index_offset = 0u;
            h.triangle_count = 128u;
            h.material_layer = L;
            headers[slot] = h;
            node_ids[slot] = uint4(L, ci, cj, shift);
        }
        GroupMemoryBarrierWithGroupSync();
    }
}
