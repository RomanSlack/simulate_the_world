// terrain layer shaders (terrain-0002 cube-sphere clusters, terrain-0005 data heights,
// terrain-0004 CDLOD-style morphing).
// Spec: layers/terrain/README.md, "How heights are produced (normative)".
//
// cs_generate: one workgroup per cluster job. Each of the 81 vertices of a cluster
// (8 x 8 cells of level V on the face's finest-unit lattice) evaluates
//   h_rel = data(page, V) + refinement(V > P) - h_ref
// with the data part a Catmull-Rom (C1) interpolant of the page's u16 cell-centre
// samples, already relative to h_ref (offset - h_ref is formed in f64 on the CPU),
// and the refinement zero-mean gradient-noise octaves from procgen-core with
// wavelengths at or below the data cell (w <= 32 - P) and at least two vertex
// spacings (w >= 33 - V). Normals use the analytic derivatives of both parts and
// tangents from planet-shape's rel_offset (no finite differences of heights).
// It also stores the parent level's surface at the vertex (src/morph.rs): at even
// vertices the same function at level V - 1 (without the finest octave, or from the
// level V - 1 page when V is a data level), at odd vertices the mean of the two even
// vertices of the parent's triangle edge it lies on.
// Output per vertex: 12 bytes: h_rel (f32); normal and parent-level normal as
// octahedral 12 + 12 bits in face-local cube axes (1, u, v); h_parent - h_rel as f16
// split over the top bytes.
//
// vs_main / fs_main: forward debug shading (no materials layer yet): vertex position
// from rel_offset relative to the cluster anchor, rotated by the face frame into ECEF
// axes and offset by the anchor-minus-camera vector (f64 on the CPU), so no absolute
// f32 position is ever formed. Heights and normals morph toward the parent level's
// with m = clamp((d / D1 - S0) / (S1 - S0), 0, 1), d the vertex's distance to the
// selection camera and D1 the parent level's split distance at the vertex (src/morph.rs).
// Skirts (32 extra vertices per cluster, lowered by a per-cluster depth) still cover
// what morphing cannot close (face edges, residency fallback, page borders; README).

#include "slope_cover.slang"
import planet_shape;

static const uint SIDE = 68u;        // page samples per row (64 + 2 x 2 border)
static const uint PAGE_WORDS = 2312u; // 68 * 68 u16
static const float A0 = 0.047;        // research 05: steep terrain, RMS per octave at 1-2 m
static const float LAMBDA0 = 1.41;    // centre of that octave, metres
static const float BETA_H = 1.07;     // RMS growth per octave (2^1.07), fitted to 0.047 / 0.43 / 3.7 m
static const float LAMBDA_CAP = 256.0; // the measured power law holds 1 to 256 m
static const float GNOISE_RMS = 0.305; // RMS of procgen gnoise (terrain::height::GNOISE_RMS)
static const float SLOPE_REF = 0.7;   // tan 35 deg, median slope of steep terrain (research 05)

struct GenJob
{
    AnchorGpu anchor; // face-local basis (m = identity), h_ref
    int4 page_base;   // (vertex 0 column, row in level-V units from the page sample origin, s = V - P, page slot)
    float4 page_q;    // (offset - h_ref, scale, finest-unit length m, slope filter)
    uint4 lattice;    // (face, I of vertex 0, J of vertex 0, V)
    uint4 info;       // (output slot, P, normal tile (terrain-0026; NO_TILE: none), shading levels baked 0..2)
    float4 misc;      // slot record: (skirt depth m, h_ref, geoid N at the anchor, 0)
    int4 cpage_base;  // the level V - 1 page when P = V, as page_base (slot -1: none, roots)
    float4 cpage_q;   // (offset - h_ref, scale, 0, 0) of that page
    float4 alb0;      // albedo (terrain-0011) at level V + 2: (atlas texel x, y of vertex (0, 0),
    float4 alb1;      //   texels per vertex step, 1 = present); alb1 one level up (morph)
    int4 fine0;       // terrain-0026: the level V + 1 page: (sample column, row of the cluster's corner cell, slot,
                      //   1 + the slot whose tile this job took, 0: none)
    int4 fine1;       //   and the level V + 2 page
    float4 fine_q;    //   their scales, 0, 0
};

struct SlotInfo
{
    AnchorGpu anchor; // face-local basis, h_ref
    float4 misc;      // (skirt depth m, h_ref, geoid N at the anchor, shading levels in the normal tile (terrain-0026; 0: none))
    uint4 lat;        // (step in finest units, face, V, normal tile)
    float4 alb0;      // GenJob.alb0, alb1
    float4 alb1;
};

// terrain-0026: per-cluster normal tiles (gpu.rs NTILES, Rg8Unorm), TILE_SIDE^2 texels at
// the level V + 2 lattice (4 per vertex step) in a TILE_COLS^2 atlas, rendered by
// vs_bake / fs_bake. A texel holds the data surface's normal at level V + 2 (V + 1 where
// V + 2 has no page) as its components along the cluster's tangents (0.5 + 0.5 x); the up
// component is the rest of the unit length (a heightfield's normal stays in the upper
// half-space), so bilinear filtering works.
static const uint TILE_SIDE = 33u;
static const uint TILE_COLS = 128u;
static const float TILE_ATLAS = 4224.0; // TILE_SIDE x TILE_COLS
static const uint NO_TILE = 0xffffffffu;

struct GenParams
{
    uint4 ls;     // procgen LayerSeed state (3-word keys) of the terrain layer
    uint4 counts; // (jobs, 0, 0, 0)
};

[[vk::binding(0, 0)]] StructuredBuffer<GenJob> jobs;
[[vk::binding(1, 0)]] StructuredBuffer<uint> pages;
[[vk::binding(2, 0)]] RWStructuredBuffer<uint> verts;  // 3 words per vertex
[[vk::binding(3, 0)]] ConstantBuffer<GenParams> gp;
[[vk::binding(4, 0)]] RWStructuredBuffer<SlotInfo> slots_w;  // per-slot record read by the draw pass
[[vk::binding(5, 0)]] RWStructuredBuffer<uint2> slot_meta_w; // (h_ref bits, page level | shading levels baked << 8) for GPU selection

