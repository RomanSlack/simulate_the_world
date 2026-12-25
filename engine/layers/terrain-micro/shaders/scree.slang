// Loose rock too small to draw stone by stone (ADR 0112): where crate::talus covers the ground,
// terrain's own shade and normal take the broken faces of stones a few pixels across. Two
// draws: the first relights terrain.color for the tilted faces, the second writes the normal it
// was relit with, so the resolve finds terrain's albedo again and later passes see rough ground.

struct ScreeFrame
{
    float4x4 inv_vp;    // clip to camera-relative position
    float4 sun;         // direction, w intensity (as terrain shades)
    float4 sky;         // rgb, w ambient
    float4 up;          // vertical at the camera, w: pixel angle (rad)
    float4 jac_i;       // cover cells per metre, w: camera's cell coordinate in the map
    float4 jac_j;
    int4 cam_q;         // camera ECEF in 2^-8 m, floor
    float4 cam_sub;     // its fraction, w: cells from the camera to the map's rim
};

[[vk::binding(0, 0)]] ConstantBuffer<ScreeFrame> F;
[[vk::binding(1, 0)]] Texture2D<float4> cover_map;      // small stones, blocks; repeats every MAP cells
[[vk::binding(2, 0)]] Texture2D<float> depth_tex;       // terrain.depth, reversed Z
[[vk::binding(3, 0)]] Texture2D<float4> normal_tex;     // terrain.normal

static const int MAP = 1024; // scree_pass.rs MAP

uint3 pcg3(uint3 v)
{
    v = v * 1664525u + 1013904223u;
    v.x += v.y * v.z; v.y += v.z * v.x; v.z += v.x * v.y;
    v ^= v >> 16u;
    v.x += v.y * v.z; v.y += v.z * v.x; v.z += v.x * v.y;
    return v;
}
float3 u3(uint3 h) { return float3(h >> 8u) / 16777216.0; }

// d50: median stone, 0.13 m on small rubble to 0.35 m where blocks lie.
float cover_at(float2 c, out float d50)
{
    float2 u = c - 0.5, f = floor(u), t = u - f;
    int2 a = int2(f);
    float4 v = 0.0;
    [unroll] for (int k = 0; k < 4; ++k)
    {
        int2 o = int2(k & 1, k >> 1);
        float2 w = lerp(1.0 - t, t, float2(o));
        v += w.x * w.y * cover_map.Load(int3((a + o) & (MAP - 1), 0));
    }
    d50 = lerp(0.13, 0.35, v.y / max(v.x + v.y, 1e-3));
    return 1.0 - (1.0 - v.x) * (1.0 - 0.8 * v.y);
}

// The stone at lattice position q (2^-8 m units), stones of 2^w units: its hash, and the
// distance to its edge as a share of its size.
void stone_at(int3 q, float3 sub, uint w, out uint3 h, out float edge)
{
    uint3 c = asuint(q) - ((1u << w) >> 1u);
    uint3 cell = c >> w;
    float3 f = (float3(c & ((1u << w) - 1u)) + sub) / float(1u << w);
    uint mask = 0xffffffffu >> w;
    float a = 100.0, b = 100.0;
    h = 0u;
    [unroll] for (uint k = 0u; k < 8u; ++k)
    {
        uint3 o = uint3(k & 1u, (k >> 1u) & 1u, k >> 2u);
        uint3 g = pcg3(((cell + o) & mask) ^ (uint3(0x7f4a7c15u, 0x1b873593u, 0x85ebca6bu) + w));
        float3 r = f - float3(o) - 0.8 * (u3(g) - 0.5);
        float d = dot(r, r);
        bool first = d < a;
        b = first ? a : min(b, d);
        h = first ? g : h;
        a = first ? d : a;
    }
    edge = sqrt(b) - sqrt(a);
}

struct Rough
{
    float3 face;    // direction the visible stone face looks
    float tilt;     // how far the ground's normal goes there, 0 none
    float tone;
};

