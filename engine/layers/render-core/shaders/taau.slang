// render.taau (render-core-0012, ADR 0024): temporal anti-aliasing, moved unchanged from
// apps/stw's app.taa (valley-view-0002). Rust side: src/taau.rs.
//
// Every layer renders with the camera rotated by a sub-pixel Halton offset (rotation
// jitter: a homography, so the jittered image position of any direction is exact whatever
// its depth). For each output pixel (unjittered frame):
//   1. its view direction, projected into the jittered frame, gives the current sample
//      position q; the current colour is a Blackman-Harris weighted 3 x 3 around q;
//   2. depth at q gives the camera-relative point, moved by the camera translation and
//      projected with last frame's unjittered view-projection: the history position
//      plus the surface's own motion from vis.motion (plants in the wind, ADR 0100);
//   3. history (Catmull-Rom) is clipped to the 3 x 3 neighbourhood's colour box in YCoCg
//      (variance clipping) and blended with the current colour, luminance weighted.
// Sky pixels (depth 0) reproject as directions (w = 0), so camera rotation keeps them.

struct VsOut
{
    float4 pos : SV_Position;
};

// One triangle covering the target.
[shader("vertex")]
VsOut fs_vs(uint vid : SV_VulkanVertexID)
{
    float2 p = float2(float((vid << 1) & 2u), float(vid & 2u));
    VsOut o;
    o.pos = float4(p * 2.0 - 1.0, 0.0, 1.0);
    return o;
}

struct TaaParams
{
    float4x4 inv_vp;      // unjittered camera-relative clip -> position (this frame)
    float4x4 vp;          // unjittered view-projection (this frame)
    float4x4 vp_jit;      // jittered view-projection (this frame, what the layers drew with)
    float4x4 inv_vp_jit;  // its inverse
    float4x4 vp_prev;     // last frame's unjittered view-projection
    float4 delta;         // xyz: camera position this frame minus last frame (m), w: weight at speed
    float4 params;        // x: blend weight of the current frame, y: 1 resets the history, zw: size
    float4 tune;          // x: clip box half-width in sigma, y: speed (px/frame) of full weight, z: 1 uses vis.motion, w: pre-exposure now / last frame
    float4 rest;          // x: clip half-width near rest, in sigma of the history's own spread (0: off), y: speed (px/frame) where rest ends
};

[[vk::binding(0, 0)]] ConstantBuffer<TaaParams> tp;
[[vk::binding(1, 0)]] Texture2D<float4> taa_cur;   // color.hdr
[[vk::binding(2, 0)]] Texture2D<float> taa_depth;  // vis.depth (reversed Z, 0 = sky)
[[vk::binding(3, 0)]] Texture2D<float4> taa_hist;  // last frame's output
[[vk::binding(4, 0)]] SamplerState taa_lin;
[[vk::binding(5, 0)]] Texture2D<float2> taa_motion; // vis.motion: NDC, this frame to the last

float3 rgb_to_ycocg(float3 c)
{
    return float3(0.25 * c.r + 0.5 * c.g + 0.25 * c.b, 0.5 * c.r - 0.5 * c.b, -0.25 * c.r + 0.5 * c.g - 0.25 * c.b);
}

float3 ycocg_to_rgb(float3 c)
{
    return float3(c.x + c.y - c.z, c.x + c.z, c.x - c.y - c.z);
}

// Catmull-Rom history fetch with 5 bilinear taps (Jimenez 2016, "Filmic SMAA").
float4 history_catmull_rom(float2 uv, float2 size)
{
    float2 pos = uv * size;
    float2 c = floor(pos - 0.5) + 0.5;
    float2 f = pos - c;
    float2 w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    float2 w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    float2 w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    float2 w3 = f * f * (-0.5 + 0.5 * f);
    float2 w12 = w1 + w2;
    float2 tc12 = (c + w2 / w12) / size;
    float2 tc0 = (c - 1.0) / size;
    float2 tc3 = (c + 2.0) / size;
    float4 r = taa_hist.SampleLevel(taa_lin, float2(tc12.x, tc0.y), 0) * (w12.x * w0.y)
             + taa_hist.SampleLevel(taa_lin, float2(tc0.x, tc12.y), 0) * (w0.x * w12.y)
             + taa_hist.SampleLevel(taa_lin, float2(tc12.x, tc12.y), 0) * (w12.x * w12.y)
             + taa_hist.SampleLevel(taa_lin, float2(tc3.x, tc12.y), 0) * (w3.x * w12.y)
             + taa_hist.SampleLevel(taa_lin, float2(tc12.x, tc3.y), 0) * (w12.x * w3.y);
    float wsum = w12.x * w0.y + w0.x * w12.y + w12.x * w12.y + w3.x * w12.y + w12.x * w3.y;
    return max(r / wsum, float4(0.0, 0.0, 0.0, 0.0));
}

