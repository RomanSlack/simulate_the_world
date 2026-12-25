// clouds.march (clouds-0006): half-resolution ray march of the cloud layer, spike S9's
// scheme on the clouds-0005 density (texture backend). One thread per march pixel:
//   * the ray is clipped to the cloud shell (ellipsoids at the snapshot's lowest base and
//     highest top), the ground ellipsoid and vis.depth, for one render pixel of its
//     2 x 2 block per frame (ADR 0098: clouds.reconstruct fills full resolution);
//   * a near segment [0, D_near] (marched every frame, never reused) and a far segment
//     (accumulated by clouds.reconstruct); steps about one pixel footprint long, geometric
//     in distance, at least 4, at most cf.ctl.w (near) and cf.ctl.z (far);
//   * per in-cloud step: sun transmittance from cf.light.x exponentially spaced samples
//     (2 beyond a 1 km footprint), Wrenninge octaves with the Jendersie and d'Eon
//     HG + Draine phase (liquid) and HG (ice), sky and ground ambient; energy-conserving
//     step integration (Hillaire 2016); terminate at T < 0.01 except near the solar disc.
// Output radiance is multiplied by pre_exposure (atmo_frame.solar.w) and has no aerial
// perspective yet (clouds.reconstruct applies it).
// clouds-0010: density samples come from the baked clipmap (clipmap.slang) where a valid level
// holds them, else from the direct density as before.

#define ATMOSPHERE_SET 1
#include "atmosphere_frame.slang"
#include "cloud_field.slang"
#include "clipmap.slang"
#include "clouds_frame.slang"

[[vk::binding(6, 0)]] ConstantBuffer<CloudFrame> cf;
[[vk::binding(7, 0)]] Texture2D<float> cf_vis_depth;
[[vk::binding(8, 0)]] [[vk::image_format("rgba16f")]] WTexture2D<float4> m_far;
[[vk::binding(9, 0)]] [[vk::image_format("rgba16f")]] WTexture2D<float4> m_near;
[[vk::binding(10, 0)]] [[vk::image_format("rgba32f")]] WTexture2D<float4> m_aux;
[[vk::binding(23, 0)]] [[vk::image_format("r32f")]] WTexture2D<float> m_fdepth;
// clouds.sky: per direction, the sky as it is (clouds included) and the clear sky
[[vk::binding(28, 0)]] RWStructuredBuffer<float4> sky_out;

static uint cnt_sun = 0u;
static uint cnt_lit = 0u;
static uint cnt_deep = 0u;
static uint cnt_it = 0u;
struct Seg
{
    float3 L;
    float T;
    float dsum;
    float wsum;
    float steps;
};

// Lighting state reused for every sample of one column fetch.
struct LightCol
{
    float forwardWeight;
    float3 sun_e;  // sun irradiance normal to the beam at the fetch point (W m^-2)
    float3 e_up;   // diffuse irradiance from above (sky)
    float3 e_dn;   // diffuse irradiance from below (ground bounce)
    // Phase of Wrenninge octaves 0..2 (clouds-0011: vectors, not arrays; an array indexed
    // by the octave loop's runtime bound lives in local memory)
    float3 ph_liq;
    float3 ph_ice;
    float mu0;     // clouds-0021: cosine of the sun zenith angle at the fetch point
};

// Ice fraction and normalized height of the dominant layer at height h, from the column alone
// (the baked path has no per-layer extinction): layers weighted by their extinction at full
// cover times the height profile.
void col_icef_hn(CloudCol c, float h, out float icef, out float hn)
{
    float wsum = 0.0;
    float isum = 0.0;
    float best = 0.0;
    hn = 0.0;
    [ForceUnroll]
    for (uint l = 0u; l < 3u; l++)
    {
        ClLayer L = c.L[l];
        float x = L.z1 > L.z0 ? (h - L.z0) / (L.z1 - L.z0) : -1.0;
        float w = L.sigma_l * cl_profile(x);
        wsum += w;
        // clouds-0012: the cumulus part is liquid.
        isum += w * L.icef * (l == 2u ? 1.0 : 1.0 - L.cu);
        if (w > best)
        {
            best = w;
            hn = x;
        }
    }
    icef = wsum > 0.0 ? isum / wsum : 0.0;
}

// No layer of the column spans h (the direct density's own cheap reject).
bool col_clear(CloudCol c, float h)
{
    bool any = false;
    [ForceUnroll]
    for (uint l = 0u; l < 3u; l++)
        any = any || (c.L[l].sigma_l > 0.0 && h > c.L[l].z0 && h < c.L[l].z1);
    return !any;
}

// Bit l: layer l of the column spans h.
uint col_layers(CloudCol c, float h)
{
    uint m = 0u;
    [ForceUnroll]
    for (uint l = 0u; l < 3u; l++)
        m |= c.L[l].sigma_l > 0.0 && h > c.L[l].z0 && h < c.L[l].z1 ? 1u << l : 0u;
    return m;
}

// Extinction at camera offset p and footprint fp: baked where the clipmap holds p. Samples
// the column says are clear air skip the clipmap (as cheap as the direct density there).
float sample_sigma(CloudCol c, float3 p, float h, float fp, out float icef, out float hn)
{
    cl_openness = 1.0;
    icef = 0.0;
    hn = 0.0;
    cl_clear_m = 0.0;
    if (col_clear(c, h)) return 0.0;
    bool ok;
    float s = clip_sigma(p, h, fp, ok);
    if (!ok) return cl_density_col(c, p, fp, icef, hn);
    col_icef_hn(c, h, icef, hn);
    return s;
}

// Extinction only (sun samples).
float sample_sigma_t(CloudCol c, float3 p, float fp)
{
    float h = cl_height(p);
    if (col_clear(c, h)) return 0.0;
    bool ok;
    float s = clip_sigma(p, h, fp, ok);
    if (ok) return s;
    float ic, hq;
    return cl_density_col(c, p, fp, ic, hq);
}

