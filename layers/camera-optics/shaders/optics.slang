// camera-optics observer passes. Input: color.hdr = linear Rec.709 radiance
// (W m^-2 sr^-1 per channel) times pre_exposure. Output: color.display, sRGB-encoded
// bytes for the display. Constants and their sources: src/photometry.rs, src/eye.rs,
// src/exposure.rs. Layout of OpticsParams must match src/pass.rs.

struct OpticsParams
{
    uint4 dims;      // x width, y height, z mode (0 camera, 1 eye), w frame index
    uint4 misc;      // x noise seed, y blur radius px (0 = none), z glare source count, w camera look (0 off, 1 on)
    float4 scale;    // x 1/pre_exposure, y camera: 683/L_sat; eye: cone scale m_c / display peak, z blur sigma px, w highlight knee
    float4 scot;     // xyz scotopic cd/m^2 per unit Rec.709 radiance, w eye: rod scale m_r / display peak
    float4 sensor;   // x full-well electrons at this ISO, y read noise e-, z vignetting on (1/0), w eye age
    float4 view;     // x tan(half fov y), y aspect (w/h), z eye pigmentation p, w S:P ratio of glare light
    float4 wb;       // xyz white-balance gains (camera) / scotopic tint (eye, luminance 1), w camera: deep-shadow chroma on (1/0)
    float4 cam_fwd;  // xyz camera basis in any frame shared with glare_dir
    float4 cam_right;
    float4 cam_up;
    float4 glare_dir[2]; // xyz unit direction to source, w illuminance at the eye (lux)
    float4 glare_rgb[2]; // xyz luminance-normalised colour of the source
    float4 lens;     // camera: xyz lensfun pa vignetting k1 k2 k3 (r = 1 at the half-diagonal), w on (1/0)
    float4 look;     // camera look (misc.w = 1): x grade power, y grade saturation, z display dither on (1/0), w exposure offset, stops
    float4 look_hl;  // camera look highlight shoulder: x start, y end (stops over grey after the look's exposure), z strength (0 = off), w unused
    // camera-optics-0015 (camera only; all zero = off, byte-identical to before)
    float4 optic;    // x radial distortion k1 (r = 1 at the half-diagonal), y R and z B magnification vs G (lateral CA), w veiling glare fraction
    float4 engine;   // x in-camera sharpening amount (per axis, 3-tap), y camera-processed noise: chroma share kept (0 = white per-channel noise), z glare kernel normalisation, w glare core radius (low-res texels)
    float4 grade;    // x, y look grade choices (misc.w = 1): split-tone strength, saturation after the curve; z camera chroma PSF sigma px (0 = chroma as luma), w JPEG quality (jpeg pass)
    uint4 glare_dims; // xy low-res glare grid size, z downsample factor, w unused
    float4 jpeg_q[32]; // JPEG quantisers (jpeg pass): [0, 16) luma, [16, 32) chroma, row order (v, u), 4 per float4
};

[[vk::binding(0, 0)]] ConstantBuffer<OpticsParams> P;

static const float3 REC709_Y = float3(0.2126729, 0.7151522, 0.0721750);
static const float KM = 683.0;

// Meter histogram: 128 bins of log2(cd/m^2) from -20 to +34 (src/exposure.rs).
static const uint HIST_BINS = 128;
static const float HIST_LOG2_MIN = -20.0;
static const float HIST_LOG2_STEP = 54.0 / 128.0;

uint pcg(uint v)
{
    uint s = v * 747796405u + 2891336453u;
    uint w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
    return (w >> 22u) ^ w;
}

// Two independent standard normal samples from integer inputs (deterministic noise).
float2 gauss2(uint2 px, uint frame, uint seed)
{
    uint h1 = pcg(px.x ^ pcg(px.y ^ pcg(frame ^ pcg(seed))));
    uint h2 = pcg(h1 ^ 0x9e3779b9u);
    float u1 = (float(h1 >> 8) + 0.5) * (1.0 / 16777216.0);
    float u2 = float(h2 >> 8) * (1.0 / 16777216.0);
    float r = sqrt(-2.0 * log(u1));
    float a = 6.28318530718 * u2;
    return float2(r * cos(a), r * sin(a));
}

float3 view_dir(uint2 px)
{
    float2 ndc = (float2(px) + 0.5) / float2(P.dims.xy) * 2.0 - 1.0;
    float3 d = P.cam_fwd.xyz + ndc.x * P.view.x * P.view.y * P.cam_right.xyz - ndc.y * P.view.x * P.cam_up.xyz;
    return normalize(d);
}

// CIE general disability glare equation (CIE 146:2002), sr^-1, theta in degrees.
float glare_psf(float theta_deg, float age, float p)
{
    float t = clamp(theta_deg, 0.1, 100.0);
    float a = 1.0 + pow(age / 62.5, 4.0);
    return 10.0 / (t * t * t) + (5.0 / (t * t) + 0.1 * p / t) * a + 0.0025 * p;
}

float srgb_encode(float x)
{
    x = saturate(x);
    return x <= 0.0031308 ? 12.92 * x : 1.055 * pow(x, 1.0 / 2.4) - 0.055;
}

