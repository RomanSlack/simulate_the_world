// water.rivers: river pixels over color.hdr (water-rivers-0004). Temporary own full-screen
// pass drawn before water.surface so seasonally flooded channels are submerged. It
// uses the same river_at module (set 2) that water.surface will call (ADR 0033 review
// notes), and folds into that pass once both are measured.
//
// Per pixel: the terrain point from vis.depth; river_at (coverage, surface, depth, velocity)
// from the baked segments; then
//   - surface normal = resolved slopes: bed-locked standing waves along the flow with
//     wavelength 2 pi D F^2 / (1 + F^2 / 3) (Muraro et al. 2021; none below 0.23 m/s), and
//     turbulence advected with the flow by
//     a two-phase flow map (Vlachos 2010); every component fades out below 2 px per
//     wavelength and its slope variance moves into the BRDF (ocean Decision 4 budget, ADR 0010);
//   - glint (shared Cox-Munk BRDF) + mean Fresnel x sky in the mirror direction + upwelling;
//   - whitewater from the energy dissipation rate g S U (Ulseth et al. 2019; coverage fitted
//     to Dufficy, Eaton and Moore 2024), advected;
//   - the bed seen through the water: the terrain already in color.hdr, attenuated by
//     (1 - Fresnel) x transmittance (green band) through blending; a = coverage x (1 - that).
// Initial calibration in docs/research/creek-surface-optics.md. Changes to
// the transfer, transport and wakes are in docs/research/running-water-0012.md.

import water_surface;
#define ATMOSPHERE_SET 1
#include "atmosphere_frame.slang"
#include "river_surface.slang"

struct RiverPassFrame
{
    float4 sky_ratio;
    float4 water_sky[256];
    float4x4 inv_view_proj; // camera-relative clip -> position (m)
    float4 cam;             // xyz: camera ECEF (f32); w: pre_exposure
    float4 sun;             // xyz: unit direction to the sun; w: 1 applies light.sun_vis
    float4 misc;            // x: px angle (rad); y: time (s, mod 2048); z: debug (1 = coverage); w: footprint mode (0 isotropic as 0004, 1 anisotropic)
    float4 rrs;             // rgb: deep band Rrs (1/sr); w: n_water
    float4 k;               // rgb: band a + bb (1/m); w: whitewater onset, dissipation g S U (W/kg)
    float4 up_c;            // xyz: geodetic up at the camera; w: radius of curvature + camera height (m)
    float4 cam_h;           // x: camera ellipsoidal height (m); y: stone mask present
    float4 obstacles;       // xy: tangent-plane origin, z: inverse span, w: texels/m
    float4x4 view_proj;     // camera-relative position to clip
    float4 sheet; // camera-relative mesh origin, w enables the patch
    float4 inlet; // plane xy, discharge (L/s), suspended fines (g/s)
    float4 air_velocity; // ECEF m/s
};

[[vk::binding(0, 0)]] ConstantBuffer<RiverPassFrame> pf;
#define WATER_FRAME pf
#include "water_sky.slang"
[[vk::binding(1, 0)]] Texture2D<float> depth_tex;
[[vk::binding(2, 0)]] Texture2D<float> sun_vis;
[[vk::binding(3, 0)]] Texture2D<float4> stone_material;
[[vk::binding(4, 0)]] Texture2D<float4> wake_map;
[[vk::binding(6, 0)]] Texture2D<float4> free_map;
[[vk::binding(5, 0)]] Texture2D<float4> bank_scene;

[[vk::binding(7, 0)]] StructuredBuffer<float4> river_plumes;

static const float G = 9.80665;
static const float TAU = 6.28318530718;

struct VsOut
{
    float4 pos : SV_Position;
};

[shader("vertex")]
VsOut vs_full(uint vid : SV_VulkanVertexID)
{
    VsOut o;
    float2 uv = float2((vid << 1) & 2, vid & 2);
    o.pos = float4(uv * 2.0 - 1.0, 0.0, 1.0);
    return o;
}

uint hash3(int2 p, uint s)
{
    uint h = uint(p.x) * 0x8da6b343u ^ uint(p.y) * 0xd8163841u ^ (s + 0x9e3779b9u) * 0xcb1ab31fu;
    h ^= h >> 16;
    h *= 0x7feb352du;
    h ^= h >> 15;
    h *= 0x846ca68bu;
    h ^= h >> 16;
    return h;
}

// Gradient noise value and analytic derivative (quintic), planet-fixed plane coordinates.
float3 gnoise(float2 x, uint s, int wrap_x = -1)
{
    float2 i = floor(x);
    float2 f = x - i;
    float2 u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    float2 du = 30.0 * f * f * (f * (f - 2.0) + 1.0);
    int2 p = int2(i);
    float3 r = 0.0;
    float v[4];
    float2 gs[4];
    [ForceUnroll]
    for (int k = 0; k < 4; k++)
    {
        int2 o = int2(k & 1, k >> 1);
        int2 h = p + o;
        h.x &= wrap_x;
        float a = float(hash3(h, s) & 0xffffu) / 65536.0 * TAU;
        float2 g = float2(cos(a), sin(a));
        gs[k] = g;
        v[k] = dot(g, f - float2(o));
    }
    float va = v[0], vb = v[1], vc = v[2], vd = v[3];
    float val = va + u.x * (vb - va) + u.y * (vc - va) + u.x * u.y * (va - vb - vc + vd);
    float2 grad = lerp(lerp(gs[0], gs[1], u.x), lerp(gs[2], gs[3], u.x), u.y)
        + du * float2(u.y * (va - vb - vc + vd) + (vb - va), u.x * (va - vb - vc + vd) + (vc - va));
    return float3(val, grad);
}