// Roots (t_near, t_far, hit) of the unit ray `dir` from the camera with a shell (see CloudFrame).
float3 shell_roots(float4 sh, float4 up, float3 dir)
{
    float3 d = float3(dir.x, dir.y, dir.z * sh.z);
    float len = length(d);
    float b = sh.w * dot(up.xyz, d) / len;
    float c = -sh.x * sh.y;
    float disc = b * b - c;
    if (disc < 0.0) return float3(0.0, 0.0, 0.0);
    float sq = sqrt(disc);
    float q = -(b + (b >= 0.0 ? sq : -sq));
    float t2 = abs(q) > 1e-6 ? c / q : -b;
    return float3(min(q, t2) / len, max(q, t2) / len, 1.0);
}

// Interval (ta, tb) of the unit ray `dir` from the camera (height h) inside the shell between
// the ellipsoids sb (bottom) and st (top) (see CloudFrame); tb < ta when it misses or the
// ground comes first. A ray that dips below the bottom and misses the ground re-emerges
// (Earth curvature): its interval then ends at the top exit (the hull, conservative).
float2 shell_interval(float4 sb, float4 sbu, float4 st, float4 stu, float h, float3 dir)
{
    float3 bot = shell_roots(sb, sbu, dir);
    float3 top = shell_roots(st, stu, dir);
    float3 gnd = shell_roots(cf.shell_gnd, cf.shell_gnd_up, dir);
    bool hits_ground = h > cf.shell_gnd_up.w && gnd.z > 0.5 && gnd.x > 0.0;
    bool down_bot = bot.z > 0.5 && bot.x > 0.0;
    float t_down = hits_ground ? bot.x : top.y;
    float ta = 0.0;
    float tb = -1.0;
    if (h > stu.w)
    {
        if (top.z > 0.5 && top.y > 0.0)
        {
            ta = max(top.x, 0.0);
            tb = down_bot ? t_down : top.y;
        }
    }
    else if (h >= sbu.w)
    {
        tb = down_bot ? t_down : top.y;
    }
    else
    {
        if (!hits_ground)
        {
            ta = max(bot.y, 0.0);
            tb = top.y;
        }
    }
    return float2(ta, tb);
}

float hg(float cos_t, float g)
{
    float g2 = g * g;
    return (1.0 - g2) / (4.0 * CL_PI * pow(max(1.0 + g2 - 2.0 * g * cos_t, 1e-6), 1.5));
}

// Jendersie and d'Eon 2023 HG + Draine fit for droplet diameter d_um (5 to 50 um); g scaled by gs.
float jd_phase(float cos_t, float d_um, float gs)
{
    float g_hg = exp(-0.0990567 / (d_um - 1.67154)) * gs;
    float g_d = exp(-2.20679 / (d_um + 3.91029) - 0.428934) * gs;
    float alpha = exp(3.62489 - 8.29288 / (d_um + 5.52825));
    float w_d = exp(-0.599085 / (d_um - 0.641583) - 0.665888);
    float g2 = g_d * g_d;
    float draine = hg(cos_t, g_d) * (1.0 + alpha * cos_t * cos_t) / (1.0 + alpha * (1.0 + 2.0 * g2) / 3.0);
    return lerp(hg(cos_t, g_hg), draine, w_d);
}

LightCol light_col(float3 p, CloudCol c, float cos_s, float3 e_sky_cam)
{
    LightCol lc;
    lc.sun_e = sun_radiance(p);
    lc.forwardWeight = smoothstep(.82, .995, cos_s);
    float3 sun = atmo_frame.sun.xyz;
    float mu = dot(normalize(cl_pf3(0u) + p), sun);
    // Above about 10 km the camera's SH9 sky is not the sky over a distant cloud: a stand-in
    // proportional to the sun irradiance at the point, until clouds.sky provides it.
    float3 e_high = lc.sun_e * (0.1 * clamp(mu + 0.1, 0.0, 1.0)) * float3(0.8, 0.95, 1.25);
    lc.e_up = lerp(e_sky_cam, e_high, cf.light.z);
    // The ground still returns diffuse sky under cloud and after sunset.
    lc.e_dn = atmo_frame.albedo.rgb * (lc.sun_e * max(mu, 0.0) + lc.e_up);
    lc.mu0 = mu;
    float d_um = lerp(cf.drop.y, cf.drop.x, c.land);
    float g1 = cf.ms.z;
    float g2 = g1 * g1;
    lc.ph_liq = float3(jd_phase(cos_s, d_um, 1.0), jd_phase(cos_s, d_um, g1), jd_phase(cos_s, d_um, g2));
    lc.ph_ice = float3(hg(cos_s, cf.ms.w), hg(cos_s, cf.ms.w * g1), hg(cos_s, cf.ms.w * g2));
    return lc;
}

// clouds-0021: multiply scattered radiance per unit sun irradiance (1/sr) of a conservative
// plane-parallel cloud of optical depth tc lit at mu0, seen from above (face 1: the delta-
// Eddington reflectance R = ((1 - g) tc + (2/3 - mu0)(1 - exp(-tc / mu0))) / (4/3 + (1 - g) tc),
// g = 0.85) or from below (face 0: the diffuse transmittance 1 - R - exp(-tc / mu0)), as a
// Lambertian face (x mu0 / pi), spread over the cloud's own view opacity so that a march through
// the slab returns it. Coarse cloud samples are such slabs (independent columns): the octaves
// keep only a few percent of this at backscatter (phase about 0.004 /sr at 150 deg for g 0.85).
float slab_reflectance(float tc, float m, float e)
{
    return saturate((0.15 * tc + (0.6666667 - m) * (1.0 - e)) / (1.3333333 + 0.15 * tc));
}

float slab_source(float tc, float mu0, float face)
{
    float m = max(mu0, 0.02);
    float e = exp(-tc / m);
    float r = slab_reflectance(tc, m, e);
    float td = max(1.0 - r - e, 0.0);
    return lerp(td, r, face) * max(mu0, 0.0) / CL_PI / max(1.0 - exp(-tc), 0.1);
}