float srgb_decode(float v)
{
    return v <= 0.04045 ? v / 12.92 : pow((v + 0.055) / 1.055, 2.4);
}

// Deep-shadow chroma of camera JPEGs relative to midtones (pass.rs SHADOW_CHROMA, measured):
// knots (display L*, factor) (5, 0.72), (11.5, 0.92), (20, 0.94), (40, 1).
float shadow_chroma_factor(float l)
{
    if (l < 2.0)
        return 1.0; // below the population data (pass.rs SHADOW_CHROMA_MIN_L): untouched
    if (l <= 5.0)
        return 0.72;
    if (l <= 11.5)
        return lerp(0.72, 0.92, (l - 5.0) / 6.5);
    if (l <= 20.0)
        return lerp(0.92, 0.94, (l - 11.5) / 8.5);
    if (l <= 40.0)
        return lerp(0.94, 1.0, (l - 20.0) / 20.0);
    return 1.0;
}

// Scales chroma of a linear display colour around its luminance by the factor at its L*.
float3 shadow_chroma(float3 y)
{
    float yl = dot(y, REC709_Y);
    float l = yl > 0.008856 ? 116.0 * pow(yl, 1.0 / 3.0) - 16.0 : 903.3 * yl;
    return max(yl + shadow_chroma_factor(l) * (y - yl), 0.0);
}

// Measured renderings (pass.rs PHONE_CURVE, CAMERA_CURVE and their saturations): linear
// display value at log2(signal / metered level) = -9 .. 5.
static const float PHONE_SATURATION = 1.481;
static const float CAMERA_SATURATION = 0.984;
static const float ISO_METER_FRACTION = 0.104; // q K / 78: metered level, fraction of saturation

// PHONE_CURVE = { 0.0001, 0.00012, 0.00023, 0.00025, 0.00034, 0.00078, 0.00324, 0.01465, 0.0541, 0.1451, 0.25668, 0.3648, 0.50086, 0.67348, 0.84608 }
// CAMERA_CURVE = { 0.00005, 0.00042, 0.00092, 0.00096, 0.00129, 0.00289, 0.00624, 0.01697, 0.05384, 0.15301, 0.34733, 0.60596, 0.76893, 0.83494, 0.89906 }
// Knot i of either curve, read with a select tree rather than a runtime-indexed static const
// array (those became function-scope copies zero-initialised per pixel: render-core-0013).
float curve_at(bool phone, int i)
{
    float p = (i <= 7 ? (i <= 3 ? (i <= 1 ? (i <= 0 ? 0.0001 : 0.00012) : (i <= 2 ? 0.00023 : 0.00025)) : (i <= 5 ? (i <= 4 ? 0.00034 : 0.00078) : (i <= 6 ? 0.00324 : 0.01465))) : (i <= 11 ? (i <= 9 ? (i <= 8 ? 0.0541 : 0.1451) : (i <= 10 ? 0.25668 : 0.3648)) : (i <= 13 ? (i <= 12 ? 0.50086 : 0.67348) : 0.84608)));
    float c = (i <= 7 ? (i <= 3 ? (i <= 1 ? (i <= 0 ? 0.00005 : 0.00042) : (i <= 2 ? 0.00092 : 0.00096)) : (i <= 5 ? (i <= 4 ? 0.00129 : 0.00289) : (i <= 6 ? 0.00624 : 0.01697))) : (i <= 11 ? (i <= 9 ? (i <= 8 ? 0.05384 : 0.15301) : (i <= 10 ? 0.34733 : 0.60596)) : (i <= 13 ? (i <= 12 ? 0.76893 : 0.83494) : 0.89906)));
    return phone ? p : c;
}

// Interpolated in log-log; linear below the first knot, up to 1 at log2 x = 6.
float measured_curve(bool phone, float x)
{
    float l = log2(max(x, 1e-12)) + 9.0;
    if (l <= 0.0)
        return curve_at(phone, 0) * exp2(l);
    if (l >= 14.0)
        return min(exp2(lerp(log2(curve_at(phone, 14)), 0.0, saturate(l - 14.0))), 1.0);
    int i = int(floor(l));
    return exp2(lerp(log2(curve_at(phone, i)), log2(curve_at(phone, i + 1)), l - float(i)));
}

// Cinematic look (camera-optics-0014; pass.rs `Look`): AgX tone mapping after linear HDR, as
// in three.js (MIT; Filament's fit of Blender's AgX, Troy Sobotka), then an optional
// ASC CDL grade in AgX's display-encoded space, as Blender's AgX looks. Input: scene-linear
// Rec.709 with middle grey at 0.18. Output: linear Rec.709 display values in [0, 1].
// Matrices are listed by column, as GLSL's mat3 constructor (mul_cols).
float3 mul_cols(float3 c0, float3 c1, float3 c2, float3 v)
{
    return c0 * v.x + c1 * v.y + c2 * v.z;
}

float3 agx_contrast(float3 x)
{
    float3 x2 = x * x;
    float3 x4 = x2 * x2;
    return 15.5 * x4 * x2 - 40.14 * x4 * x + 31.96 * x4 - 6.868 * x2 * x + 0.4298 * x2 + 0.1191 * x - 0.00232;
}

