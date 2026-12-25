// Loose rock as geometry (ADR 0112): fracture-plane polyhedra, instanced per 64-block page.
// Drawn into terrain's targets before the depth copy. Alpha 2/3 in terrain.normal tells
// geology.rock that the pixel is a stone (ADR 0093), so the blocks carry the material of the
// cliff they fell from; the colour here is terrain's own shade over a rock grey, which the
// resolve divides out again.

struct TalusFrame
{
    float4x4 vp;
    float4 sun;     // direction, w intensity
    float4 sky;     // rgb, w ambient
    float4 up;      // vertical at the camera, w: pixel angle (rad)
    uint4 opt;      // x: 0 the view, 1 the sun map
};
struct TalusBlock
{
    float3 p;               // centre from its page's (m)
    float4 q;               // axes as a quaternion
    float3 half; uint kind; // half axes (m); archetype | lithology << 8 | age << 16 | tone << 24
};
struct PackedBlock { uint w[6]; }; // talus_pass.rs GpuBlock
struct TalusVertex { float p[3]; float face; float n[3]; float edge; uint bucket; };

[[vk::binding(0, 0)]] ConstantBuffer<TalusFrame> F;
[[vk::binding(1, 0)]] StructuredBuffer<PackedBlock> blocks;
[[vk::binding(2, 0)]] StructuredBuffer<TalusVertex> verts;
// This frame's pages: xyz centre - camera (m, as float), w: slot | blocks << 15 | mesh level << 22
// | in view << 24 | shades << 25 | reach << 26 (talus_pass.rs)
[[vk::binding(3, 0)]] StructuredBuffer<uint4> pages;
// Blocks to draw (page << 6 | block), sorted into one bucket per mesh level and archetype
[[vk::binding(4, 0)]] StructuredBuffer<uint> picked;
[[vk::binding(5, 0)]] StructuredBuffer<uint> starts;

static const uint PAGE = 64u;       // talus_pass.rs PAGE
static const uint BUCKETS = 320u;   // block_shape.rs ARCHETYPES x LOD_TRIS
static const uint NONE = 0xffffffffu;
// A block shrinks into the ground between this size on screen (px) and twice it
float px_gone(float b) { return b >= 0.57 ? 1.3 : 2.5; } // b axis (m); talus_pass.rs px_gone

struct TalusOut
{
    float4 pos : SV_Position;
    float3 n : NORMAL;
    nointerpolation float4 tint : TINT; // tone, face hash, unused, age
    float edge : EDGE;                  // 0 mid-face to 1 at its edge, 1 on a spall
    nointerpolation uint lith : LITH;
};

float2 two(uint w) { return float2(float(int(w << 16u) >> 16), float(int(w) >> 16)) / 32767.0; }

TalusBlock block_at(uint page, uint k)
{
    PackedBlock r = blocks[(page & 32767u) * PAGE + k];
    TalusBlock b;
    b.p = float3(two(r.w[0]), two(r.w[1]).x) * (float(1u << ((page >> 26u) & 15u)) / 128.0);
    // 16-bit floats, unpacked by hand: naga rejects the 16-bit integers slangc makes of f16tof32
    b.half = asfloat((uint3(r.w[1] >> 16u, r.w[2] & 0xffffu, r.w[2] >> 16u) << 13u) + (112u << 23u));
    b.q = normalize(float4(two(r.w[3]), two(r.w[4])));
    b.kind = r.w[5];
    return b;
}

float3 spin(float4 q, float3 v) { return v + 2.0 * cross(q.xyz, cross(q.xyz, v) + q.w * v); }

float shrink(TalusBlock b, float3 c)
{
    float px = 2.0 * b.half.y / (max(length(c), 1e-3) * F.up.w);
    float gone = px_gone(2.0 * b.half.y);
    return smoothstep(gone, 2.0 * gone, px);
}

float4 place(uint vid, uint iid, out uint kind, out float3 n, out float2 face)
{
    TalusVertex v = verts[vid];
    uint id = picked[starts[v.bucket] + iid];
    uint4 page = pages[id >> 6u];
    TalusBlock b = block_at(page.w, id & 63u);
    float3 c = b.p + asfloat(page.xyz);
    kind = b.kind;
    n = normalize(spin(b.q, float3(v.n[0], v.n[1], v.n[2]) / b.half));
    face = float2(v.face, v.edge);
    return mul(F.vp, float4(c + spin(b.q, float3(v.p[0], v.p[1], v.p[2]) * b.half * shrink(b, c)), 1.0));
}

[shader("vertex")]
TalusOut vs_talus(uint vid : SV_VulkanVertexID, uint iid : SV_VulkanInstanceID)
{
    TalusOut o;
    uint kind;
    float2 face;
    o.pos = place(vid, iid, kind, o.n, face);
    o.edge = face.y;
    o.lith = (kind >> 8u) & 255u;
    o.tint = float4(float(kind >> 24u) / 255.0, face, float((kind >> 16u) & 255u) / 255.0);
    return o;
}

[shader("vertex")]
float4 vs_talus_sun(uint vid : SV_VulkanVertexID, uint iid : SV_VulkanInstanceID) : SV_Position
{
    uint kind;
    float3 n;
    float2 face;
    return place(vid, iid, kind, n, face);
}

