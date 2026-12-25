// clouds.shadow (clouds-0016, ADR 0037): the sun-transmittance map `clouds.sun_transmittance`.
// Two raster passes per frame over the rows planned this frame (src/shadow.rs; raster because
// R16Float is not a storage format): the optical depth in shares, then their sum. A texel is a line
// parallel to the sun direction; the fragment marches the cloud density (cloud_field.slang, the
// same function the bake evaluates) along it between the heights of the column's cloud layers
// and stores exp(-tau). Every receiver on that line below cloud base sees this transmittance.
// Texels on the map's border store 1, so the clamped sampler gives "no cloud" outside it.

#include "cloud_field.slang"

struct ShadowFrame
{
    float4 o0;    // xyz: a point on the line of texel (0, 0), camera-relative; w: footprint (m)
    float4 du;    // xyz: step between texel columns; w: rc (sphere radius at the camera: R + h_cam)
    float4 dv;    // xyz: step between texel rows; w: h_cam
    float4 s;     // xyz: unit direction to the sun; w: most march steps per layer
    float4 up;    // xyz: up at the camera; w: 0
    float4 zr;    // x: shell bottom, y: shell top (m above the ellipsoid); z: strength; w: longest march step (m)
    uint4 rows;   // x: first row, y: row count, z: march grid size, w: output scale
};

[[vk::binding(33, 0)]] ConstantBuffer<ShadowFrame> sf;

// Larger parameter t where the line b + t s crosses the sphere of height z (local sphere
// through the camera, centre -up rc). Returns false when the line stays above that height.
bool sphere_exit(float3 b, float z, out float t)
{
    float rc = sf.du.w;
    float hc = sf.dv.w;
    float bb = dot(sf.s.xyz, b) + rc * dot(sf.s.xyz, sf.up.xyz);
    // |b + up rc|^2 - (rc - hc + z)^2 without the rc^2 cancellation.
    float c = dot(b, b) + 2.0 * rc * dot(b, sf.up.xyz) + (hc - z) * (2.0 * rc - hc + z);
    float disc = bb * bb - c;
    if (disc < 0.0)
    {
        t = -bb;
        return false;
    }
    float sq = sqrt(disc);
    t = bb >= 0.0 ? -c / (bb + sq) : sq - bb;
    return true;
}

// Optical depth of layer l along b + t s, share `part` of PARTS of the march's steps (the
// march of one texel is split over 3 x PARTS fragments: one fragment's chain of dependent
// fetches is what limits the pass). The layer's height range comes from the range grid
// (layer_range, fs_ranges). Only layer l's
// extinction is integrated, so layers whose ranges overlap are not counted twice. A share is
// a run of at most 4 steps and reads the column at its middle.
static const uint PART_COLS = 4u;
static const uint PART_ROWS = 4u;
static const uint PARTS = PART_COLS * PART_ROWS;
// Probe heights per layer: at 7 deg sun 6 probes over 0.5 to 9 km are about 12 km of path
// apart, under half the 28 km column grid.
static const uint PROBES = 6u;
float probe_height(uint l, uint k)
{
    float f = float(k) / float(PROBES - 1u);
    if (l == 0u) return lerp(500.0, 9000.0, f);
    if (l == 1u) return lerp(2500.0, 11000.0, f);
    return lerp(5000.0, 18000.0, f);
}

// Height range of layer l on the line b + t s: probe heights spread over where layer l can
// sit (ERA5 low / mid / high), then the ends of the range found; at low sun the probes are
// tens of km apart along the line. (1e30, -1e30) where the layer is absent.
float2 layer_range(float3 b, float3 s, uint l)
{
    float z0 = 1e30;
    float z1 = -1e30;
    for (uint k = 0u; k < PROBES + 2u; k++)
    {
        float zp = k < PROBES ? probe_height(l, k) : (k == PROBES ? z0 : z1);
        if (zp < 1e29 && zp > -1e29)
        {
            float tp;
            sphere_exit(b, zp, tp);
            ClLayer P = cl_col_layer(cl_column(b + s * tp), l);
            if (P.sigma_l > 0.0)
            {
                z0 = min(z0, P.z0);
                z1 = max(z1, P.z1);
            }
        }
    }
    return float2(z0, z1);
}