float3 agx_look(float3 x)
{
    const float AGX_MIN_EV = -12.47393; // log2(2^-10 * 0.18)
    const float AGX_MAX_EV = 4.026069;  // log2(2^6.5 * 0.18)
    x = mul_cols(float3(0.6274, 0.0691, 0.0164), float3(0.3293, 0.9195, 0.0880), float3(0.0433, 0.0113, 0.8956), x * exp2(P.look.w));
    x = mul_cols(float3(0.856627153315983, 0.137318972929847, 0.11189821299995),
                 float3(0.0951212405381588, 0.761241990602591, 0.0767994186031903),
                 float3(0.0482516061458583, 0.101439036467562, 0.811302368396859), x);
    x = saturate((log2(max(x, 1e-10)) - AGX_MIN_EV) / (AGX_MAX_EV - AGX_MIN_EV));
    x = agx_contrast(x);
    // Grade (ASC CDL power and saturation around Rec.709 luma); power 1, saturation 1 = none.
    float luma = dot(x, float3(0.2126, 0.7152, 0.0722));
    x = pow(max(x, 0.0), float3(P.look.x, P.look.x, P.look.x));
    x = luma + P.look.y * (x - luma);
    x = mul_cols(float3(1.1271005818144368, -0.1413297634984383, -0.14132976349843826),
                 float3(-0.11060664309660323, 1.157823702216272, -0.11060664309660294),
                 float3(-0.016493938717834573, -0.016493938717834257, 1.2519364065950405), x);
    x = pow(max(x, 0.0), float3(2.2, 2.2, 2.2));
    x = mul_cols(float3(1.6605, -0.1246, -0.0182), float3(-0.5876, 1.1329, -0.1006), float3(-0.0728, -0.0083, 1.1187), x);
    return saturate(x);
}

// Highlight shoulder after AgX (camera-optics-0014 follow-up; pass.rs `agx_display`): AgX's
// white is 6.5 stops over grey, so bright cumulus lands grey. Display luminance is pulled
// towards white by a smoothstep in scene stops over grey (start to end) times the strength;
// the colour is scaled with its luminance (hue kept) and its chroma reduced only where a
// channel would pass 1. Below the start the AgX result is untouched, so shadows do not lift.
float3 highlight_shoulder(float3 y, float3 scene)
{
    if (P.look_hl.z <= 0.0)
        return y;
    float stops = log2(max(dot(scene, REC709_Y), 1e-10) / 0.18);
    float h = P.look_hl.z * smoothstep(P.look_hl.x, P.look_hl.y, stops);
    float yl = max(dot(y, REC709_Y), 1e-10);
    float yt = yl + (1.0 - yl) * h;
    float3 c = y * (yt / yl);
    float m = max(c.r, max(c.g, c.b));
    if (m > 1.0)
        c = yt + (c - yt) * ((1.0 - yt) / max(m - yt, 1e-10));
    return saturate(c);
}

// ---------------------------------------------------------------------------------
// camera_optics.meter: log-luminance histogram of the frame (integer atomics, so the
// result is independent of thread order).

[[vk::binding(1, 0)]] Texture2D<float4> hdr_in;
[[vk::binding(2, 0)]] RWStructuredBuffer<uint> hist;

groupshared uint local_hist[HIST_BINS];

[shader("compute")]
[numthreads(16, 16, 1)]
void meter(uint3 id : SV_DispatchThreadID, uint gi : SV_GroupIndex)
{
    if (gi < HIST_BINS)
        local_hist[gi] = 0u;
    GroupMemoryBarrierWithGroupSync();
    if (all(id.xy < P.dims.xy))
    {
        float3 rad = hdr_in.Load(int3(id.xy, 0)).rgb * P.scale.x;
        float l = max(KM * dot(rad, REC709_Y), 1e-30);
        int b = int(floor((log2(l) - HIST_LOG2_MIN) / HIST_LOG2_STEP));
        uint bin = uint(clamp(b, 0, int(HIST_BINS) - 1));
        InterlockedAdd(local_hist[bin], 1u);
    }
    GroupMemoryBarrierWithGroupSync();
    if (gi < HIST_BINS && local_hist[gi] != 0u)
        InterlockedAdd(hist[gi], local_hist[gi]);
}

// ---------------------------------------------------------------------------------
// camera_optics.observe: scene radiance -> observer signal (linear).
// Camera: fraction of sensor saturation (before noise). Eye: fraction of display peak.

[[vk::binding(3, 0)]] [[vk::image_format("rgba16f")]] WTexture2D<float4> lin_out;

// Bilinear read of color.hdr at a continuous pixel position (pixel centres at +0.5), clamped.
float3 hdr_bilinear(float2 pos)
{
    float2 q = clamp(pos - 0.5, float2(0.0, 0.0), float2(P.dims.xy) - 1.0);
    int2 i = int2(floor(q));
    int2 j = min(i + 1, int2(P.dims.xy) - 1);
    float2 f = q - float2(i);
    float3 a = lerp(hdr_in.Load(int3(i, 0)).rgb, hdr_in.Load(int3(j.x, i.y, 0)).rgb, f.x);
    float3 b = lerp(hdr_in.Load(int3(i.x, j.y, 0)).rgb, hdr_in.Load(int3(j, 0)).rgb, f.x);
    return lerp(a, b, f.y);
}