// Whitewater aeration a in [0, 1] (water-rivers-0010): the lerp weight from water toward dense
// whitewater, so partial aeration lets the water and bed show through. Sources and calibration
// in docs/research/creek-surface-optics.md section 5:
//   - sources at steps (step-pool, cascade: spacing L = H / (1.6 S) within 1 to 2 widths) or
//     riffles (other beds, 6 widths), placed along the baked step coordinate with a hashed
//     jitter of the toe (spacing between regular and random, Erikson and Turowski 2026);
//   - a dense roller below each toe, Gaussian over Lr = 4.7 H (roller length 4.7 (y2 - y1),
//     Hassanpour et al. 2017), plus a lip rising over the last 0.4 m above it; a partial tail
//     decaying over 6 (depth + H) / 1.65. The 0012 trial caps H by depth and
//     advects packets by integrated travel time. Patchy bands weaken at banks.
//   - intensity from the energy dissipation rate g S U: 1 - exp(-(eD - onset) / 0.4); riffles
//     at half strength (UNVERIFIED), dune-ripple beds none;
//   - prefiltered (ADR 0010): streaks fade to their mean below 2 px per streak width, the
//     profile to its period mean below 2 px per roller length.
// Original 0010 baseline (tools/aeration_calib.py) on Dufficy, Eaton and Moore 2024's
// fully aerated reach fractions 0.07 to 0.43 (reach means 0.13 to 0.33) and the reference photo
// bench/references/heldout/creek/bcc_hurley_2008-07.jpg (dense white 20 to 25%): Big Cottonwood
// at the canyon mouth (eD 0.79) is 0.25 white (a > 0.7), mean a 0.27, reach albedo 0.17; a
// low-flow step-pool (eD 0.3) 0.14 white; the far field is within 0.012 of the near mean. Foam is drawn bimodal (foam or clear water, soft
// edges) with a local fraction, as it looks, never as a uniform grey; the far field is the mean.
static const float WW_TAIL = 0.5;      // tuned in tools/aeration_calib.py
static const float WW_CORE_LO = 0.25;  // core strength where the patch noise is 0 (patch adds 0 to 1)
static const float WW_RIFFLE = 0.5;
static const float WW_WARP = 0.3;      // step coordinate warp across the channel (cycles)
static const float WW_CORE_MEAN = 0.6267; // sqrt(pi / 8): Gaussian core period integral / Lr (x mean multiplier)
static const float WW_FAR_C = 2.0;

float ww_hash01(float k)
{
    return float(hash3(int2(int(k), 0), 53u) & 0xffffu) / 65536.0;
}

// E[a^2] / E[a] of the soft foam as a function of its mean (tools/aeration_calib.py fit, max
// error 0.012): the foam albedo rises with a, so a prefiltered texel shades with this instead of
// its mean to keep the near-field brightness (ADR 0010, rule 4).
float ww_albedo_weight(float mean_a)
{
    return saturate(0.505 + 0.555 * sqrt(mean_a));
}

// x: aeration (foam cover, 0 to 1); y: weight w for the foam albedo 0.5 x (0.5 + 0.5 w), the
// pixel's own aeration where resolved and ww_albedo_weight of the mean where prefiltered.
float2 river_aeration(RiverSample s, float speed, float t, float foot, float onset, float2 drift, float agitation, float rapid, float smallPacket, float gate, out float2 froth)
{
    froth = 0.0;
    if (s.bed == 5u)
        return float2(0.0, 0.0);
    // A small catchment can have a steep mean reach but a shallow
    // local glide. Weight the local grade and cap roller height by
    // the available flow depth to prevent overlapping white bands.
    float local_grade = lerp(s.slope, clamp(s.grade, 0.0, 0.8), 0.68);
    float e_diss = G * local_grade * speed;
    float I = 1.0 - exp(-max(e_diss - onset, 0.0) / 0.4);
    if (s.bed != 1u && s.bed != 2u)
        I *= WW_RIFFLE;
    if (I < 1e-4)
        return float2(0.0, 0.0);
    float L = s.step_len;
    float H = min(RIVER_STEP_H, s.d_mean * 0.93);
    I *= lerp(smoothstep(0.15, 0.95, s.u_mean), 1.0, smoothstep(0.1, 0.42, s.grade));
    float Lr = 4.7 * H;
    float Lt = 6.0 * (s.d_mean + H);
    float lat = 1.0 - 0.5 * smoothstep(0.6, 1.0, abs(s.across_m) / max(s.half_width, 0.1));
    // period mean of the near field (tools/aeration_calib.py fit, within WW_FAR_ERR)
    float tail_len = Lt / 1.65;
    float pbar = (WW_CORE_MEAN * (WW_CORE_LO + 0.5) * Lr + WW_TAIL * tail_len * (1.0 - exp(-L / tail_len))) / L;
    float far_a = saturate(WW_FAR_C * (1.0 - exp(-I * pbar * lat / WW_FAR_C)));
    float keep = saturate((Lr / max(foot, 1e-3) - 2.0) * 0.5);
    float2 far = float2(far_a, ww_albedo_weight(far_a));
    if (keep <= 0.0)
        return far;
    // step coordinate warped across the channel (+-0.1 step), so the bands wobble and break
    float3 g = gnoise(float2(s.across_m / 2.0, s.step_cyc / 0.7), 71u);
    float kc = s.step_cyc + WW_WARP * g.x;
    float k = floor(kc);
    float u = kc - k;
    float jk = 0.1 + 0.8 * ww_hash01(k);
    float jp = 0.1 + 0.8 * ww_hash01(k - 1.0);
    float jn = 0.1 + 0.8 * ww_hash01(k + 1.0);
    float x = u >= jk ? (u - jk) * L : (u + 1.0 - jp) * L;  // downstream of the last toe (m)
    float xn = u >= jk ? (u - 1.0 - jn) * L : (u - jk) * L; // to the next toe (m, negative)
    // local foam fraction: dense roller cores (patchy across the channel: boulders, chutes;
    // continuous along it) and the partial tail decaying over the jump length
    float patch = saturate(0.5 + 2.0 * gnoise(float2(s.across_m / 1.5, kc / 0.7), 73u).x);
    float core = max(exp(-2.0 * (x / Lr) * (x / Lr)), smoothstep(-0.4, 0.0, xn)) * (WW_CORE_LO + patch);
    float p_core = saturate(I * core * lat);
    // Aerated tails decay into sparse bubbles, leaving transparent gaps.
    float p_tail = saturate(I * WW_TAIL * exp(-x / tail_len) * lat);
    float p = 1.0 - (1.0 - p_core) * (1.0 - p_tail);
    // Where stones are placed the foam gathers at them (see the caller).
    p = saturate(p * gate);
    p += (1.0 - p) * agitation;
    // Whitewater is a mix of foam and clear water at every scale, so the surface is drawn as
    // soft foam over three octaves (0.5 x 0.45, 0.125 x 0.14 and 0.0625 x 0.045,
    // seconds x metres), faded below 2 px across and normalized. Transfer keeps the
    // mean at p (ww_soft_th), and past the coarse octave's footprint the result is p itself.
    // The x axis is travel time. Each octave fits an integer number
    // of periods in the 2048 s clock, including both noise endpoints.
    float k_C = saturate((0.45 / max(foot, 1e-3) - 2.0) * 0.5);
    float k_c = saturate((0.14 / max(foot, 1e-3) - 2.0) * 0.5);
    float k_f = saturate((0.045 / max(foot, 1e-3) - 2.0) * 0.5);
    float2 streak = float2(p, ww_albedo_weight(p));
    if (k_C > 0.0)
    {
        float2 sc = float2(s.transit_s - t, s.across_m);
        // Foam is stretched by the current and folded by local eddies.
        // Deflect fine structure more at the edge of the large packets.
        sc += drift;
        float3 coarse = gnoise(sc / float2(0.5, 0.45), 61u, 4095);
        sc += 0.020 * float2(-coarse.z, coarse.y);
        float3 mid = k_c > 0.0 ? k_c * gnoise(sc / float2(0.125, 0.14), 63u, 16383) : 0.0;
        sc += 0.006 * float2(-mid.z, mid.y);
        float3 fine = k_f > 0.0 ? k_f * gnoise(sc / float2(0.0625, 0.045), 65u, 32767) : 0.0;
        float n_C = coarse.x;
        float n_c = mid.x;
        float n_f = fine.x;
        froth = k_C * (0.16 * coarse.yz + 0.20 * mid.yz + 0.23 * fine.yz);
        // Soft, translucent foam: aer = 1 - exp(-(v - th) / WW_EDGE) past a threshold th that
        // keeps the mean at p (tables below). Dense cores: patches with holes on the full
        // three-octave sum. Thin foam in the tails: lace lines on the middle octave, broken by
        // the fine one, with a density that the coarse octave modulates; where the middle
        // octave is unresolved the lace is replaced by that density (its mean), not drawn on a
        // coarser octave (which reads as contour lines: run 5 to 7).
        float pc = min(p, WW_P_CAP);
        float w_body = smoothstep(0.015, 0.20, p);
        float a_soft = 0.0;
        if (w_body < 1.0)
        {
            float p_mod = clamp(p * (1.0 + 2.8 * n_C), 0.0, WW_P_CAP);
            float a_lace = p_mod;
            if (k_c > 0.0)
            {
                float th = lerp(ww_soft_th(p_mod, 0), ww_soft_th(p_mod, 1), pow(k_f, 1.6));
                float v = -abs(n_c / max(k_c, 1e-3)) + 0.5 * n_f;
                a_lace = lerp(p_mod, 1.0 - exp(-max(v - th, 0.0) / WW_EDGE), k_c);
            }
            a_soft = a_lace;
        }
        if (w_body > 0.0)
        {
            float n = (n_C + n_c + n_f) * rsqrt(1.0 + k_c * k_c + k_f * k_f);
            float a_body = 1.0 - exp(-max(n - ww_soft_th(pc, 2), 0.0) / WW_EDGE);
            a_soft = lerp(a_soft, a_body, w_body);
        }
        a_soft = lerp(a_soft, 1.0, saturate((p - WW_P_CAP) / (1.0 - WW_P_CAP)));
        // Break the foam up by eddies in metres. Structure in transit time stretches
        // with speed and reads as marbled strands (swarm water-snow, 2026-12-24).
        float blend18 = lerp(.7, .85, rapid) * w_body;
        float packet = p + min(p, 1. - p) * clamp(4.4 * smallPacket, -1., 1.);
        float cover = lerp(a_soft, packet, blend18);
        float energy = lerp(a_soft * a_soft, packet * ww_albedo_weight(p), blend18);
        streak = lerp(streak, float2(cover, energy / max(cover, 1e-5)), k_C);
    }
    return lerp(far, streak, keep);
}