[shader("fragment")]
float4 taa_fs(VsOut i) : SV_Target0
{
    float2 size = tp.params.zw;
    int2 lim = int2(size) - 1;
    float2 pc = i.pos.xy; // pixel centre, unjittered output frame
    float2 ndc = float2(pc.x / size.x * 2.0 - 1.0, 1.0 - pc.y / size.y * 2.0);
    // 1. direction of this pixel, into the jittered frame
    float4 dn = mul(tp.inv_vp, float4(ndc, 1.0, 1.0));
    float4 cj = mul(tp.vp_jit, float4(dn.xyz / dn.w, 0.0));
    float2 qn = cj.xy / cj.w;
    float2 q = float2((qn.x * 0.5 + 0.5) * size.x, (0.5 - qn.y * 0.5) * size.y);
    int2 qi = clamp(int2(floor(q)), int2(0, 0), lim);
    float2 off = q - (float2(qi) + 0.5);

    float3 m1 = float3(0.0, 0.0, 0.0);
    float3 m2 = float3(0.0, 0.0, 0.0);
    float4 cur = float4(0.0, 0.0, 0.0, 0.0);
    float wsum = 0.0;
    float dmax = 0.0;
    int2 dpx = qi;
    for (int y = -1; y <= 1; y++)
    {
        for (int x = -1; x <= 1; x++)
        {
            int2 p = clamp(qi + int2(x, y), int2(0, 0), lim);
            float4 c = taa_cur.Load(int3(p, 0));
            c.rgb = max(c.rgb, float3(0.0, 0.0, 0.0));
            float3 yc = rgb_to_ycocg(c.rgb / (1.0 + c.r * 0.2126 + c.g * 0.7152 + c.b * 0.0722));
            m1 += yc;
            m2 += yc * yc;
            float2 d = float2(x, y) - off;
            float w = exp(-2.29 * dot(d, d)); // Blackman-Harris fit (Karis 2014)
            cur += c * w;
            wsum += w;
            // nearest depth of the 3 x 3 (reversed Z: largest) for the motion vector,
            // so thin foreground edges reproject with the foreground
            float dz = taa_depth.Load(int3(p, 0));
            if (dz > dmax)
            {
                dmax = dz;
                dpx = p;
            }
        }
    }
    cur /= wsum;
    if (tp.params.y > 0.5)
        return cur;

    // 2. reprojection: the point at dpx (jittered frame), moved into last frame's camera
    float2 dn2 = float2((float(dpx.x) + 0.5) / size.x * 2.0 - 1.0, 1.0 - (float(dpx.y) + 0.5) / size.y * 2.0);
    float4 wp = mul(tp.inv_vp_jit, float4(dn2, dmax, 1.0));
    // shift the depth point back to this pixel's own direction (dpx can be a neighbour)
    float4 pprev = mul(tp.vp_prev, float4(wp.xyz + tp.delta.xyz * wp.w, wp.w));
    float4 pcur = mul(tp.vp, wp);
    if (pprev.w <= 1e-12 || pcur.w <= 1e-12)
        return cur;
    // motion of the depth sample between the two unjittered frames, applied to this pixel
    float2 motion_ndc = pprev.xy / pprev.w - pcur.xy / pcur.w + tp.tune.z * taa_motion.Load(int3(dpx, 0));
    float2 pndc = ndc + motion_ndc;
    float2 uv = float2(pndc.x * 0.5 + 0.5, 0.5 - pndc.y * 0.5);
    if (any(uv < 0.0) || any(uv > 1.0))
        return cur;

    // 3. clip and blend
    float4 hist = history_catmull_rom(uv, size);
    hist.rgb *= tp.tune.w; // the history holds radiance x last frame's pre_exposure
    float3 mean = m1 / 9.0;
    float3 sigma = sqrt(max(m2 / 9.0 - mean * mean, float3(0.0, 0.0, 0.0)));
    float3 hy = rgb_to_ycocg(hist.rgb / (1.0 + dot(hist.rgb, float3(0.2126, 0.7152, 0.0722))));
    float speed = length(motion_ndc * size * 0.5);
    float still = 1.0 - saturate(speed / max(tp.rest.y, 1e-6));
    float3 box = tp.tune.x * sigma;
    if (still * tp.rest.x > 0.0)
    {
        // A blade thinner than a pixel is missed by most frames' 3 x 3, whose narrow box then
        // clips it out of the history. Near rest the box also holds the history's own spread:
        // detail the history already has stays while the means agree, and a real change of
        // shading moves the mean out of that spread and still clips.
        float3 h1 = hy, h2 = hy * hy;
        for (int k = 0; k < 4; k++)
        {
            float2 o = float2((k & 1) != 0 ? 1.0 : -1.0, (k & 2) != 0 ? 1.0 : -1.0);
            float3 h = taa_hist.SampleLevel(taa_lin, uv + o / size, 0).rgb * tp.tune.w;
            h = rgb_to_ycocg(h / (1.0 + dot(h, float3(0.2126, 0.7152, 0.0722))));
            h1 += h;
            h2 += h * h;
        }
        h1 /= 5.0;
        box = max(box, still * tp.rest.x * sqrt(max(h2 / 5.0 - h1 * h1, float3(0.0, 0.0, 0.0))));
    }
    float3 r = hy - mean;
    float3 ext = max(abs(r) / max(box, float3(1e-6, 1e-6, 1e-6)), float3(1.0, 1.0, 1.0));
    float s = max(ext.x, max(ext.y, ext.z));
    hy = mean + r / s;
    float3 hrgb = ycocg_to_rgb(hy);
    hrgb = hrgb / max(1.0 - dot(hrgb, float3(0.2126, 0.7152, 0.0722)), 1e-4); // undo the luma weight
    float a = lerp(tp.params.x, tp.delta.w, saturate(speed / tp.tune.y));
    float wc = a / (1.0 + dot(cur.rgb, float3(0.2126, 0.7152, 0.0722)));
    float wh = (1.0 - a) / (1.0 + dot(hrgb, float3(0.2126, 0.7152, 0.0722)));
    float3 outc = (cur.rgb * wc + hrgb * wh) / (wc + wh);
    float outa = lerp(hist.a, cur.a, a);
    return float4(outc, outa);
}