// Lens geometry (camera-optics-0015): radial distortion k1 (barrel < 0) scaled so the corners
// stay in frame, and lateral chromatic aberration as a per-channel magnification against G.
// Image point x shows the scene at x (1 + k1) / ((1 + k1 r^2)(1 + m_c)), r = |x| / half-diagonal.
float3 hdr_lens(uint2 px)
{
    float2 h = 0.5 * float2(P.dims.xy);
    float2 d = float2(px) + 0.5 - h;
    float r2 = dot(d, d) / dot(h, h);
    float g = (1.0 + P.optic.x) / (1.0 + P.optic.x * r2);
    float3 c;
    c.r = hdr_bilinear(h + d * (g / (1.0 + P.optic.y))).r;
    c.g = P.optic.x == 0.0 ? hdr_in.Load(int3(px, 0)).g : hdr_bilinear(h + d * g).g;
    c.b = hdr_bilinear(h + d * (g / (1.0 + P.optic.z))).b;
    return c;
}

[shader("compute")]
[numthreads(8, 8, 1)]
void observe(uint3 id : SV_DispatchThreadID)
{
    if (any(id.xy >= P.dims.xy))
        return;
    bool lens_geom = P.dims.z == 0u && any(P.optic.xyz != 0.0);
    float3 rad = (lens_geom ? hdr_lens(id.xy) : hdr_in.Load(int3(id.xy, 0)).rgb) * P.scale.x;
    float3 c;
    if (P.dims.z == 0u)
    {
        // Camera: exposure = 683 / L_sat, so a neutral at L_sat reaches 1.0.
        c = rad * P.scale.y * P.wb.xyz;
        if (P.lens.w > 0.5)
        {
            // Measured lens (pass.rs CameraObserver::lens_vignetting), cos^4 included.
            float2 h = 0.5 * float2(P.dims.xy);
            float2 d = (float2(id.xy) + 0.5 - h);
            float r2 = dot(d, d) / dot(h, h);
            c *= max(1.0 + r2 * (P.lens.x + r2 * (P.lens.y + r2 * P.lens.z)), 0.0);
        }
        else if (P.sensor.z > 0.5)
        {
            float cos_t = dot(view_dir(id.xy), P.cam_fwd.xyz);
            c *= cos_t * cos_t * cos_t * cos_t; // natural vignetting (cos^4 law)
        }
    }
    else
    {
        // Eye: photopic colour (cd/m^2 per channel) and rod signal (scotopic cd/m^2).
        float3 lum = KM * rad;
        float ls = dot(rad, P.scot.xyz);
        float3 dir = view_dir(id.xy);
        for (uint k = 0u; k < P.misc.z; k++)
        {
            float cos_t = clamp(dot(dir, P.glare_dir[k].xyz), -1.0, 1.0);
            float theta = degrees(acos(cos_t));
            float veil = P.glare_dir[k].w * glare_psf(theta, P.sensor.w, P.view.z);
            lum += veil * P.glare_rgb[k].xyz;
            ls += veil * P.view.w;
        }
        float l = dot(lum, REC709_Y);
        // Ferwerda et al. 1996: cone and rod signals each scaled by their threshold
        // ratio to the display; rods weighted by their share at this luminance
        // (Hunt 1995 via Krawczyk et al. 2005), drawn in the scotopic tint.
        float sigma = 0.04 / (0.04 + l);
        c = P.scale.y * lum + (sigma * P.scot.w * ls) * P.wb.xyz;
    }
    lin_out.Store(id.xy, float4(c, 1.0));
}

// ---------------------------------------------------------------------------------
// camera_optics.glare_down and camera_optics.glare_conv (camera-optics-0015): the lens's veiling
// glare. The linear signal is box-averaged onto a low-res grid (glare_dims.z pixels per texel),
// then every texel gathers all others through the glare spread function
// k(d) = (d^2 + r0^2)^-1.25 (d in texels; normalised to unit integral over the plane, so light
// leaving the frame is lost as in a real lens). finish mixes (1 - g) sharp + g glare.

[[vk::binding(7, 0)]] Texture2D<float4> glare_src;
[[vk::binding(8, 0)]] [[vk::image_format("rgba16f")]] WTexture2D<float4> glare_dst;

// One workgroup of 64 threads per glare texel (dispatch = glare grid): each thread gathers a strided
// share, then a groupshared reduction (one thread per texel left the GPU idle: 0.08 ms).
groupshared float3 glare_red[64];

float3 glare_reduce(uint gi, float3 v)
{
    glare_red[gi] = v;
    GroupMemoryBarrierWithGroupSync();
    for (uint s = 32u; s > 0u; s >>= 1u)
    {
        if (gi < s)
            glare_red[gi] += glare_red[gi + s];
        GroupMemoryBarrierWithGroupSync();
    }
    return glare_red[0];
}

