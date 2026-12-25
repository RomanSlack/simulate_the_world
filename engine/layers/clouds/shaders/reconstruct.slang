// clouds.reconstruct (clouds-0006): temporal accumulation of the far segment (exponential
// average reprojected with its transmittance-weighted depth, history clamped to the current
// 3 x 3 neighbourhood; Hillaire 2016 section 5.5.3, spike S9), merge with the near segment
// (never reused), aerial perspective at the cloud depth through the atmosphere's published
// functions. Writes clouds.radiance (rgb x pre_exposure, a = cloud transmittance) and
// clouds.depth (m, CL_NONE where clear) at render resolution.

#define ATMOSPHERE_SET 1
#include "atmosphere_frame.slang"
#include "clouds_frame.slang"

[[vk::binding(6, 0)]] ConstantBuffer<CloudFrame> cf;
[[vk::binding(11, 0)]] Texture2D<float4> r_far;
[[vk::binding(12, 0)]] Texture2D<float4> r_near;
[[vk::binding(13, 0)]] Texture2D<float4> r_aux;
[[vk::binding(14, 0)]] Texture2D<float4> r_hist_in;
[[vk::binding(15, 0)]] [[vk::image_format("rgba16f")]] WTexture2D<float4> r_hist_out;
[[vk::binding(16, 0)]] [[vk::image_format("rgba16f")]] WTexture2D<float4> r_radiance;
[[vk::binding(17, 0)]] [[vk::image_format("r32f")]] WTexture2D<float> r_depth;
[[vk::binding(18, 0)]] SamplerState r_linear;
[[vk::binding(24, 0)]] Texture2D<float> r_fdepth;
[[vk::binding(7, 0)]] Texture2D<float> cf_vis_depth;

// A march sample says something about a pixel only when both rays end on the same thing.
bool same_end(float t_px, float t_tex)
{
    if (t_px >= CL_NONE || t_tex >= CL_NONE) return t_px >= CL_NONE && t_tex >= CL_NONE;
    return abs(t_px - t_tex) < 0.25 * min(t_px, t_tex) + 50.0;
}

// The march texels around one 8 x 8 group of render pixels, loaded once and shared: a pixel's
// 3 x 3 taps lie within texel 4 g - 1 to 4 g + 5 of group g. Each pixel used to load its own 36
// texels (9 taps of 4 textures), 2,304 per group; this loads 196.
static const int TAPS = 7;
groupshared float4 gs_far[49];
groupshared float4 gs_near[49];
groupshared float3 gs_aux[49]; // near depth, ray limit, far depth

float3 march_aux(int3 t) { return float3(r_aux.Load(t).yz, r_fdepth.Load(t)); }