// Picks the blocks that can show, so the vertex shader runs only for those and only on real
// triangles: count per bucket, lay the buckets out, fill them. All three clean up behind them.
[[vk::binding(6, 0)]] RWStructuredBuffer<uint> out_picked;
[[vk::binding(7, 0)]] RWStructuredBuffer<uint> out_starts;
[[vk::binding(8, 0)]] RWStructuredBuffer<uint> args;    // five words per bucket: an indexed draw
[[vk::binding(9, 0)]] RWStructuredBuffer<uint> tally;   // blocks per bucket, then blocks placed
[[vk::binding(10, 0)]] StructuredBuffer<uint2> ranges;  // per bucket: indices, first index

bool outside(float4 plane, float3 c, float reach)
{
    return dot(plane.xyz, c) + plane.w < -reach * length(plane.xyz);
}

uint bucket(uint ref, uint k)
{
    uint4 page = pages[ref];
    uint found = NONE;
    if (k < ((page.w >> 15u) & 127u) && ((page.w >> (24u + F.opt.x)) & 1u) != 0u)
    {
        TalusBlock b = block_at(page.w, k);
        float3 c = b.p + asfloat(page.xyz);
        float s = shrink(b, c);
        float reach = 1.5 * s * length(b.half);
        float4 x = F.vp[0], y = F.vp[1], w = F.vp[3];
        bool off = s <= 0.0 || outside(w + x, c, reach) || outside(w - x, c, reach) || outside(w + y, c, reach) || outside(w - y, c, reach);
        // a stone in the sun map is a few texels wide: the two coarse meshes only
        uint lod = max((page.w >> 22u) & 3u, 2u * F.opt.x);
        found = off ? NONE : lod * 80u + (b.kind & 255u);
    }
    return found;
}

[shader("compute")]
[numthreads(64, 1, 1)]
void cs_count(uint3 id : SV_GroupID, uint k : SV_GroupIndex)
{
    uint b = bucket(id.x, k);
    if (b != NONE)
        InterlockedAdd(tally[b], 1u);
}

// 64 threads share the 320 buckets: one thread alone waits for each of its reads in turn (0.08 ms)
groupshared uint found[BUCKETS];

[shader("compute")]
[numthreads(64, 1, 1)]
void cs_layout(uint k : SV_GroupIndex)
{
    [unroll] for (uint i = 0u; i < 5u; ++i)
    {
        uint b = k * 5u + i;
        found[b] = tally[b];
        tally[b] = 0u;
        tally[BUCKETS + b] = 0u;
    }
    GroupMemoryBarrierWithGroupSync();
    uint sum = 0u;
    for (uint j = 0u; j < k * 5u; ++j)
        sum += found[j];
    [unroll] for (uint i = 0u; i < 5u; ++i)
    {
        uint b = k * 5u + i;
        args[b * 5u] = ranges[b].x;
        args[b * 5u + 1u] = found[b];
        args[b * 5u + 2u] = ranges[b].y;
        args[b * 5u + 3u] = 0u;
        args[b * 5u + 4u] = 0u;
        out_starts[b] = sum;
        sum += found[b];
    }
}

[shader("compute")]
[numthreads(64, 1, 1)]
void cs_fill(uint3 id : SV_GroupID, uint k : SV_GroupIndex)
{
    uint b = bucket(id.x, k);
    if (b != NONE)
    {
        uint at;
        InterlockedAdd(tally[BUCKETS + b], 1u, at);
        out_picked[out_starts[b] + at] = id.x << 6u | k;
    }
}

// Mean reflectance of the weathered faces (the means of geology's rockface.slang palettes)
float3 rock_mean(uint lith)
{
    if (lith == 5u) return float3(0.36, 0.33, 0.29);  // granite
    if (lith == 4u) return float3(0.15, 0.12, 0.10);  // argillite, shale
    if (lith == 3u) return float3(0.30, 0.28, 0.25);  // limestone
    return float3(0.35, 0.27, 0.19);                  // quartzite and the rest
}

struct TalusPixel { float4 color : SV_Target0; float4 normal : SV_Target1; };

[shader("fragment")]
TalusPixel fs_talus(TalusOut i)
{
    float3 n = normalize(i.n);
    // each block its own tone, each face a little; spalled edges are fresh and paler
    float tone = 0.72 + 0.56 * i.tint.x + 0.16 * (i.tint.y - 0.5);
    tone *= lerp(1.0, 1.16, smoothstep(0.90, 1.0, i.edge));
    float3 light = F.sun.w * float3(1.0, 0.96, 0.90) * max(dot(n, F.sun.xyz), 0.0) + F.sky.w * F.sky.rgb * (0.6 + 0.4 * dot(n, F.up.xyz));
    // What this face has been through, for geology's stone faces (terrain.color alpha): 0 fresh
    // break, then iron stain, varnish, lichen crust. Every face of a block differs; old faces
    // turned to the sky have grown over.
    float past = frac(i.tint.y * 7.31 + i.tint.x * 3.17);
    past = past * lerp(0.45, 1.0, i.tint.w) + 0.36 * i.tint.w * saturate(dot(n, F.up.xyz));
    past *= 1.0 - 0.55 * smoothstep(0.88, 1.0, i.edge); // edges chip and stay pale
    TalusPixel o;
    o.color = float4(saturate(rock_mean(i.lith) * tone * light), saturate(past));
    o.normal = float4(n * 0.5 + 0.5, 2.0 / 3.0);
    return o;
}