Rough scree(float4 pos)
{
    Rough o;
    o.face = 0.0; o.tilt = 0.0; o.tone = 1.0;
    int2 px = int2(pos.xy);
    float d = depth_tex.Load(int3(px, 0));
    float wide, high;
    depth_tex.GetDimensions(wide, high);
    float2 ndc = float2(pos.x / wide * 2.0 - 1.0, 1.0 - pos.y / high * 2.0);
    float4 wp = mul(F.inv_vp, float4(ndc, max(d, 1e-9), 1.0));
    float3 p = wp.xyz / wp.w;
    float3 n = cross(ddx(p), ddy(p));
    n = dot(n, n) > 0.0 ? normalize(n) : F.up.xyz;
    n = dot(n, p) > 0.0 ? -n : n;
    float2 off = float2(dot(F.jac_i.xyz, p), dot(F.jac_j.xyz, p));
    float rim = max(abs(off.x), abs(off.y)) / F.cam_sub.w;
    if (d <= 0.0 || rim >= 1.0)
        return o;
    // stones that still have a few pixels are drawn as geometry: only what is smaller is here
    float fp = length(p) * F.up.w / max(dot(n, -normalize(p)), 0.3);
    float d50;
    float c = cover_at(float2(F.jac_i.w, F.jac_j.w) + off, d50) * smoothstep(0.008, 0.03, fp) * (1.0 - smoothstep(0.8, 1.0, rim));
    c *= smoothstep(0.62, 0.74, dot(n, F.up.xyz)); // loose rock does not hold on the walls beside it
    if (c <= 0.02)
        return o;
    float3 u = F.cam_sub.xyz + p * 256.0;
    float3 fl = floor(u);
    int3 q = F.cam_q.xyz + int3(fl);
    float lod = log2(fp * 256.0 * 1.8);
    float base = floor(lod);
    float3 sum = 0.0;
    [unroll] for (int k = 1; k <= 2; ++k)
    {
        // two sizes that slide with distance; past 1 m they are heaps of stones, ever flatter
        float lw = base + float(k), x = lw - lod;
        float g = saturate(x) * saturate(2.0 - x) * saturate(0.25 * (13.0 - lw));
        g *= saturate(3.6 * d50 / exp2(lw - 8.0)); // a cell of many stones shows only what they do not average out
        uint3 h;
        float edge;
        stone_at(q, u - fl, uint(clamp(lw, 1.0, 13.0)), h, edge);
        float3 r = u3(pcg3(h ^ 0x5bd1e995u));
        float on = step(u3(h).x, 1.15 * c) * g; // each stone is there or not
        sum += on * normalize(n + 1.3 * (2.0 * r - 1.0));
        o.tilt += on;
        // gaps between stones are dark, faces differ; the mean stays 1
        o.tone *= 1.0 + on * ((0.72 + 0.56 * r.x) * (0.45 + 0.835 * smoothstep(0.0, 0.22, edge)) - 1.0);
    }
    o.face = o.tilt > 0.0 ? normalize(sum + 1e-4 * n) : n;
    o.tilt = 0.62 * saturate(o.tilt);
    // the mean light stays that of the smooth ground: less relief where the sun grazes and the 2 x
    // blend would clip, and what tilted faces lose in full sun given back
    float ns = dot(n, F.sun.xyz);
    o.tilt *= 0.4 + 0.6 * smoothstep(0.0, 0.4, ns);
    o.tone *= 1.0 + 0.23 * o.tilt * smoothstep(0.25, 0.6, ns);
    return o;
}

[shader("vertex")]
float4 vs_scree(uint vid : SV_VulkanVertexID) : SV_Position
{
    return float4(vid == 1u ? 3.0 : -1.0, vid == 2u ? 3.0 : -1.0, 0.0, 1.0);
}

float3 light(float3 n)
{
    return F.sun.w * float3(1.0, 0.96, 0.90) * max(dot(n, F.sun.xyz), 0.0) + F.sky.w * F.sky.rgb * (0.6 + 0.4 * dot(n, F.up.xyz));
}

// Blended as 2 x source x target.
[shader("fragment")]
float4 fs_scree_color(float4 pos : SV_Position) : SV_Target0
{
    Rough r = scree(pos);
    if (r.tilt <= 0.0)
        discard;
    float3 n = normalize(normal_tex.Load(int3(int2(pos.xy), 0)).xyz * 2.0 - 1.0);
    float3 m = normalize(lerp(n, r.face, r.tilt));
    return float4(saturate(0.5 * r.tone * light(m) / max(light(n), 1e-3)), 1.0);
}

// Blended over the target by alpha.
[shader("fragment")]
float4 fs_scree_normal(float4 pos : SV_Position) : SV_Target0
{
    Rough r = scree(pos);
    if (r.tilt <= 0.0)
        discard;
    return float4(r.face * 0.5 + 0.5, r.tilt);
}
