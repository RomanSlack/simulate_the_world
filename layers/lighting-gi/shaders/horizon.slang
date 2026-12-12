// lighting.horizon: horizon pages (lighting-gi-0002). Spec: layers/lighting-gi/README.md,
// Decision 1 (far segment), Decision 4 rule 4, Outputs `light.horizon_pages`.
//
// One thread per (texel, sector pair): the horizon elevation of a texel of a level-L data
// page along azimuths 2w and 2w + 1 (x 22.5 deg, clockwise from geodetic north), packed
// as two u16 (`v / 65535 * pi - pi/2`) into word w of the texel's 8 words.
//
// The march (f64 twin: src/horizon.rs `twin_texel`, `march_samples`):
// - segment 0 reads level L over [r_h, K] cells, segment n reads level L - n over
//   (K/2, K] cells of that level, nearest first, to MAX_DIST; the step grows as
//   sqrt(distance) from `fine_step` at r_h up to `step_cells`;
// - heights: Catmull-Rom of the deepest page at or above the segment's level that holds
//   the sample (terrain's fallback rule), from the page pool through a hash table
//   (stand-in for `terrain.height_pages` and its page table);
// - sample position: straight lattice line from the texel (local Jacobian) up to
//   `gc_from_m`, beyond it the great circle in normal space (face projection), so far
//   samples follow the reference path;
// - geometry: planet-shape's rel_offset relative to the page anchor (no absolute f32
//   positions), elevation against the texel's geodetic up, plus refraction k D / (2 R0).

import planet_shape;

static const uint SIDE = 68u;
static const uint PAGE_WORDS = 2312u;
static const uint PAGE_CELLS = 64u;
static const uint EMPTY = 0xffffffffu;
static const float HALF_PI = 1.57079632679;
static const float PI = 3.14159265359;

struct HzJob
{
    AnchorGpu anchor; // page centre vertex, ENU basis, h_ref = centre sample
    uint4 page;       // (level, face, pi, pj)
    float4 geo;       // (cell_m, 1/M, 1/N, 0): mean cell edge, inverse radii of curvature
    uint4 out;        // (output page slot, 0, 0, 0)
};

struct HzParams
{
    uint4 counts; // (jobs, items, hash mask, mode: 0 = whole pages, 1 = item list)
    float4 kp;    // (band K, fine_step, step_cells, r_h cells)
    float4 kp2;   // (gc_from_m, max_dist_m, refraction k / (2 R0), fine_step^2 / r_h)
    uint4 slice;  // x, y: march levels n0 .. n1 of this dispatch (y = 0: all); levels below n0
                  // come from the stored words (a page job over several frames, lighting-gi-0010)
};

[[vk::binding(0, 0)]] StructuredBuffer<uint> pages;
[[vk::binding(1, 0)]] StructuredBuffer<float4> page_dir; // (offset, scale, max height of all samples, 0) per slot
[[vk::binding(2, 0)]] StructuredBuffer<uint4> table;     // (key0, key1, slot, 0)
[[vk::binding(3, 0)]] StructuredBuffer<HzJob> jobs;
[[vk::binding(4, 0)]] StructuredBuffer<uint2> items;     // (job, texel) in mode 1
[[vk::binding(5, 0)]] RWStructuredBuffer<uint> out_words;
[[vk::binding(6, 0)]] ConstantBuffer<HzParams> P;

uint hash2(uint a, uint b)
{
    uint h = a * 0x9E3779B1u ^ b * 0x85EBCA77u;
    h ^= h >> 15u;
    h *= 0x2C1B3C6Du;
    h ^= h >> 12u;
    return h;
}

uint find_slot(uint level, uint face, uint pi, uint pj)
{
    uint k0 = pi | (face << 24u) | (level << 27u);
    uint i = hash2(k0, pj) & P.counts.z;
    for (uint n = 0u; n <= P.counts.z; n++)
    {
        uint4 e = table[i];
        if (e.x == k0 && e.y == pj)
            return e.z;
        if (e.x == EMPTY)
            return EMPTY;
        i = (i + 1u) & P.counts.z;
    }
    return EMPTY;
}

float page_q(uint slot, int x, int y)
{
    uint idx = uint(clamp(y, 0, 67)) * SIDE + uint(clamp(x, 0, 67));
    uint w = pages[slot * PAGE_WORDS + (idx >> 1u)];
    return float(((idx & 1u) != 0u) ? (w >> 16u) : (w & 0xffffu));
}

