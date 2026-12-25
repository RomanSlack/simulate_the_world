// water.surface for lake pixels (water-lakes-0003 / ocean-0005, statistical M2 water).
//
// Full-screen triangle over color.hdr, blended (src alpha): rgb = water radiance x
// pre_exposure, a = water fraction of the pixel. Per pixel:
//   1. bed position from vis.depth; body id from the region raster (nearest texel);
//   2. water fraction: the per-pixel test (bed below the body's level, README Decision 2)
//      where the footprint is near terrain's data resolution, the area-mean coverage
//      pyramid (trilinear at the footprint) where it is coarser, cross-faded;
//   3. shading from the shared water optics (ocean/shaders/water_surface.slang): Cox-Munk
//      glint for the frame's wind with a zero-mean gust modulation of the slope variance
//      (prefiltered by footprint, ADR 0010), facet Fresnel times the sky radiance in each
//      facet's mirror direction (visible-area Gauss rule over the unresolved slopes), explicit
//      wave slopes from water.waves near the camera (water-lakes-0005), upwelling Rrs x
//      downwelling irradiance with the Lee et al. 1999 shallow term over the body's bed (synthesized where the data bed is flattened DEM water).
// Aerial perspective and clouds composite over it afterwards, as over terrain.

import water_surface;
#define ATMOSPHERE_SET 1
#include "atmosphere_frame.slang"

#include "rain_impacts.slang"
#include "../../wind/shaders/wind.slang"

struct LakeFrame
{
    float4 sky_ratio;
    float4 water_sky[256];
    float4x4 inv_view_proj; // camera-relative clip -> position (m)
    float4x4 view_proj;
    float4 cam;             // xyz: camera ECEF (f32); w: camera ellipsoidal height (m)
    float4 up_c;            // xyz: geodetic up at the camera; w: radius of curvature (m)
    float4 anchor_rel;      // xyz: camera minus the noise anchor (m, ECEF axes); w: time (s, mod 2048)
    float4 anchor_e;        // xyz: anchor east; w: pre_exposure
    float4 anchor_n;        // xyz: anchor north; w: px angle (rad)
    float4 region;          // (north deg, west deg, texels per deg, texel N-S size m)
    float4 region_size;     // (cols, rows, coverage mips, shore unit m)
    float4 local_grid;      // camera texel xy, east and north texels per metre
    float4 grid;            // level grid: (north deg, west deg, cells per deg, cols)
    float4 grid_size;       // (rows, debug 2 reference Rrs R, G, B)
    float4 wind;            // (0, 0, 0, gust amplitude): the wind is per body (LakeGpu.wind)
    float4 fine;            // (footprint m where the per-pixel test is full, where coverage is full, debug view 0/1/2, 0)
    float4 sun;             // xyz: unit direction to the sun; w: 1 applies light.sun_vis
    float4 waves;           // x: body id with explicit waves (0: none)
    float4 wave_rel;        // xyz: camera minus the body's wave anchor (m, ECEF axes)
    float4 wave_e;          // xyz: anchor east
    float4 wave_n;          // xyz: anchor north
    float4 wave_tile;       // xyz: cascade tile lengths (m)
    float4 wave_var0;       // slope variance (up, cross) of cascades 0 and 1
    float4 wave_var1;       // xy: of cascade 2; z: per-term dump width in px (0: off); w: dump frame tag
    float4 long_var; // cumulative slope variance at radial cutoffs 20 and 8
    float4x4 ridge_proj;
    float4 ridge; // pre-exposure, confidence, z: 1 takes the cheaper lookups (STW_LAKES_LEAN)
    float4 inlet[5]; // relative ECEF, body id
    float4 inlet_flow[5]; // discharge m^3/s, downstream EN, width m
    float4 rain;
    float4 rain_origin;
    float4 mirror_rel; // off-screen mirror: camera minus its anchor (m, ECEF axes); w: 1 when built
    float4 mirror_e;   // w: 1 / shore map width (1/m)
    float4 mirror_n;   // w: share of snow on the land around
    float4 wind_field[WIND_ROWS]; // layers/wind
};

struct LakeGpu
{
    float4 level;  // x: level (m, ellipsoidal; grid bodies add the grid), y: anomaly now (m), z: 1 = level grid, w: kind
    float4 rrs;    // rgb: deep band Rrs (1/sr); w: n_water
    float4 k;      // rgb: band a + bb (1/m); w: max synthesized depth (m)
    float4 bed;    // x: synthesized bed slope; yzw: bottom albedo
    float4 wind;   // xy: 10 m wind (east, north, m/s, toward); z: surfactant; w: fetch-limited slope variance factor
    float4 ice;    // stage, ice thickness m, snow depth m, unused
};

[[vk::binding(0, 0)]] ConstantBuffer<LakeFrame> lf;
#define WATER_FRAME lf
#include "water_sky.slang"
[[vk::binding(1, 0)]] Texture2D<float> depth_tex;
[[vk::binding(2, 0)]] Texture2D<float> sun_vis;
[[vk::binding(3, 0)]] Texture2D<uint> body_tex;
[[vk::binding(4, 0)]] Texture2D<float2> cov_tex;   // r: coverage, g: shore distance in water (x 255 x shore unit)
[[vk::binding(5, 0)]] SamplerState lin;
[[vk::binding(6, 0)]] Texture2D<float> level_grid;
[[vk::binding(7, 0)]] StructuredBuffer<LakeGpu> lakes;
[[vk::binding(8, 0)]] Texture2DArray<float4> wave_slopes; // water.waves: rg = (d eta / d east, d eta / d north)
[[vk::binding(9, 0)]] SamplerState wave_lin;              // repeat
[[vk::binding(11, 0)]] RWStructuredBuffer<float4> terms;  // STW_LAKES_TERMS: per pixel (glint, sky, upwelling, tag), (alpha, vis ratio, resolved var, v.z)
[[vk::binding(10, 0)]] Texture2D<float> fetch_ratio;      // per-pixel fetch: slope variance factor over the body's, x 1/2 (half resolution)

[[vk::binding(13, 0)]] Texture2D<float4> lake_scene;
[[vk::binding(15, 0)]] Texture2D<float4> sky_cloud;
[[vk::binding(14, 0)]] Texture2D<float4> lake_ridge;

// Off-screen mirror (src/mirror.rs, ADR 0099): layer 0 (albedo, 1 / distance), layer 1 (normal
// east, north, sun visibility, cover), per azimuth and elevation at one water point.
[[vk::binding(16, 0)]] Texture2DArray<float4> lake_mirror;
[[vk::binding(20, 0)]] Texture2D<float> local_sun; // stones' and plants' shade
[[vk::binding(17, 0)]] Texture2D<float> shore_map; // m to the drawn shoreline, north up in v
[[vk::binding(18, 0)]] Texture2D<float4> lake_skyline; // per mirror column: v of the skyline, 1 / distance there

float2 mirror_uv(float3 d)
{
    float el = atan2(d.z, max(length(d.xy), 1e-4));
    return float2(frac(atan2(d.x, d.y) / 6.2831853), sqrt(saturate(el / 1.25)));
}

// Terrain radiance along a mirrored ray, relit from the stored surface; `sky` where the ray
// clears the skyline. Three steps move the direction from the anchor to this water point.
// `mirror_gain` matches the stored surfaces to the drawn ones (cloud shadow, forest).
static float3 mirror_gain = float3(1.0);
// Share of snow on the drawn land: the stored albedo is bare ground.
static float mirror_snow = 0.0;