[shader("compute")]
[numthreads(64, 1, 1)]
void glare_down(uint3 g : SV_GroupID, uint gi : SV_GroupIndex)
{
    int f = int(P.glare_dims.z);
    int2 o = int2(g.xy) * f;
    int2 hi = int2(P.dims.xy) - 1;
    float3 acc = 0.0;
    for (int k = int(gi); k < f * f; k += 64)
        acc += glare_src.Load(int3(min(o + int2(k % f, k / f), hi), 0)).rgb;
    float3 sum = glare_reduce(gi, acc);
    if (gi == 0u)
        glare_dst.Store(g.xy, float4(sum / float(f * f), 1.0));
}

[shader("compute")]
[numthreads(64, 1, 1)]
void glare_conv(uint3 g : SV_GroupID, uint gi : SV_GroupIndex)
{
    float r02 = P.engine.w * P.engine.w;
    uint n = P.glare_dims.x * P.glare_dims.y;
    float3 acc = 0.0;
    for (uint k = gi; k < n; k += 64u)
    {
        uint x = k % P.glare_dims.x;
        uint y = k / P.glare_dims.x;
        float dx = float(int(x) - int(g.x));
        float dy = float(int(y) - int(g.y));
        float q = dx * dx + dy * dy + r02;
        acc += glare_src.Load(int3(x, y, 0)).rgb * rsqrt(q * q * sqrt(q)); // q^-1.25
    }
    float3 sum = glare_reduce(gi, acc);
    if (gi == 0u)
        glare_dst.Store(g.xy, float4(sum * P.engine.z, 1.0));
}

[[vk::binding(9, 0)]] Texture2D<float4> glare_tex;

// Bilinear read of the glare grid at a full-resolution pixel.
float3 glare_at(uint2 px)
{
    float2 q = clamp((float2(px) + 0.5) / float(P.glare_dims.z) - 0.5, float2(0.0, 0.0), float2(P.glare_dims.xy) - 1.0);
    int2 i = int2(floor(q));
    int2 j = min(i + 1, int2(P.glare_dims.xy) - 1);
    float2 f = q - float2(i);
    float3 a = lerp(glare_tex.Load(int3(i, 0)).rgb, glare_tex.Load(int3(j.x, i.y, 0)).rgb, f.x);
    float3 b = lerp(glare_tex.Load(int3(i.x, j.y, 0)).rgb, glare_tex.Load(int3(j, 0)).rgb, f.x);
    return lerp(a, b, f.y);
}

// Sensor noise, unit normal per channel. Camera-processed (engine.y = b > 0, camera-optics-0015): the
// white per-photosite noise through a 5-tap cross (0.5 centre, 0.125 each neighbour), renormalised
// to unit variance, as a demosaic correlates neighbouring pixels (reference photos' sky noise
// spectrum: high band 1.6 to 2.8 stops under the mid band; the cross gives 1.7), then the JPEG
// engine's chroma noise reduction keeps fraction b of the chroma part at unit total variance.
float3 camera_nr(float3 n)
{
    float b = P.engine.y;
    float m = (n.x + n.y + n.z) / 3.0;
    float a = sqrt(max(3.0 * (1.0 - b * b * (2.0 / 3.0)), 0.0)); // var(m) = 1/3, var(n - m) = 2/3
    return 1.78885438 * (a * m + b * (n - m)); // 1 / sqrt(0.5^2 + 4 0.125^2): cross renormalised
}

// Shot and read noise for one pixel: rows 0 and 1 of the result (one hash chain serves both).
float3x3 noise_pair(int2 px)
{
    float2 n0 = gauss2(uint2(px), P.dims.w, P.misc.x);
    float2 n1 = gauss2(uint2(px), P.dims.w, P.misc.x ^ 0x68e31da4u);
    float2 n2 = gauss2(uint2(px), P.dims.w, P.misc.x ^ 0x1b873593u);
    return float3x3(float3(n0.x, n0.y, n1.x), float3(n1.y, n2.x, n2.y), float3(0.0, 0.0, 0.0));
}

// Unit-normal shot (row 0) and read (row 1) noise, white or camera-processed (engine.y > 0).
float3x3 sensor_noise(int2 px)
{
    float3x3 c = noise_pair(px);
    if (P.engine.y <= 0.0)
        return c;
    float3x3 s = noise_pair(px + int2(1, 0)) + noise_pair(px - int2(1, 0)) + noise_pair(px + int2(0, 1)) + noise_pair(px - int2(0, 1));
    float3x3 n = 0.5 * c + 0.125 * s;
    return float3x3(camera_nr(n[0]), camera_nr(n[1]), float3(0.0, 0.0, 0.0));
}

// Photo look grade choices (camera-optics-0015, `--look photo`; not a camera measurement), in
// display-encoded values: a blue lift in the shadows, a warm push in the highlights (split tone,
// after github.com/Leonxlnx/watershed post.frag), then saturation around Rec.709 luma.
float3 grade_split(float3 s)
{
    float k = P.grade.x;
    s += k * float3(0.009, 0.021, 0.029) * (1.0 - s);
    float l = dot(s, float3(0.2126, 0.7152, 0.0722));
    s += k * float3(0.012, 0.006, -0.013) * smoothstep(0.46, 0.92, l);
    l = dot(s, float3(0.2126, 0.7152, 0.0722));
    return saturate(l + P.grade.y * (s - l));
}