// The column water path describes a full cloud. A partially resolved
// margin has less surrounding material to scatter light back. Approximate
// its chord by the square root of its occupied area. Use in-cloud extinction
// after the independent-column split so distant coverage is counted once.
float local_slab_path(float tc, float sigma, float full, float face)
{
    if (cf.thick.x < 0.5 || full <= 0.0) return tc;
    return tc * lerp(1.0, sqrt(saturate(sigma / full)), smoothstep(0.5, 0.8, face));
}

float3 cl_light(float3 p, CloudCol c, float h, float fp, float icef, float hn, float sig, LightCol lc, float tsc,
                float slab_w, float slab_tc, float face, float open, inout float sun_od, bool keep_od)
{
    float3 sun = atmo_frame.sun.xyz;
    uint nl = uint(cf.light.x);
    float tau = 0.0;
    float dist = 0.0;
    float ds = max(30.0, fp);
    // Rain has no billows and the shortest horizontal mode is 1 km.
    // Integrate the first 30 + 60 + 120 m as one midpoint tap only
    // if the entire interval stays inside rain, clear of the source deck.
    bool rain = c.front >= 1.0 && nl >= 3u && ds == 30.0 && h > c.L[0].z0 + 210.0
             && h + 210.0 < min(c.L[0].z1, min(c.L[1].z0, c.L[2].z0));
    // The projected ice erosion field has no bands shorter than 200 m.
    // Reuse the local sample for the first short sunlight interval.
    // Blend back to full quadrature before its midpoint leaves the core.
    float ice = (h > c.L[1].z1 && h > c.L[2].z0 && nl > 0u && !rain)
        ? 1.0 - smoothstep(30.0, 60.0, ds) : 0.0;
    uint start = rain ? 2u : (ice >= 1.0 ? 1u : 0u);
    if (rain) ds = 120.0;
    else if (start == 1u)
    {
        tau = sig * ds;
        dist = ds;
        ds *= 2.0;
    }
    // Retain the two coarse sun taps. Fade each additional octave
    // before its stride exceeds 4 km instead of switching all extra
    // taps on together at a 1 km footprint.
    if (keep_od) tau = sun_od;
    for (uint k = start; !keep_od && k < nl && (k < 2u || ds < 4000.0); k++)
    {
        float span = rain && k == start ? 210.0 : ds;
        uint f0 = cnt_f;
        float extinction = sample_sigma_t(c, p + sun * (dist + 0.5 * span), max(fp, cf.light2.x * ds));
        cnt_sun += cnt_f - f0;
        // At a backlit boundary a long midpoint step can land completely
        // outside the cloud. Include the illuminated skin at the origin.
        if (k == 0u || (rain && k == start))
            extinction = lerp(extinction, sig, lerp(.25 * lc.forwardWeight, 1.0, ice));
        if (k >= 2u) extinction *= 1.0 - smoothstep(2000.0, 4000.0, ds);
        tau += extinction * span;
        dist += span;
        ds *= 2.0;
    }
    sun_od = tau;
    // clouds-0021: a coarse sample composited as its cloudy fraction p is lit through the cloud's
    // own optical depth toward the sun, the diluted one divided by p (tsc = 1 / p; 1 elsewhere).
    tau *= tsc;
    // Octaves n < cf.light.y (at most 3): sum of a^n phase_n exp(-b^n tau).
    float no = cf.light.y;
    float3 wa = float3(1.0, cf.ms.x, cf.ms.x * cf.ms.x) * float3(no > 0.5 ? 1.0 : 0.0, no > 1.5 ? 1.0 : 0.0, no > 2.5 ? 1.0 : 0.0);
    float3 wb = float3(1.0, cf.ms.y, cf.ms.y * cf.ms.y);
    // Deep inside the lower part of a thick cloud (ADR 0098): the ground it sees is in its own
    // shadow, so its base gets about half the light from below.
    float deep = (1.0 - icef) * (1.0 - exp(-0.05 * tau));
    float base_dim = 1.0 - 0.5 * deep * (1.0 - smoothstep(0.1, 0.8, hn));
    float ms = dot(wa * lerp(lc.ph_liq, lc.ph_ice, icef), exp(-wb * tau));
    // clouds-0012 (cf.thick.x): diffusion term for optically thick cloud, replacing octaves
    // 1 and 2 (which lose the light diffused through the body beyond tau ~ 10). Two-stream
    // estimate of the mean intensity inside a conservative cloud: near the lit surface
    // J ~ (F_up + F_down) / 2 pi ~ 1.6 E / 2 pi ~ 0.25 E (reflectance 0.8 below a normally lit
    // surface; Bohren 1987), decaying with the sun-path optical depth like the diffuse flux,
    // 1 / (1 + 3/4 (1 - g) tau) with g = 0.85.
    // In-scatter probability (Schneider 2017, Nubis, SIGGRAPH Advances: "depth_probability =
    // 0.05 + pow(lodded_density, remap(height, 0.3, 0.85, 0.5, 2.0))", "vertical_probability =
    // pow(remap(height, 0.07, 0.14, 0.1, 1.0), 0.8)"): the diffused light is weaker near the
    // cloud's boundary, most of all at its base and thin edges, which the slab estimate above
    // ignores (Kallweit et al. 2017: it depends on the density around the point). Applied to the
    // diffusion term only; height = hn in the layer, density = sigma / 0.08 /m.
    if (cf.thick.x > 0.5)
    {
        float hgt = clamp(hn, 0.0, 1.0);
        float dprob = 0.05 + pow(saturate(sig / 0.08), lerp(0.5, 2.0, saturate((hgt - 0.3) / 0.55)));
        // The upslope parcel model has much lower peak extinction than
        // the adiabatic cumulus profile. Use the probability of scattering
        // within a 120 m parcel instead of normalizing by that profile.
        if (cl_pf(31u) != 0.0)
            dprob = 1.0 - exp(-120.0 * sig);
        // A thin mixed-phase surface scatters well below the liquid peak.
        float parcel = (1.0 - exp(-210.0 * sig)) * smoothstep(0.12, 0.45, icef);
        dprob = max(dprob, parcel * smoothstep(0.35, 0.7, hgt));
        float vprob = pow(lerp(cf.thick.z, 1.0, saturate((hgt - 0.07) / 0.07)), 0.8);
        // The lower deck receives the projected solar flux. At grazing
        // incidence the illuminated side of a tower still faces the sun.
        // ADR 0098: so does any flank with little cloud between it and the sun, at any height,
        // and thin scraps there are lit through, not dark as the parcel density alone says.
        float sunlit = exp(-0.25 * tau) * (1.0 - icef);
        float projected = lerp(saturate(lc.mu0), 1.0, max(smoothstep(.25, .8, hgt), sunlit));
        // A low sun meets most of a round cloud at a slant. Its path to a point just inside the
        // surface grows as 1 / cos of that angle, which stands in for the missing normal.
        float low_sun = (1.0 - smoothstep(0.22, 0.4, lc.mu0)) * (1.0 - icef);
        projected *= lerp(1.0, 0.68 * sqrt(saturate(2.0 / (1.0 + tau))), low_sun);
        float scatter = max(min(dprob, 1.0) * vprob, 0.55 * sunlit);
        ms = dot(wa * lerp(lc.ph_liq, lc.ph_ice, icef), exp(-wb * tau) * float3(1.0, 0.0, 0.0))
           + 0.25 * projected / (1.0 + cf.thick.w * tau) * scatter * open * base_dim;
    }
    if (slab_w > 0.0)
    {
        // clouds-0021: coarse samples: single scattering plus the slab's multiple scattering.
        // Resolve sunlit lobes and occluded folds only where the march
        // samples individual clouds. Keep the column mean at orbital scale.
        float resolved = smoothstep(0.5, 0.8, face) * (1.0 - smoothstep(64.0, 500.0, fp));
        float escape = 1.0 / (1.0 + cf.thick.w * tau);
        float diffuse = slab_source(slab_tc, lc.mu0, face);
        diffuse = lerp(diffuse, min(0.25, diffuse * 1.22) * escape, resolved);
        float ms_slab = dot(float3(1.0, 0.0, 0.0) * lerp(lc.ph_liq, lc.ph_ice, icef), exp(-wb * tau))
                      + diffuse;
        ms = lerp(ms, ms_slab, slab_w);
    }
    // A thin ice layer also returns diffuse light from the deck below.
    // Its two-way transmission is (1-R)^2 in the single-return slab
    // approximation. Remove the direct path the view march already carries.
    if (face > 0.5 && lc.mu0 > 0.0 && c.L[1].tau > 0.0 &&
        h >= c.L[1].z1 && h > c.L[2].z0 && h < c.L[2].z1)
    {
        ClLayer deck = c.L[1];
        float cover = deck.cc;
        if (c.front > 0.0)
        {
            float edge = cl_front(deck, deck, 1u, p, 0.5 * (deck.z0 + deck.z1), fp, cl_dcov(p));
            cover *= lerp(1.0, edge, cl_front_share(c, deck, 1u));
        }
        float m = max(lc.mu0, 0.02);
        float path = lerp(c.L[2].tau, slab_tc, slab_w);
        float trans = 1.0 - slab_reflectance(path, m, exp(-path / m));
        float direct = exp(-path);
        float returned = saturate((trans * trans - direct) / max(1.0 - direct, 0.1));
        float lower = slab_reflectance(deck.tau, m, exp(-deck.tau / m));
        ms += smoothstep(0.5, 0.85, face) * cover * lower * returned * max(0.0, lc.mu0 / CL_PI - ms);
    }
    float3 amb = base_dim * lerp(lc.e_dn + (0.5 - 0.35 * deep) * lc.e_up, lc.e_up, clamp(hn, 0.0, 1.0)) / (4.0 * CL_PI);
    // The directly exposed edge sees more of the sky hemisphere than
    // the interior. Limit this correction to optically thin sun paths.
    float escapeSky = exp(-tau) * (1. - saturate(hn));
    amb += lc.e_up * (.5 * escapeSky / (4. * CL_PI));
    return lc.sun_e * ms + amb * open;
}