float4 cr_w(float t)
{
    float t2 = t * t, t3 = t2 * t;
    return 0.5 * float4(-t3 + 2.0 * t2 - t, 3.0 * t3 - 5.0 * t2 + 2.0, -3.0 * t3 + 4.0 * t2 + t, t3 - t2);
}

// Height of the level-`level` data surface at cell-edge coordinate (ci + cf) per axis
// (integer cell, fraction in [0, 1)), falling back to coarser pages.
float surface_h(uint face, uint level, int2 ci, float2 cf)
{
    uint l = level;
    for (;;)
    {
        int m = int((1u << (l - 6u)) - 1u);
        int pi = clamp(ci.x >> 6, 0, m), pj = clamp(ci.y >> 6, 0, m);
        uint slot = find_slot(l, face, uint(pi), uint(pj));
        if (slot != EMPTY || l <= 6u)
        {
            if (slot == EMPTY)
                return 0.0;
            float2 lc = float2(ci - int2(pi, pj) * 64) + cf + 1.5; // sample coords (border 2, centres at +0.5)
            float2 f0 = floor(lc);
            int2 x0 = int2(f0);
            float4 wx = cr_w(lc.x - f0.x), wy = cr_w(lc.y - f0.y);
            float h = 0.0;
            [unroll] for (int b = 0; b < 4; b++)
            {
                float r = 0.0;
                [unroll] for (int a = 0; a < 4; a++)
                    r += wx[a] * page_q(slot, x0.x - 1 + a, x0.y - 1 + b);
                h += wy[b] * r;
            }
            float2 d = page_dir[slot].xy;
            return d.x + d.y * h;
        }
        cf = (float2(ci & 1) + cf) * 0.5;
        ci = ci >> 1;
        l -= 1u;
    }
}

float uv_to_st(float u)
{
    return u >= 0.0 ? 0.5 * sqrt(1.0 + 3.0 * u) : 1.0 - 0.5 * sqrt(1.0 - 3.0 * u);
}

float step_at(float j)
{
    return clamp(sqrt(j * P.kp2.w), P.kp.y, P.kp.z);
}

// Finest-unit offset (int, sub) of a position `x` level-L cells from the anchor's cell.
void finest_split(float x, uint sh, out int i, out float sub)
{
    float f = x * float(1u << sh);
    float fl = floor(f);
    i = int(fl);
    sub = f - fl;
}