// ---------------------------------------------------------------------------------
// camera_optics.blur_h and camera_optics.finish: separable Gaussian (lens or acuity),
// then sensor noise and tone curve (camera) or highlight compression (eye), sRGB bytes.

[[vk::binding(4, 0)]] Texture2D<float4> blur_src;
[[vk::binding(5, 0)]] [[vk::image_format("rgba16f")]] WTexture2D<float4> blur_dst;
[[vk::binding(6, 0)]] [[vk::image_format("rgba8")]] WTexture2D<float4> display_out;

// Gaussian tap (sigma = scale.z; sigma 0 = a delta, for sharpening alone).
float blur_tap(int i, float inv)
{
    return P.scale.z > 0.0 ? exp(float(i * i) * inv) : (i == 0 ? 1.0 : 0.0);
}

// One axis of the lens PSF core (Gaussian, sigma scale.z), convolved with the camera's 3-tap
// sharpening [-a, 1 + 2a, -a] per axis (engine.x = a; camera-optics-0015). Weights are normalised
// by the Gaussian's sum; the sharpening taps sum to 0, so flat areas keep their value.
float3 blur_line(int2 px, int2 axis)
{
    int r = int(P.misc.y);
    if (r == 0)
        return blur_src.Load(int3(px, 0)).rgb;
    float inv = -0.5 / max(P.scale.z * P.scale.z, 1e-6);
    float a = P.engine.x;
    // Chroma PSF (camera-optics-0015): demosaic interpolation and 4:2:0 subsampling leave a camera
    // JPEG's colour softer than its luma; chroma takes a wider Gaussian (grade.z), luma keeps the lens.
    bool chroma = P.dims.z == 0u && P.grade.z > 0.0;
    float invc = -0.5 / max(P.grade.z * P.grade.z, 1e-6);
    float3 acc = 0.0;
    float3 accc = 0.0;
    float wsum = 0.0;
    float wc = 0.0;
    int2 hi = int2(P.dims.xy) - 1;
    for (int i = -r; i <= r; i++)
    {
        float g = blur_tap(i, inv);
        float w = g + a * (2.0 * g - blur_tap(i - 1, inv) - blur_tap(i + 1, inv));
        float3 v = blur_src.Load(int3(clamp(px + i * axis, int2(0, 0), hi), 0)).rgb;
        acc += w * v;
        wsum += g;
        if (chroma)
        {
            float gc = exp(float(i * i) * invc);
            accc += gc * v;
            wc += gc;
        }
    }
    float3 o = acc / wsum;
    if (chroma)
    {
        float3 oc = accc / wc;
        o = oc + dot(o - oc, REC709_Y); // luma of the lens path, chroma of the wide one
    }
    return o;
}

[shader("compute")]
[numthreads(8, 8, 1)]
void blur_h(uint3 id : SV_DispatchThreadID)
{
    if (any(id.xy >= P.dims.xy))
        return;
    blur_dst.Store(id.xy, float4(blur_line(int2(id.xy), int2(1, 0)), 1.0));
}