// clouds-0021: extinction at full cover of the layers spanning h (the in-cloud extinction of
// the coverage part: cl_layer_sigma is sigma_l x coverage x erosion there).
// tc: the column optical depth at full cover of those layers (the cloud's own thickness).
float col_full_sigma(CloudCol c, float h, out float tc)
{
    float sf = 0.0;
    tc = 0.0;
    [ForceUnroll]
    for (uint l = 0u; l < 3u; l++)
    {
        ClLayer L = c.L[l];
        if (L.sigma_l > 0.0 && h > L.z0 && h < L.z1)
        {
            sf += L.sigma_l;
            tc += L.tau;
        }
    }
    return sf;
}

// clouds-0021: weight of the independent-column compositing at footprint fp: 0 below a quarter
// of cf.orbit.x (the near field composites exactly as before), 1 from cf.orbit.x on.
float ica_weight(float fp)
{
    float f1 = cf.orbit.x;
    return f1 > 0.0 ? cl_smoothstep(0.25 * f1, f1, fp) : 0.0;
}

// clouds-0021: a closed run of cloudy samples enters the segment as its cloudy fraction rp
// (independent columns, maximum overlap inside the run, random overlap between runs).
void ica_close(inout Seg s, inout bool run, float3 rL, float rT, float rp, float rd, float rw)
{
    if (!run) return;
    float a = s.T * rp;
    s.L += rL * a;
    s.dsum += rd * a;
    s.wsum += rw * a;
    s.T *= 1.0 - rp * (1.0 - rT);
    run = false;
}

float tmap(float x, float ta, float len, float k, float ek)
{
    if (k < 1e-3) return ta + len * x;
    return ta + len * (exp(k * x) - 1.0) / ek;
}

