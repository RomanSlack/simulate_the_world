// Reconstruction network in the render.taau slot (ADR 0164, proposed; STW_NEURAL=weights.bin).
// The torch twin is bench/neural/recon.py (gather, recon, Net size "s"): keep them equal.
// It only weights samples: each output pixel is a convex mix of the 3 x 3 jittered samples
// around it and the reprojected history (raw and clipped). Layers are 16 channels wide, so a
// layer's output is one float4x4 (no function-scope arrays). Activations are packed half floats.

struct NeuralParams
{
    float4x4 inv_vp, vp, vp_jit, inv_vp_jit, vp_prev; // as TaaParams (render-core taau.slang)
    float4 delta;
    float4 size; // w, h, pre-exposure over last frame's, 1 = no history
    uint4 flip;  // x: which half of nn_age this frame writes
};
[[vk::binding(200, 0)]] ConstantBuffer<NeuralParams> nnp;
[[vk::binding(201, 0)]] Texture2D<float4> nn_cur;
[[vk::binding(202, 0)]] Texture2D<float> nn_depth;
[[vk::binding(203, 0)]] Texture2D<float4> nn_hist;
[[vk::binding(204, 0)]] SamplerState nn_lin;
[[vk::binding(205, 0)]] Texture2D<float2> nn_motion;
[[vk::binding(206, 0)]] StructuredBuffer<float4> nn_w;
[[vk::binding(207, 0)]] RWStructuredBuffer<uint2> nn_act;
[[vk::binding(208, 0)]] RWStructuredBuffer<float> nn_age;
[[vk::binding(209, 0)]] [[vk::image_format("rgba16f")]] WTexture2D<float4> nn_out;

float nn_luma(float3 c) { return dot(c, float3(0.2126, 0.7152, 0.0722)); }
float3 nn_squash(float3 c) { return c / (1.0 + nn_luma(c)); }
float3 nn_ycocg(float3 c) { return float3(0.25 * c.r + 0.5 * c.g + 0.25 * c.b, 0.5 * c.r - 0.5 * c.b, -0.25 * c.r + 0.5 * c.g - 0.25 * c.b); }
float3 nn_gam(float3 c) { return min(pow(max(c, 0.0) / 0.4 + 1e-4, float3(1.0 / 2.2)), 1.6); }

float3 nn_catmull(float2 pos)
{
    float2 size = nnp.size.xy;
    float2 c = floor(pos - 0.5) + 0.5;
    float2 f = pos - c;
    float2 w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    float2 w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    float2 w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    float2 w3 = f * f * (-0.5 + 0.5 * f);
    float2 w12 = w1 + w2;
    float2 t12 = (c + w2 / w12) / size, t0 = (c - 1.0) / size, t3 = (c + 2.0) / size;
    float3 r = nn_hist.SampleLevel(nn_lin, float2(t12.x, t0.y), 0).rgb * (w12.x * w0.y)
             + nn_hist.SampleLevel(nn_lin, float2(t0.x, t12.y), 0).rgb * (w0.x * w12.y)
             + nn_hist.SampleLevel(nn_lin, float2(t12.x, t12.y), 0).rgb * (w12.x * w12.y)
             + nn_hist.SampleLevel(nn_lin, float2(t3.x, t12.y), 0).rgb * (w3.x * w12.y)
             + nn_hist.SampleLevel(nn_lin, float2(t12.x, t3.y), 0).rgb * (w12.x * w3.y);
    return max(r / (w12.x * w0.y + w0.x * w12.y + w12.x * w12.y + w3.x * w12.y + w12.x * w3.y), 0.0);
}

float nn_age_at(float2 pos)
{
    int2 lim = int2(nnp.size.xy) - 1;
    float2 p = pos - 0.5;
    int2 a = int2(floor(p));
    float2 f = p - float2(a);
    int2 b = clamp(a + 1, int2(0, 0), lim);
    a = clamp(a, int2(0, 0), lim);
    uint o = nnp.flip.x == 0u ? uint((lim.x + 1) * (lim.y + 1)) : 0u; // last frame's half
    int w = lim.x + 1;
    return lerp(lerp(nn_age[o + uint(a.y * w + a.x)], nn_age[o + uint(a.y * w + b.x)], f.x),
                lerp(nn_age[o + uint(b.y * w + a.x)], nn_age[o + uint(b.y * w + b.x)], f.x), f.y);
}