// The display value of one pixel (sRGB-encoded, 0..1): camera or eye. `finish` stores it; the
// JPEG pass (camera-optics-0015) computes it for a whole 16 x 16 block first.
float3 finish_pixel(uint2 idxy)
{
    uint3 id = uint3(idxy, 0u);
    float3 c = blur_line(int2(id.xy), int2(0, 1));
    if (P.dims.z == 0u)
    {
        if (P.optic.w > 0.0)
            c = (1.0 - P.optic.w) * c + P.optic.w * glare_at(id.xy); // veiling glare (energy kept)
        // Sensor: photon shot noise (Poisson, Gaussian approximation) plus read noise,
        // in electrons, seeded by (pixel, frame, seed) only.
        float fwc = P.sensor.x;
        float3 e = max(c, 0.0) * fwc;
        float3x3 nz = sensor_noise(int2(id.xy));
        e += sqrt(e) * nz[0] + P.sensor.y * nz[1];
        if (P.misc.w != 0u)
        {
            // Cinematic look: replaces the response curve and the shadow chroma; no sensor
            // clip, so AgX's shoulder rolls highlights off up to 6.5 stops over grey. The
            // metered level (10.4% of saturation) is AgX's middle grey 0.18.
            float3 scene = max(e / fwc, 0.0) * (0.18 / ISO_METER_FRACTION);
            float3 y = highlight_shoulder(agx_look(scene), scene * exp2(P.look.w));
            float3 s = float3(srgb_encode(y.r), srgb_encode(y.g), srgb_encode(y.b));
            if (P.grade.x != 0.0 || P.grade.y != 1.0)
                s = grade_split(s);
            if (P.look.z > 0.5)
            {
                // TPDF display dither, +-1 LSB of 8 bits (difference of two uniforms), one
                // draw per channel from (pixel, frame, seed): breaks sky banding.
                uint h = pcg(id.x ^ pcg(id.y ^ pcg(P.dims.w ^ pcg(P.misc.x ^ 0x2545f491u))));
                float3 u1 = float3(float(h & 1023u), float((h >> 10) & 1023u), float((h >> 20) & 1023u));
                uint g = pcg(h ^ 0x9e3779b9u);
                float3 u2 = float3(float(g & 1023u), float((g >> 10) & 1023u), float((g >> 20) & 1023u));
                s += (u1 - u2) * (1.0 / (1023.0 * 255.0));
            }
            return saturate(s);
        }
        if (P.sensor.w > 1.5)
        {
            // Measured phone (2) or camera (3) rendering: per-channel curve of the signal
            // relative to the metered level, then saturation around luminance.
            bool phone = P.sensor.w < 2.5;
            float3 x = max(e / fwc, 0.0) / ISO_METER_FRACTION;
            float3 y = float3(measured_curve(phone, x.r), measured_curve(phone, x.g), measured_curve(phone, x.b));
            float yl = dot(y, REC709_Y);
            y = max(yl + (phone ? PHONE_SATURATION : CAMERA_SATURATION) * (y - yl), 0.0);
            if (P.wb.w > 0.5)
                y = shadow_chroma(y);
            return float3(srgb_encode(y.r), srgb_encode(y.g), srgb_encode(y.b));
        }
        c = min(e / fwc, 1.0); // clip at saturation
        // Standard camera response (stand-in for a measured curve, README): a shoulder
        // that puts the meter's 10.4% of saturation at 18% display, saturation at 1.
        if (P.sensor.w > 0.5)
        {
            // Measured digital cameras (DoRF median of 25 curves, fit in pass.rs
            // CameraResponse::DorfDigitalMedian): irradiance straight to the encoded value.
            const float n = 1.0976;
            const float kn = pow(0.2343, n);
            // DoRF curves are normalised to their own measured range, so their irradiance
            // scale is free: anchored so the meter's 10.4% of saturation lands on the ISO
            // 12232 standard output (18% grey at 118 of 255): x = 1.4677 c.
            float3 xn = pow(min(max(c, 0.0) * 1.4677, 1.0), float3(n, n, n));
            c = xn / (xn + kn) * (1.0 + kn);
            if (P.wb.w > 0.5)
            {
                float3 y = shadow_chroma(float3(srgb_decode(c.r), srgb_decode(c.g), srgb_decode(c.b)));
                c = float3(srgb_encode(y.r), srgb_encode(y.g), srgb_encode(y.b));
            }
            return c;
        }
        c = (1.0 - exp(-1.4 * max(c, 0.0))) / (1.0 - exp(-1.4));
        if (P.wb.w > 0.5)
            c = shadow_chroma(c);
    }
    else
    {
        // Eye on a display: luminance above the knee rolls off towards peak white,
        // hue kept; channels still over 1 clip.
        float y = dot(c, REC709_Y);
        float knee = P.scale.w;
        if (y > knee)
        {
            float k = 1.0 - knee;
            float yc = knee + k * (1.0 - exp(-(y - knee) / k));
            c *= yc / y;
        }
    }
    return float3(srgb_encode(c.r), srgb_encode(c.g), srgb_encode(c.b));
}

[shader("compute")]
[numthreads(8, 8, 1)]
void finish(uint3 id : SV_DispatchThreadID)
{
    if (any(id.xy >= P.dims.xy))
        return;
    display_out.Store(id.xy, float4(finish_pixel(id.xy), 1.0));
}

// ---------------------------------------------------------------------------------
// camera_optics.jpeg (camera-optics-0015, `--jpeg Q`, opt-in for scoring experiments): a baseline
// JPEG round trip of the finished frame in place of `finish`. One workgroup per 16 x 16 MCU: the
// finished pixels (edge pixels replicated, as encoders pad), JFIF YCbCr, 4:2:0 chroma (2 x 2
// mean), 8 x 8 DCT-II, quantisation with the Annex K tables scaled to quality Q (IJG rule), inverse
// DCT, chroma upsampled by replication, back to RGB and 8 bits. Not libjpeg's exact rounding or
// its triangle chroma upsampling; the block grid, coefficient loss and chroma softness are kept.

groupshared float jp_y[16][16];
groupshared float jp_c[2][8][8];
groupshared float jp_cos[8][8];   // C[u][x] = a(u) cos((2x + 1) u pi / 16)
groupshared float jp_q[2][8][8];  // quantiser, [0] luma, [1] chroma, [v][u]
groupshared float jp_t[6][8][8];  // separable DCT scratch per block: 4 luma, Cb, Cr
groupshared float jp_f[6][8][8];

// Block b's sample (y, x): b 0..3 the luma quadrants, 4 Cb, 5 Cr (level-shifted by -128).
float jpeg_sample(uint b, uint y, uint x)
{
    if (b < 4u)
        return jp_y[(b >> 1) * 8u + y][(b & 1u) * 8u + x];
    return jp_c[b - 4u][y][x];
}