float page_q(uint slot, int x, int y)
{
    uint idx = uint(clamp(y, 0, 67)) * SIDE + uint(clamp(x, 0, 67));
    uint w = pages[slot * PAGE_WORDS + (idx >> 1u)];
    return float(((idx & 1u) != 0u) ? (w >> 16u) : (w & 0xffffu));
}

// Catmull-Rom weights and their derivatives at t in [0, 1).
void cr_weights(float t, out float4 w, out float4 dw)
{
    float t2 = t * t, t3 = t2 * t;
    w = 0.5 * float4(-t3 + 2.0 * t2 - t, 3.0 * t3 - 5.0 * t2 + 2.0, -3.0 * t3 + 4.0 * t2 + t, t3 - t2);
    dw = 0.5 * float4(-3.0 * t2 + 4.0 * t - 1.0, 9.0 * t2 - 10.0 * t, -9.0 * t2 + 8.0 * t + 1.0, 3.0 * t2 - 2.0 * t);
}

// Floor and fraction of x = dv / 2^s - 1/2 without forming x (exact for s <= 24).
void split_coord(int dv, uint s, out int x0, out float t)
{
    int ci = dv >> s;
    uint rem = uint(dv) & ((1u << s) - 1u);
    float frac = float(rem) * asfloat((127u - s) << 23u);
    if (frac >= 0.5) { x0 = ci; t = frac - 0.5; }
    else { x0 = ci - 1; t = frac + 0.5; }
}

// Octahedral encoding with 12 bits per component (24 bits; about 0.03 deg).
uint oct12(float3 n)
{
    n /= (abs(n.x) + abs(n.y) + abs(n.z));
    float2 e = n.xy;
    if (n.z < 0.0)
    {
        float2 s = float2(e.x >= 0.0 ? 1.0 : -1.0, e.y >= 0.0 ? 1.0 : -1.0);
        e = (1.0 - abs(n.yx)) * s;
    }
    int2 q = int2(round(clamp(e, -1.0, 1.0) * 2047.0));
    return (uint(q.x) & 0xfffu) | ((uint(q.y) & 0xfffu) << 12u);
}

float3 oct12_decode(uint p)
{
    float2 e = float2(float(int(p << 20u) >> 20), float(int(p << 8u) >> 20)) / 2047.0;
    float3 n = float3(e.x, e.y, 1.0 - abs(e.x) - abs(e.y));
    if (n.z < 0.0)
    {
        float2 s = float2(n.x >= 0.0 ? 1.0 : -1.0, n.y >= 0.0 ? 1.0 : -1.0);
        n.xy = (1.0 - abs(n.yx)) * s;
    }
    return normalize(n);
}

// IEEE half-precision bits of x (round half up, clamped to the largest finite value).
// Written out because f32tof16 needs 16-bit integer support in naga.
uint f16_bits(float x)
{
    uint u = asuint(x);
    uint sign = (u >> 16u) & 0x8000u;
    int e = int((u >> 23u) & 0xffu) - 112; // f16 exponent field
    uint m = u & 0x7fffffu;
    if (e <= 0)
    {
        if (e < -10)
            return sign;
        uint sh = uint(14 - e);
        return sign | (((m | 0x800000u) + (1u << (sh - 1u))) >> sh); // subnormal
    }
    if (e >= 31)
        return sign | 0x7bffu;
    uint r = ((uint(e) << 10u) | (m >> 13u)) + ((m >> 12u) & 1u);
    return sign | min(r, 0x7bffu);
}

float f16_value(uint b)
{
    float s = ((b & 0x8000u) != 0u) ? -1.0 : 1.0;
    uint e = (b >> 10u) & 0x1fu;
    float m = float(b & 0x3ffu);
    if (e == 0u)
        return s * m * 5.9604644775390625e-8; // 2^-24
    return s * (1.0 + m / 1024.0) * asfloat((e + 112u) << 23u);
}

// The ONE refinement noise call (value, d/dI, d/dJ per finest unit) at finest-unit
// vertex (face, I, J). Today: procgen-core's 2D per-face gradient noise. ADR 0009
// (pending) replaces it with 3D planet-fixed noise3 at the planet-fixed point of the
// canonicalized vertex; swapping is a change to this function only (and its CPU twin
// terrain::height::refine_noise).
float3 refine_noise(LatticePoint p, uint w)
{
    return gnoise(p, w, noise_octave_seed(gp.ls, w, 0u));
}

// Data part: Catmull-Rom of page `slot` at the level-V vertex (bx, by) counted from
// the page's sample origin, s = V - P. Returns (h relative to h_ref, dh per vertex
// step along I, along J).
float3 cr_data(int bx, int by, uint s, uint slot, float off, float scale)
{
    int x0, y0;
    float tx, ty;
    split_coord(bx, s, x0, tx);
    split_coord(by, s, y0, ty);
    float4 wx, dwx, wy, dwy;
    cr_weights(tx, wx, dwx);
    cr_weights(ty, wy, dwy);
    float hq = 0.0, dqx = 0.0, dqy = 0.0;
    for (int j = 0; j < 4; j++)
    {
        float r = 0.0, dr = 0.0;
        for (int i = 0; i < 4; i++)
        {
            float q = page_q(slot, x0 - 1 + i, y0 - 1 + j);
            r += wx[i] * q;
            dr += dwx[i] * q;
        }
        hq += wy[j] * r;
        dqx += wy[j] * dr;
        dqy += dwy[j] * r;
    }
    float inv_s = asfloat((127u - s) << 23u); // 2^-s: data cells per vertex cell
    return float3(off + scale * hq, scale * dqx * inv_s, scale * dqy * inv_s);
}

// terrain-0026: the cluster's shading frame in face-local axes (1, u, v): up the cube
// direction of the anchor, t1 the u axis made perpendicular to it, t2 = up x t1. Bake and
// draw take it from the anchor alone, so nothing is stored.
void tile_frame(AnchorGpu an, out float3 t1, out float3 t2)
{
    float3 up = normalize(float3(1.0, an.xy0.z, an.xy0.w));
    t1 = normalize(float3(0.0, 1.0, 0.0) - up * up.y);
    t2 = cross(up, t1);
}

