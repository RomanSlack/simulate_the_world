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
    float4 moon; // apparent unit direction, angular radius (radians), zero disables
    float4 focus; // inverse near, focus diopters, sigma per diopter, unused
    // camera-optics-0015 (camera only; all zero = off, byte-identical to before)
    float4 optic;    // x radial distortion k1 (r = 1 at the half-diagonal), y R and z B magnification vs G (lateral CA), w veiling glare fraction
    float4 engine;   // x in-camera sharpening amount (per axis, 3-tap), y camera-processed noise: chroma share kept (0 = white per-channel noise), z glare kernel normalisation, w glare core radius (low-res texels)
    float4 grade;    // x, y look grade choices (misc.w = 1): split-tone strength, saturation after the curve; z camera chroma PSF sigma px (0 = chroma as luma), w unused
    uint4 glare_dims; // xy low-res glare grid size, z downsample factor, w unused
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
// Camera colour (pass.rs CAMERA_CHROMA): chroma gain by hue in the encoded picture, a second
// order Fourier series of the hue angle, so no angle is needed: a 1, b cos h, c sin h, d cos 2h, e sin 2h.
float3 camera_colour(float3 s)
{
    float l = dot(s, float3(0.2126, 0.7152, 0.0722));
    float2 v = float2(s.r - 0.5 * (s.g + s.b), 0.8660254 * (s.g - s.b));
    float n2 = max(dot(v, v), 1e-9);
    float2 h = v * rsqrt(n2);
    float g = 0.982 + 0.05 * h.x - 0.102 * h.y - 0.052 * (h.x * h.x - h.y * h.y) + 0.13 * h.x * h.y;
    return saturate(l + g * (s - l));
}
static const float ISO_METER_FRACTION = 0.104; // q K / 78: metered level, fraction of saturation

