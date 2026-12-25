// Loose rock as geometry (ADR 0112): fracture-plane polyhedra, instanced per 256-block page.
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
};
struct TalusBlock
{
    float3 p; uint seed;    // centre from its page's origin (m)
    float4 q;               // axes as a quaternion
    float3 half; uint kind; // half axes (m); archetype | age << 16 | 8 bits of tone << 24
};
struct TalusVertex { float4 p; float4 n; };

[[vk::binding(0, 0)]] ConstantBuffer<TalusFrame> F;
[[vk::binding(1, 0)]] StructuredBuffer<TalusBlock> blocks;
[[vk::binding(2, 0)]] StructuredBuffer<TalusVertex> verts;
[[vk::binding(3, 0)]] StructuredBuffer<float4> pages;   // page origin - camera (m), w unused

static const uint PAGE = 256u;                 // pass.rs PAGE
static const uint STRIDE = 3u * (2400u + 280u + 84u + 44u); // block_shape.rs LOD_TRIS
// A block shrinks into the ground between these sizes on screen (px)
static const float PX_GONE = 2.5;
static const float PX_FULL = 5.0;

struct TalusOut
{
    float4 pos : SV_Position;
    float3 n : NORMAL;
    nointerpolation float4 tint : TINT; // tone, face hash, spall, age
};

float3 spin(float4 q, float3 v) { return v + 2.0 * cross(q.xyz, cross(q.xyz, v) + q.w * v); }

float4 place(uint vid, uint iid, out TalusBlock b, out float3 n, out float2 face)
{
    b = blocks[iid];
    float3 c = b.p + pages[iid / PAGE].xyz;
    float px = 2.0 * b.half.y / (max(length(c), 1e-3) * F.up.w);
    float s = smoothstep(PX_GONE, PX_FULL, px);
    n = float3(0.0, 0.0, 1.0);
    face = 0.0;
    if (s <= 0.0)
        return float4(0.0, 0.0, -1.0, 1.0);
    TalusVertex v = verts[(b.kind & 255u) * STRIDE + vid];
    n = normalize(spin(b.q, v.n.xyz / b.half));
    face = float2(v.p.w, v.n.w);
    return mul(F.vp, float4(c + spin(b.q, v.p.xyz * b.half * s), 1.0));
}

[shader("vertex")]
TalusOut vs_talus(uint vid : SV_VulkanVertexID, uint iid : SV_VulkanInstanceID)
{
    TalusOut o;
    TalusBlock b;
    float2 face;
    o.pos = place(vid, iid, b, o.n, face);
    o.tint = float4(float(b.kind >> 24u) / 255.0, face, float((b.kind >> 16u) & 255u) / 255.0);
    return o;
}

[shader("vertex")]
float4 vs_talus_sun(uint vid : SV_VulkanVertexID, uint iid : SV_VulkanInstanceID) : SV_Position
{
    TalusBlock b;
    float3 n;
    float2 face;
    return place(vid, iid, b, n, face);
}

struct TalusPixel { float4 color : SV_Target0; float4 normal : SV_Target1; };

[shader("fragment")]
TalusPixel fs_talus(TalusOut i)
{
    float3 n = normalize(i.n);
    // each block its own tone, each face a little; spalled edges are fresh and paler
    float tone = 0.72 + 0.56 * i.tint.x + 0.16 * (i.tint.y - 0.5);
    tone *= lerp(1.0, 1.16, i.tint.z);
    float3 light = F.sun.w * float3(1.0, 0.96, 0.90) * max(dot(n, F.sun.xyz), 0.0) + F.sky.w * F.sky.rgb * (0.6 + 0.4 * dot(n, F.up.xyz));
    TalusPixel o;
    o.color = float4(saturate(float3(0.24, 0.21, 0.17) * tone * light), 1.0);
    o.normal = float4(n * 0.5 + 0.5, 2.0 / 3.0);
    return o;
}
