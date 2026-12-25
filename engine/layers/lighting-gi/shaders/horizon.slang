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
//
// Sweep (lighting-gi-0009; f64 twin: src/horizon.rs `sweep_texel`): for pages at or
// finer than `sweep_min_level`, `cs_sweep` writes each texel's whole horizon per sector:
// the far part (beyond `near` cells) from parallel sweep lines, one workgroup per (strip
// group, sector, job), and the near field [r_h, near) along the texel's own lattice line
// (sphere-model elevation); `cs_horizon` then only packs those pages.
// A job's `out.yz` selects the sector pairs it computes, so one page can be spread over
// several frames. No loop here contains `continue` (it hung the L40S, lighting-gi-0004).

import planet_shape;

static const uint SIDE = 68u;
static const uint PAGE_WORDS = 2312u;
static const uint PAGE_CELLS = 64u;
static const uint EMPTY = 0xffffffffu;
static const float HALF_PI = 1.57079632679;
static const float PI = 3.14159265359;
static const uint MAXS = 1152u; // sweep samples per line at most

struct HzJob
{
    AnchorGpu anchor; // page centre vertex, ENU basis, h_ref = centre sample
    uint4 page;       // (level, face, pi, pj)
    float4 geo;       // (cell_m, 1/M, 1/N, 0): mean cell edge, inverse radii of curvature
    uint4 out;        // (output page slot, first sector pair, sector pairs, 0 or arc + 1: an arc page, see sector_az)
    float4 sectors[16]; // per sector: (lattice direction i, j, metres per cell along it, 1 / Euler radius)
};

struct HzParams
{
    uint4 counts; // (jobs, items, hash mask, mode: 0 = whole pages, 1 = item list)
    float4 kp;    // (band K, fine_step, step_cells, r_h cells)
    float4 kp2;   // (gc_from_m, max_dist_m, refraction k / (2 R0), fine_step^2 / r_h)
    uint4 slice;  // x, y: march levels n0 .. n1 of this dispatch (y = 0: all); levels below n0
                  // come from the stored words (a page job over several frames, lighting-gi-0010)
    float4 kp3;   // (near cells N (0: no sweep), step at N, sqrt-growth beta, line spacing (cells))
    uint4 misc;   // (sweep_min_level, samples per coarse segment, strip index offset, samples in [N, K])
};

[[vk::binding(0, 0)]] StructuredBuffer<uint> pages;
[[vk::binding(1, 0)]] StructuredBuffer<float4> page_dir; // (offset, scale, max height of all samples, 0) per slot
[[vk::binding(2, 0)]] StructuredBuffer<uint4> table;     // (key0, key1, slot, 0)
[[vk::binding(3, 0)]] StructuredBuffer<HzJob> jobs;
[[vk::binding(4, 0)]] StructuredBuffer<uint2> items;     // (job, texel) in mode 1
[[vk::binding(5, 0)]] RWStructuredBuffer<uint> out_words;
[[vk::binding(6, 0)]] ConstantBuffer<HzParams> P;
[[vk::binding(7, 0)]] StructuredBuffer<float> far_in;    // (job * 4096 + texel) * 16 + sector
[[vk::binding(8, 0)]] RWStructuredBuffer<float> far_out; // same layout, written by cs_sweep

// Azimuth of sector k of a job: k x 22.5 deg, or step k of an arc page (1/16 of the arc
// from sector out.w - 1 to the next; src/horizon.rs `arc_azimuth`).
float sector_az(uint arc1, uint k)
{
    return arc1 == 0u ? float(k) * (PI / 8.0) : (float(arc1 - 1u) + float(k) / 16.0) * (PI / 8.0);
}

bool job_sweeps(uint level)
{
    return P.kp3.x > 0.0 && level >= P.misc.x;
}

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