// PHONE_CURVE = { 0.0001, 0.00012, 0.00023, 0.00025, 0.00034, 0.00078, 0.00324, 0.01465, 0.0541, 0.1451, 0.25668, 0.3648, 0.50086, 0.67348, 0.84608 }
// CAMERA_CURVE = { 0.0001, 0.00019, 0.00038, 0.00077, 0.00154, 0.00308, 0.00662, 0.01809, 0.0569, 0.16271, 0.36418, 0.64667, 0.90339, 0.98068, 0.99614 }
// Knot i of either curve, read with a select tree rather than a runtime-indexed static const
// array (those became function-scope copies zero-initialised per pixel: render-core-0013).
float curve_at(bool phone, int i)
{
    float p = (i <= 7 ? (i <= 3 ? (i <= 1 ? (i <= 0 ? 0.0001 : 0.00012) : (i <= 2 ? 0.00023 : 0.00025)) : (i <= 5 ? (i <= 4 ? 0.00034 : 0.00078) : (i <= 6 ? 0.00324 : 0.01465))) : (i <= 11 ? (i <= 9 ? (i <= 8 ? 0.0541 : 0.1451) : (i <= 10 ? 0.25668 : 0.3648)) : (i <= 13 ? (i <= 12 ? 0.50086 : 0.67348) : 0.84608)));
    float c = (i <= 7 ? (i <= 3 ? (i <= 1 ? (i <= 0 ? 0.0001 : 0.00019) : (i <= 2 ? 0.00038 : 0.00077)) : (i <= 5 ? (i <= 4 ? 0.00154 : 0.00308) : (i <= 6 ? 0.00662 : 0.01809))) : (i <= 11 ? (i <= 9 ? (i <= 8 ? 0.0569 : 0.16271) : (i <= 10 ? 0.36418 : 0.64667)) : (i <= 13 ? (i <= 12 ? 0.90339 : 0.98068) : 0.99614)));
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

// Fixed point 2^36 counts per W/m^2. One lux is about 100 million counts.
// The extra three words never enter CPU histogram readback.
static const float FLUX_SCALE = 68719476736.0;
groupshared uint local_hist[HIST_BINS];

uint meter_bin(float3 rad)
{
    float l = max(KM * dot(rad, REC709_Y), 1e-30);
    int b = int(floor((log2(l) - HIST_LOG2_MIN) / HIST_LOG2_STEP));
    return uint(clamp(b, 0, int(HIST_BINS) - 1));
}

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
        InterlockedAdd(local_hist[meter_bin(rad)], 1u);
        if (P.moon.w > 0.0 && l > 1.0)
        {
            // Pixel solid angle of a rectilinear camera. Include the final
            // partial edge pixel of the supersampled refracted disc.
            float3 d = view_dir(id.xy);
            float pitch = 2.0 * P.view.x / float(P.dims.y);
            if (length(d - P.moon.xyz) < P.moon.w + pitch)
            {
                float z = dot(d, P.cam_fwd.xyz);
                float omega = pitch * pitch * z * z * z;
                uint3 flux = uint3(round(max(rad, 0.0) * (omega * FLUX_SCALE)));
                InterlockedAdd(hist[HIST_BINS], flux.x);
                InterlockedAdd(hist[HIST_BINS+1], flux.y);
                InterlockedAdd(hist[HIST_BINS+2], flux.z);
            }
        }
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

float3 exposed(uint3 id)
{
    bool lens_geom = P.dims.z == 0u && any(P.optic.xyz != 0.0);
    float3 rad = (lens_geom ? hdr_lens(id.xy) : hdr_in.Load(int3(id.xy, 0)).rgb) * P.scale.x;
    if (P.moon.w > 0.0)
    {
        float3 flux = float3(hist[HIST_BINS], hist[HIST_BINS+1], hist[HIST_BINS+2]) / FLUX_SCALE;
        if (any(flux > 0.0))
        {
            float3 delta = view_dir(id.xy) - P.moon.xyz;
            float r = P.moon.w;
            float t2 = dot(delta, delta) + r * r;
            // Finite-disc regularisation. Ocular CIE veil integrates to
            // ~14% for a 0.54-degree disc. Camera uses a much weaker
            // normalised beta=1.5 Moffat wing (provisional, ADR 0048).
            bool eye = P.dims.z != 0u;
            float wing = eye ? glare_psf(degrees(2.0 * asin(min(1.0, .5 * sqrt(t2)))), P.sensor.w, P.view.z)
                             : .005 * r / (6.2831853 * t2 * sqrt(t2));
            if (dot(delta,delta) < r*r && KM * dot(rad, REC709_Y) > 1.0)
                rad *= eye ? .86 : .995;
            rad += flux * wing;
        }
    }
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
    return c;
}

[shader("compute")]
[numthreads(8, 8, 1)]
void observe(uint3 id : SV_DispatchThreadID)
{
    if (any(id.xy >= P.dims.xy))
        return;
    lin_out.Store(id.xy, float4(exposed(id), 0.0));
}

[[vk::binding(7, 0)]] Texture2D<float> focus_depth;

[shader("compute")]
[numthreads(8, 8, 1)]
void observe_focus(uint3 id : SV_DispatchThreadID)
{
    if (any(id.xy >= P.dims.xy)) return;
    float inverseZ = focus_depth.Load(int3(id.xy,0)) * P.focus.x;
    lin_out.Store(id.xy, float4(exposed(id), clamp((inverseZ - P.focus.y) * P.focus.z, -2.4, 2.4)));
}

// ---------------------------------------------------------------------------------
// camera_optics.glare_down and camera_optics.glare_conv (camera-optics-0015): the lens's veiling
// glare. The linear signal is box-averaged onto a low-res grid (glare_dims.z pixels per texel),
// then every texel gathers all others through the glare spread function
// k(d) = (d^2 + r0^2)^-1.25 (d in texels; normalised to unit integral over the plane, so light
// leaving the frame is lost as in a real lens). finish mixes (1 - g) sharp + g glare.

[[vk::binding(10, 0)]] Texture2D<float4> glare_src;
[[vk::binding(11, 0)]] [[vk::image_format("rgba16f")]] WTexture2D<float4> glare_dst;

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

[[vk::binding(8, 0)]] Texture2D<float4> eye_source;

// Split before either blur and restore once after both. Splitting per
// axis would create horizontal and vertical streaks around bright stars.
float3 eye_core(float3 tap)
{
    float share = .22 * smoothstep(.8,2.,P.scale.z);
    return tap * (share * smoothstep(.012,.075,dot(tap,REC709_Y)));
}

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
    if (P.focus.z > 0.0)
    {
        float4 center = blur_src.Load(int3(px,0));
        float variance = center.a * center.a + P.scale.z * P.scale.z;
        if (variance < 0.0625) return center.rgb;
        float3 sum = center.rgb;
        float total = 1.0;
        int2 bound = int2(P.dims.xy) - 1;
        int radius = min(6, int(ceil(2.5 * sqrt(variance))));
        for (int j = 1; j <= radius; ++j)
        {
            float kernel = exp(-0.5 * float(j*j) / variance);
            for (int sign = -1; sign <= 1; sign += 2)
            {
                float4 tap = blur_src.Load(int3(clamp(px + sign*j*axis, int2(0), bound),0));
                // Suppress colour bleeding across a focused silhouette.
                float w = kernel * (1.0 - smoothstep(.4, 1.6, abs(tap.a-center.a)));
                sum += w * tap.rgb;
                total += w;
            }
        }
        return sum / total;
    }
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
    bool split = axis.x != 0 && P.dims.z != 0u && P.scale.z > .8;
    int2 hi = int2(P.dims.xy) - 1;
    for (int i = -r; i <= r; i++)
    {
        float g = blur_tap(i, inv);
        float w = g + a * (2.0 * g - blur_tap(i - 1, inv) - blur_tap(i + 1, inv));
        float3 v = blur_src.Load(int3(clamp(px + i * axis, int2(0, 0), hi), 0)).rgb;
        if (split) v -= eye_core(v);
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
        // Luma of the lens path, colour ratios of the wide one. Adding the difference instead
        // turns negative beside the Sun's disc and drew a yellow ring round it.
        o = oc * (dot(o, REC709_Y) / max(dot(oc, REC709_Y), 1e-9));
    }
    return o;
}

