// clouds.composite (clouds-0006): full-screen triangle over color.hdr after
// atmosphere.composite, blend color = color x T_cloud + L_cloud (src One, dst SrcAlpha).
// clouds.radiance is at march resolution; each render pixel takes the 4 nearest march
// texels with bilinear weights times a depth match between the pixel's vis.depth distance
// and the ray limit each texel was marched to (the march stops at the nearest surface of
// its 2 x 2 block), so clouds behind a ridge do not bleed over it and the sky next to a
// ridge keeps the clouds behind it.

#include "clouds_frame.slang"

[[vk::binding(6, 0)]] ConstantBuffer<CloudFrame> cf;
[[vk::binding(7, 0)]] Texture2D<float> cf_vis_depth;
[[vk::binding(13, 0)]] Texture2D<float4> c_aux;
[[vk::binding(19, 0)]] Texture2D<float4> c_radiance;

struct VsOut
{
    float4 pos : SV_Position;
};

[shader("vertex")]
VsOut composite_vs(uint vid: SV_VulkanVertexID)
{
    VsOut o;
    float2 p = float2(float((vid << 1u) & 2u), float(vid & 2u));
    o.pos = float4(p * 2.0 - 1.0, 0.0, 1.0);
    return o;
}

float depth_match(float t_px, float t_tex)
{
    bool a = t_px >= CL_NONE;
    bool b = t_tex >= CL_NONE;
    if (a && b) return 1.0;
    if (a != b) return 1e-3;
    float rel = abs(t_px - t_tex) / max(min(t_px, t_tex), 1.0);
    return 1.0 / (1.0 + 32.0 * rel);
}

[shader("fragment")]
float4 composite_fs(VsOut i) : SV_Target
{
    int2 px = int2(i.pos.xy);
    float2 uv = i.pos.xy / float2(cf.size.zw);
    float t_px = cf_depth_distance(cf, uv, cf_vis_depth.Load(int3(px, 0)));
    int2 msz = int2(cf.size.xy);
    float2 hp = i.pos.xy * 0.5 - 0.5;
    int2 b = int2(floor(hp));
    float2 f = hp - float2(b);
    float4 sum = float4(0.0, 0.0, 0.0, 0.0);
    float wsum = 0.0;
    float best = -1.0;
    float4 best_v = float4(0.0, 0.0, 0.0, 1.0);
    for (uint k = 0u; k < 4u; k++)
    {
        int2 o = int2(int(k & 1u), int(k >> 1u));
        int2 q = clamp(b + o, int2(0, 0), msz - 1);
        float wb = (o.x == 1 ? f.x : 1.0 - f.x) * (o.y == 1 ? f.y : 1.0 - f.y);
        float wd = depth_match(t_px, c_aux.Load(int3(q, 0)).z);
        float4 v = c_radiance.Load(int3(q, 0));
        sum += v * (wb * wd);
        wsum += wb * wd;
        if (wd > best)
        {
            best = wd;
            best_v = v;
        }
    }
    // A narrow sky gap can have all four marches clipped by their 2x2
    // terrain blocks. Recover the nearest unoccluded sample on the next ring.
    if (t_px >= CL_NONE && best < 1.0)
    {
        float nearest = 8.0;
        for (int y = -1; y <= 2; y++)
        for (int x = -1; x <= 2; x++)
        {
            int2 q = clamp(b + int2(x, y), int2(0, 0), msz - 1);
            float2 delta = float2(q) - hp;
            float d2 = dot(delta, delta);
            if (d2 < nearest && c_aux.Load(int3(q, 0)).z >= CL_NONE)
            {
                nearest = d2;
                best_v = c_radiance.Load(int3(q, 0));
            }
        }
        return best_v;
    }
    float4 c = wsum > 1e-3 ? sum / wsum : best_v;
    return float4(c.rgb, clamp(c.a, 0.0, 1.0));
}