struct NnPixel
{
    int2 qi;
    float2 off;
    float3 cur, raw, clipped; // linear, linear, squashed
    float alpha, sigma, age, speed, spread, wsum;
    bool ok;
};

NnPixel nn_pixel(int2 px)
{
    NnPixel o;
    float2 size = nnp.size.xy;
    int2 lim = int2(size) - 1;
    float2 pc = float2(px) + 0.5;
    float2 ndc = float2(pc.x / size.x * 2.0 - 1.0, 1.0 - pc.y / size.y * 2.0);
    float4 dn = mul(nnp.inv_vp, float4(ndc, 1.0, 1.0));
    float4 cj = mul(nnp.vp_jit, float4(dn.xyz / dn.w, 0.0));
    float2 q = float2((cj.x / cj.w * 0.5 + 0.5) * size.x, (0.5 - cj.y / cj.w * 0.5) * size.y);
    o.qi = int2(floor(q));
    o.off = q - floor(q) - 0.5;
    float3 m1 = 0.0, m2 = 0.0;
    float4 cur = 0.0;
    o.wsum = 0.0;
    float dmax = 0.0, dmin = 1e9;
    int2 dpx = o.qi;
    for (int y = -1; y <= 1; y++)
        for (int x = -1; x <= 1; x++)
        {
            int2 p = clamp(o.qi + int2(x, y), int2(0, 0), lim);
            float4 c = max(nn_cur.Load(int3(p, 0)), 0.0);
            float3 yc = nn_ycocg(nn_squash(c.rgb));
            m1 += yc;
            m2 += yc * yc;
            float2 d = float2(x, y) - o.off;
            float w = exp(-2.29 * dot(d, d));
            cur += c * w;
            o.wsum += w;
            float dz = nn_depth.Load(int3(p, 0));
            dmin = min(dmin, dz);
            if (dz > dmax)
            {
                dmax = dz;
                dpx = o.qi + int2(x, y);
            }
        }
    cur /= o.wsum;
    o.cur = cur.rgb;
    o.alpha = cur.a;
    o.spread = saturate((dmax - dmin) / max(dmax, 1e-9));
    float2 dn2 = float2((float(dpx.x) + 0.5) / size.x * 2.0 - 1.0, 1.0 - (float(dpx.y) + 0.5) / size.y * 2.0);
    float4 wp = mul(nnp.inv_vp_jit, float4(dn2, dmax, 1.0));
    float4 pp = mul(nnp.vp_prev, float4(wp.xyz + nnp.delta.xyz * wp.w, wp.w));
    float4 pcur = mul(nnp.vp, wp);
    float2 mot = pp.xy / pp.w - pcur.xy / pcur.w + nn_motion.Load(int3(clamp(dpx, int2(0, 0), lim), 0));
    float2 pn = ndc + mot;
    o.ok = nnp.size.w < 0.5 && pp.w > 1e-12 && all(abs(pn) <= 1.0);
    o.speed = o.ok ? min(length(mot * size * 0.5), 1000.0) : 0.0;
    float2 hp = float2((pn.x * 0.5 + 0.5) * size.x, (0.5 - pn.y * 0.5) * size.y);
    o.raw = o.ok ? nn_catmull(hp) * nnp.size.z : o.cur;
    o.age = o.ok ? nn_age_at(hp) : 1.0;
    float3 mean = m1 / 9.0;
    float3 sigma = sqrt(max(m2 / 9.0 - mean * mean, 0.0));
    float3 r = nn_ycocg(nn_squash(o.raw)) - mean;
    float3 e = abs(r) / max(sigma, 1e-6);
    float3 c = mean + r / max(1.0, max(e.x, max(e.y, e.z)));
    o.clipped = float3(c.x + c.y - c.z, c.x + c.z, c.x - c.y - c.z);
    o.sigma = sigma.x;
    return o;
}