// Thresholds for the soft foam transfer 1 - exp(-max(v - th, 0) / WW_EDGE) whose mean over
// the plane is p, on a grid uniform in sqrt(p) (node i: p = (i / 16)^2): body v = n, the
// normalised three-octave sum (sd 0.216); lace v = -|middle| + 0.5 fine, with the fine octave
// at full weight (LACE1) and faded out (LACE0), blended by k_f^1.6 (fit; mean within 9% of p
// through the fade, 1% at its ends). Measured on 1e6 to 2e6 samples of the numpy twin
// (tools/aeration_calib.py); the lookup keeps the mean within 0.007 of p up to
// WW_P_CAP = (15 / 16)^2, above which the result ramps linearly to 1 (exact in the mean).
static const float WW_EDGE = 0.08;
static const float WW_P_CAP = 0.87890625;
static const float WW_TH_BODY[16] = { 0.8312, 0.5038, 0.4017, 0.3295, 0.2702, 0.2177, 0.1692, 0.1231,
                                      0.0781, 0.0331, -0.0129, -0.0613, -0.1138, -0.1736, -0.2465, -0.3507 };
static const float WW_TH_LACE1[16] = { 0.3117, 0.1472, 0.0888, 0.0442, 0.0066, -0.0279, -0.0608, -0.0931,
                                       -0.1254, -0.1585, -0.1935, -0.2312, -0.2733, -0.3225, -0.3848, -0.4765 };
static const float WW_TH_LACE0[16] = { 0.0, -0.0142, -0.0292, -0.0451, -0.0622, -0.0803, -0.0998, -0.1205,
                                       -0.1427, -0.1666, -0.1930, -0.2231, -0.2587, -0.3023, -0.3591, -0.4416 };

// table: 0 lace with the fine octave faded, 1 lace at full weight, 2 body
float ww_soft_th(float p, int table)
{
    float x = sqrt(saturate(p)) * 16.0;
    int i = min(int(x), 14);
    float f = x - float(i);
    if (table == 0)
        return lerp(WW_TH_LACE0[i], WW_TH_LACE0[i + 1], f);
    if (table == 1)
        return lerp(WW_TH_LACE1[i], WW_TH_LACE1[i + 1], f);
    return lerp(WW_TH_BODY[i], WW_TH_BODY[i + 1], f);
}

// Mean Fresnel of a rough surface (Bruneton, Neyret and Holzschuch 2010, eq. 12 fit). The fit
// is Schlick's grazing term: the 2% that water reflects straight down (R0) is added here.
// Twin of the one in src/pass.rs tests.
float mean_fresnel(float cos_v, float sigma2)
{
    const float R0 = 0.0204;
    float s = sqrt(sigma2);
    float grazing = pow(1.0 - clamp(cos_v, 0.0, 1.0), 5.0 * exp(-2.69 * s)) / (1.0 + 22.7 * pow(s, 1.5));
    return R0 + (1.0 - R0) * grazing;
}