// terrain-0026: gradient (q units per level-F cell) of page `ps`'s Catmull-Rom interpolant at
// sample-space point x (cell centres at integers + 1/2 from the page sample origin).
float2 page_grad(uint ps, float2 x)
{
    x -= 0.5;
    float2 xf = floor(x);
    int2 x0 = int2(xf);
    float4 wx, dwx, wy, dwy;
    cr_weights(x.x - xf.x, wx, dwx);
    cr_weights(x.y - xf.y, wy, dwy);
    float gx = 0.0, gy = 0.0;
    for (int j = 0; j < 4; j++)
    {
        float r = 0.0, dr = 0.0;
        for (int i = 0; i < 4; i++)
        {
            float q = page_q(ps, x0.x - 1 + i, x0.y - 1 + j);
            r += wx[i] * q;
            dr += dwx[i] * q;
        }
        gx += wy[j] * dr;
        gy += dwy[j] * r;
    }
    return float2(gx, gy);
}


// terrain-0026: a normal tile texel: the level V + 2 lattice point (a, b) / 4 cells from the
// cluster's corner on the deepest shading page (V + 2, else V + 1), as components along
// the tile frame. Tangents per level-V cell at the cluster centre (the mapping's change
// across one cluster is far below the 8-bit step).
float2 bake_texel(GenJob job, uint2 ab)
{
    float3 t1, t2;
    tile_frame(job.anchor, t1, t2);
    float3 up = cross(t1, t2);
    float hs = 0.5 * float(1u << (32u - job.lattice.w));
    float3 ea = rel_offset(job.anchor, 0, 0, float2(hs, 0.0), 0.0) - rel_offset(job.anchor, 0, 0, float2(-hs, 0.0), 0.0);
    float3 eb = rel_offset(job.anchor, 0, 0, float2(0.0, hs), 0.0) - rel_offset(job.anchor, 0, 0, float2(0.0, -hs), 0.0);
    bool two = job.info.w >= 2u;
    int4 fp = two ? job.fine1 : job.fine0;
    float sc = two ? job.fine_q.y : job.fine_q.x;
    float c = two ? 0.25 : 0.5; // level-(V + k) cell in level-V cells
    float2 g = page_grad(uint(fp.z), float2(fp.xy) + float2(ab) * (0.25 / c)) * sc;
    float3 n = normalize(cross(ea * c + g.x * up, eb * c + g.y * up));
    if (dot(n, up) < 0.0) n = -n;
    return float2(dot(n, t1), dot(n, t2));
}

struct BakeOut
{
    float4 pos : SV_Position;
    nointerpolation uint jid : JID;
};

// terrain-0026: one quad per generation job over its tile in the atlas (none without a tile).
[shader("vertex")]
BakeOut vs_bake(uint vid : SV_VulkanVertexID, uint iid : SV_VulkanInstanceID)
{
    BakeOut o;
    o.jid = iid;
    GenJob job = jobs[iid];
    o.pos = float4(-2.0, -2.0, 0.0, 1.0);
    if (job.info.z == NO_TILE || job.info.w == 0u)
        return o;
    uint q = (0x312210u >> (4u * vid)) & 15u; // corners 0 1 2, 2 1 3
    float2 px = float2(uint2(job.info.z % TILE_COLS, job.info.z / TILE_COLS) * TILE_SIDE) + float2(q & 1u, q >> 1u) * float(TILE_SIDE);
    o.pos = float4(px.x / TILE_ATLAS * 2.0 - 1.0, 1.0 - px.y / TILE_ATLAS * 2.0, 0.0, 1.0);
    return o;
}

[shader("fragment")]
float4 fs_bake(BakeOut i) : SV_Target
{
    GenJob job = jobs[i.jid];
    uint2 org = uint2(job.info.z % TILE_COLS, job.info.z / TILE_COLS) * TILE_SIDE;
    return float4(bake_texel(job, uint2(i.pos.xy) - org) * 0.5 + 0.5, 0.0, 1.0);
}

// Parent-level surface at the 25 even vertices: (h_c, normal), shared with the odd ones.
groupshared float4 g_coarse[25];