// One percent residual transmittance is enough to burn a bright hole
// through an opaque deck when the background is the actual solar disc.
// Continue through the optical tail only near the sun, allowing room for
// half-resolution reconstruction and reprojection around the limb.
float cl_stop(float cos_s)
{
    return lerp(0.01, 1e-6, smoothstep(0.9994, 0.99985, cos_s));
}

Seg march_seg(float3 dir, float ta, float tb, float nmax, float j, float cos_s, float3 e_sky_cam)
{
    cl_skip = cf.cost.x > 0.5;
    Seg s;
    s.L = float3(0.0, 0.0, 0.0);
    s.T = 1.0;
    s.dsum = 0.0;
    s.wsum = 0.0;
    s.steps = 0.0;
    if (tb <= ta) return s;
    float stop_t = cl_stop(cos_s);
    float len = tb - ta;
    float pa = cf.cam.z;
    // Keep the primary sample grid continuous through orbital descent.
    // Only the last interval grows from zero as another step comes in.
    float steps = clamp(len / max(max(ta, 1.0) * pa, 1.0), 4.0, nmax);
    CloudCol c = cl_column(dir * ta);
    float base = max(ta, 50.0);
    // Rain shafts have kilometre-scale structure. Below the shelf,
    // spread the clustered near samples over its clearance and retain
    // the same log spacing in the distance. Keep the original grid while
    // approaching the cloud base or leaving the precipitation region.
    if (c.front > 0.0 && c.L[0].sigma_l > 0.0 && ta < 1100.0)
    {
        float clearance = c.L[1].z0 - cf.cam.x;
        float rain = c.front * smoothstep(0.0, 1200.0, clearance);
        float wider = max(ta, 50.0 + 1050.0 * rain);
        float ratio = log(1.0 + len / wider) / max(log(1.0 + len / base), 1e-6);
        steps = min(steps, max(4.0, nmax * ratio));
        base = wider;
    }
    uint n = uint(ceil(steps)) + 1u;
    float k = log(1.0 + len / base);
    float ek = len / base;
    // The column's lighting is evaluated at its first lit sample: most steps of most rays are
    // clear air, and a distant ray refetches its column every step (ADR 0111).
    LightCol lc = {};
    bool lc_ok = false;
    float c_at = ta;
    // clouds-0011: cl_height along this ray from per-ray constants (no parameter loads per
    // sample): its Q and |M p|^2 are quadratics in t (in units of the equatorial radius).
    float du = dot(dir, cl_pf3(3u));
    float3 ha = cl_pf3(0u) / CL_WGS84_A;
    float3 hma = ha * CL_WGS84_M;
    float3 hmd = dir * CL_WGS84_M;
    float3 hq = float3(cl_pf(12u), 2.0 * dot(ha, hmd), dot(dir, hmd));
    float3 hm = float3(dot(hma, hma), 2.0 * dot(hma, hmd), dot(hmd, hmd));
    float prev_sig = 0.0;
    float t_prev = ta;
    float refine = 0.0;
    // clouds-0011: one loop iteration = at most one density sample and one lit sample, so
    // lanes in a warp stay in step. A step that enters a dense cloud runs its surface
    // bisection (6 probes), skin sub-steps (up to 8) and remainder as further iterations
    // (states below) instead of nested loops the other lanes wait for. Per lane the samples,
    // their order and the arithmetic are those of the nested form (clouds-0012).
    //   0 step i   1 bisection probe   2 skin sub-step   3 remainder of the step
    // clouds-0021: open run of coarse cloudy samples (in-cloud radiance rL, transmittance rT,
    // cloudy fraction rp, depth sums rd and rw, start distance r_t0); h_sig: height of `sig`.
    bool run = false;
    float3 rL = float3(0.0, 0.0, 0.0);
    float rT = 1.0, rp = 0.0, rd = 0.0, rw = 0.0, r_t0 = 0.0, h_sig = 0.0, op_sig = 1.0;
    uint state = 0u;
    uint i = 0u;
    uint b = 0u;
    uint kk = 0u;
    float lo = 0.0, hi = 0.0, tt = 0.0, ls = 0.0, l2 = 0.0;
    float t = ta, t1 = ta, dt = 0.0, fp = 0.0, sig = 0.0, icef = 0.0, hn = 0.0, sig_next = 0.0;
    float3 p = float3(0.0, 0.0, 0.0);
    // Sun optical depth of the last lit sample (< 0: none).
    float sun_od = -1.0;
    // Up to t_clear the density is certain to be 0 while the ray stays in the layers `in_clear`.
    float t_clear = -1.0;
    uint in_clear = 0u;
    uint stride = 1u;
    uint guard = 0u;
    while (i < n && guard < 16u * n + 16u)
    {
        guard++;
        cnt_it++;
        // 1. where this iteration samples
        bool do_sample = false;
        float ts = 0.0;
        if (state == 0u)
        {
            // The jitter shifts the whole grid, boundaries included: the skin of a cloud ends at the
            // next boundary, and fixed ones drew lines of equal distance on lit flanks.
            float t0 = tmap(saturate((float(i) - 1.0 + j) / steps), ta, len, k, ek);
            // A thin cloud needs no finer steps than its optical depth asks for.
            stride = prev_sig > 0.0 && prev_sig * dt < cf.cost.z * float(stride) ? 2u : 1u;
            t1 = tmap(saturate((float(i + stride) - 1.0 + j) / steps), ta, len, k, ek);
            if (t1 > t0)
            {
                t = 0.5 * (t0 + t1);
                dt = t1 - t0;
                p = dir * t;
                s.steps += 1.0;
                // Column refetch: every cf.light.w metres, at least every step, and
                // (clouds-0010) at least a fraction cf.light2.w of the distance (the 28 km
                // columns only feed lighting and the direct fallback there).
                if (abs(t - c_at) > max(max(cf.light.w, dt), cf.light2.w * t))
                {
                    c = cl_column(p);
                    lc_ok = false;
                    c_at = t;
                    t_clear = -1.0;
                }
                fp = t * pa;
                do_sample = true;
                ts = t;
            }
        }
        else if (state == 1u)
        {
            do_sample = true;
            ts = 0.5 * (lo + hi);
        }
        else if (state == 2u)
        {
            l2 = min(ls, t1 - tt);
            do_sample = true;
            ts = tt + 0.5 * l2;
            if (kk == 0u) ts = lerp(t, ts, refine);
        }
        // 2. the sample
        float sg = 0.0, im = 0.0, nm = 0.0, hs = 0.0, op = 1.0;
        if (do_sample)
        {
            float tq = ts / CL_WGS84_A;
            hs = cl_quadric_h(hq.x + tq * (hq.y + tq * hq.z), hm.x + tq * (hm.y + tq * hm.z));
            if (!(ts < t_clear && (col_layers(c, hs) & ~in_clear) == 0u))
            {
                sg = sample_sigma(c, dir * ts, hs, fp, im, nm);
                op = cl_openness;
                t_clear = -1.0;
                // Beyond a 125 m footprint the cold decks blend into the unbounded plain cover.
                if (sg <= 0.0 && fp < 125.0 && cl_skip)
                {
                    t_clear = min(ts + cl_clear_m, 125.0 / pa);
                    in_clear = col_layers(c, hs);
                }
            }
        }
        // 3. what it means, and the lit sample if any
        bool do_light = false;
        float3 lp = p;
        float lsig = 0.0, lic = 0.0, lhn = 0.0, llen = 0.0, ldep = 0.0, lh = 0.0, lop = op;
        bool step_done = false;
        if (state == 0u)
        {
            if (!do_sample)
            {
                // empty step (t1 <= t0): nothing integrated, prev_sig and t_prev unchanged
                i += stride;
                if (s.T < stop_t) break;
            }
            else
            {
                sig = sg;
                icef = im;
                hn = nm;
                h_sig = hs;
                op_sig = op;
                sig_next = sig;
                // A surface sample can be tens of km wide from orbit. Refine
                // only when it is actually finer than this primary interval.
                if (sig > 0.0 && (cf.thick.x > 0.5 || (du < -0.1 && fp < 500.0))
                    && prev_sig <= 0.0 && sig * dt > 0.25 && dt > max(6.0, 2.0 * fp))
                {
                    // Entering a dense cloud within a long step, the visible part is the
                    // first 1 / sigma behind the surface, not the jittered sample deep
                    // inside: bisect for the surface between the previous sample and this one.
                    state = 1u;
                    b = 0u;
                    lo = t_prev;
                    hi = t;
                }
                else
                {
                    if (sig > 0.0)
                    {
                        do_light = true;
                        lsig = sig;
                        lic = icef;
                        lhn = hn;
                        llen = dt;
                        ldep = t;
                        lh = hs;
                    }
                    step_done = true;
                }
            }
        }
        else if (state == 1u)
        {
            if (sg > 0.0) hi = ts; else lo = ts;
            b++;
        }
        else if (state == 2u)
        {
            if (sg > 0.0)
            {
                do_light = true;
                lp = dir * ts;
                lsig = sg;
                lic = im;
                lhn = nm;
                llen = l2;
                ldep = ts;
                lh = hs;
            }
            sig_next = sg;
            tt += l2;
            ls *= 1.6;
            kk++;
        }
        else
        {
            // Remainder of the step behind the skin.
            do_light = true;
            lsig = sig;
            lic = icef;
            lhn = hn;
            llen = t1 - tt;
            ldep = t;
            lh = h_sig;
            lop = op_sig;
            sig_next = sig;
            step_done = true;
        }
        if (do_light && !lc_ok)
        {
            lc = light_col(dir * c_at, c, cos_s, e_sky_cam);
            lc_ok = true;
        }
        float wi = do_light ? ica_weight(fp) : 0.0;
        if (do_light) { cnt_lit++; if (s.T < 0.1) cnt_deep++; }
        // clouds-0021: slab multiple scattering at every footprint (Dive profile), or only on
        // coarse samples (with the thick-cloud term of the Valley View profile).
        float ws = cf.orbit.y > 0.5 && cf.thick.x < 0.5 ? 1.0 : wi;
        float face = 0.5 - 0.5 * dot(dir, normalize(cl_pf3(0u) + lp));
        // Near a cloud top the multiple-scattering source remains column-like
        // until the skin is resolved. Decouple it from independent-column coverage.
        if (cf.thick.x > 0.5 && do_light) {
            float top = smoothstep(0.5, 0.9, face);
            float skin = smoothstep(0.0, 4.0, log2(max(fp, 16.0) / 16.0));
            ws = max(wi, top * skin);
        }
        bool keep_od = sun_od >= 0.0 && s.T < cf.cost.y;
        if (do_light && wi <= 0.0)
        {
            float tcn = 0.0;
            if (ws > 0.0)
            {
                float full = col_full_sigma(c, lh, tcn);
                tcn = local_slab_path(tcn, lsig, full, face);
            }
            float3 li = cl_light(lp, c, lh, fp, lic, lhn, lsig, lc, 1.0, ws, tcn, face, lop, sun_od, keep_od);
            float tr = exp(-lsig * llen);
            float w = s.T * (1.0 - tr);
            s.L += li * w;
            s.dsum += ldep * w;
            s.wsum += w;
            s.T *= tr;
        }
        else if (do_light)
        {
            // clouds-0021: coarse sample = cloudy fraction p of in-cloud extinction sigma / p
            // (the field keeps its mean extinction; this keeps its mean reflectance and the
            // ground seen through the gaps, as satellite pixels do). p from the column.
            float tc;
            float sf = col_full_sigma(c, lh, tc);
            float pp = sf > 0.0 ? clamp(lsig / sf, 0.02, 1.0) : 1.0;
            float pe = lerp(1.0, pp, wi);
            float si = lsig / pe;
            tc = local_slab_path(tc, si, sf, face);
            if (!run)
            {
                run = true;
                rL = float3(0.0, 0.0, 0.0);
                rT = 1.0;
                rp = 0.0;
                rd = 0.0;
                rw = 0.0;
                r_t0 = ldep;
            }
            // face: the top when the ray goes down at the sample, the base when it goes up
            float3 li = cl_light(lp, c, lh, fp, lic, lhn, si, lc, 1.0 / pe, max(wi, ws), tc, face, lop, sun_od, keep_od);
            float tr = exp(-si * llen);
            float w = rT * (1.0 - tr);
            rL += li * w;
            rd += ldep * w;
            rw += w;
            rT *= tr;
            rp = max(rp, pe);
            // A run spans at most one coverage correlation length (8 km, or 4 footprints):
            // beyond it, columns are independent (random overlap).
            if (ldep - r_t0 > max(8000.0, 4.0 * fp)) ica_close(s, run, rL, rT, rp, rd, rw);
        }
        else if (step_done && run)
        {
            // a clear sample ends the run
            ica_close(s, run, rL, rT, rp, rd, rw);
        }
        // 4. transitions after the accumulation (the skin checks the updated transmittance)
        bool skin_end = false;
        if (state == 1u && b >= 6u)
        {
            // Blend from the original jittered sample to the bisected
            // surface. Stop at the primary boundary so the growing steps
            // cannot jump through another layer or reuse its predecessor's column.
            state = 2u;
            float skin = max(6.0, 2.0 * fp);
            refine = smoothstep(skin, 2.0 * skin, dt);
            tt = lerp(t1 - dt, lo, refine);
            ls = lerp(dt, skin, refine);
            kk = 0u;
            skin_end = !(tt < t1 && s.T >= stop_t);
        }
        else if (state == 2u)
        {
            skin_end = kk >= 8u || !(tt < t1 && s.T >= stop_t);
        }
        if (skin_end)
        {
            if (tt < t1 && s.T >= stop_t) state = 3u;
            else step_done = true;
        }
        if (step_done)
        {
            prev_sig = sig_next;
            t_prev = max(t, tt);
            state = 0u;
            i += stride;
            if (s.T < stop_t) break;
            if (run && s.T * (1.0 - rp * (1.0 - rT)) < stop_t) break;
        }
    }
    ica_close(s, run, rL, rT, rp, rd, rw);
    return s;
}