// Layer ranges on a grid of RANGE_CELL x RANGE_CELL texels, built once per map build
// (fs_ranges): x = cell x 2 + half; half 0 holds layers 0 and 1, half 1 layer 2.
static const uint RANGE_CELL = 8u;
[[vk::binding(36, 0)]] Texture2D<float4> ranges;

float2 cell_range(int2 c, uint l)
{
    int n = int(sf.rows.z / RANGE_CELL);
    c = clamp(c, int2(0, 0), int2(n - 1, n - 1));
    float4 v = ranges.Load(int3(c.x * 2 + (l == 2u ? 1 : 0), c.y, 0));
    return l == 1u ? v.zw : v.xy;
}

float layer_tau(float3 b, float3 s, uint2 px, uint l, uint part)
{
    // Union of the ranges of the 4 cells around the texel (ranges change over kilometres).
    float2 c = (float2(px) + 0.5) / float(RANGE_CELL) - 0.5;
    int2 c0 = int2(floor(c));
    float2 r = cell_range(c0, l);
    float2 r1 = cell_range(c0 + int2(1, 0), l);
    float2 r2 = cell_range(c0 + int2(0, 1), l);
    float2 r3 = cell_range(c0 + int2(1, 1), l);
    float z0 = min(min(r.x, r1.x), min(r2.x, r3.x));
    float z1 = max(max(r.y, r1.y), max(r2.y, r3.y));
    if (z1 <= z0) return 0.0;
    float t0, t1;
    sphere_exit(b, max(z0, sf.zr.x), t0);
    if (!sphere_exit(b, min(z1, sf.zr.y), t1)) return 0.0;
    if (t1 <= t0) return 0.0;
    uint steps = clamp(uint(ceil((t1 - t0) / sf.zr.w)), 4u, uint(sf.s.w));
    float dt = (t1 - t0) / float(steps);
    uint k0 = part * steps / PARTS;
    uint k1 = (part + 1u) * steps / PARTS;
    if (k1 <= k0) return 0.0;
    float fp = sf.o0.w;
    float tau = 0.0;
    CloudCol col = cl_column(b + s * (t0 + 0.5 * float(k0 + k1) * dt));
    for (uint k = k0; k < k1; k++)
    {
        float3 o = b + s * (t0 + (float(k) + 0.5) * dt);
        float icl;
        if (cl_pf(31u) != 0.0)
            tau += cl_upslope(col.L[0], o, cl_height(o), fp, icl) * dt;
        else
            tau += cl_weather_sigma(col, l, cl_height(o), o, cl_dcov(o), fp, icl) * dt;
    }
    return tau;
}

struct VsOut
{
    float4 pos : SV_Position;
};

[shader("vertex")]
VsOut vs_full(uint vid: SV_VulkanVertexID)
{
    VsOut o;
    float2 uv = float2(float((vid << 1u) & 2u), float(vid & 2u));
    o.pos = float4(uv * 2.0 - 1.0, 0.0, 1.0);
    return o;
}

// Pass 1: target (SIZE x PART_COLS) by (3 x PART_ROWS x rows of the slice); fragment
// x = texel x PART_COLS + part % PART_COLS, y = ((row - first row) x 3 + layer) x PART_ROWS
// + part / PART_COLS. Writes that share of the optical depth.
[shader("fragment")]
float fs_partial(VsOut i) : SV_Target
{
    uint2 q = uint2(i.pos.xy);
    uint linear = (q.y / (3u * PART_ROWS)) * (sf.rows.z * sf.rows.w) + q.x / PART_COLS;
    uint2 px = uint2(linear % sf.rows.z, sf.rows.x + linear / sf.rows.z);
    float3 b = sf.o0.xyz + float(px.x) * sf.du.xyz + float(px.y) * sf.dv.xyz;
    return layer_tau(b, sf.s.xyz, px, (q.y / PART_ROWS) % 3u, (q.y % PART_ROWS) * PART_COLS + q.x % PART_COLS);
}