[shader("compute")]
[numthreads(96, 1, 1)]
void cs_generate(uint3 gid: SV_GroupID, uint li: SV_GroupIndex)
{
    uint jid = gid.x + gid.y * 32768u;
    if (jid >= gp.counts.x)
        return; // whole workgroup
    GenJob job = jobs[jid];
    bool vert = li < 81u;
    int a = int(li % 9u), b = int(li / 9u);
    bool even = vert && (a & 1) == 0 && (b & 1) == 0;
    uint V = job.lattice.w;
    uint P = job.info.y;
    uint s = uint(job.page_base.z);
    uint stepw = 32u - V;
    uint step = 1u << stepw;
    float h = 0.0, dh_da = 0.0, dh_db = 0.0;
    float3 n = float3(0.0, 0.0, 1.0);
    if (vert)
    {
        if (li == 0u)
        {
            SlotInfo si;
            si.anchor = job.anchor;
            // the levels found go to selection even without a tile (no request loop)
            uint nb = job.info.z == NO_TILE ? 0u : job.info.w;
            si.misc = float4(job.misc.xyz, float(nb));
            si.lat = uint4(step, job.lattice.x, V, job.info.z);
            si.alb0 = job.alb0;
            si.alb1 = job.alb1;
            slots_w[job.info.x] = si;
            slot_meta_w[job.info.x] = uint2(asuint(job.misc.y), P | (job.info.w << 8u));
            // the cluster whose tile this job took (off screen) shades with vertex normals
            // and asks again if drawn. Cleared here, not by CPU buffer writes: 2,000 to
            // 3,000 steals a frame in a fast turn cost 6 to 7 ms of write_buffer calls.
            if (job.fine0.w > 0)
            {
                uint o = uint(job.fine0.w - 1);
                slot_meta_w[o].y = slot_meta_w[o].y & 255u;
                slots_w[o].misc.w = 0.0;
            }
        }
        // data part: Catmull-Rom over the page's cell centres
        float3 d = cr_data(job.page_base.x + a, job.page_base.y + b, s, uint(job.page_base.w), job.page_q.x, job.page_q.y);
        h = d.x;
        dh_da = d.y;
        dh_db = d.z;
        // the parent level's surface (level V - 1), for the morph
        float hc = h, dca = dh_da, dcb = dh_db;

        // refinement below data resolution: zero-mean octaves, amplitude from research 05
        if (V > P)
        {
            float finest_m = job.page_q.z;
            float cell_p = finest_m * asfloat((127u + 32u - P) << 23u); // metres per data cell
            float slope = length(d.yz) * asfloat((127u + s) << 23u) / cell_p;
            float f = clamp(slope / SLOPE_REF, 0.1, 1.0) / (1.0 + job.page_q.w * slope * slope);
            uint I = job.lattice.y + uint(a) * step;
            uint J = job.lattice.z + uint(b) * step;
            if (a > 0 && I < job.lattice.y) I = 0xffffffffu; // far face edge (2^32): one unit in
            if (b > 0 && J < job.lattice.z) J = 0xffffffffu;
            LatticePoint p;
            p.face = job.lattice.x;
            p.i = I;
            p.j = J;
            p.sub = float2(0.0, 0.0);
            float hs = 0.0, dI = 0.0, dJ = 0.0;
            float3 last = float3(0.0, 0.0, 0.0); // the finest octave: the one level V - 1 lacks
            for (uint w = 33u - V; w <= 32u - P; w++)
            {
                float lam = finest_m * asfloat((127u + w) << 23u);
                float amp = f * A0 * pow(min(lam, LAMBDA_CAP) / LAMBDA0, BETA_H) / GNOISE_RMS;
                float3 o = amp * refine_noise(p, w);
                if (w == 33u - V)
                    last = o;
                hs += o.x;
                dI += o.y;
                dJ += o.z;
            }
            h += hs;
            dh_da += dI * float(step);
            dh_db += dJ * float(step);
            hc = h - last.x;
            dca = dh_da - last.y * float(step);
            dcb = dh_db - last.z * float(step);
        }
        else if (even && job.cpage_base.w >= 0)
        {
            // V is a data level: the parent level samples the level V - 1 page
            float3 c = cr_data(job.cpage_base.x + a, job.cpage_base.y + b, uint(job.cpage_base.z), uint(job.cpage_base.w), job.cpage_q.x, job.cpage_q.y);
            hc = c.x;
            dca = c.y;
            dcb = c.z;
        }

        // normals from analytic height derivatives and rel_offset tangents
        int di = (a - 4) * int(step);
        int dj = (b - 4) * int(step);
        float hstep = 0.5 * float(step);
        float3 ea = rel_offset(job.anchor, di, dj, float2(hstep, 0.0), 0.0) - rel_offset(job.anchor, di, dj, float2(-hstep, 0.0), 0.0);
        float3 eb = rel_offset(job.anchor, di, dj, float2(0.0, hstep), 0.0) - rel_offset(job.anchor, di, dj, float2(0.0, -hstep), 0.0);
        float3 up = normalize(cross(ea, eb));
        n = normalize(cross(ea + dh_da * up, eb + dh_db * up));
        if (even)
            g_coarse[(b >> 1) * 5 + (a >> 1)] = float4(hc, normalize(cross(ea + dca * up, eb + dcb * up)));
    }
    GroupMemoryBarrierWithGroupSync();
    if (!vert)
        return;
    // odd vertices lie on the parent's triangle edges (diagonal (i, j)-(i+1, j+1),
    // as in cluster_indices): the parent's surface there is the mean of the two ends
    float4 c;
    if (even)
        c = g_coarse[(b >> 1) * 5 + (a >> 1)];
    else
    {
        int2 e0 = int2(a & ~1, b & ~1);
        int2 e1 = int2(a + (a & 1), b + (b & 1));
        float4 c0 = g_coarse[e0.y / 2 * 5 + e0.x / 2];
        float4 c1 = g_coarse[e1.y / 2 * 5 + e1.x / 2];
        c = float4(0.5 * (c0.x + c1.x), normalize(c0.yzw + c1.yzw));
    }
    uint dh16 = f16_bits(c.x - h);
    uint o = (job.info.x * 81u + li) * 3u;
    verts[o] = asuint(h);
    verts[o + 1u] = oct12(n) | ((dh16 & 0xffu) << 24u);
    verts[o + 2u] = oct12(c.yzw) | ((dh16 >> 8u) << 24u);
}

// ---------------------------------------------------------------- drawing

struct DrawUniforms
{
    float4x4 view_proj; // camera-relative ECEF axes -> clip (reversed-Z infinite)
    float4 face[18];    // face frames F (ECEF = F (1, u, v)), 3 columns per face
    float4 sun;         // (direction to the sun, ECEF; intensity)
    float4 sky;         // (rgb of sky light and haze, ambient strength)
    float4 haze;        // (sigma0 per metre at sea level, scale height m, camera height m, |camera| in ECEF m)
    float4 tint;        // (0 data colours, 1 level debug colours, 2 normals; skirt depth scale; 1 = vertex normals only (terrain-0026); shading cell target px (terrain-0026))
    float4 morph;       // (px per radian / target px, S0, S1, 1 = morph on)
    float4 eye;         // selection camera minus projection camera (ECEF m; 0 except metrics); w: projection camera's distance from the planet's centre (m)
    float4 up;          // selection up (ECEF radial) and local stand-in clearance (m)
    float4 bed[2];      // relative ECEF to local displacement UV
    int4 cam_units;     // projection camera ECEF, 2^-8 m units (floor); w: slope_cover (ADR 0104) 0 off, 1 on, 2 on and skipping
    float4 cam_sub;     // and its fraction; w: radians per pixel
    float4 drain[3];    // drainage window (drainage.rs `Placed`): see drain_uv
    float4x4 inv_view_proj; // clip -> camera-relative ECEF axes
};