// Ray of march pixel `px`: direction, cloud interval [ta, tb] clipped to the shell, the
// ground and vis.depth, and the vis.depth distance t_end.
struct RaySetup
{
    float3 dir;
    float2 uv;
    float ta;
    float tb;
    float t_end;
    float j;
    float cos_s;
    float3 e_sky_cam;
};

// Cloud interval (ta, tb) of the unit ray `dir` from the camera, clipped to the shells and
// the ground (tb < ta: none).
float2 cloud_interval(float3 dir)
{
    // Clip to the cloud shells and the ground: within region.x of the camera to regional tier
    // 0, within region.y to tier 1, beyond to the global shell (clouds-0011); the hull of the
    // three parts is marched.
    float h = cf.cam.x;
    float2 g = shell_interval(cf.shell_bot, cf.shell_bot_up, cf.shell_top, cf.shell_top_up, h, dir);
    float2 i0 = float2(0.0, -1.0);
    float2 i1 = float2(0.0, -1.0);
    if (cf.region.z > 0.5)
        i0 = shell_interval(cf.reg[0], cf.reg[1], cf.reg[2], cf.reg[3], h, dir);
    if (cf.region.w > 0.5)
        i1 = shell_interval(cf.reg[4], cf.reg[5], cf.reg[6], cf.reg[7], h, dir);
    i0.y = min(i0.y, cf.region.x);
    i1 = float2(max(i1.x, cf.region.x), min(i1.y, cf.region.y));
    g.x = max(g.x, cf.region.y);
    float ta = 1e30;
    float tb = -1.0;
    if (i0.y > i0.x)
    {
        ta = i0.x;
        tb = i0.y;
    }
    if (i1.y > i1.x)
    {
        ta = min(ta, i1.x);
        tb = max(tb, i1.y);
    }
    if (g.y > g.x)
    {
        ta = min(ta, g.x);
        tb = max(tb, g.y);
    }
    if (tb < ta)
    {
        ta = 0.0;
        tb = -1.0;
    }
    return float2(ta, tb);
}