// Turbulence slopes (plane axes) advected with velocity vel through a two-phase flow map:
// two copies of the noise displaced by vel x t_k, offset by half a period and cross-faded,
// so the pattern moves with the water and never stretches. lam: wavelength (m).
float3 flow_wave(float2 p, float2 vel, float lam, float t, uint seed)
{
    const float PERIOD = 2.0; // s
    float3 s = 0.0;
    [ForceUnroll]
    for (uint k = 0; k < 2; k++)
    {
        float ph = frac(t / PERIOD + 0.5 * float(k));
        // Smooth fade with constant sum of squared amplitudes, so the
        // agitation does not pulse when the two maps exchange weight.
        float w = smoothstep(0.0, 1.0, 1.0 - abs(2.0 * ph - 1.0));
        w *= rsqrt(w * w + (1.0 - w) * (1.0 - w));
        float2 q = (p - vel * (ph * PERIOD)) / lam;
        uint cyc = uint(floor(t / PERIOD + 0.5 * float(k)));
        float3 n = gnoise(q, seed + k + (cyc & 1023u) * 31u);
        s += w * n;
    }
    return s; // per unit amplitude per wavelength (d(noise)/d(q))
}

// Wet coarse gravel and cobbles over the surveyed bed. Four jittered
// potential centres suffice: offset <= 0.24 cell, support <= 0.71.
// Keep local horizon lighting and the dry terrain radiance underneath.
// The bed is planet-fixed. Only the perturbation of the refracted ray
// relative to a flat interface changes the apparent sample position.
float3 cobble_light(float2 p, float3 sun, float3 sky, float3 lw, float cl, float aa)
{
    float2 cell = floor(p);
    float2 f = p - cell;
    float best = 1.0;
    float2 normal = 0.0;
    float value = 0.0;
    [ForceUnroll]
    for (int k = 0; k < 4; k++)
    {
        int2 corner = int2(k & 1, k >> 1);
        uint bits = hash3(int2(cell) + corner, 203u);
        float2 off = (float2(bits & 255u, (bits >> 8) & 255u) - 127.5) / 532.0;
        float2 d = f - float2(corner) - off;
        float r = 0.245 + 0.44 * float((bits >> 16) & 63u) / 63.0;
        float2 axis = (bits & 0x400000u) != 0u ? float2(0.8, 0.6) : float2(0.6, -0.8);
        float2 a = d + axis * dot(axis, d) * (0.18 + 1.8 * abs(off.x - off.y));
        float delta = dot(d, a) / (r * r);
        if (delta < best)
        {
            normal = a / r;
            best = delta;
            value = float(bits >> 23) / 511.0;
        }
    }
    float height = sqrt(max(0.0, 1.0 - best));
    float coverage = smoothstep(0.0, 0.18 + aa, 1.0 - best);
    float3 m = normalize(float3(0.66 * normal, 0.28 + height));
    float diffuse = lerp(0.8 * cl, saturate(dot(lw, m)), coverage);
    float3 rock = lerp(float3(0.056,0.048,0.035), float3(0.173,0.145,0.097), value * value);
    float3 albedo = lerp(float3(0.046,0.038,0.025), rock, coverage);
    return albedo * (sun * diffuse + sky * (0.56 + 0.44 * height)) / 3.14159265;
}

// Project the mirror ray against visible bank relief. Reject hits under
// the projected water plane, poorly converged depths and missing pixels.
// The lake pass supplies the pre-water copy. No second scene render.
float3 bank_light(float3 surface, float3 ray, float3 up, float3 sky, float2 size)
{
    float4 start = mul(pf.view_proj, float4(surface,1.0));
    float4 step = mul(pf.view_proj, float4(ray,0.0));
    if (step.w <= .05) return sky;
    float t = 500.0;
    float error = 1.0;
    float height = 0.0;
    float2 uv = 0.0;
    [ForceUnroll]
    for (int k = 0; k < 4; k++)
    {
        float4 clip = start + step * t;
        float2 ndc = clip.xy / clip.w;
        uv = ndc * float2(.5,-.5) + .5;
        if (any(uv <= 0.0) || any(uv >= 1.0)) return sky;
        float z = depth_tex.Load(int3(int2(uv * size),0));
        if (z <= 0.0) return sky;
        float4 hit = mul(pf.inv_view_proj,float4(ndc,z,1.0));
        float3 point = hit.xyz / hit.w - surface;
        height = dot(point,up);
        float next = dot(point,ray);
        if (next <= .2) return sky;
        error = abs(next - t) / next;
        t = next;
    }
    float2 edge = min(uv,1.0-uv);
    float confidence = smoothstep(0.0,.04,min(edge.x,edge.y))
        * (1.0-smoothstep(.05,.35,error)) * smoothstep(.03,.28,height);
    float3 bank = bank_scene.Load(int3(int2(uv * size),0)).rgb / max(1e-8,pf.cam.w);
    return lerp(sky,bank,confidence);
}

#include "sheet.slang"