float3 mirror_shade(float2 uv, float3 e_sun, float3 e_sky, out float cover, out float inv)
{
    float4 a = lake_mirror.SampleLevel(lin, float3(uv, 0), 0);
    float4 g = lake_mirror.SampleLevel(lin, float3(uv, 1), 0);
    cover = g.w;
    inv = a.a;
    float2 nh = g.xy / max(g.w, .004);
    float3 n = float3(nh, sqrt(saturate(1.0 - dot(nh, nh))));
    float3 l = float3(dot(lf.sun.xyz, lf.mirror_e.xyz), dot(lf.sun.xyz, lf.mirror_n.xyz), dot(lf.sun.xyz, cross(lf.mirror_e.xyz, lf.mirror_n.xyz)));
    return lerp(a.rgb / max(g.w, .004), float3(.8), mirror_snow) / 3.14159265 * (e_sun * (max(dot(n, l), 0.0) * g.z / max(g.w, .004)) + e_sky * (.5 + .5 * n.z));
}

float3 mirror_land(float3 pos, float3 ray, float3 sky, float3 e_sun, float3 e_sky)
{
    if (lf.mirror_rel.w == 0.0) return sky;
    float3 me = lf.mirror_e.xyz, mn = lf.mirror_n.xyz, mu = cross(me, mn);
    float3 q = lf.mirror_rel.xyz + pos;
    float3 o = float3(dot(q, me), dot(q, mn), 0.0);
    float3 r = float3(dot(ray, me), dot(ray, mn), dot(ray, mu));
    float2 uv = mirror_uv(r);
    [unroll] for (int j = 0; j < 4; ++j)
    {
        float cover = lake_mirror.SampleLevel(lin, float3(uv, 1), 0).w;
        float flat = cover / max(lake_mirror.SampleLevel(lin, float3(uv, 0), 0).a, 1e-6);
        // Stored distance is horizontal from the anchor: the ray's point nearest that hit.
        float az = uv.x * 6.2831853;
        float3 hit = float3(sin(az), cos(az), tan(1.25 * uv.y * uv.y)) * flat;
        if (cover > .02) uv = mirror_uv(o + r * max(dot(hit - o, r), 2.0));
    }
    float cover, inv;
    float3 rad = mirror_gain * mirror_shade(uv, e_sun, e_sky, cover, inv);
    if (cover < .004) return sky;
    // Air in front of it: clear mountain air, about 60 km to 1 / e.
    rad = lerp(rad, sky, 1.0 - exp(-cover / max(inv, 1e-6) / 60000.0));
    return lerp(sky, rad, cover);
}

// Skyline elevation (rad) of the mirrored terrain from water point `pos` along the azimuth of
// `ray`, 0 where the horizon is open. Cover is 1 below the skyline in every column.
float mirror_skyline(float3 pos, float3 ray)
{
    if (lf.mirror_rel.w == 0.0) return 0.0;
    float3 q = lf.mirror_rel.xyz + pos;
    float2 o = float2(dot(q, lf.mirror_e.xyz), dot(q, lf.mirror_n.xyz));
    float2 r = normalize(float2(dot(ray, lf.mirror_e.xyz), dot(ray, lf.mirror_n.xyz)));
    float2 at = r;
    float es = 0.0;
    [unroll] for (int k = 0; k < 2; ++k)
    {
        float u = mirror_uv(float3(at, 0.0)).x, v = 0.0, inv = 0.0;
        if (lf.ridge.z > .5)
        {
            // The same skyline, found once per column on the CPU (mirror::skyline): one fetch
            // instead of a chain of eleven.
            uint cols, rows;
            lake_skyline.GetDimensions(cols, rows);
            float2 top = lake_skyline.Load(int3(min(int(u * float(cols)), int(cols) - 1), 0, 0)).xy;
            v = top.x;
            inv = top.y;
        }
        else
        {
            [unroll] for (int i = 1; i <= 9; ++i)
            {
                float up = v + exp2(-float(i));
                v = lake_mirror.SampleLevel(lin, float3(u, up, 1), 0).w > .5 ? up : v;
            }
            inv = lake_mirror.SampleLevel(lin, float3(u, v, 0), 0).a / max(lake_mirror.SampleLevel(lin, float3(u, v, 1), 0).w, .004);
        }
        float2 hit = float2(sin(6.2831853 * u), cos(6.2831853 * u)) / max(inv, 1e-6);
        float ahead = max(dot(hit - o, r), 2.0);
        es = v > 0.0 ? atan2(tan(1.25 * v * v) * length(hit), ahead) : 0.0;
        at = o + r * ahead;
    }
    return es;
}

float normal_cdf(float x) { return 1.0 / (1.0 + exp(-1.5976 * x - .07056 * x * x * x)); }

// Share of a rough surface's mirrored light that comes from below elevation `es`: facets seen
// at grazing angle g send it to e = 2 g - alpha, weighted by visible area (g), Fresnel
// (exp(-6 g)) and a normal slope spread; only e > 0 leaves the water. alpha: depression of the
// view, e0: elevation of the mean facet's ray, s: twice the slope deviation. Twin in src/pass.rs.
float land_share(float alpha, float e0, float s, float es)
{
    float m = max(e0, -.5 * s) - 3.0 * s * s;
    float a0 = -m / s, a1 = (es - m) / s;
    float p0 = .39894228 * exp(-.5 * a0 * a0), p1 = .39894228 * exp(-.5 * a1 * a1);
    float c0 = normal_cdf(a0);
    return saturate((s * (p0 - p1) + (m + alpha) * (normal_cdf(a1) - c0)) / max(s * p0 + (m + alpha) * (1.0 - c0), 1e-6));
}

// 1 where the surface is smooth enough to mirror single clouds, 0 where waves blur them.
static float cloud_detail = 1.0;

// What the screen shows along the mirrored ray, and how far to trust it. Correct parallax
// using depth and converge towards the far shore.
// Flags instead of returns inside the loop: naga rejects what the early exits compile to.
float4 screen_reflection(float3 pos, float3 ray, float3 sky, float2 size)
{
    float4 start = mul(lf.view_proj, float4(pos, 1.0));
    float4 step = mul(lf.view_proj, float4(ray, 0.0));
    float t = 4000.0;
    float2 uv = 0.0;
    float error = 0.0;
    bool open = step.w > .01, lost = !open;
    [unroll] for (int j = 0; j < 3; ++j)
    {
        float4 clip = start + t * step;
        float2 at = clip.xy / max(clip.w, 1e-3) * float2(.5, -.5) + .5;
        bool inside = all(at > 0.0) && all(at < 1.0);
        float z = depth_tex.Load(int3(int2(clamp(at * size, 0.0, size - 1.0)), 0));
        float4 hit = mul(lf.inv_view_proj, float4(clip.xy / max(clip.w, 1e-3), max(z, 1e-12), 1.0));
        float t_next = dot(hit.xyz / hit.w - pos, ray);
        bool land = open && inside && z > 0.0 && t_next >= .2;
        lost = lost || (open && (!inside || (z > 0.0 && t_next < .2)));
        open = land;
        uv = land ? at : uv;
        error = land ? abs(t_next - t) / t_next : error;
        t = land ? t_next : t;
    }
    if (lost) return float4(0.0);
    if (!open)
    {
        // The last step saw sky. Only use the hemisphere image if the mirror direction
        // actually sees sky. Fade to the directional field off screen.
        float2 sky_uv = step.xy / step.w * float2(.5,-.5) + .5;
        float2 rim = min(sky_uv, 1.0 - sky_uv);
        float w_sky = smoothstep(.0, .05, min(rim.x, rim.y));
        float3 view = sky;
        if (lf.sky_ratio.w != 0.0 && cloud_detail > 0.0)
        {
            w_sky = depth_tex.Load(int3(int2(clamp(sky_uv * size, 0.0, size - 1.0)), 0)) > 0.0 ? 0.0 : w_sky;
            float4 c = sky_cloud.SampleLevel(lin, saturate(sky_uv), 0);
            view = lerp(sky, c.rgb / max(lf.anchor_e.w, 1e-8) + c.a * sky_radiance(ray), cloud_detail);
        }
        return float4(view, w_sky);
    }
    float2 edge = min(uv, 1.0 - uv);
    float weight = smoothstep(.0, .2, min(edge.x, edge.y)) * (1.0 - smoothstep(.15, .8, error));
    return float4(lake_scene.SampleLevel(lin, saturate(uv), 0).rgb / max(1e-8, lf.anchor_e.w), weight);
}