// sin and 1 - cos of an arc angle th: series up to |th| = 0.03 (190 km), as the GPU's sin
// has an absolute error near 4e-7 (NVIDIA SFU), 10% of sin(3e-6) at 19 m; the hardware
// functions beyond (coarse pages reach back up to 0.3 rad from a line's exit).
float sin_arc(float th)
{
    float t2 = th * th;
    return abs(th) > 0.03 ? sin(th) : th * (1.0 - t2 * (1.0 / 6.0) * (1.0 - t2 * 0.05));
}
float vers_arc(float th)
{
    float t2 = th * th;
    return abs(th) > 0.03 ? 1.0 - cos(th) : 0.5 * t2 * (1.0 - t2 * (1.0 / 12.0));
}

// Elevation (with refraction) of a point at height hs, arc distance d, from height ho,
// on the sphere of radius 1 / inv_r (f64 twin: `sphere_elevation`).
float sphere_elev(float d, float hs, float ho, float inv_r)
{
    float th = d * inv_r;
    float rr = 1.0 / inv_r + hs;
    float vu = hs - ho - rr * vers_arc(th);
    float vh = rr * sin_arc(th);
    return atan2(vu, vh) + P.kp2.z * vh;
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

// 16-bit horizon code of an elevation in [-pi/2, pi/2].
uint horizon_code(float e)
{
    return uint(clamp(round((e + HALF_PI) / PI * 65535.0), 0.0, 65535.0));
}

[numthreads(64, 1, 1)]
void cs_horizon(uint3 grp : SV_GroupID, uint3 lt : SV_GroupThreadID)
{
    uint w = grp.y;
    uint job, texel, out_index;
    if (P.counts.w == 0u)
    {
        job = grp.z;
        if (grp.y >= jobs[job].out.z)
            return;
        w = jobs[job].out.y + grp.y;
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
    uint L = J.page.x, face = J.page.y;
    if (job_sweeps(L))
    {
        // Sweep pages: cs_sweep wrote the whole horizon (near field included); pack.
        uint b = (job * 4096u + texel) * 16u + 2u * w;
        out_words[out_index] = horizon_code(far_in[b]) | (horizon_code(far_in[b + 1u]) << 16u);
        return;
    }
    AnchorGpu A = J.anchor;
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
        float az = sector_az(jobs[job].out.w, 2u * w + hs);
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
        packed |= horizon_code(best) << (16u * hs);
    }
    out_words[out_index] = packed;
}

// ---------------------------------------------------------------------------------
// cs_sweep (lighting-gi-0009): far horizons from sweep lines. One workgroup of 256
// threads per (strip group, sector of the job's slice, job). Strip s holds the texels
// with floor(c / spacing) = s (c: perpendicular lattice coordinate, cells); its lines
// are at c = s spacing and (s + 1) spacing. A group is G = 2 / spacing adjacent strips
// (2 cells wide) sharing G + 1 lines, all sampled at the same distances D from the
// group's exit (closed form, f64 twin `sweep_samples`), heights kept as
// g = h - D^2 / (2 R_eff) in shared memory; each texel (one per thread) takes the
// maximum slope in g beyond `near` cells on its strip's two lines, evaluates those two
// samples exactly on the sphere of the Euler radius and interpolates linearly in c.

static const uint SWL = 5u; // lines per group at most (spacing 0.5)
static const uint CH = 16u; // samples per chunk of the query
static const uint NCH = MAXS / 16u;
groupshared float sw_x[MAXS];
groupshared float sw_g[SWL * MAXS];
groupshared float sw_chg[SWL * NCH]; // per line and chunk: max g
groupshared float2 sw_chd[NCH];      // per chunk: (min D, max D)
groupshared float2 sw_red[256];
groupshared float4 sw_ln[3u * SWL]; // per line: (face-local normal, st.x), (tangent, st.y), (exit lattice point, 0, 0)

float2 lattice_st(float3 n)
{
    return float2(uv_to_st(n.y / n.x), uv_to_st(n.z / n.x));
}

// Height of the level-(L - n) data surface at lattice offset `p` (level-L cells from the
// page centre corner `base`, absolute level-L cell-edge coordinates).
float lattice_h(uint face, uint L, uint n, int2 base, float2 p)
{
    float s = float(1u << n);
    float2 g = (float2(base & int2(int((1u << n) - 1u))) + p) / s;
    float2 gf = floor(g);
    return surface_h(face, L - n, (base >> n) + int2(gf), g - gf);
}

int floor_div(int a, int b)
{
    return a >= 0 ? a / b : -((-a + b - 1) / b);
}

[numthreads(256, 1, 1)]
void cs_sweep(uint3 grp : SV_GroupID, uint3 lt : SV_GroupThreadID)
{
    uint job = grp.z;
    HzJob J = jobs[job];
    uint L = J.page.x, face = J.page.y;
    if (grp.y >= 2u * J.out.z || !job_sweeps(L))
        return;
    uint k = 2u * J.out.y + grp.y;
    float4 sgeo = J.sectors[k];
    float2 dl = sgeo.xy;
    float m_c = sgeo.z, inv_r = sgeo.w;
    float inv_reff = inv_r - 2.0 * P.kp2.z;
    float cell_m = J.geo.x;
    float spacing = P.kp3.w;
    int G = int(round(2.0 / spacing));
    int gi = int(grp.x) - int(P.misc.z); // group index
    int s0g = gi * G;                     // first strip of the group

    // Claim: thread (sub, v) takes column v (row v when the direction is j-major), the
    // sub-th of the 4 rows around the band's middle; the band (2 cells across, rows at
    // least 1 / sqrt 2 apart in c) holds at most 3 texels of a column.
    uint v = lt.x & 63u, sub = lt.x >> 6u;
    bool imaj = abs(dl.x) >= abs(dl.y);
    float fv = float(v) - 31.5;
    float cm = (float(s0g) + 0.5 * float(G)) * spacing;
    float mid = imaj ? (cm + dl.y * fv) / dl.x : (dl.x * fv - cm) / dl.y;
    int o = int(floor(mid + 31.5 - 1.5)) + int(sub);
    bool mine = false;
    uint texel = 0u;
    float cpos = 0.0, apos = 0.0;
    int strip = 0;
    if (o >= 0 && o < 64)
    {
        uint tx = imaj ? v : uint(o);
        uint ty = imaj ? uint(o) : v;
        float x = float(tx) - 31.5, y = float(ty) - 31.5;
        float c = (-dl.y * x + dl.x * y) / spacing;
        strip = int(floor(c));
        if (floor_div(strip, G) == gi)
        {
            mine = true;
            texel = ty * 64u + tx;
            cpos = c;
            apos = dl.x * x + dl.y * y;
        }
    }
    // Along-line extent of the group's texels (tree reduction).
    sw_red[lt.x] = mine ? float2(apos, apos) : float2(1e30, -1e30);
    GroupMemoryBarrierWithGroupSync();
    for (uint w = 128u; w > 0u; w >>= 1u)
    {
        if (lt.x < w)
        {
            float2 a = sw_red[lt.x], b = sw_red[lt.x + w];
            sw_red[lt.x] = float2(min(a.x, b.x), max(a.y, b.y));
        }
        GroupMemoryBarrierWithGroupSync();
    }
    float a_lo = sw_red[0].x, a_hi = sw_red[0].y;
    if (a_hi < a_lo)
        return; // empty group (uniform over the workgroup)
    uint nl = uint(G) + 1u;

    // Exit point of each line: face-local normal and tangent for the great circle.
    float2 nh = float2(-dl.y, dl.x);
    AnchorGpu A = J.anchor;
    uint sh = 32u - L;
    float az = sector_az(J.out.w, k);
    float sa = sin(az), ca = cos(az);
    if (lt.x < nl)
    {
        float2 E = (float(s0g + int(lt.x)) * spacing) * nh + a_hi * dl;
        int eI, eJ;
        float su, sv;
        finest_split(E.x, sh, eI, su);
        finest_split(E.y, sh, eJ, sv);
        float3 oo = rel_offset(A, eI, eJ, float2(su, sv), 0.0);
        float3 up = normalize(rel_offset(A, eI, eJ, float2(su, sv), 1000.0) - oo);
        float3 ez = A.m[0].xyz * A.zrow.x + A.m[1].xyz * A.zrow.y + A.m[2].xyz * A.zrow.z;
        float3 east = normalize(cross(ez, up));
        float3 north = cross(up, east);
        float3 tv = east * sa + north * ca;
        float3 nt = float3(dot(A.m[0].xyz, up), dot(A.m[1].xyz, up), dot(A.m[2].xyz, up));
        float3 tl = float3(dot(A.m[0].xyz, tv), dot(A.m[1].xyz, tv), dot(A.m[2].xyz, tv));
        float2 st0 = lattice_st(nt);
        sw_ln[3u * lt.x] = float4(nt, st0.x);
        sw_ln[3u * lt.x + 1u] = float4(tl, st0.y);
        sw_ln[3u * lt.x + 2u] = float4(E, 0.0, 0.0);
    }

    // Sample counts (closed form, as `sweep_samples`).
    float span_m = (a_hi - a_lo) * m_c;
    float N = P.kp3.x, s0 = P.kp3.y, beta = P.kp3.z;
    uint nB = P.misc.w;
    uint per = P.misc.y;
    float K = P.kp.x, maxd = P.kp2.y;
    uint nA = uint(ceil(span_m / (s0 * cell_m)));
    uint nseg = 0u;
    for (uint sg = 1u; sg + 6u <= L; sg++)
    {
        if (K * float(1u << (sg - 1u)) * cell_m < maxd + span_m)
            nseg = sg;
    }
    uint ns = min(nA + nB + per * nseg, MAXS);
    GroupMemoryBarrierWithGroupSync();

    int2 base = int2(int(J.page.z * 64u + 32u), int(J.page.w * 64u + 32u));
    float scale_l = float(1u << L);
    for (uint j = lt.x; j < ns; j += 256u)
    {
        float D;
        uint n = 0u;
        if (j < nA)
            D = -span_m + (N + float(j) * s0) * cell_m;
        else if (j < nA + nB)
        {
            float r = sqrt(N) + beta * float(j - nA);
            D = r * r * cell_m;
        }
        else
        {
            uint i = j - nA - nB;
            n = 1u + i / per;
            float r = sqrt(0.5 * K) + beta * float(i % per + 1u);
            D = r * r * float(1u << n) * cell_m;
        }
        bool gc = D > P.kp2.x;
        float th = D * inv_r;
        float cth = 1.0 - vers_arc(th), sth = sin_arc(th);
        float dg = 0.5 * D * D * inv_reff;
        sw_x[j] = D;
        for (uint li = 0u; li < nl; li++)
        {
            float4 nn = sw_ln[3u * li], tt = sw_ln[3u * li + 1u], ep = sw_ln[3u * li + 2u];
            float2 p = gc ? ep.xy + (lattice_st(nn.xyz * cth + tt.xyz * sth) - float2(nn.w, tt.w)) * scale_l : ep.xy + dl * (D / m_c);
            sw_g[li * MAXS + j] = lattice_h(face, L, n, base, p) - dg;
        }
    }
    GroupMemoryBarrierWithGroupSync();
    // Chunks of CH samples: max g per line, (min D, max D), for skipping chunks whose
    // slope bound cannot beat a texel's current best.
    uint nch = (ns + CH - 1u) / CH;
    for (uint c = lt.x; c < nch; c += 256u)
    {
        uint je = min(c * CH + CH, ns);
        float2 dd = float2(1e30, -1e30);
        for (uint j = c * CH; j < je; j++)
            dd = float2(min(dd.x, sw_x[j]), max(dd.y, sw_x[j]));
        sw_chd[c] = dd;
        for (uint li = 0u; li < nl; li++)
        {
            float m = -1e30;
            for (uint j = c * CH; j < je; j++)
                m = max(m, sw_g[li * MAXS + j]);
            sw_chg[li * NCH + c] = m;
        }
    }
    GroupMemoryBarrierWithGroupSync();

    // Each claimed texel: maximum slope in g beyond `near` cells on its two lines.
    if (mine)
    {
        uint slot0 = find_slot(L, face, J.page.z, J.page.w);
        float2 d0 = page_dir[slot0].xy;
        float near_m = N * cell_m;
        int tx = int(texel & 63u), ty = int(texel >> 6u);
        float h_o = d0.x + d0.y * page_q(slot0, tx + 2, ty + 2);
        float x_t = (apos - a_hi) * m_c;
        float g_t = h_o - 0.5 * x_t * x_t * inv_reff;
        uint l0 = uint(strip - s0g); // the texel's lines: l0 and l0 + 1
        uint o0 = l0 * MAXS, o1 = o0 + MAXS;
        float b0 = -1e30, b1 = -1e30;
        uint i0 = MAXS, i1 = MAXS;
        for (uint c = 0u; c < nch; c++)
        {
            // Upper bound of the slope over the chunk: (max g - g_t) / nearest d when
            // positive, / farthest d when not.
            float2 dd = sw_chd[c];
            float dlo = max(dd.x - x_t, near_m), dhi = min(dd.y - x_t, maxd);
            float u0 = sw_chg[l0 * NCH + c] - g_t, u1 = sw_chg[(l0 + 1u) * NCH + c] - g_t;
            bool open = dhi >= dlo && (u0 / (u0 > 0.0 ? dlo : dhi) > b0 || u1 / (u1 > 0.0 ? dlo : dhi) > b1);
            if (open)
            {
                uint je = min(c * CH + CH, ns);
                for (uint j = c * CH; j < je; j++)
                {
                    float d = sw_x[j] - x_t;
                    if (d >= near_m && d <= maxd)
                    {
                        float r = 1.0 / d;
                        float s0v = (sw_g[o0 + j] - g_t) * r;
                        float s1v = (sw_g[o1 + j] - g_t) * r;
                        if (s0v > b0)
                        {
                            b0 = s0v;
                            i0 = j;
                        }
                        if (s1v > b1)
                        {
                            b1 = s1v;
                            i1 = j;
                        }
                    }
                }
            }
        }
        float f0 = -HALF_PI, f1 = -HALF_PI;
        if (i0 < MAXS)
        {
            float xs = sw_x[i0];
            f0 = sphere_elev(xs - x_t, sw_g[o0 + i0] + 0.5 * xs * xs * inv_reff, h_o, inv_r);
        }
        if (i1 < MAXS)
        {
            float xs = sw_x[i1];
            f1 = sphere_elev(xs - x_t, sw_g[o1 + i1] + 0.5 * xs * xs * inv_reff, h_o, inv_r);
        }
        float best = f0 + (f1 - f0) * (cpos - float(strip));
        // Near field [r_h, N) cells, sphere-model elevation: beyond gc_from on the
        // texel's own great circle along the sector (geodetic normal of the cube point,
        // planet-shape's cube_to_normal), nearer on the straight lattice line (page-centre
        // direction and scale) through the texel (twin: `sweep_near`).
        float2 tp = float2(float(tx) - 31.5, float(ty) - 31.5);
        float2 xy = (float2(base - int2(int(1u << (L - 1u)))) + tp) / scale_l; // s, t - 1/2
        float3 nt = normalize(float3(1.0, (4.0 / 3.0) * xy * (1.0 + abs(xy))));
        // East and north in the anchor basis (a rotation; face axes may be mirrored).
        float3 up = A.m[0].xyz * nt.x + A.m[1].xyz * nt.y + A.m[2].xyz * nt.z;
        float3 ez = A.m[0].xyz * A.zrow.x + A.m[1].xyz * A.zrow.y + A.m[2].xyz * A.zrow.z;
        float3 east = normalize(cross(ez, up));
        float3 tv = east * sa + cross(up, east) * ca;
        float3 tl = float3(dot(A.m[0].xyz, tv), dot(A.m[1].xyz, tv), dot(A.m[2].xyz, tv));
        float2 st0 = lattice_st(nt);
        float jlim = N - 1e-4;
        for (float j = P.kp.w; j <= jlim && j * cell_m <= maxd; j += step_at(j))
        {
            float d = j * cell_m;
            float2 p = tp + dl * (d / m_c);
            if (d > P.kp2.x)
            {
                float th = d * inv_r;
                p = tp + (lattice_st(nt * (1.0 - vers_arc(th)) + tl * sin_arc(th)) - st0) * scale_l;
            }
            best = max(best, sphere_elev(d, lattice_h(face, L, 0u, base, p), h_o, inv_r));
        }
        far_out[(job * 4096u + texel) * 16u + k] = best;
    }
}