// Buffer layout, in uint2 (4 half floats): FEAT 12 and LOGITS 11 groups per 2 x 2 block, E, U 4;
// D0, D1 4 groups per 4 x 4 block. NB: blocks at half size.
int2 nn_half() { return int2(nnp.size.xy) / 2; }
uint nn_nb() { int2 h = nn_half(); return uint(h.x * h.y); }
// GLSL.std.450 packing: naga rejects the 16-bit integers of f32tof16
uint nn_pack(float2 v) { return spirv_asm { result:$$uint = OpExtInst glsl450 PackHalf2x16 $(v) }; }
float2 nn_unpack(uint u) { return spirv_asm { result:$$float2 = OpExtInst glsl450 UnpackHalf2x16 $(u) }; }
void nn_put(uint i, float4 v) { nn_act[i] = uint2(nn_pack(v.xy), nn_pack(v.zw)); }
float4 nn_get(uint i) { uint2 u = nn_act[i]; return float4(nn_unpack(u.x), nn_unpack(u.y)); }

// One 4-channel input group times its 16 x 4 weights at w (4 rows per output group).
void nn_mad(inout float4x4 a, uint w, float4 v)
{
    a[0] += float4(dot(nn_w[w], v), dot(nn_w[w + 1], v), dot(nn_w[w + 2], v), dot(nn_w[w + 3], v));
    a[1] += float4(dot(nn_w[w + 4], v), dot(nn_w[w + 5], v), dot(nn_w[w + 6], v), dot(nn_w[w + 7], v));
    a[2] += float4(dot(nn_w[w + 8], v), dot(nn_w[w + 9], v), dot(nn_w[w + 10], v), dot(nn_w[w + 11], v));
    a[3] += float4(dot(nn_w[w + 12], v), dot(nn_w[w + 13], v), dot(nn_w[w + 14], v), dot(nn_w[w + 15], v));
}

float4x4 nn_bias(uint w) { return float4x4(nn_w[w], nn_w[w + 1], nn_w[w + 2], nn_w[w + 3]); }

// 3 x 3 convolution at input position c: G groups in, 16 channels out, zero padding, ReLU.
float4x4 nn_conv3(uint w, uint base, int2 size, int2 c, uint G)
{
    float4x4 a = nn_bias(w);
    w += 4;
    for (int y = -1; y <= 1; y++)
        for (int x = -1; x <= 1; x++)
        {
            int2 p = c + int2(x, y);
            bool in_ = all(p >= 0) && all(p < size);
            for (uint g = 0; g < G; g++)
            {
                if (in_)
                    nn_mad(a, w, nn_get(base + uint(p.y * size.x + p.x) * G + g));
                w += 16;
            }
        }
    return max(a, 0.0);
}

void nn_put16(uint i, float4x4 a)
{
    nn_put(i, a[0]);
    nn_put(i + 1, a[1]);
    nn_put(i + 2, a[2]);
    nn_put(i + 3, a[3]);
}

// weight offsets (float4), written in this order by recon.py export
static const uint W_C1 = 0;                         // 4 + 9 x 12 x 16
static const uint W_D1 = W_C1 + 4 + 9 * 12 * 16;
static const uint W_D2 = W_D1 + 4 + 9 * 4 * 16;
static const uint W_D3 = W_D2 + 4 + 9 * 4 * 16;
static const uint W_U1 = W_D3 + 4 + 9 * 4 * 16;     // 4 + 8 x 16
static const uint W_C2 = W_U1 + 4 + 8 * 16;
static const uint W_OUT = W_C2 + 4 + 9 * 4 * 16;    // 11 biases, then 4 groups x 44 rows

