// clouds.composite (clouds-0006): full-screen triangle over color.hdr after
// atmosphere.composite, blend color = color x T_cloud + L_cloud (src One, dst SrcAlpha).
// clouds.radiance is at render resolution on the unjittered camera's pixel grid (ADR 0098); the
// raster pixel's own ray falls between its texels by the TAA jitter. Open sky is resampled
// sharply; next to terrain the 4 nearest texels are weighted by a depth match between the
// pixel's vis.depth distance and the texel's, so clouds behind a ridge do not bleed over it.

#include "clouds_frame.slang"

[[vk::binding(6, 0)]] ConstantBuffer<CloudFrame> cf;
[[vk::binding(7, 0)]] Texture2D<float> cf_vis_depth;
[[vk::binding(18, 0)]] SamplerState c_linear;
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

// `skip`: leave pixels alone whose four texels hold no cloud (STW_CLOUD_SHARE=0: blend them
// with radiance 0 and transmittance 1, the same picture).
float4 composite(VsOut i, bool skip)
{
    int2 px = int2(i.pos.xy);
    int2 fsz = int2(cf.size.zw);
    float2 uv = i.pos.xy / float2(fsz);
    float2 huv = uv + cf.orbit.zw;
    float2 hp = huv * float2(fsz) - 0.5;
    int2 b = int2(floor(hp));
    float2 f = hp - float2(b);
    bool clear = skip;
    for (uint n = 0u; n < 4u; n++)
    {
        int2 q = clamp(b + int2(int(n & 1u), int(n >> 1u)), int2(0, 0), fsz - 1);
        clear = clear && all(c_radiance.Load(int3(q, 0)) == float4(0.0, 0.0, 0.0, 1.0));
    }
    if (clear) discard;
    float t_px = cf_depth_distance(cf, uv, cf_vis_depth.Load(int3(px, 0)));
    float4 sum = float4(0.0, 0.0, 0.0, 0.0);
    float wsum = 0.0;
    float worst = 1.0;
    float4 mn = float4(1e30, 1e30, 1e30, 1e30);
    float4 mx = -mn;
    for (uint k = 0u; k < 4u; k++)
    {
        int2 o = int2(int(k & 1u), int(k >> 1u));
        int2 q = clamp(b + o, int2(0, 0), fsz - 1);
        float2 quv = (float2(q) + 0.5) / float2(fsz);
        float wb = (o.x == 1 ? f.x : 1.0 - f.x) * (o.y == 1 ? f.y : 1.0 - f.y);
        float wd = depth_match(t_px, cf_depth_distance(cf, quv, cf_vis_depth.Load(int3(cf_raster_px(cf, quv), 0))));
        float4 v = c_radiance.Load(int3(q, 0));
        sum += v * ((wb + 1e-3) * wd);
        wsum += (wb + 1e-3) * wd;
        worst = min(worst, wd);
        mn = min(mn, v);
        mx = max(mx, v);
    }
    float4 c = sum / max(wsum, 1e-6);
    if (t_px >= CL_NONE && worst >= 1.0)
    {
        // a little headroom around the four texels keeps the sharpening without halos
        float4 pad = 0.1 * (mx - mn);
        c = clamp(cf_sharp(c_radiance, c_linear, huv, float2(fsz)), mn - pad, mx + pad);
    }
    return float4(max(c.rgb, 0.0), clamp(c.a, 0.0, 1.0));
}

[shader("fragment")]
float4 composite_fs(VsOut i) : SV_Target
{
    return composite(i, true);
}

[shader("fragment")]
float4 composite_ref(VsOut i) : SV_Target
{
    return composite(i, false);
}