[shader("compute")]
[numthreads(16, 16, 1)]
void jpeg(uint3 g : SV_GroupID, uint3 l : SV_GroupThreadID, uint gi : SV_GroupIndex)
{
    uint2 px = g.xy * 16u + l.xy;
    float3 rgb = 255.0 * finish_pixel(min(px, P.dims.xy - 1u));
    float yy = 0.299 * rgb.r + 0.587 * rgb.g + 0.114 * rgb.b;
    jp_y[l.y][l.x] = yy - 128.0;
    // chroma of this pixel, kept in registers until the 2 x 2 means
    float cb = -0.168736 * rgb.r - 0.331264 * rgb.g + 0.5 * rgb.b;
    float cr = 0.5 * rgb.r - 0.418688 * rgb.g - 0.081312 * rgb.b;
    if (gi < 64u)
    {
        uint u = gi >> 3, x = gi & 7u;
        jp_cos[u][x] = (u == 0u ? 0.35355339 : 0.5) * cos(float((2u * x + 1u) * u) * 0.19634954);
        // quantisers from the CPU (pass.rs jpeg_quantisers: Annex K tables, IJG quality scaling);
        // static const tables here were copied per thread (1.96 ms for the pass)
        jp_q[0][u][x] = P.jpeg_q[gi >> 2][gi & 3u];
        jp_q[1][u][x] = P.jpeg_q[16u + (gi >> 2)][gi & 3u];
    }
    GroupMemoryBarrierWithGroupSync();
    // 4:2:0: the 2 x 2 mean of chroma, the four quadrant values parked in jp_t[0..3] and jp_f[0..3]
    jp_t[(l.y & 1u) * 2u + (l.x & 1u)][l.y >> 1][l.x >> 1] = cb;
    jp_f[(l.y & 1u) * 2u + (l.x & 1u)][l.y >> 1][l.x >> 1] = cr;
    GroupMemoryBarrierWithGroupSync();
    if (gi < 64u)
    {
        uint y = gi >> 3, x = gi & 7u;
        jp_c[0][y][x] = 0.25 * (jp_t[0][y][x] + jp_t[1][y][x] + jp_t[2][y][x] + jp_t[3][y][x]);
        jp_c[1][y][x] = 0.25 * (jp_f[0][y][x] + jp_f[1][y][x] + jp_f[2][y][x] + jp_f[3][y][x]);
    }
    GroupMemoryBarrierWithGroupSync();
    // forward DCT, rows: t[b][y][u] = sum_x s[b][y][x] C[u][x]   (384 outputs over 256 threads)
    for (uint k = gi; k < 384u; k += 256u)
    {
        uint b = k >> 6, y = (k >> 3) & 7u, u = k & 7u;
        float a = 0.0;
        for (uint x = 0u; x < 8u; x++)
            a += jpeg_sample(b, y, x) * jp_cos[u][x];
        jp_t[b][y][u] = a;
    }
    GroupMemoryBarrierWithGroupSync();
    // columns, quantise: f[b][v][u] = round(sum_y t[b][y][u] C[v][y] / Q) Q
    for (uint k = gi; k < 384u; k += 256u)
    {
        uint b = k >> 6, v = (k >> 3) & 7u, u = k & 7u;
        float a = 0.0;
        for (uint y = 0u; y < 8u; y++)
            a += jp_t[b][y][u] * jp_cos[v][y];
        float q = jp_q[b < 4u ? 0 : 1][v][u];
        jp_f[b][v][u] = round(a / q) * q;
    }
    GroupMemoryBarrierWithGroupSync();
    // inverse, rows: t[b][v][x] = sum_u f[b][v][u] C[u][x]
    for (uint k = gi; k < 384u; k += 256u)
    {
        uint b = k >> 6, v = (k >> 3) & 7u, x = k & 7u;
        float a = 0.0;
        for (uint u = 0u; u < 8u; u++)
            a += jp_f[b][v][u] * jp_cos[u][x];
        jp_t[b][v][x] = a;
    }
    GroupMemoryBarrierWithGroupSync();
    // columns: s[b][y][x] = sum_v t[b][v][x] C[v][y], back into the sample arrays
    for (uint k = gi; k < 384u; k += 256u)
    {
        uint b = k >> 6, y = (k >> 3) & 7u, x = k & 7u;
        float a = 0.0;
        for (uint v = 0u; v < 8u; v++)
            a += jp_t[b][v][x] * jp_cos[v][y];
        jp_f[b][y][x] = a; // jp_f reused as the decoded samples
    }
    GroupMemoryBarrierWithGroupSync();
    if (any(px >= P.dims.xy))
        return;
    uint b = (l.y >> 3) * 2u + (l.x >> 3);
    float Y = jp_f[b][l.y & 7u][l.x & 7u] + 128.0;
    float Cb = jp_f[4][l.y >> 1][l.x >> 1];
    float Cr = jp_f[5][l.y >> 1][l.x >> 1];
    float3 o = float3(Y + 1.402 * Cr, Y - 0.344136 * Cb - 0.714136 * Cr, Y + 1.772 * Cb);
    display_out.Store(px, float4(saturate(round(o) / 255.0), 1.0));
}
