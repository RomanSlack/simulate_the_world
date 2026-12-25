// clouds.reconstruct (clouds-0006): temporal accumulation of the far segment (exponential
// average reprojected with its transmittance-weighted depth, history clamped to the current
// 3 x 3 neighbourhood; Hillaire 2016 section 5.5.3, spike S9), merge with the near segment
// (never reused), aerial perspective at the cloud depth through the atmosphere's published
// functions. Writes clouds.radiance (rgb x pre_exposure, a = cloud transmittance) and
// clouds.depth (m, CL_NONE where clear) at march resolution.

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

// How far the cloud at distance d along dir moved since the last frame. Without it a fast
// clock (60x, 600x) lays every frame's cloud edge beside the last one, as a comb.
float3 cloud_drift(float3 dir, float d)
{
    float up = dot(dir, cf.shell_gnd_up.xyz);
    float h = cf.cam.x + d * up + d * d * (1.0 - up * up) / (2.0 * 6371000.0);
    return h < cf.drift[0].w ? cf.drift[0].xyz : (h < cf.drift[1].w ? cf.drift[1].xyz : cf.drift[2].xyz);
}

[shader("compute")]
[numthreads(8, 8, 1)]
void reconstruct_main(uint3 id: SV_DispatchThreadID)
{
    uint2 msz = cf.size.xy;
    if (id.x >= msz.x || id.y >= msz.y) return;
    int2 px = int2(id.xy);
    float4 cur = r_far.Load(int3(px, 0));
    float4 aux = r_aux.Load(int3(px, 0));
    float2 uv = (float2(id.xy) + 0.5) / float2(msz);
    float3 dir = cf_ray_dir(cf, uv);
    float4 acc = cur;
    uint mode = uint(cf.drop.z + 0.5);
    // Sparse far update: only one pixel of each 2 x 2 block was marched (T >= 0); the others
    // (T = -1) take the reprojected history, or their fresh neighbours where there is none.
    bool sparse = mode == 0u && cf.light2.y > 1.5;
    bool fresh = cur.a >= 0.0;
    // Far depth: this pixel's, or for a stale pixel its block's fresh pixel's (also used
    // for the merged depth and aerial perspective below).
    float df = r_fdepth.Load(int3(px, 0));
    if (!fresh)
        df = r_fdepth.Load(int3(min(int2((id.xy & ~1u) + cf_phase(cf)), int2(msz) - 1), 0));
    if (mode == 1u)
    {
        // Converged reference: running mean over cf.drop.w + 1 samples.
        float n = cf.drop.w;
        if (n > 0.5)
            acc = lerp(r_hist_in.Load(int3(px, 0)), cur, 1.0 / (n + 1.0));
    }
    else if (mode == 0u)
    {
        // 3 x 3 neighbourhood of fresh far samples: clamp box, and the fill for stale pixels.
        float4 mn = float4(1e30, 1e30, 1e30, 1e30);
        float4 mx = -mn;
        float4 sum = float4(0.0, 0.0, 0.0, 0.0);
        float cnt = 0.0;
        float dsum = 0.0;
        float dcnt = 0.0;
        int2 lim = int2(msz) - 1;
        for (int dy = -1; dy <= 1; dy++)
        {
            for (int dx = -1; dx <= 1; dx++)
            {
                int3 tap = int3(clamp(px + int2(dx, dy), int2(0, 0), lim), 0);
                // A terrain-clipped march is not evidence of clear sky. Keep it out
                // of both the history clamp and the sparse fill above a skyline.
                bool visible = aux.z < CL_NONE || r_aux.Load(tap).z >= CL_NONE;
                float4 c = r_far.Load(tap);
                if (visible && c.a >= 0.0)
                {
                    mn = min(mn, c);
                    mx = max(mx, c);
                    sum += c;
                    cnt += 1.0;
                }
                float dq = r_fdepth.Load(tap);
                if (visible && dq < CL_NONE)
                {
                    dsum += dq;
                    dcnt += 1.0;
                }
            }
        }
        float4 fill = cnt > 0.0 ? sum / cnt : float4(0.0, 0.0, 0.0, 1.0);
        if (!fresh)
            acc = fill;
        if (cf.prev_delta.w > 0.5)
        {
            // The far segment's mean cloud point in the previous camera's frame (direction
            // only where it is clear).
            float3 q = df < CL_NONE ? dir * df + cf.prev_delta.xyz - cloud_drift(dir, df) : dir;
            float4 clip = mul(cf.prev_view_proj, float4(q, 1.0));
            if (clip.w > 0.0)
            {
                float2 ndc = clip.xy / clip.w;
                float2 puv = float2(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
                if (all(puv >= 0.0) && all(puv <= 1.0))
                {
                    float4 hc = r_hist_in.SampleLevel(r_linear, puv, 0.0);
                    hc.rgb *= cf.ctl.y;
                    hc = cnt > 0.0 ? clamp(hc, mn, mx) : hc;
                    // Same decay per 4 frames when each pixel is marched every 4th frame.
                    float a = sparse ? 1.0 - pow(1.0 - cf.ctl.x, 4.0) : cf.ctl.x;
                    acc = fresh ? lerp(hc, cur, a) : hc;
                }
            }
        }
        // clouds-0012: a pixel whose current far march missed the cloud (a jittered thin edge)
        // while the accumulated history still holds some: no far depth would skip the aerial
        // perspective for that cloud light, leaving dark speckle along the silhouettes; take
        // the depth of its cloudy neighbours instead.
        if (df >= CL_NONE && acc.a < 0.999 && dcnt > 0.0)
            df = dsum / dcnt;
    }
    else if (!fresh)
        acc = float4(0.0, 0.0, 0.0, 1.0);
    r_hist_out.Store(px, acc);

    float4 nr = r_near.Load(int3(px, 0));
    float3 L = nr.rgb + nr.a * acc.rgb;
    float T = nr.a * acc.a;
    // Transmittance-weighted mean distance of the merged ray.
    float wn = 1.0 - nr.a;
    // (clouds-0010) no far depth (a stale pixel whose block has no fresh far sample): the far
    // part takes no weight, else aerial perspective at 1e12 m paints sky over the near cloud.
    float wf = df < CL_NONE ? nr.a * (1.0 - acc.a) : 0.0;
    float d = CL_NONE;
    if (wn + wf > 1e-4)
    {
        float dn = wn > 1e-4 ? aux.y : 0.0;
        float dfm = wf > 1e-4 ? df : 0.0;
        d = (wn * min(dn, 1e12) + wf * min(dfm, 1e12)) / (wn + wf);
    }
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