// The screen first; then the last higher view, which keeps trees and rock detail for the
// directions it held; then the mirrored terrain.
float3 lake_reflection(float3 pos, float3 ray, float3 up, float3 sky, float3 e_sun, float3 e_sky, float2 size)
{
    float4 near = screen_reflection(pos, ray, sky, size);
    float4 prior = mul(lf.ridge_proj, float4(ray, 0.0));
    float2 prev = prior.xy / max(prior.w, .001) * float2(.5, -.5) + .5;
    float2 border = min(prev, 1.0 - prev);
    float valid = prior.w > .01 ? smoothstep(.0, .12, min(border.x, border.y)) * lf.ridge.y : 0.0;
    float3 back = sky;
    if (near.a < 1.0)
    {
        if (valid < 1.0)
            back = mirror_land(pos, ray, sky, e_sun, e_sky);
        back = lerp(back, lake_ridge.SampleLevel(lin, saturate(prev), 0).rgb / max(lf.ridge.x, 1e-8), valid);
    }
    return lerp(back, near.rgb, near.a);
}

static const float DEG = 0.0174532925199433;

struct VsOut
{
    float4 pos : SV_Position;
    nointerpolation float3 gain : GAIN;
};

// Ratio of drawn to mirrored radiance over the land on screen that the mirror also holds.
float3 fit_mirror_gain()
{
    if (lf.mirror_rel.w == 0.0 || lf.fine.w < .5) return float3(1.0);
    uint w, h;
    depth_tex.GetDimensions(w, h);
    float3 me = lf.mirror_e.xyz, mn = lf.mirror_n.xyz, mu = cross(me, mn);
    float3 up = lf.up_c.xyz;
    float3 e_sun = sun_radiance(float3(0.0)), e_sky = sky_irradiance(up) * lf.sky_ratio.rgb;
    // A weak prior: forest and small shadows hold about 0.7 of the open surface's light.
    mirror_snow = lf.mirror_n.w;
    float3 seen = .07 * e_sky, held = .1 * e_sky;
    [ForceUnroll] for (int y = 0; y < 8; ++y)
        [ForceUnroll] for (int x = 0; x < 12; ++x)
        {
            float2 uv = (float2(x, y) + .5) / float2(12.0, 8.0);
            float z = depth_tex.Load(int3(int2(uv * float2(w, h)), 0));
            float4 c = mul(lf.inv_view_proj, float4(uv * float2(2, -2) + float2(-1, 1), max(z, 1e-9), 1.0));
            float3 q = lf.mirror_rel.xyz + c.xyz / c.w;
            float3 d = float3(dot(q, me), dot(q, mn), dot(q, mu));
            float flat = length(d.xy);
            float cover, inv;
            float3 m = mirror_shade(mirror_uv(d), e_sun, e_sky, cover, inv);
            bool same = z > 0.0 && d.z > 1.0 && cover > .9 && abs(inv * flat - 1.0) < .25;
            float3 v = lake_scene.SampleLevel(lin, uv, 0).rgb / max(lf.anchor_e.w, 1e-8);
            seen += same ? v : float3(0.0);
            held += same ? m : float3(0.0);
        }
    return clamp(seen / max(held, 1e-6), .15, 1.6);
}

[shader("vertex")]
VsOut vs_full(uint vid : SV_VulkanVertexID)
{
    VsOut o;
    float2 uv = float2((vid << 1) & 2, vid & 2);
    o.pos = float4(uv * 2.0 - 1.0, 0.0, 1.0);
    o.gain = fit_mirror_gain();
    return o;
}

float level_from_grid(float lat, float lon)
{
    float y = clamp((lf.grid.x - lat) * lf.grid.z, 0.0, lf.grid_size.x - 1.001);
    float x = clamp((lon - lf.grid.y) * lf.grid.z, 0.0, lf.grid.w - 1.001);
    int2 i = int2(floor(float2(x, y)));
    float2 f = float2(x, y) - float2(i);
    float a = lerp(level_grid.Load(int3(i, 0)), level_grid.Load(int3(i + int2(1, 0), 0)), f.x);
    float b = lerp(level_grid.Load(int3(i + int2(0, 1), 0)), level_grid.Load(int3(i + int2(1, 1), 0)), f.x);
    return lerp(a, b, f.y);
}

// Integer hash (PCG-style) of a lattice point and an octave: planet-fixed, deterministic.
float lattice_value(int2 p, uint oct)
{
    uint h = uint(p.x) * 0x8da6b343u ^ uint(p.y) * 0xd8163841u ^ (oct + 0x9e3779b9u) * 0xcb1ab31fu;
    h ^= h >> 16;
    h *= 0x7feb352du;
    h ^= h >> 15;
    h *= 0x846ca68bu;
    h ^= h >> 16;
    return float(h & 0xffffu) / 32767.5 - 1.0;
}

float value_noise(float2 x, uint oct)
{
    float2 i = floor(x);
    float2 f = x - i;
    float2 u = f * f * (3.0 - 2.0 * f);
    int2 p = int2(i);
    float a = lerp(lattice_value(p, oct), lattice_value(p + int2(1, 0), oct), u.x);
    float b = lerp(lattice_value(p + int2(0, 1), oct), lattice_value(p + int2(1, 1), oct), u.x);
    return lerp(a, b, u.y);
}

// Visible-area weight of a facet seen from v (z up): projected area over flat projected
// area, max(v.nf, 0) / (nf.z v.z), with a floor of a quarter of the flat value so faces turned
// away read dim instead of black. Means are taken with the same weight in both paths, so the
// floor does not break their agreement. Used through its mean (vis_mean_c) and quadrature.

// Glint over explicit plus residual slopes (water-lakes-0005 step E): the statistical BRDF
// (ocean water_brdf_glint) in the local frame, its slope pdf replaced by the residual's
// centred on the explicit slope, Smith masking for the total slopes. Over the explicit
// slopes the shifted Gaussian averages to the total's (a convolution), so the block mean is
// the statistical glint exactly. Step C evaluated the BRDF in the frame tilted to the
// explicit normal and weighted the pixel by that normal's visible area: +24 to +65% too
// bright at 1 to 10 deg view toward the sun (CPU model), +48 to +52% live at 5 to 80 m.
float glint_shifted(float n_w, float3 s_tot, float3 s_r, float2 slope, float3 l, float3 v)
{
    if (l.z <= 0.0 || v.z <= 0.0)
        return 0.0;
    float3 h = normalize(l + v);
    float p = slope_pdf(-h.x / h.z - slope.x, -h.y / h.z - slope.y, s_r);
    float f = water_fresnel(dot(l, h), n_w);
    float g = 1.0 / (1.0 + smith_lambda(l, s_tot) + smith_lambda(v, s_tot));
    float c2 = h.z * h.z;
    return f * p * g / (4.0 * l.z * v.z * c2 * c2);
}