// Pass 0 (once per build): the layer ranges of every RANGE_CELL x RANGE_CELL cell, at the
// line through the cell's centre.
[shader("fragment")]
float4 fs_ranges(VsOut i) : SV_Target
{
    uint2 q = uint2(i.pos.xy);
    float2 f = float2(q.x / 2u, q.y) * float(RANGE_CELL) + 0.5 * float(RANGE_CELL - 1u);
    float3 b = sf.o0.xyz + f.x * sf.du.xyz + f.y * sf.dv.xyz;
    if ((q.x & 1u) == 0u)
        return float4(layer_range(b, sf.s.xyz, 0u), layer_range(b, sf.s.xyz, 1u));
    return float4(layer_range(b, sf.s.xyz, 2u), 0.0, 0.0);
}

[[vk::binding(35, 0)]] Texture2D<float> partial_tau;

// Inverse of fs_partial packing. Mix transmittance, not optical depth.
float transmission(uint2 px)
{
    uint width = sf.rows.z * sf.rows.w;
    uint linear = (px.y - sf.rows.x) * sf.rows.z + px.x;
    uint2 origin = uint2((linear % width) * PART_COLS, (linear / width) * 3u * PART_ROWS);
    float tau = 0.0;
    for (uint k = 0u; k < 3u * PARTS; k++)
        tau += partial_tau.Load(int3(origin + uint2(k % PART_COLS, k / PART_COLS), 0));
    return exp(-tau);
}

[shader("fragment")]
float fs_resolve(VsOut i) : SV_Target
{
    uint n = sf.rows.z * sf.rows.w;
    uint2 px = uint2(i.pos.xy);
    if (px.x == 0u || px.y == 0u || px.x == n - 1u || px.y == n - 1u)
        return 1.0;
    float tr;
    if (sf.rows.w > 1u)
    {
        float2 p = clamp(i.pos.xy / float(sf.rows.w) - 0.5, 0.0, float(sf.rows.z - 1u));
        uint2 a = min(uint2(p), sf.rows.z - 2u);
        float2 t = p - float2(a);
        tr = lerp(lerp(transmission(a), transmission(a + uint2(1,0)), t.x),
                  lerp(transmission(a + uint2(0,1)), transmission(a + uint2(1,1)), t.x), t.y);
    }
    else tr = transmission(px);
    // Fade the last 12 km into the atmosphere outside the finite map.
    uint2 d = min(px, uint2(n - 1u, n - 1u) - px);
    float w = smoothstep(0.0, 0.125 * float(n), float(min(d.x, d.y)));
    return lerp(1.0, tr, w * sf.zr.z);
}

// Published map (every frame of a fade): the previous map, moved into the new map's
// placement, dissolved into the new one. A build takes SLICES frames, so publishing it in one
// step moved every cloud shadow in jumps of over a second of wind and camera travel.
struct FadeFrame
{
    float4 pu; // previous map's u = pu.x u + pu.y v + pu.z; w: weight of the new map
    float4 pv; // previous map's v, the same way
};
[[vk::binding(45, 0)]] ConstantBuffer<FadeFrame> ff;
[[vk::binding(46, 0)]] Texture2D<float> fade_prev;
[[vk::binding(47, 0)]] Texture2D<float> fade_next;
[[vk::binding(48, 0)]] SamplerState fade_sampler;

[shader("fragment")]
float fs_fade(VsOut i) : SV_Target
{
    float next = fade_next.Load(int3(int2(i.pos.xy), 0));
    uint w, h;
    fade_next.GetDimensions(w, h);
    float3 q = float3(i.pos.xy / float2(float(w), float(h)), 1.0);
    float prev = fade_prev.SampleLevel(fade_sampler, float2(dot(ff.pu.xyz, q), dot(ff.pv.xyz, q)), 0.0);
    return lerp(prev, next, ff.pu.w);
}