[[vk::binding(7, 0)]] Texture2D<float4> snow_bed;
[[vk::binding(0, 0)]] ConstantBuffer<DrawUniforms> du;
[[vk::binding(1, 0)]] StructuredBuffer<SlotInfo> slots;
[[vk::binding(2, 0)]] StructuredBuffer<float4> instances; // (anchor - camera in ECEF, slot as bits)
// terrain-0020: set on stand-in tiles within 50 m of the eye (select.slang emit_draw)
static const uint FALLBACK_BIT = 0x80000000u;
[[vk::binding(3, 0)]] StructuredBuffer<uint> rverts;
[[vk::binding(4, 0)]] Texture2D<float4> albedo_atlas; // Rgba8UnormSrgb: rgb linear albedo, a land coverage
[[vk::binding(5, 0)]] SamplerState albedo_sampler;
[[vk::binding(6, 0)]] Texture2D<float4> ntiles; // terrain-0026: normal tiles (cs_generate binding 6)
// Shading cell target (du.tint.w): a level is used once its cells are at least this many
// pixels wide (footprint prefilter, ADR 0010; the pyramid levels are area means, so
// blending them by footprint keeps the mean, rule 4).

struct VsOut
{
    float4 pos : SV_Position;
    float3 rel : REL;
    float3 n : NRM;
    float3 up : UP;
    float h_ortho : HORTHO;
    float h_abs : HABS;
    nointerpolation uint level : LEVEL;
    float4 auv : AUV;   // albedo atlas texel coordinates at level V + 2 (xy) and V + 1 (zw)
    float morph : MORPH; // CDLOD morph factor: blends the two albedo levels like the geometry
    nointerpolation float2 ahave : AHAVE; // which albedo levels are present
    float2 lc : LCOORD;   // terrain-0026: position in the cluster, level-V cells (0..8)
    nointerpolation float3 t1 : TANA; // terrain-0026: the normal tile's frame (ECEF), tile
    nointerpolation float3 t2 : TANB; //   texel origin and levels baked (0: no tile)
    nointerpolation float3 tile : TILE;
};

float3 to_ecef(uint face, float3 l)
{
    return du.face[face * 3u].xyz * l.x + du.face[face * 3u + 1u].xyz * l.y + du.face[face * 3u + 2u].xyz * l.z;
}

// Edge vertex k (0..31) of the 9 x 9 grid, counter-clockwise from (0, 0).
uint2 edge_vertex(uint k)
{
    if (k < 8u) return uint2(k, 0u);
    if (k < 16u) return uint2(8u, k - 8u);
    if (k < 24u) return uint2(8u - (k - 16u), 8u);
    return uint2(0u, 8u - (k - 24u));
}

// planet_shape.slang's du_axis and constants (module-internal there; keep in step).
static const float E2 = 0.00669437999014132;
static const float SEMI_MAJOR = 6378137.0;
float du_axis_t(float x0, float dx)
{
    float x = x0 + dx;
    if ((x >= 0.0) == (x0 >= 0.0))
        return (4.0 / 3.0) * dx * (1.0 + abs(x) + abs(x0));
    return (4.0 / 3.0) * (dx + x * abs(x) - x0 * abs(x0));
}

// planet_shape's rel_offset at (dI, dJ) split into base and height direction,
// rel_offset(h) = lb + lh h (face-local axes: the generation anchor's basis is the
// face frame). Same algebra as planet_shape.slang rel_offset (keep in step).
void rel_offset_lin(AnchorGpu a, int dI, int dJ, out float3 lb, out float3 lh)
{
    float dx = float(dI) * 2.3283064365386963e-10;
    float dy = float(dJ) * 2.3283064365386963e-10;
    float x0 = a.xy0.x, y0 = a.xy0.y, u0 = a.xy0.z, v0 = a.xy0.w;
    float3 zrow = a.zrow.xyz;
    float z0 = a.zrow.w, r0 = a.misc.x, h_ref = a.misc.y, sw0 = a.misc.z;
    float du_ = du_axis_t(x0, dx);
    float dv_ = du_axis_t(y0, dy);
    float3 c0 = float3(1.0, u0, v0);
    float3 dc = float3(0.0, du_, dv_);
    float delta = du_ * (2.0 * u0 + du_) + dv_ * (2.0 * v0 + dv_);
    float r = sqrt(r0 * r0 + delta);
    float k = -delta / (r * r0 * (r + r0));
    float3 dn = dc / r + c0 * k;
    float3 n0 = c0 / r0;
    float dz = dot(zrow, dn);
    float dw = -E2 * dz * (2.0 * z0 + dz);
    float sw = sqrt(sw0 * sw0 + dw);
    float dg = -(dw / (sw + sw0)) / (sw * sw0);
    float g = 1.0 / sw;
    float3 dir = dn * g + n0 * dg;
    float3 dp = (dir - zrow * (E2 * dot(zrow, dir))) * SEMI_MAJOR;
    float3 b = dp + dn * h_ref;
    float3 hv = dn + n0;
    lb = a.m[0].xyz * b.x + a.m[1].xyz * b.y + a.m[2].xyz * b.z;
    lh = a.m[0].xyz * hv.x + a.m[1].xyz * hv.y + a.m[2].xyz * hv.z;
}

// Edge length (m) of a level-`level` cell at face coordinates (x, y) = (s, t) - 1/2:
// the longer lattice direction, closed form (src/morph.rs `cell_len`).
float cell_len(float x, float y, uint level)
{
    float u = (4.0 / 3.0) * (x + x * abs(x));
    float v = (4.0 / 3.0) * (y + y * abs(y));
    float r2 = 1.0 + u * u + v * v;
    float fi = (4.0 / 3.0) * (1.0 + 2.0 * abs(x)) * sqrt(1.0 + v * v);
    float fj = (4.0 / 3.0) * (1.0 + 2.0 * abs(y)) * sqrt(1.0 + u * u);
    return 6371000.0 * max(fi, fj) / r2 * asfloat((127u - level) << 23u);
}