// Slopes s (variance along, across the wind; s.z wind azimuth) in the frame of the view
// azimuth: unit vectors along (dv) and across (dp) it, the standard deviation along it, and
// the across-slope's regression on the along-slope and its conditional deviation.
void view_slopes(float3 v, float3 s, out float2 dv, out float2 dp, out float su, out float beta, out float sc)
{
    float kh = length(v.xy);
    dv = kh > 1e-6 ? v.xy / kh : float2(1.0, 0.0);
    dp = float2(-dv.y, dv.x);
    float2 w = float2(cos(s.z), sin(s.z));
    float2 wp = float2(-w.y, w.x);
    float a1 = dot(dv, w), a2 = dot(dv, wp), b1 = dot(dp, w), b2 = dot(dp, wp);
    float vu = max(s.x * a1 * a1 + s.y * a2 * a2, 1e-12);
    float vc = s.x * b1 * b1 + s.y * b2 * b2;
    float cov = s.x * a1 * b1 + s.y * a2 * b2;
    su = sqrt(vu);
    beta = cov / vu;
    sc = sqrt(max(vc - cov * beta, 0.0));
}

// Standard normal CDF (Abramowitz and Stegun 7.1.26 erf, |error| < 1.5e-7).
float norm_cdf(float x)
{
    float z = abs(x) * 0.70710678;
    float t = 1.0 / (1.0 + 0.3275911 * z);
    float e = 1.0 - (((((1.061405429 * t - 1.453152027) * t) + 1.421413741) * t - 0.284496736) * t + 0.254829592) * t * exp(-z * z);
    return 0.5 + 0.5 * (x < 0.0 ? -e : e);
}

// Mean of max(c0 - a z, 1/4) over z ~ N(0, 1), closed form: with z* = (c0 - 1/4) / a it is
// 1/4 + (c0 - 1/4) Phi(z*) + a phi(z*). Along the view azimuth the weight is max(1 - k u, 1/4)
// (k = |v_h| / v.z, u the slope along it), so slopes u_e + sigma z give c0 = 1 - k u_e and
// a = k sigma. The 3 x 3 Gauss-Hermite estimate this replaced (step C) was up to 26% low at
// grazing view (tools/vis_quadrature.py), which brightened distant explicit waves.
float vis_mean_c(float c0, float a, out float zs)
{
    zs = (c0 - 0.25) / max(a, 1e-6);
    return 0.25 + (c0 - 0.25) * norm_cdf(zs) + a * 0.39894228 * exp(-0.5 * min(zs * zs, 80.0));
}

// Mean of the visible-area weight over zero-mean Gaussian slopes s (c0 = 1).
float vis_mean(float3 v, float3 s)
{
    float2 dv, dp;
    float su, beta, sc;
    view_slopes(v, s, dv, dp, su, beta, sc);
    float zs;
    return vis_mean_c(1.0, su * length(v.xy) / v.z, zs);
}

// Visible-area ramp rule (tools/vis_quadrature.py): the 4-node Gauss rule for
// max(z* - z, 0) phi(z), 33 steps of z* from -6 to 10, each two float4 (4 nodes z, then 4
// weights summing to 1). In a buffer, not a static
// const array: indexed dynamically, the array was copied into every invocation and made
// the lakes pass 100x slower (21.7 ms full screen on the L40S, step C review).
[[vk::binding(12, 0)]] StructuredBuffer<float4> vis_rule;

#include "lake_ice.slang"

