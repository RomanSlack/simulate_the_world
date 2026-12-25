// Bare rock as the blocks between its joints (ADR 0177, src/outcrop.rs): closed solids, made once
// per tile on the CPU, culled here page by page and drawn into terrain's targets before the depth
// copy, and into the loose rock's sun map. Alpha 2/3 in terrain.normal marks a stone (ADR 0093);
// terrain.color's alpha is 128 + 8 * sky seen between the blocks (0..15) + the block's tone (0..7).

struct OutcropFrame
{
    float4x4 vp;        // joint frame, relative to the camera, to clip
    float4x4 sun_vp;    // the same to the sun map
    float4 axis[3];     // joint frame axes in ECEF
    int4 cam;           // camera in the joint frame, 2^-9 m units (floor); w: pages listed
    float4 cam_sub;     // its fraction (m); w: distance where the blocks are gone (m)
    float4 sun;         // direction (joint frame), w intensity
    float4 sky;         // rgb, w ambient
    float4 up;          // vertical (joint frame); w: radius units of the sun map per metre
    float4 plane[4];    // the view's sides, inward
};
struct Page
{
    int3 origin; float radius;
    float3 n; uint count;   // the ground's normal; indices
};
struct Draw { uint count; uint instances; uint first; int base; uint first_instance; };

static const uint PAGES = 4096u;        // outcrop_pass.rs
static const uint PAGE_VERTS = 2048u;   // outcrop.rs
static const uint PAGE_IDX = 4096u;

[[vk::binding(0, 0)]] ConstantBuffer<OutcropFrame> F;
[[vk::binding(1, 0)]] StructuredBuffer<Page> pages;

// How far a page has sunk back into the terrain (m), which carries the same rock from there.
float sunk(Page g, float dist)
{
    return smoothstep(0.70 * F.cam_sub.w, F.cam_sub.w, dist) * 3.2;
}
float3 from_camera(int3 origin) { return float3(origin - F.cam.xyz) / 512.0 - F.cam_sub.xyz; }

// ---- culling ----

[[vk::binding(2, 0)]] StructuredBuffer<uint> list;
[[vk::binding(3, 0)]] RWStructuredBuffer<Draw> draws;   // the view's, then the sun's
[[vk::binding(4, 0)]] RWStructuredBuffer<Atomic<uint>> counts;

[shader("compute")]
[numthreads(64, 1, 1)]
void outcrop_cull(uint3 id : SV_DispatchThreadID)
{
    if (id.x >= uint(F.cam.w))
        return;
    uint slot = list[id.x];
    Page g = pages[slot];
    float3 c = from_camera(g.origin);
    float dist = length(c);
    if (dist - g.radius > F.cam_sub.w)
        return;
    Draw d;
    d.count = g.count;
    d.instances = 1u;
    d.first = slot * PAGE_IDX;
    d.base = int(slot * PAGE_VERTS);
    d.first_instance = 0u;
    bool seen = true;
    [unroll] for (uint k = 0u; k < 4u; ++k)
        seen = seen && dot(F.plane[k].xyz, c) + F.plane[k].w >= -g.radius;
    if (seen)
    {
        uint at = counts[0].add(1u);
        draws[at] = d;
    }
    float3 s = mul(F.sun_vp, float4(c, 1.0)).xyz;
    if (max(abs(s.x), abs(s.y)) < 1.0 + g.radius * F.up.w)
    {
        uint at = counts[1].add(1u);
        draws[PAGES + at] = d;
    }
}

// ---- drawing ----

struct OutcropOut
{
    float4 pos : SV_Position;
    float open : OPEN;
    nointerpolation float3 n : NORMAL;
    nointerpolation uint tone : TONE;
};

float3 unfold(uint v)
{
    float2 e = float2(v & 1023u, (v >> 10u) & 1023u) / 1023.0 * 2.0 - 1.0;
    float3 n = float3(e, 1.0 - abs(e.x) - abs(e.y));
    if (n.z < 0.0)
        n.xy = (1.0 - abs(n.yx)) * float2(n.x >= 0.0 ? 1.0 : -1.0, n.y >= 0.0 ? 1.0 : -1.0);
    return normalize(n);
}

float3 place(uint3 v)
{
    Page g = pages[v.z >> 20u];
    int3 q = int3(int(v.x << 16u) >> 16, int(v.x) >> 16, int(v.y << 16u) >> 16);
    float3 c = from_camera(g.origin);
    return c + float3(q) / 512.0 - g.n * sunk(g, length(c + float3(q) / 512.0));
}

[shader("vertex")]
OutcropOut vs_outcrop([[vk::location(0)]] uint3 v : ATTR)
{
    OutcropOut o;
    o.pos = mul(F.vp, float4(place(v), 1.0));
    o.open = float((v.y >> 16u) & 255u) / 255.0;
    o.n = unfold(v.z);
    // 0: a fresh break
    o.tone = (v.y >> 27u) != 0u ? 0u : max((v.y >> 24u) & 7u, 1u);
    return o;
}

[shader("vertex")]
float4 vs_outcrop_sun([[vk::location(0)]] uint3 v : ATTR) : SV_Position
{
    return mul(F.sun_vp, float4(place(v), 1.0));
}

struct OutcropPixel { float4 color : SV_Target0; float4 normal : SV_Target1; };

[shader("fragment")]
OutcropPixel fs_outcrop(OutcropOut i)
{
    float3 n = i.n;
    float3 light = F.sun.w * float3(1.0, 0.96, 0.90) * max(dot(n, F.sun.xyz), 0.0) + F.sky.w * F.sky.rgb * (0.6 + 0.4 * dot(n, F.up.xyz));
    OutcropPixel o;
    float code = 128.0 + floor(saturate(i.open) * 15.0 + 0.5) * 8.0 + float(i.tone);
    // terrain's own shade over a rock grey, which the resolve divides out again
    o.color = float4(saturate(float3(0.30, 0.26, 0.21) * light), code / 255.0);
    o.normal = float4((n.x * F.axis[0].xyz + n.y * F.axis[1].xyz + n.z * F.axis[2].xyz) * 0.5 + 0.5, 2.0 / 3.0);
    return o;
}