[shader("vertex")]
VsOut vs_main(uint vid : SV_VulkanVertexID, uint iid : SV_VulkanInstanceID)
{
    float4 inst = instances[iid];
    uint slot = asuint(inst.w) & ~FALLBACK_BIT;
    bool fallback = (asuint(inst.w) & FALLBACK_BIT) != 0u;
    SlotInfo si = slots[slot];
    uint2 ab;
    float lower = 0.0;
    if (vid < 81u) ab = uint2(vid % 9u, vid / 9u);
    else { ab = edge_vertex(vid - 81u); lower = si.misc.x * du.tint.y; }
    uint o = (slot * 81u + ab.y * 9u + ab.x) * 3u;
    float h = asfloat(rverts[o]);
    uint w1 = rverts[o + 1u], w2 = rverts[o + 2u];
    float dh = f16_value((w1 >> 24u) | ((w2 >> 24u) << 8u));
    float3 n = oct12_decode(w1 & 0xffffffu);
    float3 nc = oct12_decode(w2 & 0xffffffu);
    int step = int(si.lat.x);
    uint face = si.lat.y;
    int di = (int(ab.x) - 4) * step, dj = (int(ab.y) - 4) * step;
    float3 lb, lh;
    rel_offset_lin(si.anchor, di, dj, lb, lh);
    float morph = 0.0;
    if (du.morph.w > 0.5)
    {
        // distance to the selection camera; the parent level's split distance here
        float d = length(to_ecef(face, lb + lh * h) + inst.xyz);
        float x = si.anchor.xy0.x + float(di) * 2.3283064365386963e-10;
        float y = si.anchor.xy0.y + float(dj) * 2.3283064365386963e-10;
        float d1 = cell_len(x, y, si.lat.z - 1u) * du.morph.x;
        float m = saturate((d / d1 - du.morph.y) / (du.morph.z - du.morph.y));
        h += m * dh;
        morph = m;
        n = normalize(lerp(n, nc, m));
    }
    h -= lower;
    VsOut vo;
    vo.morph = morph;
    vo.auv = float4(si.alb0.xy + float2(ab) * si.alb0.z, si.alb1.xy + float2(ab) * si.alb1.z);
    vo.ahave = float2(si.alb0.w, si.alb1.w);
    vo.rel = to_ecef(face, lb + lh * h) + inst.xyz;
    if (fallback && (si.lat.z < 22u || dot(vo.rel,vo.rel) < 4.))
    {
        // terrain-0020: a tile standing in near the eye (for missing children, or made
        // from coarser data than exists) may lie above the eye: its mean includes higher
        // ground kilometres away. Seen from below it is a ceiling and its skirts are walls.
        // Only relax the cap for close ground. Raising distant fallback
        // vertices to a crouched eye can cut a rectangle into the horizon.
        float vh = dot(vo.rel, du.up.xyz);
        float clearance = si.lat.z < 22u ? .5 : du.up.w;
        if (vh > -clearance)
            vo.rel -= (vh + clearance) * du.up.xyz;
    }
    if (du.bed[0].w > 0. && dot(vo.rel,vo.rel) < 100.)
    {
        float4 p = float4(vo.rel,1.);
        float2 uv = float2(dot(du.bed[0],p),dot(du.bed[1],p));
        float fade = 1.-smoothstep(4.,6.,length(vo.rel));
        vo.rel += du.up.xyz * (snow_bed.SampleLevel(albedo_sampler,uv,0.).r * fade);
    }
    vo.pos = mul(du.view_proj, float4(vo.rel + du.eye.xyz, 1.0));
    vo.n = to_ecef(face, n);
    vo.up = to_ecef(face, normalize(float3(1.0, si.anchor.xy0.z, si.anchor.xy0.w)));
    vo.lc = float2(ab);
    float3 ft1, ft2;
    tile_frame(si.anchor, ft1, ft2);
    vo.t1 = to_ecef(face, ft1);
    vo.t2 = to_ecef(face, ft2);
    uint tile = si.lat.w;
    vo.tile = float3(float2(tile % TILE_COLS, tile / TILE_COLS) * float(TILE_SIDE), si.misc.w);
    vo.h_abs = si.misc.y + h;
    vo.h_ortho = vo.h_abs - si.misc.z;
    vo.level = si.lat.z;
    return vo;
}

struct FsOut
{
    float4 color : SV_Target0;
    // terrain.normal (terrain-0025, Rgb10a2Unorm): 0.5 + 0.5 x the shading normal `color`
    // was lit with (ECEF, unit), w = 1; sky keeps the clear (0, 0, 0, 0)
    float4 normal : SV_Target1;
    // For terrain.slope_cover (ADR 0104): sqrt of the measured colour and its land coverage (0 = no
    // cover here).
    float4 land : SV_Target2;
};

// terrain-0026: the data surface's normal at level V + k (k = 1, 2) from the cluster's
// normal tile (bilinear).
float3 tile_normal(VsOut i, float2 t)
{
    float2 c = t * 2.0 - 1.0;
    float3 up = cross(i.t1, i.t2);
    return normalize(c.x * i.t1 + c.y * i.t2 + sqrt(saturate(1.0 - dot(c, c))) * up);
}

// terrain-0026: the shading normal. The vertex normal (level V) blended by footprint with
// the data surface at levels V + 1 and V + 2 from the cluster's normal tile: level V + k
// counts once its cells are FINE_PX pixels wide (prefilter, ADR 0010). V + 2 is one
// bilinear fetch; V + 1 the mean of four fetches half a texel around it (a 1-2-1 tent over
// the V + 2 lattice, two V + 2 cells wide: a V + 1 cell, the pyramid's area mean).
float3 shading_normal(VsOut i)
{
    float3 nv = normalize(i.n);
    // footprint in level-V cells (the larger of the pixel's two steps)
    float fp = max(length(ddx(i.lc)), length(ddy(i.lc)));
    float k = clamp(-log2(max(du.tint.w * fp, 1e-9)), 0.0, 2.0);
    if (du.tint.z > 0.5 || k <= 0.0 || i.tile.z < 0.5)
        return nv;
    float2 x = i.tile.xy + i.lc * 4.0 + 0.5; // atlas texels; the tile spans [0.5, 32.5] + origin
    float2 lo = i.tile.xy + 0.5, hi = i.tile.xy + float(TILE_SIDE) - 0.5;
    float2 t1 = 0.0;
    for (uint q = 0u; q < 4u; q++)
    {
        float2 o = float2(float(q & 1u), float(q >> 1u)) - 0.5;
        t1 += ntiles.SampleLevel(albedo_sampler, clamp(x + o, lo, hi) / TILE_ATLAS, 0.0).xy;
    }
    float3 n1 = tile_normal(i, 0.25 * t1);
    float3 n = normalize(lerp(nv, n1, saturate(k)));
    if (k > 1.0)
        n = normalize(lerp(n1, tile_normal(i, ntiles.SampleLevel(albedo_sampler, x / TILE_ATLAS, 0.0).xy), k - 1.0));
    return n;
}

