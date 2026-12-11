// terrain layer shaders (terrain-0002 cube-sphere clusters, terrain-0005 data heights).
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
// Output per vertex: 8 bytes (h_rel as f32, normal as octahedral snorm16 x 2 in the
// face-local cube axes (1, u, v)).
//
// vs_main / fs_main: forward debug shading (no materials layer yet): vertex position
// from rel_offset relative to the cluster anchor, rotated by the face frame into ECEF
// axes and offset by the anchor-minus-camera vector (f64 on the CPU), so no absolute
// f32 position is ever formed. Skirts (32 extra vertices per cluster, lowered by a
// per-cluster depth) hide cracks between levels until CDLOD morphing (terrain-0004).

#include "procgen.slang"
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
    float4 page_q;    // (offset - h_ref, scale, finest-unit length m, 0)
    uint4 lattice;    // (face, I of vertex 0, J of vertex 0, V)
    uint4 info;       // (output slot, P, 0, 0)
    float4 misc;      // slot record: (skirt depth m, h_ref, geoid N at the anchor, 0)
};

struct SlotInfo
{
    AnchorGpu anchor; // face-local basis, h_ref
    float4 misc;      // (skirt depth m, h_ref, geoid N at the anchor, 0)
    uint4 lat;        // (step in finest units, face, V, 0)
};

struct GenParams
{
    uint4 ls;     // procgen LayerSeed state (3-word keys) of the terrain layer
    uint4 counts; // (jobs, 0, 0, 0)
};

[[vk::binding(0, 0)]] StructuredBuffer<GenJob> jobs;
[[vk::binding(1, 0)]] StructuredBuffer<uint> pages;
[[vk::binding(2, 0)]] RWStructuredBuffer<uint2> verts;
[[vk::binding(3, 0)]] ConstantBuffer<GenParams> gp;
[[vk::binding(4, 0)]] RWStructuredBuffer<SlotInfo> slots_w;  // per-slot record read by the draw pass
[[vk::binding(5, 0)]] RWStructuredBuffer<uint2> slot_meta_w; // (h_ref bits, page level) for GPU selection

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

uint oct_encode(float3 n)
{
    n /= (abs(n.x) + abs(n.y) + abs(n.z));
    float2 e = n.xy;
    if (n.z < 0.0)
    {
        float2 s = float2(e.x >= 0.0 ? 1.0 : -1.0, e.y >= 0.0 ? 1.0 : -1.0);
        e = (1.0 - abs(n.yx)) * s;
    }
    int2 q = int2(round(clamp(e, -1.0, 1.0) * 32767.0));
    return (uint(q.x) & 0xffffu) | (uint(q.y) << 16u);
}