[shader("compute")]
[numthreads(8, 8, 1)]
void nn_feat_cs(uint3 id : SV_DispatchThreadID)
{
    int2 hs = nn_half();
    if (any(int2(id.xy) >= hs))
        return;
    uint b = uint(int(id.y) * hs.x + int(id.x)) * 12;
    NnPixel p0 = nn_pixel(int2(id.xy) * 2), p1 = nn_pixel(int2(id.xy) * 2 + int2(1, 0));
    NnPixel p2 = nn_pixel(int2(id.xy) * 2 + int2(0, 1)), p3 = nn_pixel(int2(id.xy) * 2 + int2(1, 1));
    float3 a0 = nn_gam(p0.cur), a1 = nn_gam(p1.cur), a2 = nn_gam(p2.cur), a3 = nn_gam(p3.cur);
    nn_put(b, float4(a0.r, a1.r, a2.r, a3.r));
    nn_put(b + 1, float4(a0.g, a1.g, a2.g, a3.g));
    nn_put(b + 2, float4(a0.b, a1.b, a2.b, a3.b));
    a0 = nn_gam(p0.raw); a1 = nn_gam(p1.raw); a2 = nn_gam(p2.raw); a3 = nn_gam(p3.raw);
    nn_put(b + 3, float4(a0.r, a1.r, a2.r, a3.r));
    nn_put(b + 4, float4(a0.g, a1.g, a2.g, a3.g));
    nn_put(b + 5, float4(a0.b, a1.b, a2.b, a3.b));
    nn_put(b + 6, float4(p0.sigma, p1.sigma, p2.sigma, p3.sigma) * 4.0);
    nn_put(b + 7, log2(float4(p0.age, p1.age, p2.age, p3.age)) / 5.0);
    nn_put(b + 8, log(1.0 + float4(p0.speed, p1.speed, p2.speed, p3.speed)) / 3.0);
    nn_put(b + 9, float4(p0.spread, p1.spread, p2.spread, p3.spread));
    nn_put(b + 10, float4(p0.off.x, p1.off.x, p2.off.x, p3.off.x));
    nn_put(b + 11, float4(p0.off.y, p1.off.y, p2.off.y, p3.off.y));
}

uint nn_e() { return nn_nb() * 12; }
uint nn_d0() { return nn_nb() * 16; }
uint nn_d1() { return nn_nb() * 17; }
uint nn_u() { return nn_nb() * 18; }
uint nn_l() { return nn_nb() * 22; } // ends at 33

[shader("compute")]
[numthreads(8, 8, 1)]
void nn_c1_cs(uint3 id : SV_DispatchThreadID)
{
    int2 hs = nn_half();
    if (any(int2(id.xy) >= hs))
        return;
    nn_put16(nn_e() + uint(int(id.y) * hs.x + int(id.x)) * 4, nn_conv3(W_C1, 0, hs, int2(id.xy), 12));
}

[shader("compute")]
[numthreads(8, 8, 1)]
void nn_d1_cs(uint3 id : SV_DispatchThreadID)
{
    int2 hs = nn_half(), qs = hs / 2;
    if (any(int2(id.xy) >= qs))
        return;
    nn_put16(nn_d0() + uint(int(id.y) * qs.x + int(id.x)) * 4, nn_conv3(W_D1, nn_e(), hs, int2(id.xy) * 2, 4));
}

[shader("compute")]
[numthreads(8, 8, 1)]
void nn_d2_cs(uint3 id : SV_DispatchThreadID)
{
    int2 qs = nn_half() / 2;
    if (any(int2(id.xy) >= qs))
        return;
    nn_put16(nn_d1() + uint(int(id.y) * qs.x + int(id.x)) * 4, nn_conv3(W_D2, nn_d0(), qs, int2(id.xy), 4));
}

[shader("compute")]
[numthreads(8, 8, 1)]
void nn_d3_cs(uint3 id : SV_DispatchThreadID)
{
    int2 qs = nn_half() / 2;
    if (any(int2(id.xy) >= qs))
        return;
    nn_put16(nn_d0() + uint(int(id.y) * qs.x + int(id.x)) * 4, nn_conv3(W_D3, nn_d1(), qs, int2(id.xy), 4));
}