[shader("fragment")]
FsOut fs_main(VsOut i)
{
    FsOut o;
    float3 n = shading_normal(i);
    if (i.h_ortho < 0.0)
        n = normalize(lerp(sea_up(i), n, land_cover(i))); // the sea surface, not the sea bed
    o.color = fs_color(i, n, o.land);
    o.normal = float4(n * 0.5 + 0.5, 1.0);
    return o;
}

// Measured land coverage of the pixel (albedo alpha); 0 where the pages have none.
float land_cover(VsOut i)
{
    if (i.ahave.x < 0.5)
        return 0.0;
    float w, hh;
    albedo_atlas.GetDimensions(w, hh);
    float2 inv = float2(1.0 / w, 1.0 / hh);
    float a = albedo_atlas.SampleLevel(albedo_sampler, i.auv.xy * inv, 0.0).a;
    return i.ahave.y > 0.5 ? lerp(a, albedo_atlas.SampleLevel(albedo_sampler, i.auv.zw * inv, 0.0).a, saturate(i.morph)) : a;
}

// The vertical at the pixel (i.up is one value per cluster, up to 1,000 km across).
float3 sea_up(VsOut i)
{
    return normalize(du.up.xyz * du.haze.w + i.rel);
}

// Smooth noise in [-1, 1] on the integer lattice of p (planet-fixed: p is ECEF / wavelength).
float sea_noise(float3 p)
{
    int3 c = int3(floor(p));
    float3 f = p - float3(c);
    f = f * f * (3.0 - 2.0 * f);
    float r = 0.0;
    for (uint k = 0u; k < 8u; ++k)
    {
        uint3 o = uint3(k & 1u, (k >> 1u) & 1u, k >> 2u);
        uint3 q = uint3(c) + o;
        uint h = (q.x * 73856093u) ^ (q.y * 19349663u) ^ (q.z * 83492791u);
        h = (h ^ (h >> 15u)) * 747796405u;
        h = (h ^ (h >> 13u)) * 2891336453u;
        float3 w = lerp(1.0 - f, f, float3(o));
        r += w.x * w.y * w.z * (float(h >> 16u) / 32767.5 - 1.0);
    }
    return r;
}

// ocean-0009: sun glint of a wind-roughened sea, as a factor on the sun term (pi x BRDF x
// cos): Cox and Munk (1954) isotropic slopes, Fresnel reflection of sea water. The wind
// (median 8 m/s) varies over 900 to 80 km, so calm streaks and rough patches break the disc up.
float sea_glint(float3 up, float3 sun, float3 v)
{
    float cv = dot(up, v);
    if (cv <= 0.0 || dot(up, sun) <= 0.0)
        return 0.0;
    float3 h = normalize(sun + v);
    float cb2 = max(dot(h, up) * dot(h, up), 1e-4);
    float3 p = up * 6371.0; // km
    float wind = 8.0 * exp2(1.1 * sea_noise(p / 900.0) + 0.7 * sea_noise(p / 270.0) + 0.45 * sea_noise(p / 80.0));
    float s2 = 0.003 + 0.00512 * min(wind, 20.0);
    float fr = 0.021 + 0.979 * pow(1.0 - saturate(dot(h, v)), 5.0);
    return fr * exp(-(1.0 - cb2) / (cb2 * s2)) / (4.0 * s2 * max(cv, 0.1) * cb2 * cb2);
}

float3 sun_and_sky(float3 n, float3 up)
{
    float ndl = max(dot(n, normalize(du.sun.xyz)), 0.0);
    return du.sun.w * float3(1.0, 0.96, 0.90) * ndl + du.sky.w * du.sky.rgb * (0.6 + 0.4 * dot(n, up));
}

float4 fs_color(VsOut i, float3 n, out float4 land)
{
    land = float4(0.0, 0.0, 0.0, 0.0);
    if (du.tint.x > 1.5)
        return float4(n * 0.5 + 0.5, 1.0); // metrics: normals (sRGB target: decode on read)
    float3 up = normalize(i.up);
    float slope = 1.0 - dot(n, up);
    // Neutral albedo: no materials or ecology layer yet. Warm on gentle ground,
    // grey on steep ground, so slope reads but nothing pretends to be vegetation.
    float3 albedo = lerp(float3(0.30, 0.27, 0.20), float3(0.30, 0.30, 0.29), smoothstep(0.12, 0.45, slope));
    if (i.h_ortho < 0.0)
        albedo = float3(0.006, 0.017, 0.040); // stand-in for the ocean layer: clear open water and 2% of the sky
    // Measured land albedo (terrain-0011): two pyramid levels blended by the morph factor,
    // over the stand-in where the pages have no land (alpha = coverage).
    if (i.ahave.x > 0.5)
    {
        float w, hh;
        albedo_atlas.GetDimensions(w, hh);
        float2 inv = float2(1.0 / w, 1.0 / hh);
        float4 a = albedo_atlas.SampleLevel(albedo_sampler, i.auv.xy * inv, 0.0);
        if (i.ahave.y > 0.5)
            a = lerp(a, albedo_atlas.SampleLevel(albedo_sampler, i.auv.zw * inv, 0.0), saturate(i.morph));
        float3 rho = bands_to_rgb(a.rgb);
        if (du.cam_units.w != 0 && du.tint.x < 0.5)
            land = float4(sqrt(rho), a.a);
        albedo = lerp(albedo, rho, a.a);
    }
    if (du.tint.x > 0.5)
    {
        uint l = i.level;
        albedo = 0.25 + 0.2 * float3(float(l % 3u), float((l / 3u) % 3u), float((l / 9u) % 3u));
    }
    float3 lit = albedo * sun_and_sky(n, up);
    if (i.h_ortho < 0.0)
        lit += du.sun.w * float3(1.0, 0.96, 0.90) * sea_glint(sea_up(i), normalize(du.sun.xyz), normalize(-i.rel)) * (1.0 - land_cover(i));
    // Haze: optical depth of an exponential atmosphere between camera and point.
    float d = length(i.rel);
    float H = du.haze.y;
    float hc = du.haze.z, hp = i.h_ortho;
    float dh = hc - hp;
    float col = (abs(dh) > 1.0) ? H * (exp(-min(hp, hc) / H) - exp(-max(hp, hc) / H)) / abs(dh) : exp(-hc / H);
    float tau = du.haze.x * d * col;
    float k = exp(-tau);
    return float4(lit * k + du.sky.rgb * (1.0 - k), 1.0);
}

