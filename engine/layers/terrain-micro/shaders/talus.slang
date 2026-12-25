// Loose rock as geometry (ADR 0112): fracture-plane polyhedra, instanced per 64-block page.
// Drawn into terrain's targets before the depth copy. Alpha 2/3 in terrain.normal tells
// geology.rock that the pixel is a stone (ADR 0093), so the blocks carry the material of the
// cliff they fell from; the colour here is terrain's own shade over a rock grey, which the
// resolve divides out again.

#include "include/loose.slang"

struct TalusFrame
{
    float4x4 vp;
    float4 sun;     // direction, w intensity
    float4 sky;     // rgb, w ambient
    float4 up;      // vertical at the camera, w: pixel angle (rad)
    float4 opt;     // x: 1 the deposit draws what is too small (ADR 0187)
};
struct TalusBlock
{
    float3 p; uint seed;    // centre from its page's origin (m)
    float4 q;               // axes as a quaternion
    float3 half; uint kind; // half axes (m); archetype | lithology << 8 | age << 16 | tone << 24
};
struct TalusVertex { float4 p; float4 n; };

[[vk::binding(0, 0)]] ConstantBuffer<TalusFrame> F;
[[vk::binding(1, 0)]] StructuredBuffer<TalusBlock> blocks;
[[vk::binding(2, 0)]] StructuredBuffer<TalusVertex> verts;
[[vk::binding(3, 0)]] StructuredBuffer<float4> pages;   // page centre - camera (m), w unused

static const uint PAGE = 64u;                 // pass.rs PAGE
static const uint STRIDE = 3u * (3200u + 560u + 84u + 44u); // block_shape.rs LOD_TRIS
// A block shrinks into the ground between this size on screen (px) and twice it
float px_gone(float b) { return F.opt.x > 0.5 ? 2.5 : b >= 0.57 ? 1.3 : 2.5; } // b axis (m); talus_pass.rs px_gone

struct TalusOut
{
    float4 pos : SV_Position;
    float3 n : NORMAL;
    nointerpolation float4 tint : TINT; // tone, face hash, unused, age
    float edge : EDGE;                  // 0 mid-face to 1 at its edge, 1 on a spall
    float low : LOW;                    // height over the middle of the block, -1 to 1
    nointerpolation uint lith : LITH;
};

float3 spin(float4 q, float3 v) { return v + 2.0 * cross(q.xyz, cross(q.xyz, v) + q.w * v); }

float4 place(uint vid, uint iid, out TalusBlock b, out float3 n, out float2 face)
{
    b = blocks[iid];
    float3 c = b.p + pages[iid / PAGE].xyz;
    float px = 2.0 * b.half.y / (max(length(c), 1e-3) * F.up.w);
    float gone = px_gone(2.0 * b.half.y);
    float s = smoothstep(gone, 2.0 * gone, px);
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
    o.edge = face.y;
    float3 upl = spin(float4(-b.q.xyz, b.q.w), F.up.xyz) * b.half; // the vertical in the block's half axes
    o.low = dot(verts[(b.kind & 255u) * STRIDE + vid].p.xyz, upl) / max(length(upl), 1e-6);
    o.lith = (b.kind >> 8u) & 255u;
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
// The same without the deposit (ADR 0112)
float3 walk_mean(uint lith)
{
    if (lith == 5u) return float3(0.36, 0.33, 0.29);  // granite
    if (lith == 4u) return float3(0.15, 0.12, 0.10);  // argillite, shale
    if (lith == 3u) return float3(0.30, 0.28, 0.25);  // limestone
    return float3(0.35, 0.27, 0.19);                  // quartzite and the rest
}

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
    past = past * lerp(0.60, 0.94, i.tint.w) + 0.12 * i.tint.w * saturate(dot(n, F.up.xyz));
    past *= 1.0 - 0.55 * smoothstep(0.88, 1.0, i.edge); // edges chip and stay pale
    if (F.opt.x > 0.5)
    {
        // the pile's age decides: old faces turned to the sky are grown over, chips stay pale
        past = weathered(i.tint.w, frac(i.tint.y * 7.31 + i.tint.x * 3.17), saturate(dot(n, F.up.xyz)));
        past *= 1.0 - 0.45 * smoothstep(0.90, 1.0, i.edge) * (1.0 - 0.6 * i.tint.w);
    }
    // the crevices between blocks see little sky and less sun
    float dark = F.opt.x > 0.5 ? 0.62 * smoothstep(0.25, -0.65, i.low) + 0.25 * smoothstep(0.1, -0.5, dot(n, F.up.xyz)) : 0.0;
    TalusPixel o;
    o.color = float4(saturate((F.opt.x > 0.5 ? rock_mean(i.lith) : walk_mean(i.lith)) * tone * light), F.opt.x > 0.5 ? pack(past, dark, i.lith) : saturate(past));
    o.normal = float4(n * 0.5 + 0.5, 2.0 / 3.0);
    return o;
}