[numthreads(64, 1, 1)]
void cs_horizon(uint3 grp : SV_GroupID, uint3 lt : SV_GroupThreadID)
{
    uint w = grp.y;
    uint job, texel, out_index;
    if (P.counts.w == 0u)
    {
        job = grp.z;
        texel = grp.x * 64u + lt.x;
        out_index = (jobs[job].out.x * 4096u + texel) * 8u + w;
    }
    else
    {
        uint it = grp.x * 64u + lt.x;
        if (it >= P.counts.y)
            return;
        uint2 jt = items[it];
        job = jt.x;
        texel = jt.y;
        out_index = it * 8u + w;
    }
    HzJob J = jobs[job];
    AnchorGpu A = J.anchor;
    uint L = J.page.x, face = J.page.y;
    uint sh = 32u - L;
    int tx = int(texel & 63u), ty = int(texel >> 6u);
    float cell_m = J.geo.x;
    // Observer: the texel's cell-centre sample.
    uint slot0 = find_slot(L, face, J.page.z, J.page.w);
    float2 d0 = page_dir[slot0].xy;
    float h_o = d0.x + d0.y * page_q(slot0, tx + 2, ty + 2);
    float h_ref = A.misc.y;
    // Texel centre relative to the anchor cell (pi * 64 + 32), in level-L cells.
    float2 tc = float2(tx - 32, ty - 32) + 0.5;
    int oI, oJ;
    float su, sv;
    finest_split(tc.x, sh, oI, su);
    finest_split(tc.y, sh, oJ, sv);
    float3 o = rel_offset(A, oI, oJ, float2(su, sv), h_o - h_ref);
    float3 up = normalize(rel_offset(A, oI, oJ, float2(su, sv), h_o - h_ref + 1000.0) - o);
    float3 ez = A.m[0].xyz * A.zrow.x + A.m[1].xyz * A.zrow.y + A.m[2].xyz * A.zrow.z;
    float3 east = normalize(cross(ez, up));
    float3 north = cross(up, east);
    int cu = int(1u << sh);
    float3 ji = (rel_offset(A, oI + cu, oJ, float2(su, sv), 0.0) - rel_offset(A, oI - cu, oJ, float2(su, sv), 0.0)) * 0.5;
    float3 jj = (rel_offset(A, oI, oJ + cu, float2(su, sv), 0.0) - rel_offset(A, oI, oJ - cu, float2(su, sv), 0.0)) * 0.5;
    float2x2 jm = float2x2(dot(ji, east), dot(jj, east), dot(ji, north), dot(jj, north)); // rows: east, north
    float det = jm[0][0] * jm[1][1] - jm[0][1] * jm[1][0];
    // Face-local axes of the texel normal (for the great-circle path): m^T v.
    float3 nt = float3(dot(A.m[0].xyz, up), dot(A.m[1].xyz, up), dot(A.m[2].xyz, up));
    float st0 = uv_to_st(nt.y / nt.x), tt0 = uv_to_st(nt.z / nt.x);
    float scale_l = float(1u << L);
    // Texel cell (absolute, level L).
    int2 tcell = int2(int(J.page.z * 64u) + tx, int(J.page.w * 64u) + ty);
    float K = P.kp.x;
    float kref = P.kp2.z;

    uint n0 = P.slice.x;
    uint n1 = P.slice.y == 0u ? 64u : P.slice.y;
    // a later slice starts from the horizons the earlier slices stored
    uint prev = n0 > 0u ? out_words[out_index] : 0u;
    uint packed = 0u;
    [unroll] for (uint hs = 0u; hs < 2u; hs++)
    {
        float az = float(2u * w + hs) * (PI / 8.0);
        float sa = sin(az), ca = cos(az);
        float2 u = float2(jm[1][1] * sa - jm[0][1] * ca, -jm[1][0] * sa + jm[0][0] * ca) / det; // cells per metre
        float3 tv = east * sa + north * ca;
        float3 tl = float3(dot(A.m[0].xyz, tv), dot(A.m[1].xyz, tv), dot(A.m[2].xyz, tv));
        float inv_r = ca * ca * J.geo.y + sa * sa * J.geo.z;
        float best = n0 > 0u ? float((prev >> (16u * hs)) & 0xffffu) / 65535.0 * PI - HALF_PI : -HALF_PI;
        float last = 0.0;
        bool done = false;
        for (uint n = 0u; n + 6u <= L && n < n1 && !done; n++)
        {
            uint lv = L - n;
            float s = float(1u << n);
            float c = cell_m * s;
            float j = (n == 0u) ? P.kp.w : last / s + step_at(last / s);
            while (j <= K + 1e-4)
            {
                float d = j * c;
                if (d > P.kp2.y)
                {
                    done = true;
                    break;
                }
                // Levels below n0 (an earlier slice's) only run the step sequence, the same
                // for every texel, to find where this slice starts. Written without
                // `continue` (that form hung the L40S once, lighting-gi-0004).
                if (n >= n0)
                {
                    // Sample position in level-L cells relative to the texel centre.
                    float2 q;
                    if (d > P.kp2.x)
                    {
                        float th = d * inv_r;
                        float3 nn = nt * cos(th) + tl * sin(th);
                        q = float2(uv_to_st(nn.y / nn.x) - st0, uv_to_st(nn.z / nn.x) - tt0) * scale_l;
                    }
                    else
                        q = u * d;
                    // Cell-edge coordinate at level lv: (tcell + 0.5 + q) / 2^n.
                    float2 g = (float2(tcell & int2((1u << n) - 1u)) + 0.5 + q) / s;
                    float2 gf = floor(g);
                    int2 ci = (tcell >> n) + int2(gf);
                    float h = surface_h(face, lv, ci, g - gf);
                    int sI, sJ;
                    float qu, qv;
                    finest_split(tc.x + q.x, sh, sI, qu);
                    finest_split(tc.y + q.y, sh, sJ, qv);
                    float3 v = rel_offset(A, sI, sJ, float2(qu, qv), h - h_ref) - o;
                    float vu = dot(v, up);
                    float vh = length(v - up * vu);
                    best = max(best, atan2(vu, vh) + kref * vh);
                }
                last = j * s;
                j += step_at(j);
            }
        }
        uint code = uint(clamp(round((best + HALF_PI) / PI * 65535.0), 0.0, 65535.0));
        packed |= code << (16u * hs);
    }
    out_words[out_index] = packed;
}