[shader("fragment")]
float4 fs_lakes(VsOut i) : SV_Target0
{
    int2 px = int2(i.pos.xy);
    mirror_gain = i.gain;
    mirror_snow = lf.mirror_n.w;
    float d = depth_tex.Load(int3(px, 0));
    if (d <= 0.0)
        discard; // sky (reversed Z)
    uint w, h;
    depth_tex.GetDimensions(w, h);
    float2 uv = (float2(px) + 0.5) / float2(w, h);
    float4 c = mul(lf.inv_view_proj, float4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, d, 1.0));
    float3 rel = c.xyz / c.w;
    float3 p = lf.cam.xyz + rel;
    // Geodetic latitude from the ECEF point, to 0.5 m (f32). The height term matters: without it
    // a tarn at 2,700 m lands 9 m north. Twin: shader_latitude_holds_at_height in src/pass.rs.
    float lon = atan2(p.y, p.x) / DEG;
    float rxy = length(p.xy);
    float r_ecef = length(p), sin_c = p.z / r_ecef;
    float h_ell = r_ecef - 6378137.0 * (1.0 - 0.00335281 * sin_c * sin_c);
    float lat = atan2(p.z, rxy * (0.99330562 + 0.00669438 * h_ell / 6387000.0)) / DEG;
    float tx = (lon - lf.region.y) * lf.region.z;
    float ty = (lf.region.x - lat) * lf.region.z;
    if (lf.local_grid.z > 0.0 && dot(rel, rel) < 4000000.0)
    {
        float3 e = normalize(float3(-lf.up_c.y, lf.up_c.x, 0.0));
        tx = lf.local_grid.x + dot(rel, e) * lf.local_grid.z;
        ty = lf.local_grid.y - dot(rel, cross(lf.up_c.xyz, e)) * lf.local_grid.w;
    }
    if (tx < 0.0 || ty < 0.0 || tx >= lf.region_size.x || ty >= lf.region_size.y)
        discard;
    float dist = length(rel);
    float foot = dist * lf.anchor_n.w;
    float lod = max(log2(foot / lf.region.w), 0.0);
    float t_fine = smoothstep(lf.fine.x, lf.fine.y, foot);
    // Body id: full resolution near, the dominant-body mip at the footprint far.
    uint mip = t_fine > 0.0 ? min(uint(lod), uint(lf.region_size.z) - 1u) : 0u;
    uint id = body_tex.Load(int3(int(tx) >> mip, int(ty) >> mip, int(mip)));
    if (id == 0)
        discard;
    LakeGpu b = lakes[id];
    float level = (b.level.z > 0.5 ? level_from_grid(lat, lon) : b.level.x) + b.level.y;

    // Bed height: camera height plus the offset along the camera's up and the curvature
    // rise (exact to about 1 cm at 5 km, 0.2 m at 20 km, where coverage takes over).
    float up_off = dot(rel, lf.up_c.xyz);
    float hor2 = max(dot(rel, rel) - up_off * up_off, 0.0);
    float bed_h = lf.cam.w + up_off + hor2 / (2.0 * lf.up_c.w);

    // Water fraction: per-pixel shoreline near data resolution, coverage pyramid beyond.
    float still_depth = level - bed_h;
    float edge = min(.02, max(.002, .6 * fwidth(still_depth))) + .002 * foot;
    // A tarn's lidar surface is the water of the survey day. Ground below it is not lake bed
    // but the slope under the outlet, in any month. Twin of LakeBody::is_spill: tarns have a
    // steep synthesized bed, Utah Lake's flat one may lie deeper. The drawn ground is right to
    // about a pixel: without that allowance the coarse mesh loses every tarn seen from afar.
    if (b.level.z < .5 && b.bed.x > .05 && still_depth > max(b.level.y, 0.0) + .35 + foot && t_fine < 1.0)
        discard;
    float wet_px = smoothstep(-edge, edge, still_depth);
    float2 cs = cov_tex.SampleLevel(lin, float2(tx, ty) / lf.region_size.xy, lod);
    float a = lerp(wet_px, cs.x, t_fine);
    bool waves_here = lf.waves.x > 0.5 && uint(lf.waves.x) == id;
    // Dry ground just above the water is wet: capillary rise and lapping, 2 to 12 cm, broken
    // up by the same hummocks. Wet stone reflects about 0.55 of dry (blend toward black).
    if (a <= .002 && t_fine <= 0.0 && still_depth > -.14 && lf.fine.z == 0.0)
    {
        float3 qa = lf.anchor_rel.xyz + rel;
        float2 en = float2(dot(qa, lf.anchor_e.xyz), dot(qa, lf.anchor_n.xyz));
        float top = .11 + .07 * value_noise(en / .9, 73u) * (1.0 - smoothstep(.2, .45, foot));
        return float4(0.0, 0.0, 0.0, .52 * (1.0 - smoothstep(.6, 1.0, -still_depth / top)));
    }
    if (a <= 0.002 && !(waves_here && still_depth > -.5 && t_fine < 1.0))
        discard;

    // Depth belongs to the lakebed. Intersect the view ray with the
    // water before sampling wave phase, pixel footprint and reflections.
    // Use the near root of h + up_off*t + curvature*t^2 = 0.
    float3 water_rel = rel;
    float eye = lf.cam.w - level;
    if (eye > 0.0 && up_off < 0.0 && bed_h < level)
    {
        float disc = max(up_off * up_off - 2.0 * eye * hor2 / lf.up_c.w, 0.0);
        water_rel *= saturate(2.0 * eye / (sqrt(disc) - up_off));
        foot = length(water_rel) * lf.anchor_n.w;
    }

    // Local frame at the pixel (geodetic up).
    float3 n = float3(cos(lat * DEG) * cos(lon * DEG), cos(lat * DEG) * sin(lon * DEG), sin(lat * DEG));
    float3 east = normalize(float3(-p.y, p.x, 0.0));
    float3 north = cross(n, east);
    float3 vw = -rel / dist;
    float3 lw = lf.sun.xyz;
    float3 v = float3(dot(vw, east), dot(vw, north), max(dot(vw, n), 1e-4));
    float3 l = float3(dot(lw, east), dot(lw, north), dot(lw, n));

    // Slope variance: Cox-Munk for the body's wind (June climatology at the world hour) times
    // the fetch-limited factor, zero-mean gust patches advected by the wind, each octave
    // faded out below 2 px per wavelength.
    float4 bw = b.wind;
    float3 s2 = slope_variance_total(bw.xy, bw.z);
    s2.xy *= bw.w;
    float3 q = lf.anchor_rel.xyz + water_rel;
    float vis = lf.sun.w > 0.5 ? saturate(sun_vis.Load(int3(px, 0))) : 1.0;
    vis *= lf.fine.w > .5 ? local_sun.Load(int3(px, 0)) : 1.0;
    float3 e_sun = sun_radiance(rel) * vis;
    float3 e_sky = sky_irradiance(n) * lf.sky_ratio.rgb;
    float shore_m = cs.y * 255.0 * lf.region_size.w;
    float shelf = shore_m * b.bed.x;
    if (lf.mirror_rel.w > 0.0)
    {
        // The drawn shoreline, metres away, near the camera: a shelf that starts flat, with
        // hummocks, before it reaches the body's bed slope.
        float3 q0 = lf.mirror_rel.xyz + rel;
        float2 en = float2(dot(q0, lf.mirror_e.xyz), dot(q0, lf.mirror_n.xyz));
        float2 at = en * lf.mirror_e.w;
        float inside = 1.0 - smoothstep(.42, .49, max(abs(at.x), abs(at.y)));
        float d = shore_map.SampleLevel(lin, at + .5, 0);
        float bump = inside > 0.0 || lf.ridge.z < .5 ? .55 * value_noise(en / 4.3, 71u) + .3 * value_noise(en / 1.7, 72u) : 0.0;
        shelf = lerp(shelf, b.bed.x * d * d / (d + 7.0) * (1.0 + .5 * bump), inside);
    }
    float depth = max(level - bed_h, min(shelf, b.k.w));
    // Keep rigid ice at the still shoreline. Do not advance waves
    // or integrate the open-water BRDF under an opaque sheet.
    float4 frozen = 0.0;
    if (b.ice.x > 0.0 && b.ice.y > 0.0 && lf.fine.z == 0.0 && lf.wave_var1.z == 0.0)
    {
        frozen = freeze_lake(b,q,water_rel,n,east,north,v,l,foot,shore_m,depth,e_sun,e_sky,float2(w,h));
        if (frozen.a >= 1.0)
        {
            if (a <= .002) discard;
            return float4(frozen.rgb * lf.anchor_e.w, a);
        }
    }
    float3 q_bed = lf.anchor_rel.xyz + rel;
    float2 xy_fixed_bed = float2(dot(q_bed, lf.anchor_e.xyz), dot(q_bed, lf.anchor_n.xyz));
    float2 xy_fixed = float2(dot(q, lf.anchor_e.xyz), dot(q, lf.anchor_n.xyz));
    float2 xy = xy_fixed - bw.xy * lf.anchor_rel.w;
    float g = 0.0;
    float lam = 240.0;
    [ForceUnroll]
    for (uint o = 0; o < 3; o++)
    {
        float keep = saturate((lam / max(foot, 1e-3) - 2.0) * 0.5);
        g += keep * (0.6 / float(o + 1)) * value_noise(xy / lam, o + 16u * id);
        lam *= 0.37;
    }
    // Per-pixel fetch (step C): the fetch-limited factor at this point's fetch along the
    // wind over the body's median-fetch factor, so the calm band off an upwind shore is
    // smoother. It scales the whole slope variance like the gusts (explicit slopes by its
    // square root: the cascades are built for the median fetch).
    float fr = 2.0 * fetch_ratio.SampleLevel(lin, float2(tx, ty) / lf.region_size.xy, max(lod - 1.0, 0.0));
    float m = max(1.0 + lf.wind.w * g, 0.2) * fr;
    // The gusts that bend the plants on the shore (layers/wind, ADR 0100) roughen the water
    // they cross. Slope variance is linear in the wind, so the ratio to the local mean scales
    // it; gone where the 27 m eddies fall below 2 px.
    float blow = lf.wind_field[8].z * wind_exposure(lf.wind_field, rel);
    if (blow > 0.01)
        m *= lerp(1.0, clamp(length(wind_velocity(lf.wind_field, rel, 0u, 0.0)) / blow, 0.3, 2.2), saturate((27.0 / max(foot, 1e-3) - 2.0) * 0.5));

    // Explicit waves (water-lakes-0005 step B): slopes of the three cascades, each faded out
    // by footprint before its shortest waves reach 2 px (cascades 0 and 1 keep waves of 4
    // texels and longer, cascade 2 of 2 texels; ADR 0010), so nothing aliases. The faded
    // share of slope variance stays in the BRDF (ocean Decision 4): residual = total minus
    // sum w_c^2 var_c.
    float2 slope = float2(0.0, 0.0);
    float2 res = float2(0.0, 0.0);
    if (waves_here)
    {
        float3 qw = lf.wave_rel.xyz + water_rel;
        float2 pw = float2(dot(qw, lf.wave_e.xyz), dot(qw, lf.wave_n.xyz));
        // Sample elevations at the receiving bed point for the moving
        // contact. Normals use the free surface intersection instead.
        if (abs(still_depth) < .5 && t_fine < 1.0)
        {
            float3 rb = lf.wave_rel.xyz + rel;
            float2 bank = float2(dot(rb, lf.wave_e.xyz), dot(rb, lf.wave_n.xyz));
            float2 keep = 1.0 - smoothstep(.25, .5, foot * 64.0 / lf.wave_tile.xy);
            float h0 = wave_slopes.SampleLevel(wave_lin, float3(bank / lf.wave_tile.x, 3), 0).x;
            float h1 = wave_slopes.SampleLevel(wave_lin, float3(bank / lf.wave_tile.y, 3), 0).y;
            float eta = dot(keep, float2(h0, h1)) * sqrt(m);
            eta *= 1.0 - smoothstep(.25, .5, abs(still_depth));
            a = lerp(smoothstep(-edge, edge, still_depth + eta * (1.0 - frozen.a)), cs.x, t_fine);
            if (a <= .002) discard;
        }
        float var_up[3] = { lf.wave_var0.x, lf.wave_var0.z, lf.wave_var1.x };
        float var_cr[3] = { lf.wave_var0.y, lf.wave_var0.w, lf.wave_var1.y };
        // Two fades beyond the isotropic footprint (eye-height lod-pair, step C). Footprint:
        // the geometric mean of the pixel's axes on the water, foot / sqrt(cos view zenith),
        // so grazing pixels that span many waves along the view do not alias (the long axis
        // alone erased all ripples past 40 m at eye height). Masking: one sampled normal per
        // pixel stands for the visible facets only while a = sigma |v_h| / v.z stays small;
        // beyond, its visible-area weight (up to ~50x at 0.5 deg) turns the average into
        // sparse black and white facets, so a cascade with a > 1.5 hands its slopes to the
        // statistical path, whose Gauss rule handles masking.
        float foot_w = foot * rsqrt(max(v.z, 1e-3));
        float kv = length(v.xy) / v.z;
        [ForceUnroll]
        for (uint c = 0; c < 3; c++)
        {
            float tex_m = lf.wave_tile[c] / 256.0;
            float shortest = (c == 2 ? 2.0 : 4.0) * tex_m;
            float a_c = sqrt(0.5 * (var_up[c] + var_cr[c])) * kv;
            float wc = (1.0 - smoothstep(0.25 * shortest, 0.5 * shortest, foot_w)) * (1.0 - smoothstep(1.5, 3.0, a_c));
            // Nested low-pass fields share phases with cascade zero. Weight
            // disjoint bands by squared amplitude for variance conservation.
            if (c == 0 && wc < 1.0)
            {
                float scale = 1.0 - smoothstep(1.5, 3.0, a_c);
                float2 cut = foot_w * float2(20.0, 8.0) / lf.wave_tile.x;
                float2 keep = scale * (1.0 - smoothstep(.25, .5, cut));
                float2 uv = pw / lf.wave_tile.x;
                if (keep.x > wc)
                    slope += (keep.x - wc) * wave_slopes.SampleLevel(wave_lin, float3(uv, 4), 0).xy;
                if (keep.y > keep.x)
                    slope += (keep.y - keep.x) * wave_slopes.SampleLevel(wave_lin, float3(uv, 5), 0).xy;
                res += (keep.x * keep.x - wc * wc) * lf.long_var.xy
                     + (keep.y * keep.y - keep.x * keep.x) * lf.long_var.zw;
            }
            if (wc > 0.0)
            {
                float2 sc = wave_slopes.SampleLevel(wave_lin, float3(pw / lf.wave_tile[c], float(c)), 0.0).xy;
                slope += wc * sc;
                res += wc * wc * float2(var_up[c], var_cr[c]);
            }
        }
    }
    // The gust modulation scales the whole slope variance, resolved and residual alike: the
    // far (statistical) view can only modulate the total, so the near view must too, or a
    // calm patch reads glassier from afar than up close (eye-height lod-pair, step C: the
    // residual-only version left off-specular glint 15 to 37% dark).
    slope *= sqrt(m);
    res *= m;
    s2.xy = max(s2.xy * m - res, float2(2e-4, 2e-4));

    if (lf.rain.x > 0.0)
    {
        float3 local = lf.rain_origin.xyz + water_rel;
        float2 offset = float2(dot(local,east), dot(local,north));
        float edge = max(abs(offset.x),abs(offset.y)) * lf.rain.z;
        float intensity = lf.rain.x * (1.0 - smoothstep(.38,.49,edge)) * (1.0 - frozen.a);
        float fp = foot * rsqrt(max(v.z,.001));
        slope += rain_impacts(offset,lf.rain.y,fp,intensity);
        s2.xy += .0018 * intensity * intensity * smoothstep(.006,.016,fp);
    }
    // A local hydrograph can coexist with mapped entrances. Store a
    // concentration, not a colour overlay, so direct sun, reflection,
    // shadows and ice still respond through the normal lake path.
    float plume = 0.0;
    float3 suspended = 0.0;
    [ForceUnroll]
    for (uint j = 0; j < 5; j++)
    {
        float4 source = lf.inlet[j];
        if (source.w != float(id)) continue;
        float4 flow = lf.inlet_flow[j];
        float3 delta = water_rel - source.xyz;
        float2 offset = float2(dot(delta,east), dot(delta,north));
        if (flow.w == 0.0)
        {
            float r = length(offset);
            float drive = saturate(sqrt(flow.x * 40.0));
            float band = drive * exp(-r / (0.5 + 2.0 * drive)) * (1.0 - frozen.a);
            float phase = 23.0 * r - 6.2831853 * (4890.0 / 2048.0) * lf.anchor_rel.w;
            float scatter = value_noise(offset * 3.6, 250u);
            slope += offset / max(r, .06) * (.135 * band * cos(phase + 1.6 * scatter) * (1.0 - smoothstep(.05,.13,foot)));
            s2.xy += .004 * band * band;
            // A sheet source carries g/L in y. Spread the observed
            // arrival flux locally, retaining the lake reflection.
            if (flow.y > 0.0 && r < 8.0)
            {
                float shear = value_noise(offset * 1.7, 331u);
                float mass = flow.x * 1000.0 * flow.y;
                float extent = .22 + .22 * sqrt(mass);
                float opacity = (1.0 - exp(-mass * .11)) * exp(-r * (1.35 + .42 * shear) / extent);
                opacity *= 1.0 - smoothstep(5.0,8.0,r);
                plume += opacity;
                suspended += opacity * float3(.050,.032,.015);
            }
            continue;
        }
        float2 axis = flow.yz;
        float2 side = float2(-axis.y, axis.x);
        float2 p = float2(dot(offset,axis), dot(offset,side)) / flow.w;
        if (p.x < -1.5 || p.x > 15.0 || abs(p.y) > 10.0) continue;
        // Spreading, wind shear and dilution in channel widths. Shift two
        // samples downstream and change seed only while each has zero weight.
        float d = max(0.0,p.x);
        p.y -= clamp(dot(bw.xy, side),-4.0,4.0) * .018 * d * sqrt(d);
        float spread = .37 + .16 * d;
        float speed = clamp(flow.x / (flow.w * max(.2,.08 * flow.w)),.15,3.0);
        float time = lf.anchor_rel.w / 16.0;
        float phase = frac(time);
        float2 adv = float2(speed * 16.0 / flow.w,0.0);
        float2 uv = p * float2(1.0,1.6);
        float2 uv0 = uv - (phase - .5) * adv;
        float2 uv1 = uv - (frac(phase + .5) - .5) * adv;
        uint a0 = uint(time) & 127u, a1 = (uint(time + .5) & 127u) + 128u;
        float w0 = smoothstep(0.0,1.0,1.0 - abs(phase*2.0-1.0));
        float eddy = lerp(value_noise(uv1,a1),value_noise(uv0,a0),w0);
        float detail = lerp(value_noise(uv1*4.0,a1),value_noise(uv0*4.0,a0),w0);
        detail *= 1.0 - smoothstep(.03,.09,foot / flow.w);
        float y = p.y/spread + .58 * eddy + .23 * detail;
        float mix = exp(-.65*y*y - .17*d) * smoothstep(-1.5,-.1,p.x) * (1.0 - smoothstep(9.0,15.0,d));
        mix *= saturate(flow.x / (.05 * flow.w)) * saturate(.90 + .26 * eddy + .14 * detail);
        mix *= 1.0 - smoothstep(.25,.7,foot / flow.w);
        float silt = smoothstep(4.0,19.0,flow.w);
        suspended += mix * lerp(float3(.00637,.01245,.00475),float3(.0211,.0253,.0102),silt);
        plume += mix;
        slope += .046 * mix * (axis * detail + side * eddy);
        s2.xy += .002 * mix;
    }
    // Light.
    float n_w = b.rrs.w;
    float glint = glint_shifted(n_w, float3(res + s2.xy, s2.z), s2, slope, l, v) * max(l.z, 0.0);
    // Sky reflection over the unresolved slopes: quadrature of facet Fresnel x sky radiance
    // in the facet's mirror direction, each facet weighted by its visible projected area, with
    // the residual slopes added to the explicit slope in the local frame (water-lakes-0005
    // step D). Along the view azimuth the weight is max(c0 - a z, 1/4) = 1/4 + a max(z* - z, 0)
    // (vis_mean_c): the floor by 3-node Gauss-Hermite, the ramp by the 4-node rule for z*
    // (vis_rule); 2 points across. The statistical path is slope = 0. Step C nested the
    // residual rule in the frame tilted to the explicit normal and weighted the pixel by
    // visible area of the explicit normal; that left the 5 to 80 m sky reflection 5 to 13% dark at eye height
    // (GPU per-term dump). This composition is within 1% of Monte Carlo with explicit waves and
    // 5% without (tools/vis_quadrature.py).
    float f = 0.0;
    float3 l_sky = float3(0.0, 0.0, 0.0);
    float e_r;
    {
        float2 dv, dp;
        float su, beta, sc;
        view_slopes(v, s2, dv, dp, su, beta, sc);
        float kv = length(v.xy) / v.z;
        float zs;
        e_r = vis_mean_c(1.0 - kv * dot(slope, dv), kv * su, zs);
        float tq = (clamp(zs, -6.0, 10.0) + 6.0) * 2.0;
        int iq = min(int(tq), 31);
        float4 zn = lerp(vis_rule[2 * iq], vis_rule[2 * iq + 2], tq - float(iq));
        float4 wn = lerp(vis_rule[2 * iq + 1], vis_rule[2 * iq + 3], tq - float(iq)) * (e_r - 0.25);
        float zl[7] = { zn.x, zn.y, zn.z, zn.w, -1.7320508, 0.0, 1.7320508 };
        float wl[7] = { wn.x, wn.y, wn.z, wn.w, 0.25 / 6.0, 0.25 * 2.0 / 3.0, 0.25 / 6.0 };
        [ForceUnroll]
        for (int j = 0; j < 7; j++)
        {
            float u = zl[j] * su;
            float3 rwq[2];
            float fq[2];
            [ForceUnroll]
            for (int ic = 0; ic < 2; ic++)
            {
                float2 sl = slope + u * dv + (beta * u + (ic == 0 ? -sc : sc)) * dp;
                float3 nf = normalize(float3(-sl, 1.0));
                float3 rl = reflect(-v, nf);
                rl.z = max(rl.z, 0.02);
                rwq[ic] = normalize(rl.x * east + rl.y * north + rl.z * n);
                fq[ic] = water_fresnel(max(dot(v, nf), 0.0), n_w) * wl[j] * 0.5;
            }
            f += fq[0] + fq[1];
            // The two facets across the view mirror nearly the same sky at low view angles.
            // Within 3.4 degrees of each other one lookup between them serves both.
            float3 apart = rwq[1] - rwq[0];
            if (lf.ridge.z > .5 && dot(apart, apart) < .0036)
                l_sky += (fq[0] + fq[1]) * sky_radiance(normalize(rwq[0] + rwq[1]));
            else
                l_sky += fq[0] * sky_radiance(rwq[0]) + fq[1] * sky_radiance(rwq[1]);
        }
        l_sky = f > 0.0 ? l_sky / f : l_sky;
        f = min(f / max(e_r, 1e-6), 1.0);
    }
    float3 facet = normalize(n - slope.x * east - slope.y * north);
    l_sky = water_sky_light(reflect(-vw, facet), l_sky);
    if (lf.fine.w > .5 && dist < 9000.0)
    {
        // Unresolved ripples smear the image along the view: 3-node Gauss rule over their slope.
        // Part of them is drawn as strokes: planet-fixed noise at twice the pixel's footprint
        // along the view, so each is one or two pixels tall and stretched across it.
        float fl = max(foot / max(v.z, .02), .02) * 1.6;
        float lv = log2(fl), l0 = floor(lv);
        float2 rip = xy_fixed - bw.xy * .12 * lf.anchor_rel.w;
        float2 stroke = float2(0.0);
        // No stroke is longer than the waves themselves (a few metres).
        float drawn = 1.0 - smoothstep(1.0, 4.0, fl);
        if (drawn > 0.0 || lf.ridge.z < .5)
        [ForceUnroll] for (int o = 0; o < 2; ++o)
        {
            float wl = exp2(l0 + float(o));
            float keep = o == 0 ? 1.0 - (lv - l0) : lv - l0;
            uint sd = uint(int(l0) + o + 40) * 2u;
            stroke += keep * float2(value_noise(rip / wl, sd), value_noise(rip / wl, sd + 1u));
        }
        float2 sig = sqrt(float2(max(s2.x, 0.0), max(s2.y, 0.0)));
        facet = normalize(facet - 1.6 * drawn * (stroke.x * sig.x * east + stroke.y * sig.y * north));
        cloud_detail = lerp(1.0 - smoothstep(.01, .04, sqrt(s2.x + s2.y)), 1.0, drawn);
        float3 along = normalize(vw - dot(vw, n) * n);
        float2 dv = float2(dot(along, east), dot(along, north));
        float su = sqrt(s2.x * dot(dv, float2(cos(s2.z), sin(s2.z))) * dot(dv, float2(cos(s2.z), sin(s2.z))) + s2.y * (1.0 - dot(dv, float2(cos(s2.z), sin(s2.z))) * dot(dv, float2(cos(s2.z), sin(s2.z)))));
        float3 reflected = float3(0.0);
        float3 sun_full = sun_radiance(rel);
        float3 ray = reflect(-vw, facet);
        // Near: drawn strokes carry the slope spread, one ray is enough. Far: the share of facets
        // that see land, by its skyline. Three fixed rays drew a low island as a tall box.
        // A facet that would mirror below the horizon sees other water, so it takes the mean too.
        float own = drawn * smoothstep(0.0, .03, dot(ray, n));
        if (own > 0.0)
            reflected += own * lake_reflection(water_rel, normalize(ray + max(.01 - dot(ray, n), 0.0) * n), n, l_sky, sun_full, e_sky, float2(w, h));
        if (own < 1.0)
        {
            float es = mirror_skyline(water_rel, ray);
            float3 far = l_sky;
            if (es > 0.0)
            {
                float e0 = asin(clamp(dot(ray, n), -1.0, 1.0)), sp = 2.0 * max(su, .004);
                float share = land_share(asin(saturate(v.z)), e0, sp, es);
                // Colour from the middle of the land the slopes reach, not from the peaks above it.
                float3 low = normalize(ray - dot(ray, n) * n) + tan(min(.6 * es, max(e0, 0.0) + .7 * sp)) * n;
                far = lerp(l_sky, lake_reflection(water_rel, normalize(low), n, l_sky, sun_full, e_sky, float2(w, h)), share);
            }
            reflected += (1.0 - own) * far;
        }
        l_sky = lerp(reflected, l_sky, smoothstep(6000.0, 9000.0, dist));
    }
    // Upwelling: Rrs x downwelling irradiance (Rrs = Lw / Ed); in-water cosines by Snell.
    float cs_w = sqrt(max(1.0 - (1.0 - l.z * l.z) / (n_w * n_w), 0.0));
    float cv_w = sqrt(max(1.0 - (1.0 - v.z * v.z) / (n_w * n_w), 0.0));
    UpwellingSample us;
    us.rrs_deep = b.rrs.rgb;
    us.k = b.k.rgb;
    float3 e_d = e_sun * max(l.z, 0.0) + e_sky;
    // In the shallows recover local sediment contrast from the dry
    // radiance buffer. Keep the body average for synthetic deep beds.
    float3 bottom = b.bed.yzw;
    if (lf.fine.w > .5 && depth < 3.2)
    {
        // Differential refraction relative to the flat interface. The
        // background already anchors the mean ray at the visible bed.
        float3 bent = refract(-vw, facet, 1.0 / n_w);
        float3 flat = refract(-vw, n, 1.0 / n_w);
        float3 offset = bent / max(.3, -dot(bent, n)) - flat / max(.3, -dot(flat, n));
        float4 target = mul(lf.view_proj, float4(rel + offset * max(0.0, still_depth), 1.0));
        float2 hit = target.xy / max(target.w, .001) * float2(.5, -.5) + .5;
        float2 margin = min(uv, 1.0 - uv);
        hit = uv + clamp(hit - uv, -.9 * margin, .9 * margin);
        float zhit = depth_tex.Load(int3(int2(hit * float2(w, h)), 0));
        float4 back = mul(lf.inv_view_proj, float4(hit * float2(2,-2) + float2(-1,1), zhit, 1));
        float below = -eye - dot(back.xyz, lf.up_c.xyz) / max(back.w, 1e-6);
        float2 bed_uv = lerp(uv, hit, smoothstep(0.0, .03, below));
        float3 dry = lake_scene.SampleLevel(lin, bed_uv, 0).rgb / max(lf.anchor_e.w, 1e-8);
        float3 local = min(3.141593 * dry / max(e_d, 1e-5), .65);
        // Below the splash zone a golden brown film of algae coats the stones.
        // Still water drops silt between the stones, deeper with depth, and weed roots in it.
        float2 en = xy_fixed_bed;
        float coarse = value_noise(en / 2.3, 81u), mid = value_noise(en / .71, 82u);
        float grain = value_noise(en / .13, 83u) * (1.0 - smoothstep(.03, .06, foot));
        // No snow lies on the bed: where the drawn land is white, show bare stone.
        local = lerp(local, float3(.17, .16, .14) * (1.0 + .35 * mid + .45 * grain), mirror_snow);
        local *= lerp(float3(1.0), float3(1.0, .80, .48), smoothstep(.0, .06, depth));
        float silt = smoothstep(-.25, .3, coarse + .55 * mid + .25 * grain) * smoothstep(.04, .4, depth);
        local = lerp(local, local * float3(.72, .62, .50) * (1.0 + .3 * grain + .2 * mid), .8 * silt);
        float weed = smoothstep(.45, .8, .6 * value_noise(en / 1.3, 84u) + .5 * mid + .6 * grain) * smoothstep(.1, .3, depth) * (1.0 - smoothstep(1.4, 2.4, depth));
        local = lerp(local, local * float3(.34, .36, .22), .85 * weed);
        bottom = lerp(local, bottom, smoothstep(.8, 3.2, depth));
    }
    float3 rrs = water_upwelling_rrs(us, max(depth, .01), bottom, max(cs_w, .05), max(cv_w, .05));
    if (plume > 0.0)
        rrs = lerp(rrs, suspended / plume, saturate(plume));
    // STW_LAKES_DEBUG=3 / 4 / 5: glint only / sky reflection only / upwelling only.
    float3 wt = lf.fine.z > 4.5 ? float3(0, 0, 1) : (lf.fine.z > 3.5 ? float3(0, 1, 0) : (lf.fine.z > 2.5 ? float3(1, 0, 0) : float3(1, 1, 1)));
    // One explicit normal per pixel samples facets by area, but the eye sees them by
    // projected area: weight the pixel by its visible area over the residual (e_r) over the
    // mean over all slopes, resolved and residual (equal to e_r without explicit waves), so
    // the block-mean radiance does not change where waves fade from geometry into the BRDF
    // (ocean Decision 4, lakes.lod_radiance_delta). The glint needs no weight: its BRDF
    // already carries the projected area (glint_shifted).
    float vr = res.x + res.y > 0.0 ? e_r / vis_mean(v, float3(res + s2.xy, s2.z)) : 1.0;
    float3 rad = wt.x * glint * e_sun + (wt.y * f * l_sky + wt.z * (1.0 - f) * rrs * e_d) * vr;
    rad = frozen.rgb + (1.0 - frozen.a) * rad;
    if (lf.wave_var1.z > 0.5)
    {
        // Per-term dump (linear radiance, before exposure), read back by Lakes::set_frame.
        uint ti = (uint(px.y) * uint(lf.wave_var1.z) + uint(px.x)) * 2u;
        float3 gl3 = glint * e_sun, sk3 = f * l_sky * vr, up3 = (1.0 - f) * rrs * e_d * vr;
        terms[ti] = float4((gl3.r + gl3.g + gl3.b) / 3.0, (sk3.r + sk3.g + sk3.b) / 3.0, (up3.r + up3.g + up3.b) / 3.0, lf.wave_var1.w);
        terms[ti + 1u] = float4(a, vr, res.x + res.y, v.z);
    }
    if (lf.fine.z > 1.5 && lf.fine.z < 2.5)
        return float4(lf.grid_size.yzw * e_d * lf.anchor_e.w, a); // STW_LAKES_DEBUG=2: measured reflectance, Lambertian
    if (lf.fine.z > 0.5 && lf.fine.z < 1.5)
        return float4(float3(1.0, 0.0, 1.0) * 1e3 * lf.anchor_e.w, a); // STW_LAKES_DEBUG=1: water fraction in magenta
    return float4(rad * lf.anchor_e.w, a);
}