float3 oct_decode(uint p)
{
    float2 e = float2(float(int(p << 16u) >> 16), float(int(p) >> 16)) / 32767.0;
    float3 n = float3(e.x, e.y, 1.0 - abs(e.x) - abs(e.y));
    if (n.z < 0.0)
    {
        float2 s = float2(n.x >= 0.0 ? 1.0 : -1.0, n.y >= 0.0 ? 1.0 : -1.0);
        n.xy = (1.0 - abs(n.yx)) * s;
    }
    return normalize(n);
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

[shader("compute")]
[numthreads(96, 1, 1)]
void cs_generate(uint3 gid: SV_GroupID, uint li: SV_GroupIndex)
{
    uint jid = gid.x + gid.y * 32768u;
    if (jid >= gp.counts.x || li >= 81u)
        return;
    GenJob job = jobs[jid];
    if (li == 0u)
    {
        SlotInfo si;
        si.anchor = job.anchor;
        si.misc = job.misc;
        si.lat = uint4(1u << (32u - job.lattice.w), job.lattice.x, job.lattice.w, 0u);
        slots_w[job.info.x] = si;
        slot_meta_w[job.info.x] = uint2(asuint(job.misc.y), job.info.y);
    }
    int a = int(li % 9u), b = int(li / 9u);
    uint V = job.lattice.w;
    uint P = job.info.y;
    uint s = uint(job.page_base.z);
    uint slot = uint(job.page_base.w);
    uint stepw = 32u - V;
    uint step = 1u << stepw;

    // data part: Catmull-Rom over the page's cell centres (q units)
    int x0, y0;
    float tx, ty;
    split_coord(job.page_base.x + a, s, x0, tx);
    split_coord(job.page_base.y + b, s, y0, ty);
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
    float scale = job.page_q.y;
    float h = job.page_q.x + scale * hq;
    float inv_s = asfloat((127u - s) << 23u); // 2^-s: data cells per vertex cell
    float dh_da = scale * dqx * inv_s;
    float dh_db = scale * dqy * inv_s;

    // refinement below data resolution: zero-mean octaves, amplitude from research 05
    if (V > P)
    {
        float finest_m = job.page_q.z;
        float cell_p = finest_m * asfloat((127u + 32u - P) << 23u); // metres per data cell
        float slope = length(float2(dqx, dqy)) * scale / cell_p;
        float f = clamp(slope / SLOPE_REF, 0.1, 1.0);
        uint I = job.lattice.y + uint(a) * step;
        uint J = job.lattice.z + uint(b) * step;
        if (a > 0 && I < job.lattice.y) I = 0xffffffffu; // far face edge (2^32): one unit in
        if (b > 0 && J < job.lattice.z) J = 0xffffffffu;
        LatticePoint p;
        p.face = job.lattice.x;
        p.i = I;
        p.j = J;
        p.sub = float2(0.0, 0.0);
        float dI = 0.0, dJ = 0.0;
        for (uint w = 33u - V; w <= 32u - P; w++)
        {
            float lam = finest_m * asfloat((127u + w) << 23u);
            float amp = f * A0 * pow(min(lam, LAMBDA_CAP) / LAMBDA0, BETA_H) / GNOISE_RMS;
            float3 n = refine_noise(p, w);
            h += amp * n.x;
            dI += amp * n.y;
            dJ += amp * n.z;
        }
        dh_da += dI * float(step);
        dh_db += dJ * float(step);
    }

    // normal from analytic height derivatives and rel_offset tangents
    int di = (a - 4) * int(step);
    int dj = (b - 4) * int(step);
    float hs = 0.5 * float(step);
    float3 ea = rel_offset(job.anchor, di, dj, float2(hs, 0.0), 0.0) - rel_offset(job.anchor, di, dj, float2(-hs, 0.0), 0.0);
    float3 eb = rel_offset(job.anchor, di, dj, float2(0.0, hs), 0.0) - rel_offset(job.anchor, di, dj, float2(0.0, -hs), 0.0);
    float3 up = normalize(cross(ea, eb));
    float3 n = normalize(cross(ea + dh_da * up, eb + dh_db * up));
    verts[job.info.x * 81u + li] = uint2(asuint(h), oct_encode(n));
}

// ---------------------------------------------------------------- drawing

struct DrawUniforms
{
    float4x4 view_proj; // camera-relative ECEF axes -> clip (reversed-Z infinite)
    float4 face[18];    // face frames F (ECEF = F (1, u, v)), 3 columns per face
    float4 sun;         // (direction to the sun, ECEF; intensity)
    float4 sky;         // (rgb of sky light and haze, ambient strength)
    float4 haze;        // (sigma0 per metre at sea level, scale height m, camera height m, 0)
    float4 tint;        // (0 = data colours, 1 = level debug colours, 0, 0)
};

[[vk::binding(0, 0)]] ConstantBuffer<DrawUniforms> du;
[[vk::binding(1, 0)]] StructuredBuffer<SlotInfo> slots;
[[vk::binding(2, 0)]] StructuredBuffer<float4> instances; // (anchor - camera in ECEF, slot as bits)
[[vk::binding(3, 0)]] StructuredBuffer<uint2> rverts;

struct VsOut
{
    float4 pos : SV_Position;
    float3 rel : REL;
    float3 n : NRM;
    float3 up : UP;
    float h_ortho : HORTHO;
    float h_abs : HABS;
    nointerpolation uint level : LEVEL;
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

[shader("vertex")]
VsOut vs_main(uint vid : SV_VulkanVertexID, uint iid : SV_VulkanInstanceID)
{
    float4 inst = instances[iid];
    uint slot = asuint(inst.w);
    SlotInfo si = slots[slot];
    uint2 ab;
    float lower = 0.0;
    if (vid < 81u) ab = uint2(vid % 9u, vid / 9u);
    else { ab = edge_vertex(vid - 81u); lower = si.misc.x; }
    uint2 v = rverts[slot * 81u + ab.y * 9u + ab.x];
    float h = asfloat(v.x) - lower;
    int step = int(si.lat.x);
    float3 l = rel_offset(si.anchor, (int(ab.x) - 4) * step, (int(ab.y) - 4) * step, float2(0.0, 0.0), h);
    uint face = si.lat.y;
    VsOut o;
    o.rel = to_ecef(face, l) + inst.xyz;
    o.pos = mul(du.view_proj, float4(o.rel, 1.0));
    o.n = to_ecef(face, oct_decode(v.y));
    o.up = to_ecef(face, normalize(float3(1.0, si.anchor.xy0.z, si.anchor.xy0.w)));
    o.h_abs = si.misc.y + h;
    o.h_ortho = o.h_abs - si.misc.z;
    o.level = si.lat.z;
    return o;
}

[shader("fragment")]
float4 fs_main(VsOut i) : SV_Target
{
    float3 n = normalize(i.n);
    float3 up = normalize(i.up);
    float slope = 1.0 - dot(n, up);
    // Neutral albedo: no materials or ecology layer yet. Warm on gentle ground,
    // grey on steep ground, so slope reads but nothing pretends to be vegetation.
    float3 albedo = lerp(float3(0.30, 0.27, 0.20), float3(0.30, 0.30, 0.29), smoothstep(0.12, 0.45, slope));
    if (i.h_ortho < 0.0)
        albedo = float3(0.015, 0.035, 0.07); // stand-in for the ocean layer: terrain below the geoid
    if (du.tint.x > 0.5)
    {
        uint l = i.level;
        albedo = 0.25 + 0.2 * float3(float(l % 3u), float((l / 3u) % 3u), float((l / 9u) % 3u));
    }
    float3 sun = normalize(du.sun.xyz);
    float ndl = max(dot(n, sun), 0.0);
    float3 lit = albedo * (du.sun.w * float3(1.0, 0.96, 0.90) * ndl + du.sky.w * du.sky.rgb * (0.6 + 0.4 * dot(n, up)));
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