[shader("compute")]
[numthreads(8, 8, 1)]
void blur_h(uint3 id : SV_DispatchThreadID)
{
    if (any(id.xy >= P.dims.xy))
        return;
    blur_dst.Store(id.xy, float4(blur_line(int2(id.xy), int2(1, 0)), blur_src.Load(int3(id.xy, 0)).a));
}

// TPDF display dither, +-1 LSB of 8 bits (difference of two uniforms), one draw per channel
// from (pixel, frame, seed): breaks sky banding.
float3 display_dither(uint2 px)
{
    uint h = pcg(px.x ^ pcg(px.y ^ pcg(P.dims.w ^ pcg(P.misc.x ^ 0x2545f491u))));
    float3 u1 = float3(float(h & 1023u), float((h >> 10) & 1023u), float((h >> 20) & 1023u));
    uint g = pcg(h ^ 0x9e3779b9u);
    float3 u2 = float3(float(g & 1023u), float((g >> 10) & 1023u), float((g >> 20) & 1023u));
    return (u1 - u2) * (1.0 / (1023.0 * 255.0));
}

// Observer signal to display bytes. core: the eye's unblurred highlight share (eye_core).
void finish_pixel(uint3 id, float3 c, float3 core)
{
    if (P.dims.z == 0u)
    {
        if (P.optic.w > 0.0)
            c = (1.0 - P.optic.w) * c + P.optic.w * glare_at(id.xy); // veiling glare (energy kept)
        // Sensor: photon shot noise (Poisson, Gaussian approximation) plus read noise,
        // in electrons, seeded by (pixel, frame, seed) only.
        float fwc = P.sensor.x;
        float3 e = min(max(c, 0.0), 1024.0) * fwc; // finite: a value past half-float range would turn NaN in the curve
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
                s += display_dither(id.xy);
            }
            display_out.Store(id.xy, float4(saturate(s), 1.0));
            return;
        }
        if (P.sensor.w > 1.5)
        {
            // Measured phone (2) or camera (3) rendering: per-channel curve of the signal
            // relative to the metered level, then its chroma.
            bool phone = P.sensor.w < 2.5;
            float3 x = max(e / fwc, 0.0) / ISO_METER_FRACTION;
            float3 y = float3(measured_curve(phone, x.r), measured_curve(phone, x.g), measured_curve(phone, x.b));
            float yl = dot(y, REC709_Y);
            if (phone)
                y = max(yl + PHONE_SATURATION * (y - yl), 0.0);
            if (P.wb.w > 0.5)
                y = shadow_chroma(y);
            float3 s = float3(srgb_encode(y.r), srgb_encode(y.g), srgb_encode(y.b));
            display_out.Store(id.xy, float4(phone ? s : camera_colour(s), 1.0));
            return;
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
            // Alone, the curve burns out 2.7 stops over the metered level, a third of a sunlit white
            // card. From 0.8 of white up, a shoulder keeps what lies above (unclipped signal): same
            // value and slope at 0.8, then white is approached by exp(-1.02 stops). Below 0.8 nothing
            // changes. Within 1 code of the 92-camera median 3 stops over the meter (camera-optics-0020).
            float3 x = max(e / fwc, 0.0) * 1.4677;
            float3 xn = pow(x, float3(n, n, n));
            c = xn / (xn + kn) * (1.0 + kn);
            float3 roll = 1.0 - 0.2 * exp(-1.02 * log2(max(x, 0.437) / 0.437));
            c = float3(c.r > 0.8 ? roll.r : c.r, c.g > 0.8 ? roll.g : c.g, c.b > 0.8 ? roll.b : c.b);
            if (P.wb.w > 0.5)
            {
                float3 y = shadow_chroma(float3(srgb_decode(c.r), srgb_decode(c.g), srgb_decode(c.b)));
                c = float3(srgb_encode(y.r), srgb_encode(y.g), srgb_encode(y.b));
            }
            display_out.Store(id.xy, float4(c, 1.0));
            return;
        }
        c = (1.0 - exp(-1.4 * max(c, 0.0))) / (1.0 - exp(-1.4));
        if (P.wb.w > 0.5)
            c = shadow_chroma(c);
    }
    else
    {
        c += core;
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
        // The eye has no sensor noise: without dither its dark, smooth night sky bands.
        float3 s = float3(srgb_encode(c.r), srgb_encode(c.g), srgb_encode(c.b)) + display_dither(id.xy);
        display_out.Store(id.xy, float4(saturate(s), 1.0));
        return;
    }
    display_out.Store(id.xy, float4(srgb_encode(c.r), srgb_encode(c.g), srgb_encode(c.b), 1.0));
}