// ADR 0098: runs at render resolution. Each frame clouds.march traced one render pixel of every
// 2 x 2 block (cf_sub); that pixel blends its new sample, the other three keep their reprojected
// history, clamped to the march samples around them.
// `shared`: read the march texels from the group's shared copy (texel g0 first) and leave early
// where they are clear; false loads them per pixel (STW_CLOUD_SHARE=0, the same picture).
void reconstruct(uint2 id, int2 g0, bool shared)
{
    uint2 fsz = cf.size.zw;
    int2 lim = int2(cf.size.xy) - 1;
    if (id.x >= fsz.x || id.y >= fsz.y) return;
    int2 px = int2(id.xy);
    int2 mp = min(px / 2, lim);
    float2 uv = (float2(id.xy) + 0.5) / float2(fsz);
    float3 dir = cf_ray_dir(cf, uv);
    float t_px = cf_depth_distance(cf, uv, cf_vis_depth.Load(int3(cf_raster_px(cf, uv), 0)));
    uint mode = uint(cf.drop.z + 0.5);
    int mk = (mp.y - g0.y) * TAPS + mp.x - g0.x;
    float4 cur = shared ? gs_far[mk] : r_far.Load(int3(mp, 0));
    // The march traced this very pixel (and its far segment is not stale, T = -1).
    bool fresh = all((id.xy & 1u) == cf_sub(cf)) && cur.a >= 0.0;
    // Position of the pixel among the march samples of this frame.
    float2 hp = 0.5 * (float2(px) - float2(cf_sub(cf)));
    float4 mn = float4(1e30, 1e30, 1e30, 1e30);
    float4 mx = -mn;
    float4 fsum = float4(0.0, 0.0, 0.0, 0.0);
    float4 nsum = float4(0.0, 0.0, 0.0, 0.0);
    float fw = 0.0, nw = 0.0, dsum = 0.0, dw = 0.0, dnsum = 0.0, dnw = 0.0;
    int2 b = int2(floor(hp + 0.5));
    // The nine march samples hold no cloud at all.
    bool clear = shared;
    for (int dy = -1; dy <= 1; dy++)
    {
        for (int dx = -1; dx <= 1; dx++)
        {
            int2 q = b + int2(dx, dy);
            int k = (q.y - g0.y) * TAPS + q.x - g0.x;
            int3 tap = int3(clamp(q, int2(0, 0), lim), 0);
            float3 aux = shared ? gs_aux[k] : march_aux(tap);
            float4 c = shared ? gs_far[k] : r_far.Load(tap);
            float4 nr = shared ? gs_near[k] : r_near.Load(tap);
            clear = clear && all(c == float4(0.0, 0.0, 0.0, 1.0)) && all(nr == float4(0.0, 0.0, 0.0, 1.0));
            // A terrain-clipped march is not evidence of clear sky, nor the sky of clear air
            // in front of the terrain.
            if (same_end(t_px, aux.y))
            {
                float2 e = float2(q) - hp;
                float w = max(1.0 - abs(e.x), 0.0) * max(1.0 - abs(e.y), 0.0) + 1e-3;
                if (c.a >= 0.0)
                {
                    mn = min(mn, c);
                    mx = max(mx, c);
                    fsum += c * w;
                    fw += w;
                }
                nsum += nr * w;
                nw += w;
                float dq = aux.z;
                if (dq < CL_NONE)
                {
                    dsum += dq * w;
                    dw += w;
                }
                if (aux.x < CL_NONE)
                {
                    dnsum += aux.x * w;
                    dnw += w;
                }
            }
        }
    }
    // Clear samples clamp the history to clear as well: nothing to blend, reproject or haze.
    if (clear && fw > 0.0 && mode != 1u)
    {
        r_hist_out.Store(px, float4(0.0, 0.0, 0.0, 1.0));
        r_radiance.Store(px, float4(0.0, 0.0, 0.0, 1.0));
        r_depth.Store(px, CL_NONE);
        return;
    }
    float4 acc = fw > 0.0 ? fsum / fw : float4(0.0, 0.0, 0.0, 1.0);
    float df = dw > 0.0 ? dsum / dw : CL_NONE;
    if (fresh)
    {
        acc = cur;
        float d0 = shared ? gs_aux[mk].z : r_fdepth.Load(int3(mp, 0));
        if (d0 < CL_NONE) df = d0;
    }
    if (mode == 1u)
    {
        // Converged reference: running mean over cf.drop.w + 1 samples.
        float n = cf.drop.w;
        if (n > 0.5)
            acc = lerp(r_hist_in.Load(int3(px, 0)), acc, 1.0 / (n + 1.0));
    }
    else if (mode == 0u && cf.prev_delta.w > 0.5)
    {
        // The far segment's mean cloud point in the previous camera's frame (direction
        // only where it is clear).
        float3 q = df < CL_NONE ? dir * df + cf.prev_delta.xyz : dir;
        float4 clip = mul(cf.prev_view_proj, float4(q, 1.0));
        if (clip.w > 0.0)
        {
            float2 ndc = clip.xy / clip.w;
            float2 puv = float2(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
            if (all(puv >= 0.0) && all(puv <= 1.0))
            {
                float4 hc = cf_sharp(r_hist_in, r_linear, puv, float2(fsz));
                hc.rgb *= cf.ctl.y;
                if (fw > 0.0) hc = clamp(hc, mn, mx);
                // Same decay per 4 frames as a pixel marched every frame.
                acc = fresh ? lerp(hc, cur, 1.0 - pow(1.0 - cf.ctl.x, 4.0)) : hc;
            }
        }
    }
    r_hist_out.Store(px, acc);

    float4 nr = nw > 0.0 ? nsum / nw : float4(0.0, 0.0, 0.0, 1.0);
    float3 L = nr.rgb + nr.a * acc.rgb;
    float T = nr.a * acc.a;
    // Transmittance-weighted mean distance of the merged ray. Without a far depth the far part
    // takes no weight, else aerial perspective at 1e12 m paints sky over the near cloud.
    float wn = dnw > 0.0 ? 1.0 - nr.a : 0.0;
    float wf = df < CL_NONE ? nr.a * (1.0 - acc.a) : 0.0;
    float d = CL_NONE;
    if (wn + wf > 1e-4)
        d = (wn * (dnw > 0.0 ? dnsum / dnw : 0.0) + wf * (df < CL_NONE ? df : 0.0)) / (wn + wf);
    if (T < 0.999 && d < CL_NONE)
    {
        float d_km = d * 1e-3;
        float3 t_air = aerial_transmittance(dir, d_km);
        float3 ins = aerial_inscatter_scaled(uv, dir, d_km);
        L = L * t_air + ins * (1.0 - T);
    }
    r_radiance.Store(px, float4(L, T));
    r_depth.Store(px, T < 0.999 ? d : CL_NONE);
}

[shader("compute")]
[numthreads(8, 8, 1)]
void reconstruct_main(uint3 id: SV_DispatchThreadID, uint3 gid: SV_GroupID, uint gi: SV_GroupIndex)
{
    int2 g0 = int2(gid.xy) * 4 - 1;
    if (gi < 49u)
    {
        int3 t = int3(clamp(g0 + int2(int(gi) % TAPS, int(gi) / TAPS), int2(0, 0), int2(cf.size.xy) - 1), 0);
        gs_far[gi] = r_far.Load(t);
        gs_near[gi] = r_near.Load(t);
        gs_aux[gi] = march_aux(t);
    }
    GroupMemoryBarrierWithGroupSync();
    reconstruct(id.xy, g0, true);
}

[shader("compute")]
[numthreads(8, 8, 1)]
void reconstruct_ref(uint3 id: SV_DispatchThreadID)
{
    reconstruct(id.xy, int2(0, 0), false);
}