[shader("compute")]
[numthreads(8, 8, 1)]
void nn_u1_cs(uint3 id : SV_DispatchThreadID)
{
    int2 hs = nn_half(), qs = hs / 2;
    if (any(int2(id.xy) >= hs))
        return;
    uint i = uint(int(id.y) * hs.x + int(id.x)) * 4;
    uint j = uint(int(id.y / 2) * qs.x + int(id.x / 2)) * 4;
    float4x4 a = nn_bias(W_U1);
    for (uint g = 0; g < 4; g++)
        nn_mad(a, W_U1 + 4 + g * 16, nn_get(nn_e() + i + g));
    for (uint g = 0; g < 4; g++)
        nn_mad(a, W_U1 + 68 + g * 16, nn_get(nn_d0() + j + g));
    nn_put16(nn_u() + i, max(a, 0.0));
}

[shader("compute")]
[numthreads(8, 8, 1)]
void nn_c2_cs(uint3 id : SV_DispatchThreadID)
{
    int2 hs = nn_half();
    if (any(int2(id.xy) >= hs))
        return;
    float4x4 a = nn_conv3(W_C2, nn_u(), hs, int2(id.xy), 4);
    uint i = nn_l() + uint(int(id.y) * hs.x + int(id.x)) * 11;
    for (uint k = 0; k < 11; k++)
    {
        float4 v = nn_w[W_OUT + k];
        for (uint g = 0; g < 4; g++)
        {
            uint w = W_OUT + 11 + g * 44 + k * 4;
            v += float4(dot(nn_w[w], a[g]), dot(nn_w[w + 1], a[g]), dot(nn_w[w + 2], a[g]), dot(nn_w[w + 3], a[g]));
        }
        nn_put(i + k, v);
    }
}

[shader("compute")]
[numthreads(8, 8, 1)]
void nn_mix_cs(uint3 id : SV_DispatchThreadID)
{
    int2 size = int2(nnp.size.xy), hs = nn_half();
    int2 px = int2(id.xy);
    if (any(px >= size))
        return;
    NnPixel p = nn_pixel(px);
    int2 blk = min(px / 2, hs - 1);
    uint i = nn_l() + uint(blk.y * hs.x + blk.x) * 11;
    uint sub = uint((px.y & 1) * 2 + (px.x & 1));
    float3 t = 0.0;
    float n = 0.0;
    uint k = 0;
    for (int y = -1; y <= 1; y++)
        for (int x = -1; x <= 1; x++)
        {
            float2 d = float2(x, y) - p.off;
            float w = exp(clamp(nn_get(i + k)[sub] - 2.29 * dot(d, d), -40.0, 40.0));
            t += w * nn_squash(max(nn_cur.Load(int3(clamp(p.qi + int2(x, y), int2(0, 0), size - 1), 0)).rgb, 0.0));
            n += w;
            k++;
        }
    float wh = 0.0;
    if (p.ok)
    {
        float a = 0.1 + 0.3 * saturate(p.speed / 24.0);
        float ph = log(p.wsum * (1.0 - a) / a);
        float w0 = exp(clamp(nn_get(i + 9)[sub] + ph - 3.0, -40.0, 40.0)), w1 = exp(clamp(nn_get(i + 10)[sub] + ph, -40.0, 40.0));
        t += w0 * nn_squash(p.raw) + w1 * p.clipped;
        wh = (w0 + w1) / (n + w0 + w1);
        n += w0 + w1;
    }
    t /= n;
    float3 c = t / max(1.0 - nn_luma(t), 1e-4);
    nn_out.Store(id.xy, float4(c, p.alpha));
    uint o = nnp.flip.x == 0u ? 0u : uint(size.x * size.y);
    nn_age[o + uint(px.y * size.x + px.x)] = clamp(1.0 / ((1.0 - wh) * (1.0 - wh) + wh * wh / p.age), 1.0, 32.0);
}