[shader("fragment")]
float4 fs_rivers(VsOut i) : SV_Target0
{
    int2 px = int2(i.pos.xy);
    float d = depth_tex.Load(int3(px, 0));
    if (d <= 0.0)
        discard; // sky (reversed Z)
    uint w, h;
    depth_tex.GetDimensions(w, h);
    float2 uv = (float2(px) + 0.5) / float2(w, h);
    float4 c = mul(pf.inv_view_proj, float4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, d, 1.0));
    float3 rel = c.xyz / c.w;
    float dist = length(rel);
    float4 geom = 0.0;
    if (pf.sheet.w > 0.0)
        geom = free_map.Load(int3(px,0));
    float front = smoothstep(-0.015,0.015,dist-geom.x);
    float hit = geom.w * front;
    float bedDist = dist;
    dist = lerp(dist, geom.x, hit);
    rel *= dist / bedDist;
    float foot = dist * pf.misc.x;
    // At grazing views a pixel covers 1 / sin(elevation) more ground along the view than
    // across it; an isotropic footprint point-samples thin creeks along the view and they
    // break into dashes (water-rivers-0009). misc.w: 0 isotropic (as 0004), 1 anisotropic, 2 also exact banks.
    RiverFootprint fp = river_pixel_footprint(rel, pf.misc.x, pf.up_c.xyz);
    if (pf.misc.w < 0.5)
        fp = river_footprint_iso(foot);
    RiverSample s = river_at_fp(rel, fp, pf.misc.z == 0.0);
    if (s.coverage <= 0.002)
        discard;
    // Height test: only the ground of the channel takes water, not grass, trees or a bridge
    // standing in it. The pixel's ellipsoidal height from the camera's (lakes do the same):
    // exact to about 1 cm at 5 km. Tolerance grows with the footprint, because coarse
    // terrain levels stand off the lidar surface by more at a distance.
    float up_off = dot(rel, pf.up_c.xyz);
    float hor2 = max(dot(rel, rel) - up_off * up_off, 0.0);
    float h_px = pf.cam_h.x + up_off + hor2 / (2.0 * pf.up_c.w);
    // The regenerated valley river has banks cut to its own level (layers/wetland): its water
    // ends at them instead of climbing 0.6 m up the bank.
    float exact = pf.misc.w > 1.5 ? 1.0 - smoothstep(0.002, 0.005, s.grade) : 0.0;
    float tol = lerp(0.3, 0.03, exact) + lerp(1.0, 0.5, exact) * foot;
    // On steep reaches the horizontal survey uncertainty becomes
    // a vertical error proportional to grade. Follow the rock within
    // the channel core, while retaining the hard test for boulders.
    float cascade = smoothstep(.45, 1.1, s.grade);
    float coreWidth = 1. - smoothstep(.54, .97, abs(s.across_m) / max(.1, s.half_width));
    tol += cascade * coreWidth * min(1.35, .72 * s.half_width * s.grade);
    bool stone = pf.cam_h.y > 0.5 && stone_material.Load(int3(px, 0)).a > 0.0;
    float2 q = river_plane(rel); // plane position (m), planet-fixed
    float4 wake = 0.0;
    float stones = 0.0;
    float2 uj = (q - pf.obstacles.xy) * pf.obstacles.z;
    if (pf.obstacles.z > 0.0 && all(uj > 0.0) && all(uj < 1.0))
    {
        wake = wake_map.SampleLevel(atmo_sampler, uj, 0.0);
        wake.w = (wake.w * 255.0 - 128.0) / 127.0;
        float near = 1.0 - smoothstep(0.85, 3.0, fp.major * pf.obstacles.w);
        wake *= near;
        stones = near * smoothstep(.0, .08, min(min(uj.x, uj.y), min(1.0 - uj.x, 1.0 - uj.y)));
    }
    float clearance = s.surface_h - h_px;
    // Stagnation at the upstream face converts some velocity head to rise.
    // It climbs the face of the stone, not its top.
    clearance += (stone ? 0.25 : 1.0) * wake.x * min(0.62 * dot(s.velocity, s.velocity) / (2.0 * G), 0.4 * s.d_mean);
    if (pf.misc.z == 4.0)
        return float4(float3(hit,geom.w-hit,1.0-geom.w)*pf.cam.w*800.0,1.0);
    float originalCoverage = s.coverage;
    if (stone)
    {
        // Unlike the DEM, explicit boulders are visible above this waterline.
        float edge = max(0.005, 0.5 * foot);
        s.coverage *= smoothstep(-edge, edge, clearance);
        s.depth_m = min(s.depth_m, max(clearance, 0.0));
    }
    else
        s.coverage *= 1.0 - smoothstep(tol, 2.0 * tol, -clearance);
    // Where a smoothed mesh ducks into a steep rock face, retain
    // the adhering water film. Explicit stone masks still occlude it.
    float receiver = stone ? 0. : cascade * coreWidth;
    s.coverage = lerp(s.coverage, originalCoverage * front, geom.w * (1. - receiver * (1. - front)));
    if (stone)
        s.depth_m = lerp(s.depth_m,min(s.d_mean,max(bedDist-dist,0.0)),hit);
    if (s.coverage <= 0.002)
        discard;
    if (pf.misc.z > 0.5 && pf.misc.z < 1.5)
        return float4(float3(0.0, 1.0, 1.0) * 1e3 * pf.cam.w * s.coverage, s.coverage); // STW_RIVERS_DEBUG=1

    // Local frame (geodetic up at the pixel) and the plane axes in it.
    float3 p = pf.cam.xyz + rel;
    float lon = atan2(p.y, p.x);
    float lat = atan2(p.z, length(p.xy) * (1.0 - 0.00669437999014));
    float3 n = float3(cos(lat) * cos(lon), cos(lat) * sin(lon), sin(lat));
    float3 east = normalize(float3(-p.y, p.x, 0.0));
    float3 north = cross(n, east);
    float2 pe = float2(dot(river_frame.east.xyz, east), dot(river_frame.east.xyz, north));
    float2 pn = float2(dot(river_frame.north.xyz, east), dot(river_frame.north.xyz, north));
    float2 vel = s.velocity;     // plane axes
    float speed = length(vel);
    float2 fdir = speed > 1e-4 ? vel / speed : float2(cos(s.azimuth), sin(s.azimuth));
    float2 fcross = float2(-fdir.y, fdir.x);
    // Project flow phase onto the local water plane, not onto the
    // hit below it. A vertical submerged rock face would otherwise
    // stretch the same white streak down the rock like paint.
    float3 flow_axis = fdir.x * river_frame.east.xyz + fdir.y * river_frame.north.xyz;
    float3 normal = n + s.grade * flow_axis;
    float incidence = -dot(rel / dist, normal);
    float ds = (1.0-hit) * min(max(clearance, 0.0), s.d_mean) / max(0.2, incidence);
    float2 delta = -float2(dot(rel, river_frame.east.xyz), dot(rel, river_frame.north.xyz))
        * (min(ds, 0.48) / dist) * smoothstep(0.03, 0.2, incidence);
    float2 surface_q = q + delta; // where the ray enters the water: waves and bubbles live here
    float along = dot(delta, fdir);
    s.transit_s += along / max(0.05, s.u_mean);
    s.across_m += dot(delta, fcross);
    s.chain_s += along;
    s.wave_cyc += along / max(0.05, s.wave_len);
    s.step_cyc += along / s.step_len;
    float t = pf.misc.y;
    float agitation = smoothstep(0.02, 0.9, G * s.slope * speed);
    // Hydrographic widths are smoothed over whole reaches. Break the
    // near shoreline at actual protrusions and a wet gravel fringe,
    // staying within the surveyed envelope and fading to it at distance.
    float margin = min(0.53, 0.27 * s.half_width);
    float wet = 0.0; // damp ground just outside the line
    if (s.inset < 1.6 * margin && fp.major < margin)
    {
        float bank = 0.46 + 0.87 * gnoise(q * 1.3, 302u).x;
        float detail = 1.0 - smoothstep(0.025, 0.08, fp.major);
        bank += 0.24 * detail * gnoise(q * 6.9, 304u).x;
        float line = saturate(bank) * margin - clamp(clearance, -0.26, 0.18) * 0.35;
        float immersion = smoothstep(0.0, max(0.03, 1.5 * fp.major), s.inset - line);
        float resolvedBank = 1.0 - smoothstep(0.3, 1.0, fp.major / margin);
        if (!stone)
            wet = s.coverage * resolvedBank * (1.0 - immersion) * smoothstep(-0.24, -0.03, s.inset - line);
        s.coverage *= lerp(1.0, immersion, resolvedBank);
    }

    // Slope budget: total from river_at (placeholder until fitted), resolved parts subtracted.
    float sv_total = s.s_up + s.s_cross;
    float2 slope = 0.0; // resolved slopes in plane axes
    float resolved = 0.0;
    // 1. Standing waves, locked to the bed: l0 = 2 pi D F^2 / (1 + F^2 / 3) (Muraro et al.
    // 2021, Eq. 6) with the segment's section means. Never scale the km-sized plane coordinate
    // by a length that varies in space: neighbouring pixels land thousands of periods apart
    // (per-pixel speckle, found in 0010). None below 0.23 m/s (gravity-capillary minimum phase
    // speed). They carry the stationary-wave slope variance of river_at.
    // The phase is the baked wave-cycle coordinate (water-rivers-0010, format /2): it integrates
    // ds / l0 along the chain, so it runs on across segment joints and reaches.
    float lam = s.wave_len;
    float2 sn = float2(s.chain_s, s.across_m); // along-channel coordinates (m)
    if (speed > 0.23)
    {
        float keep = saturate((lam / max(foot, 1e-3) - 2.0) * 0.5);
        float amp = sqrt(2.0 * max(s.s_up - RIVER_SHORT_WAVE_MSS, 0.0)); // cos amplitude of the rms slope
        float3 mod = gnoise(sn / 4.0, 7u); // crest bending and patchiness, bed-fixed
        float ph = TAU * s.wave_cyc + 4.0 * mod.x + 1.7 * gnoise(sn / 0.81, 29u).x;
        // Section means describe a wave train, not coherent parallel
        // crests spanning an entire wide, nearly flat channel.
        float env = saturate(0.48 + 1.6 * mod.x) * (0.28 + 0.72 * agitation);
        slope += keep * amp * env * cos(ph) * fdir;
        resolved += keep * 0.5 * amp * amp * env * env;
    }
    // 2. Short waves and boils advected with the flow, four octaves (0.6, 0.18, 0.054 and 0.016 m)
    // sharing the short-wave variance of river_at (2 x RIVER_SHORT_WAVE_MSS) 0.45 / 0.2 / 0.2 / 0.15.
    // Without the last two each sun glint is a hand-sized white blob instead of a sparkle.
    float2 eddy = 0.0;
    float boil = 0.0;
    float smallPacket = 0.;
    float lam_t = 0.6;
    [ForceUnroll]
    for (uint o = 0; o < 4; o++)
    {
        float keep = saturate((lam_t / max(foot, 1e-3) - 2.0) * 0.5);
        float amp = sqrt(4.0 * 2.0 * RIVER_SHORT_WAVE_MSS * (o == 0u ? 0.45 : o == 3u ? 0.15 : 0.2)) * saturate(speed / 0.5);
        // Spatial detail fades into the BRDF. Keep bounded distortion at the banks.
        float3 packet = keep > 0.0 ? keep * flow_wave(surface_q, vel, lam_t, t, 11u + 2u * o) : 0.0;
        if (o == 1u) smallPacket = packet.x;
        float2 wave = packet.yz;
        if (o < 2u)
        {
            boil += packet.x * (o == 0u ? 1.0 : 0.48);
            eddy += (o == 0u ? 0.073 : 0.019) * wave;
        }
        slope += amp * wave * (1.0 + 1.25 * agitation);
        resolved += keep * 0.25 * amp * amp;
        lam_t *= 0.3;
    }
    float2 drift = float2(dot(eddy, fcross), -dot(eddy, fdir));
    // Steep downstream faces and converging wakes break locally.
    // Retain darker, unbroken tongues between rollers.
    float breaker = smoothstep(0.09,0.36,-dot(geom.yz,fdir)) * hit;
    float churn = agitation * saturate(0.75*wake.x + 0.60*wake.z*wake.z + 0.49*breaker);
    churn *= saturate(0.74 + 1.4 * boil);
    drift.y -= wake.w * (0.16 + 0.25 * wake.z);
    drift.x += wake.x * 0.12;
    slope = slope * (1.0 - 0.37 * hit) + hit * geom.yz;
    slope += agitation * (0.28 * wake.x * fdir - 0.28 * wake.w * fcross);
    float2 froth;
    // The channel search projects onto the horizontal survey plane,
    // but on a chute we see the water nearly face-on. Evaluate foam
    // at that projected footprint to avoid a blurred white slab.
    float3 local_up = normalize(normal);
    float face_foot = foot / max(0.025, abs(dot(local_up, rel / dist)));
    // Stream power per width, divided by water specific weight.
    float rapid = smoothstep(.055, .45, s.u_mean * s.d_mean * max(0., s.grade));
    // The core of an upwelling carries bubbles. The gaps expose
    // the bed through the smoother water between these cores.
    rapid *= smoothstep(-.18, .24, boil);
    // Placed stones are the cause of the broken water here, so its foam moves to their
    // bows and wakes and leaves clear tongues between. The share left open and the gain at
    // a wake are set by eye to keep about the same cover as the far mean (UNVERIFIED).
    float gate = lerp(1.0, .06 + 1.9 * saturate(wake.x + wake.z), stones);
    float2 ww = river_aeration(s, speed, t, min(fp.major, face_foot), pf.k.w, drift, churn, rapid, smallPacket, gate, froth);
    // A steep sheet separates from the surveyed slope. Keep a thinner
    // dark film over rock underneath the airborne strands.
    float chute = smoothstep(0.40, 1.1, s.grade);
    float aer = ww.x * (1.0 - 0.71 * chute);
    float4 source = river_plumes[s.segment];
    float plume = 0.;
    float roller = 0.;
    float submerged = 0.;
    if (source.x + source.w > 0.)
    {
        float run = max(0., s.chain_s - river_segments[s.segment].d.x);
        float trail = source.x * exp(-run * source.y);
        float dx = s.chain_s - source.z;
        float pool = source.w * smoothstep(-.38, 0., dx) * exp(-max(0.,dx) * source.y);
        float crossflow = abs(s.across_m + .21 * eddy.x) / max(.1, s.half_width);
        plume = (trail + (1. - trail) * pool) * (1. - smoothstep(.43, 1., crossflow))
            * smoothstep(.005, .07, s.depth_m);
        // Resolve gaps between packets. The submerged plume is broader
        // than the bright foam and lets the bed show through its margins.
        float frothiness = smoothstep(.04, .53, .10 + .64 * boil + .75 * smallPacket + .22 * froth.y);
        // Submerged bubbles survive between visible foam packets.
        // Carry that scattering down the shelf to the next free jet.
        float entrainment = plume * smoothstep(.04, .19, s.u_mean * s.d_mean);
        roller = entrainment * cascade;
        submerged = entrainment * (1. - cascade) * smoothstep(.08, .47, entrainment);
        plume *= saturate(.58 + .74 * smallPacket + .38 * boil);
        aer += (1. - aer) * plume * frothiness;
        slope += .26 * plume * (froth.x * fdir + froth.y * fcross);
    }
    // Behind a detached jet only a thin film wets the rock. Restore
    // the turbulent receiving water toward the actual landing.
    float flightRun = source.z - river_segments[s.segment].d.x;
    float headwall = smoothstep(1.1, 1.75, s.grade) * smoothstep(3., 7., flightRun)
        * smoothstep(.4, 2.5, source.z - s.chain_s);
    aer *= 1. - .95 * headwall;
    s.coverage *= 1. - .78 * headwall;
    // The thin adhering flow reconnects the lower lip to the
    // impact above. Its turbulence travels down the rock face.
    float film = cascade * coreWidth * (1. - headwall) * (1. - hit);
    aer += (1. - aer) * film * saturate(.44 + .68 * smallPacket + .37 * boil);
    roller *= 1. - headwall;
    aer += (1. - aer) * roller * saturate(.73 + .38 * boil + .25 * smallPacket);
    // Short-lived near-surface bubbles move in metres, so fast reaches
    // cannot stretch a narrow strand across the entire face of a wave.
    // Outside the local mesh the analytic water can still resolve
    // bubbles. In particular the falling sheet loses mesh coverage on
    // steep breaks, right where the roller is most active.
    float impactZone = saturate(2. * plume + smoothstep(.15, .65, s.grade));
    float grains = 1.0 - smoothstep(.009,.028,face_foot);
    if (grains > .001 && aer > .001)
    {
        // Foam ends in clusters of bubbles, not in an edge: strongest at half cover, mean kept.
        float fine = 1.0 - smoothstep(.004,.011,face_foot);
        float dots = flow_wave(surface_q,vel,.061,t,343u).x + (fine > 0.0 ? .8 * fine * flow_wave(surface_q,vel,.022,t,345u).x : 0.0);
        aer = lerp(aer, saturate(aer + 5.0 * aer * (1.0 - aer) * dots), grains);
        grains *= max(hit, impactZone);
        float3 bubbles = flow_wave(surface_q,vel,.059,t,341u);
        float holes = smoothstep(-.35,.24,.65 * boil + bubbles.x + .17*froth.y);
        float coverage = saturate(aer + 2.3 * aer * (1.0-aer) * bubbles.x);
        aer = lerp(aer,coverage * (.12 + .88*holes),grains);
        slope += grains * aer * .23 * bubbles.yz;
    }
    // At the foot of a jet, overlapping aerated layers still scatter
    // beneath gaps in the surface bubbles. Let that layer thin downstream.
    float cloud = submerged * saturate(.72 + 1.1 * boil + .82 * smallPacket);
    aer += (1. - aer) * cloud;
    // A wet dark chute behind the jet should not show through as
    // dry vegetation. Thin, incompletely aerated areas retain the
    // underlying rock texture at reduced brightness.
    s.coverage *= 1.0 - 0.09 * chute;
    // A thin sheet over a stone is clear and dark. Foam lies in the water round it.
    if (stone) aer *= smoothstep(.02, .22, clearance);
    // Tilt the local plane toward the bed on chutes.
    slope -= fdir * clamp(s.grade, 0.0, 2.5);
    slope += (0.12 * agitation + 0.42 * aer) * (froth.x * fdir + froth.y * fcross);
    float sv = max(sv_total - resolved, 1e-3) + 0.004 * agitation;
    float3 s2 = float3(0.5 * sv, 0.5 * sv, 0.0);

    // Normal from the resolved slopes (plane axes -> local east/north).
    float2 sl = slope.x * pe + slope.y * pn;
    float3 m = normalize(-sl.x * east - sl.y * north + n);
    float3 vw = -rel / dist;
    float3 lw = pf.sun.xyz;
    float3 mt = normalize(cross(north, m));
    float3 mb = cross(m, mt);
    float3 v = float3(dot(vw, mt), dot(vw, mb), max(dot(vw, m), 1e-4));
    float3 l = float3(dot(lw, mt), dot(lw, mb), dot(lw, m));

    // Light.
    float vis = pf.sun.w > 0.5 ? saturate(sun_vis.Load(int3(px, 0))) : 1.0;
    float3 e_sun = sun_radiance(rel) * vis;
    float3 e_sky = sky_irradiance(n) * pf.sky_ratio.rgb;
    float n_w = pf.rrs.w;
    float glint = l.z > 0.0 ? water_brdf_glint(n_w, s2, l, v) * l.z : 0.0;
    float3 rw = reflect(-vw, m);
    rw = normalize(rw + n * max(0.02 - dot(rw, n), 0.0)); // keep the mirror ray above the horizon
    float f = mean_fresnel(v.z, sv);
    float3 l_sky = water_sky_light(rw, sky_radiance(rw));
    float reflectivity = smoothstep(1.5,4.0,s.half_width) * (1.0 - smoothstep(.2,.6,agitation));
    if (pf.cam_h.z > .5 && reflectivity > 0.0 && dot(rw,n) < .55)
    {
        float3 surface = rel + vw * min(ds,dist * .9);
        float3 reflected = bank_light(surface, rw, n, l_sky, float2(w,h));
        l_sky = lerp(l_sky,reflected,reflectivity * (1.0 - smoothstep(.35,.55,dot(rw,n))));
    }
    float cl = max(dot(lw, n), 0.0);
    float cs_w = sqrt(max(1.0 - (1.0 - l.z * l.z) / (n_w * n_w), 0.0));
    float cv_w = sqrt(max(1.0 - (1.0 - v.z * v.z) / (n_w * n_w), 0.0));
    float depth = max(s.depth_m, 0.01);
    float3 path = depth * (1.0 / max(cs_w, 0.05) + 1.0 / max(cv_w, 0.05));
    // Approximate dye-free water types by bed regime. Values interpolate the
    // three measured turbidity scenarios in creek-surface-optics.md.
    float clear = (1.0 - smoothstep(1.0, 4.0, 2.0 * s.half_width)) * float(s.bed == 1u || s.bed == 2u);
    float silt = max(s.bed == 5u ? 1.0 : 0.0, smoothstep(10.0, 19.0, 2.0 * s.half_width));
    float3 k = lerp(lerp(pf.k.rgb, float3(.409,.165,.331), clear), float3(1.218,1.131,1.914), silt);
    float3 rrs = lerp(lerp(pf.rrs.rgb, float3(.00157,.00475,.00209), clear), float3(.0211,.0253,.0102), silt);
    // Dilute local runoff into a widening strip of the receiving current.
    // Limit this tangent-plane approximation to the immediate mixing zone.
    if (pf.inlet.w > 0.0)
    {
        float2 offset = q - pf.inlet.xy;
        float downstream = dot(offset, fdir);
        float sigma = 0.24 + 0.11 * max(0.0,downstream);
        float crossflow = dot(offset, fcross) / sigma + 0.32 * eddy.x;
        float receiving = 1000.0 * speed * depth * sigma * 2.5066;
        float concentration = pf.inlet.w / max(0.01, pf.inlet.z + receiving);
        concentration *= exp(-0.5 * crossflow * crossflow) * smoothstep(-0.35,0.15,downstream)
                       * (1.0 - smoothstep(4.0,9.0,downstream));
        float3 added = float3(74.,96.,145.) * concentration;
        rrs = lerp(rrs, float3(.088,.054,.026), added / (added + k));
        k += added;
    }
    // Suspended air scatters light under the interface, even between
    // patches of surface foam. Follow the recent upstream obstacle wake
    // for a fraction of a second, with faster escape in shallow water.
    float entrained = .36 * wake.z + .12 * wake.x + .60 * breaker;
    if (pf.obstacles.z > 0.0 && agitation > 0.0 && all(uj > 0.0) && all(uj < 1.0))
    {
        float2 upflow = vel * min(.64, depth * 2.2) * pf.obstacles.z;
        float2 origin = uj - eddy * pf.obstacles.z;
        float lee = wake_map.SampleLevel(atmo_sampler, origin - upflow * .36, 0).z;
        float tail = wake_map.SampleLevel(atmo_sampler, origin - upflow, 0).z;
        entrained += (.38 * lee + .14 * tail) * (1.0 - smoothstep(.85, 3.0, fp.major * pf.obstacles.w));
    }
    float air = agitation * (1.0 - chute) * smoothstep(.14, 1.05, entrained + .26 * ww.x);
    air += (1. - air) * max(plume * .58, submerged);
    // Fast, steep flow carries air beneath gaps in the surface foam
    // even where no obstacle wake or plunging jet was resolved.
    air += (1. - air) * .44 * rapid * smoothstep(.035, .26, depth) * (1. - headwall);
    float extinction = 3.4 * air * clamp(.88 + 1.7 * boil, .16, 1.75);
    // Mix scattering sources by optical depth, limiting the bubble layer
    // to the top of the flow. The bed and the gravel share the same loss.
    float air_k = extinction * min(1.0, .32 / depth);
    rrs = (rrs * k + air_k * float3(.067, .080, .078)) / (k + air_k);
    k += air_k;
    float3 tr = exp(-k * path);
    float3 e_d = e_sun * cl + e_sky;
    float3 up_deep = rrs * e_d * (1.0 - tr); // water column only; the bed comes from color.hdr

    // Whitewater as a prefiltered aeration field (water-rivers-0010; see river_aeration).
    float2 foam_sl = froth.x * fdir + froth.y * fcross;
    float3 foam_n = normalize(m - foam_sl.x * river_frame.east.xyz - foam_sl.y * river_frame.north.xyz);
    float3 foam_light = e_sun * saturate(dot(lw, foam_n)) + e_sky * (0.6 + 0.4 * dot(n, foam_n));
    // Dense whitewater albedo 0.43, inside the measured range (fresh multi-layer foam 0.4 to 0.55: Dierssen 2019; red a
    // little lower, UNVERIFIED); partial aeration is a lerp toward it, so water and bed show through.
    // Thin foam (soft edges, lace) is darker than a dense mat: thin foam about 0.18 (Dierssen
    // 2019), so the albedo rises from 0.25 at trace cover to 0.5 at full (linear: UNVERIFIED).
    float3 foam_rad = float3(0.40, 0.43, 0.43) * (0.5 + 0.5 * ww.y) / 3.14159265 * foam_light;

    float3 water = glint * e_sun + f * l_sky + (1.0 - f) * up_deep;
    // Bed radiance is already in color.hdr (dry terrain shading): attenuated by the surface
    // transmission, the water column (green band) and wetting, which darkens a rough
    // mineral surface to about 0.6 of its dry albedo (Twomey, Bohren and Mergenthaler 1986,
    // Applied Optics 25(3), 431-437; Lekner and Dorf 1988).
    if (pf.misc.z > 1.5 && pf.misc.z < 2.5) // STW_RIVERS_DEBUG=2: aeration darkens what is below (black = 1)
        return float4(0.0, 0.0, 0.0, aer * s.coverage);
    float bed_t = (1.0 - f) * tr.g * 0.6;
    float ao = (1.0 - 0.61 * wake.y) * (1.0 - 0.45 * chute * (1. - roller));
    float3 rad = lerp(water, foam_rad, aer) * ao;
    float bed_w = lerp(bed_t, 0.0, aer) * ao;
    float coarse = s.bed == 1u || s.bed == 2u ? 1.0 : (s.bed == 3u ? 0.46 : 0.0);
    float show = coarse * (1.0 - chute) * smoothstep(0.02, 0.09, depth)
        * (1.0 - smoothstep(0.42, 1.1, depth)) * (1.0 - smoothstep(0.014, 0.042, fp.major));
    if (!stone && show > 0.0 && bed_w > 0.004)
    {
        float3 ray = refract(-vw, m, 1.0 / n_w) - refract(-vw, n, 1.0 / n_w);
        float2 bend = float2(dot(ray, river_frame.east.xyz), dot(ray, river_frame.north.xyz));
        float2 bed = q + min(depth, 0.45) * bend;
        float2 warp = gnoise(bed * 1.84, 211u).yz;
        float2 uv_bed = bed / 0.137 + 0.235 * float2(-warp.y, warp.x);
        float3 sun_dir = float3(dot(lw, river_frame.east.xyz), dot(lw, river_frame.north.xyz), cl);
        float3 gravel = cobble_light(uv_bed, e_sun, e_sky, sun_dir, cl, fp.major / 0.137);
        float blend = 0.53 * show;
        rad += blend * (1.0 - f) * (1.0 - aer) * ao * tr * gravel;
        bed_w *= 1.0 - blend;
    }
    float a = s.coverage * (1.0 - bed_w);
    // Wet mineral ground is about 0.6 of its dry albedo (Twomey et al. 1986, above).
    a += (1.0 - a) * 0.4 * wet;
    // premultiplied: dst = src.rgb + dst x (1 - a)
    return float4(rad * pf.cam.w * s.coverage, a);
}

#include "falls.slang"