RaySetup ray_setup(uint2 px)
{
    RaySetup r;
    // ADR 0098: the ray of one render pixel of the 2 x 2 block, a different one each frame.
    r.uv = (float2(min(px * 2u + cf_sub(cf), cf.size.zw - 1u)) + 0.5) / float2(cf.size.zw);
    float3 dir = cf_ray_dir(cf, r.uv);
    r.dir = dir;
    r.t_end = cf_depth_distance(cf, r.uv, cf_vis_depth.Load(int3(cf_raster_px(cf, r.uv), 0)));

    float2 iv = cloud_interval(dir);
    float ta = iv.x;
    float tb = iv.y;
    r.ta = ta;
    r.tb = min(tb, r.t_end);
    // Interleaved gradient noise, golden-ratio step per frame (deterministic).
    r.j = frac(52.9829189 * frac(0.06711056 * float(px.x) + 0.00583715 * float(px.y)) + cf.cam.w);
    r.cos_s = dot(dir, atmo_frame.sun.xyz);
    r.e_sky_cam = cf.light.z < 1.0 ? sky_irradiance(atmo_frame.up.xyz) : float3(0.0, 0.0, 0.0);
    return r;
}

float seg_depth(Seg s) { return s.wsum > 1e-4 ? s.dsum / s.wsum : CL_NONE; }