[shader("compute")]
[numthreads(8, 8, 1)]
void finish(uint3 id : SV_DispatchThreadID)
{
    if (any(id.xy >= P.dims.xy))
        return;
    float3 core = 0.0;
    if (P.dims.z != 0u && P.scale.z > .8 && P.focus.z <= 0.)
        core = eye_core(eye_source.Load(int3(id.xy,0)).rgb);
    finish_pixel(id, blur_line(int2(id.xy), int2(0, 1)), core);
}

// observe, blur_h and finish in one pass, for frames with nothing to blur (misc.y = 0, focus.z = 0):
// blur_h would copy the linear signal unchanged. It also meters, unless the Moon's flux is wanted:
// exposed() needs that finished before it starts, so camera_optics.meter runs then.
[shader("compute")]
[numthreads(16, 16, 1)]
void direct(uint3 id : SV_DispatchThreadID, uint gi : SV_GroupIndex)
{
    if (gi < HIST_BINS)
        local_hist[gi] = 0u;
    GroupMemoryBarrierWithGroupSync();
    if (all(id.xy < P.dims.xy))
    {
        if (P.moon.w <= 0.0)
            InterlockedAdd(local_hist[meter_bin(hdr_in.Load(int3(id.xy, 0)).rgb * P.scale.x)], 1u);
        finish_pixel(id, exposed(id), float3(0.0, 0.0, 0.0));
    }
    GroupMemoryBarrierWithGroupSync();
    if (gi < HIST_BINS && local_hist[gi] != 0u)
        InterlockedAdd(hist[gi], local_hist[gi]);
}