// ---- terrain.slope_cover (ADR 0104) ----
// The slope cover, once per visible pixel: triangles of about 4 px shade every pixel several times
// in the forward pass, and the cover's noise is too dear for that. Blended over terrain.color.
[[vk::binding(1, 0)]] Texture2D<float4> c_land;
[[vk::binding(2, 0)]] Texture2D<float4> drainage; // drainage.rs: log2 area / 16, relief, downhill (east, north); the hillside mask below
[[vk::binding(3, 0)]] Texture2D<float4> c_normal;
[[vk::binding(4, 0)]] Texture2D<float> c_depth;
[[vk::binding(5, 0)]] SamplerState c_linear;

[shader("vertex")]
float4 vs_cover(uint v : SV_VulkanVertexID) : SV_Position
{
    return float4(float(v & 1u) * 4.0 - 1.0, float(v >> 1u) * 4.0 - 1.0, 0.5, 1.0);
}

// Coordinates in the drainage window of the point `rel` from the camera (outside 0..1: none).
// The window is laid out by the ellipsoid's normal, (x, y, k z) with k = 1 + e2 at height 0 and a
// little less above. Everything is a difference from the camera's own coordinates, so f32 keeps
// millimetres. drain[0]: camera's (x, y, k z) along the face axis, its u, v, and the face (-1 none);
// [1]: its window coordinates, cells per face over N; [2]: k at the camera, d(k z)/dh.
float2 drain_uv(float3 rel)
{
    int f = int(du.drain[0].w);
    if (f < 0)
        return float2(-9.0, -9.0);
    float3 up = du.up.xyz;
    float dh = dot(rel, up) + dot(rel - up * dot(rel, up), rel) / 12742000.0;
    float3 d = float3(rel.xy, du.drain[2].x * rel.z + du.drain[2].y * dh);
    float3 l = float3(dot(du.face[f * 3].xyz, d), dot(du.face[f * 3 + 1].xyz, d), dot(du.face[f * 3 + 2].xyz, d));
    float len = du.drain[0].x + l.x;
    float2 uv0 = du.drain[0].yz;
    float2 duv = (l.yz - uv0 * l.x) / len;
    float2 uv = uv0 + duv;
    if (len <= 0.0 || max(abs(uv.x), abs(uv.y)) > 1.0)
        return float2(-9.0, -9.0);
    // inverse of u = 4/3 (x + x |x|), x = s - 1/2
    float2 q0 = sqrt(1.0 + 3.0 * abs(uv0)), q = sqrt(1.0 + 3.0 * abs(uv));
    float2 far = 0.5 * (sign(uv) * (q - 1.0) - sign(uv0) * (q0 - 1.0));
    float2 dx = 1.5 * duv / (q + q0);
    dx = float2(uv.x * uv0.x < 0.0 ? far.x : dx.x, uv.y * uv0.y < 0.0 ? far.y : dx.y);
    return du.drain[1].xy + dx * du.drain[1].z;
}

[shader("fragment")]
float4 fs_cover(float4 pos : SV_Position) : SV_Target0
{
    int3 px = int3(int2(pos.xy), 0);
    float4 land = c_land.Load(px);
    float3 n = normalize(c_normal.Load(px).xyz * 2.0 - 1.0 + 1e-6);
    uint w, h;
    c_land.GetDimensions(w, h);
    float2 ndc = float2(pos.x / float(w) * 2.0 - 1.0, 1.0 - pos.y / float(h) * 2.0);
    float4 q = mul(du.inv_view_proj, float4(ndc, max(c_depth.Load(px), 1e-9), 1.0));
    float3 rel = q.xyz / q.w;
    float3 up = normalize(du.up.xyz * du.eye.w + rel); // from the planet's centre, so it holds from orbit too
    float a = land.a * slope_weight(dot(n, up));
    if (a <= 0.0)
        discard;
    float2 duv = drain_uv(rel);
    float2 e = 0.5 - abs(duv - 0.5);
    float in_window = smoothstep(0.0, 0.1, min(e.x, e.y));
    float2 wuv = duv * float2(1.0, 0.5); // the upper square; the hillside mask lies below it
    // banks and ditches on the valley floor are steep too, but no mountain slope
    a *= lerp(1.0, drainage.SampleLevel(c_linear, wuv + float2(0.0, 0.5), 0.0).r, in_window);
    if (a <= 0.0)
        discard;
    // metres per pixel: across, and along the ground where it leans away. Grazing views keep detail
    // down to 0.4 of the long axis, the temporal pass resolves the rest.
    float d = length(rel);
    float across = d * du.cam_sub.w;
    float foot = across * max(1.0, 0.4 * d / max(abs(dot(n, rel)), 0.02 * d));
    float3 rho = land.rgb * land.rgb;
    bool skip = du.cam_units.w == 2;
    if (skip && foot >= CLOSED_FLAT_M && cover_closed(rho) >= 1.0)
        discard;
    float4 dr = lerp(float4(0.0, 0.5, 0.5, 0.5), drainage.SampleLevel(c_linear, wuv, 0.0), in_window);
    float3 c = slope_cover(rho, float4(dr.xy, dr.zw * 2.0 - 1.0), rel, du.cam_units.xyz, du.cam_sub.xyz, n, up, normalize(du.sun.xyz), foot, skip);
    return float4(c * sun_and_sky(n, up), a);
}