// Near segment of every pixel, and the far segment unless it is updated sparsely
// (cf.light2.y = 4: march_far_main below).
[shader("compute")]
[numthreads(8, 8, 1)]
void march_main(uint3 id: SV_DispatchThreadID)
{
    uint2 msz = cf.size.xy;
    if (id.x >= msz.x || id.y >= msz.y) return;
    RaySetup r = ray_setup(id.xy);
    float pe = atmo_frame.solar.w;
    Seg nr;
    Seg fr;
    bool sparse = false;
    bool skip = false;
    if (cf.drop.z > 0.5 && cf.drop.z < 1.5)
    {
        // Converged reference: the whole ray as one segment, every frame a new jitter.
        nr = march_seg(r.dir, r.ta, r.ta, 4.0, r.j, r.cos_s, r.e_sky_cam);
        fr = march_seg(r.dir, r.ta, r.tb, cf.ctl.z + cf.ctl.w, r.j, r.cos_s, r.e_sky_cam);
    }
    else
    {
        float dn = cf.cam.y;
        nr = march_seg(r.dir, r.ta, min(r.tb, dn), cf.ctl.w, r.j, r.cos_s, r.e_sky_cam);
        sparse = cf.light2.y > 1.5;
        // An empty interval when sparse (a branch that leaves fr unset broke naga's SPIR-V
        // front end: "expression already in scope").
        float fa = max(r.ta, dn);
        // clouds-0010: behind an opaque near segment (T < 0.01) the far segment adds at most
        // 1%: not marched, marked stale (T = -1) so clouds.reconstruct keeps its history.
        skip = nr.T < cl_stop(r.cos_s);
        fr = march_seg(r.dir, fa, (sparse || skip) ? fa - 1.0 : r.tb, cf.ctl.z, r.j, r.cos_s, r.e_sky_cam);
    }
    m_near.Store(id.xy, float4(nr.L * pe, nr.T));
    if (!sparse)
    {
        m_far.Store(id.xy, skip ? float4(0.0, 0.0, 0.0, -1.0) : float4(fr.L * pe, fr.T));
        m_fdepth.Store(id.xy, skip ? CL_NONE : seg_depth(fr));
    }
    m_aux.Store(id.xy, float4(float(min(cnt_f - cnt_sun, 4095u) + 4096u * min(cnt_sun, 4095u)), float(min(cnt_col, 1023u) + 1024u * min(cnt_deep, 1023u)), r.t_end, float(min(cnt_it, 1023u) + 1024u * min(cnt_lit, 1023u))));
}

// Sparse far update: one thread per 2 x 2 block marches the far segment of the block's
// pixel for this frame's phase and marks the other three stale (T = -1) for
// clouds.reconstruct. A separate quarter-size dispatch keeps the warps coherent (the
// per-pixel interleave inside march_main left every warp running the far loop).
[shader("compute")]
[numthreads(8, 8, 1)]
void march_far_main(uint3 id: SV_DispatchThreadID)
{
    uint2 msz = cf.size.xy;
    uint2 base = id.xy * 2u;
    if (base.x >= msz.x || base.y >= msz.y) return;
    uint2 px = min(base + cf_phase(cf), msz - 1u);
    RaySetup r = ray_setup(px);
    Seg fr = march_seg(r.dir, max(r.ta, cf.cam.y), r.tb, cf.ctl.z, r.j, r.cos_s, r.e_sky_cam);
    float pe = atmo_frame.solar.w;
    for (uint k = 0u; k < 4u; k++)
    {
        uint2 q = base + uint2(k & 1u, k >> 1u);
        if (q.x < msz.x && q.y < msz.y && any(q != px))
        {
            m_far.Store(q, float4(0.0, 0.0, 0.0, -1.0));
            m_fdepth.Store(q, CL_NONE);
        }
    }
    m_far.Store(px, float4(fr.L * pe, fr.T));
    m_fdepth.Store(px, seg_depth(fr));
}

// clouds.sky (clouds-0016): the sky as it actually is, clouds included, over the camera's
// hemisphere. SKY_RINGS x SKY_RINGS cosine-weighted directions (stratum centres, azimuth
// rotated by the golden ratio per update), each ray's cloud interval split into SKY_PARTS
// equal pieces marched by separate threads (one long march per thread was latency-bound,
// 0.83 ms). Measured, not kept: a footprint as wide as each direction's cone (0.16 rad)
// smears the cumulus into a bright haze (ratio 4.6 instead of 1.42); capping the sun samples
// at 1 or 2 per lit sample brightens it 2.1x and 1.3x. Per direction: SKY_PARTS x
// (radiance, transmittance) of its pieces, then the clear sky; the CPU composites the pieces
// front to back and adds the clear sky through them (sky.rs). Air between the camera and the
// cloud is not separated from the sky behind it.
static const uint SKY_RINGS = 16u;
static const uint SKY_PARTS = 8u;
[shader("compute")]
[numthreads(64, 1, 1)]
void sky_main(uint3 id: SV_DispatchThreadID)
{
    uint i = id.x / SKY_PARTS;
    uint part = id.x % SKY_PARTS;
    if (i >= SKY_RINGS * SKY_RINGS) return;
    float u = (float(i / SKY_RINGS) + 0.5) / float(SKY_RINGS);
    float phi = 6.2831853 * ((float(i % SKY_RINGS) + 0.5) / float(SKY_RINGS) + cf.cam.w);
    float st = sqrt(u);
    float ct = sqrt(1.0 - u);
    float3 dir = normalize(atmo_frame.up.xyz * ct + (atmo_frame.east.xyz * cos(phi) + atmo_frame.north.xyz * sin(phi)) * st);
    float2 iv = cloud_interval(dir);
    float len = max(iv.y - iv.x, 0.0) / float(SKY_PARTS);
    float ta = iv.x + len * float(part);
    float cos_s = dot(dir, atmo_frame.sun.xyz);
    float3 e_sky_cam = cf.light.z < 1.0 ? sky_irradiance(atmo_frame.up.xyz) : float3(0.0, 0.0, 0.0);
    float j = frac(0.7548777 * float(id.x) + cf.cam.w);
    Seg s = march_seg(dir, ta, len > 0.0 ? ta + len : ta - 1.0, max(ceil((cf.ctl.z + cf.ctl.w) / float(SKY_PARTS)), 4.0), j, cos_s, e_sky_cam);
    uint base = i * (SKY_PARTS + 1u);
    sky_out[base + part] = float4(s.L, s.T);
    if (part == 0u)
        sky_out[base + SKY_PARTS] = float4(sky_radiance(dir), phi);
}
