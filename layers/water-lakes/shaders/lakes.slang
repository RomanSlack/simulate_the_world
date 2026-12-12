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

struct LakeFrame
{
    float4x4 inv_view_proj; // camera-relative clip -> position (m)
    float4 cam;             // xyz: camera ECEF (f32); w: camera ellipsoidal height (m)
    float4 up_c;            // xyz: geodetic up at the camera; w: radius of curvature (m)
    float4 anchor_rel;      // xyz: camera minus the noise anchor (m, ECEF axes); w: time (s, mod 2048)
    float4 anchor_e;        // xyz: anchor east; w: pre_exposure
    float4 anchor_n;        // xyz: anchor north; w: px angle (rad)
    float4 region;          // (north deg, west deg, texels per deg, texel N-S size m)
    float4 region_size;     // (cols, rows, coverage mips, shore unit m)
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
    float4 wave_var1;       // xy: of cascade 2
};

struct LakeGpu
{
    float4 level;  // x: level (m, ellipsoidal; grid bodies add the grid), y: anomaly now (m), z: 1 = level grid, w: kind
    float4 rrs;    // rgb: deep band Rrs (1/sr); w: n_water
    float4 k;      // rgb: band a + bb (1/m); w: max synthesized depth (m)
    float4 bed;    // x: synthesized bed slope; yzw: bottom albedo
    float4 wind;   // xy: 10 m wind (east, north, m/s, toward); z: surfactant; w: fetch-limited slope variance factor
};

[[vk::binding(0, 0)]] ConstantBuffer<LakeFrame> lf;
[[vk::binding(1, 0)]] Texture2D<float> depth_tex;
[[vk::binding(2, 0)]] Texture2D<float> sun_vis;
[[vk::binding(3, 0)]] Texture2D<uint> body_tex;
[[vk::binding(4, 0)]] Texture2D<float2> cov_tex;   // r: coverage, g: shore distance in water (x 255 x shore unit)
[[vk::binding(5, 0)]] SamplerState lin;
[[vk::binding(6, 0)]] Texture2D<float> level_grid;
[[vk::binding(7, 0)]] StructuredBuffer<LakeGpu> lakes;
[[vk::binding(8, 0)]] Texture2DArray<float4> wave_slopes; // water.waves: rg = (d eta / d east, d eta / d north)
[[vk::binding(9, 0)]] SamplerState wave_lin;              // repeat
[[vk::binding(10, 0)]] Texture2D<float> fetch_ratio;      // per-pixel fetch: slope variance factor over the body's, x 1/2 (half resolution)

static const float DEG = 0.0174532925199433;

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

// Visible-area weight of a facet with normal nf seen from v (both in one frame, z up):
// projected area over flat projected area, max(v.nf, 0) / (nf.z v.z), with a floor of a
// quarter of the flat value so faces turned away read dim instead of black (one normal per
// pixel cannot show the crest in front that really hides them). Means are taken with the
// same weight in both paths, so the floor does not break their agreement.
float vis_weight(float3 v, float3 nf)
{
    return max(dot(v, nf), 0.25 * v.z) / (nf.z * v.z);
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

// Mean of vis_weight over Gaussian slopes s, closed form: along the view azimuth the weight
// is max(1 - a z, 1/4) with z ~ N(0, 1) and a = sigma |v_h| / v.z, whose mean is
// 1/4 + 3/4 Phi(3/(4a)) + a phi(3/(4a)). The 3 x 3 Gauss-Hermite estimate it replaces was up to
// 26% low at grazing view (tools/vis_quadrature.py), which brightened distant explicit waves.
float vis_mean(float3 v, float3 s)
{
    float2 dv, dp;
    float su, beta, sc;
    view_slopes(v, s, dv, dp, su, beta, sc);
    float a = su * length(v.xy) / v.z;
    if (a < 1e-4)
        return 1.0;
    float c = 0.75 / a;
    return 0.25 + 0.75 * norm_cdf(c) + a * 0.39894228 * exp(-0.5 * c * c);
}

// Generated by tools/vis_quadrature.py: 4-node Gauss rule for max(1 - a z, 1/4) phi(z),
// t = log2(1 + a) from 0 to 14 in 32 steps. Per step: nodes (z), then weights (sum 1).
static const float4 VIS_RULE[66] = {
    float4(-2.334414, -0.741964, 0.741964, 2.334414), float4(0.045876, 0.454124, 0.454124, 0.045876),
    float4(-2.591506, -1.042308, 0.384473, 1.938596), float4(0.045550, 0.459278, 0.457246, 0.037927),
    float4(-2.706621, -1.195773, 0.166281, 2.027998), float4(0.051744, 0.504585, 0.421137, 0.022534),
    float4(-2.776474, -1.292207, 0.024560, 1.999090), float4(0.055662, 0.535486, 0.388824, 0.020027),
    float4(-2.828818, -1.365526, -0.089928, 1.960560), float4(0.057111, 0.551387, 0.374071, 0.017430),
    float4(-2.873106, -1.428075, -0.194780, 1.922405), float4(0.056675, 0.555082, 0.373490, 0.014752),
    float4(-2.912643, -1.483971, -0.290134, 1.884894), float4(0.054998, 0.549884, 0.382860, 0.012258),
    float4(-2.948686, -1.534597, -0.373578, 1.846867), float4(0.052616, 0.538917, 0.398385, 0.010082),
    float4(-2.981531, -1.580065, -0.443720, 1.806465), float4(0.049948, 0.525032, 0.416748, 0.008272),
    float4(-3.011077, -1.620095, -0.500780, 1.761270), float4(0.047296, 0.510486, 0.435393, 0.006825),
    float4(-3.037204, -1.654575, -0.546183, 1.708368), float4(0.044842, 0.496727, 0.452720, 0.005711),
    float4(-3.059991, -1.683802, -0.581948, 1.644416), float4(0.042663, 0.484424, 0.468020, 0.004893),
    float4(-3.079778, -1.708471, -0.610221, 1.565773), float4(0.040763, 0.473669, 0.481229, 0.004339),
    float4(-3.097139, -1.729552, -0.633028, 1.468746), float4(0.039095, 0.464200, 0.492672, 0.004033),
    float4(-3.112816, -1.748167, -0.652196, 1.350061), float4(0.037589, 0.455561, 0.502867, 0.003983),
    float4(-3.127645, -1.765500, -0.669386, 1.207600), float4(0.036165, 0.447198, 0.512398, 0.004239),
    float4(-3.142503, -1.782758, -0.686178, 1.041380), float4(0.034742, 0.438498, 0.521833, 0.004927),
    float4(-3.158259, -1.801145, -0.704183, 0.854605), float4(0.033247, 0.428811, 0.531631, 0.006312),
    float4(-3.175716, -1.821830, -0.725143, 0.654396), float4(0.031622, 0.417470, 0.541981, 0.008928),
    float4(-3.195531, -1.845855, -0.750960, 0.451668), float4(0.029831, 0.403870, 0.552513, 0.013786),
    float4(-3.218097, -1.873950, -0.783487, 0.259671), float4(0.027878, 0.387616, 0.561938, 0.022568),
    float4(-3.243407, -1.906264, -0.823839, 0.091072), float4(0.025804, 0.368756, 0.568071, 0.037369),
    float4(-3.270952, -1.942092, -0.871243, -0.045707), float4(0.023690, 0.347985, 0.569025, 0.059300),
    float4(-3.299733, -1.979814, -0.922362, -0.148943), float4(0.021641, 0.326615, 0.565102, 0.086642),
    float4(-3.328429, -2.017231, -0.972359, -0.222851), float4(0.019755, 0.306199, 0.558817, 0.115229),
    float4(-3.355681, -2.052179, -1.017112, -0.274299), float4(0.018103, 0.288006, 0.552727, 0.141164),
    float4(-3.380384, -2.083090, -1.054543, -0.309848), float4(0.016718, 0.272704, 0.548015, 0.162562),
    float4(-3.401857, -2.109218, -1.084427, -0.334521), float4(0.015597, 0.260380, 0.544760, 0.179263),
    float4(-3.419867, -2.130530, -1.107584, -0.351809), float4(0.014712, 0.250751, 0.542624, 0.191912),
    float4(-3.434535, -2.147453, -1.125201, -0.364047), float4(0.014028, 0.243377, 0.541245, 0.201350),
    float4(-3.446205, -2.160627, -1.138455, -0.372791), float4(0.013506, 0.237802, 0.540352, 0.208341),
    float4(-3.455321, -2.170736, -1.148357, -0.379087), float4(0.013111, 0.233622, 0.539765, 0.213502),
    float4(-3.462343, -2.178412, -1.155725, -0.383648), float4(0.012816, 0.230503, 0.539374, 0.217307),
};

[shader("fragment")]
float4 fs_lakes(VsOut i) : SV_Target0
{
    int2 px = int2(i.pos.xy);
    float d = depth_tex.Load(int3(px, 0));
    if (d <= 0.0)
        discard; // sky (reversed Z)
    uint w, h;
    depth_tex.GetDimensions(w, h);
    float2 uv = (float2(px) + 0.5) / float2(w, h);
    float4 c = mul(lf.inv_view_proj, float4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, d, 1.0));
    float3 rel = c.xyz / c.w;
    float3 p = lf.cam.xyz + rel;
    // Geodetic latitude from the ECEF point (Bowring's one-step formula is overkill at
    // 0.5 m f32 resolution: geocentric -> geodetic via the WGS84 e^2 factor).
    float lon = atan2(p.y, p.x) / DEG;
    float rxy = length(p.xy);
    float lat = atan2(p.z, rxy * (1.0 - 0.00669437999014)) / DEG;
    float tx = (lon - lf.region.y) * lf.region.z;
    float ty = (lf.region.x - lat) * lf.region.z;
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
    // drop (exact to about 1 cm at 5 km, 0.2 m at 20 km, where coverage takes over).
    float up_off = dot(rel, lf.up_c.xyz);
    float hor2 = max(dot(rel, rel) - up_off * up_off, 0.0);
    float bed_h = lf.cam.w + up_off - hor2 / (2.0 * lf.up_c.w);

    // Water fraction: per-pixel shoreline near data resolution, coverage pyramid beyond.
    float wet_px = smoothstep(-0.02 - 0.002 * foot, 0.02 + 0.002 * foot, level - bed_h);
    float2 cs = cov_tex.SampleLevel(lin, float2(tx, ty) / lf.region_size.xy, lod);
    float a = lerp(wet_px, cs.x, t_fine);
    if (a <= 0.002)
        discard;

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
    float3 q = lf.anchor_rel.xyz + rel;
    float2 xy = float2(dot(q, lf.anchor_e.xyz), dot(q, lf.anchor_n.xyz)) - bw.xy * lf.anchor_rel.w;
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

    // Explicit waves (water-lakes-0005 step B): slopes of the three cascades, each faded out
    // by footprint before its shortest waves reach 2 px (cascades 0 and 1 keep waves of 4
    // texels and longer, cascade 2 of 2 texels; ADR 0010), so nothing aliases. The faded
    // share of slope variance stays in the BRDF (ocean Decision 4): residual = total minus
    // sum w_c^2 var_c.
    float2 slope = float2(0.0, 0.0);
    float2 res = float2(0.0, 0.0);
    if (lf.waves.x > 0.5 && uint(lf.waves.x) == id)
    {
        float3 qw = lf.wave_rel.xyz + rel;
        float2 pw = float2(dot(qw, lf.wave_e.xyz), dot(qw, lf.wave_n.xyz));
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
    s2.xy = max(s2.xy * m - res, float2(1e-3, 1e-3));

    // Light.
    float vis = lf.sun.w > 0.5 ? saturate(sun_vis.Load(int3(px, 0))) : 1.0;
    float3 e_sun = sun_radiance(rel) * vis;
    float3 e_sky = sky_irradiance(n);
    float n_w = b.rrs.w;
    // Resolved wave normal (east, north, up) and a frame around it whose first axis stays
    // nearest east, so the BRDF's wind azimuth (s2.z, from east) keeps its meaning.
    float3 nt = normalize(float3(-slope.x, -slope.y, 1.0));
    float3 t1 = normalize(float3(1.0, 0.0, 0.0) - nt * nt.x);
    float3 t2 = cross(nt, t1);
    float3 lt = float3(dot(l, t1), dot(l, t2), dot(l, nt));
    float3 vt = float3(dot(v, t1), dot(v, t2), max(dot(v, nt), 1e-4));
    float glint = (lt.z > 0.0 && l.z > 0.0) ? water_brdf_glint(n_w, s2, lt, vt) * lt.z : 0.0;
    // Sky reflection over the unresolved slopes: quadrature of facet Fresnel x sky radiance
    // in the facet's mirror direction, each facet weighted by its visible projected area
    // (as the explicit normal is below), so the statistical
    // and the explicit paths average the same integrand (ocean Decision 4). Replaces the
    // single mirror direction with Bruneton's mean-Fresnel fit (water-lakes-0005 step B).
    float f = 0.0;
    float3 l_sky = float3(0.0, 0.0, 0.0);
    {
        // Nodes: a 4-point Gauss rule along the view azimuth for the visible-area weight
        // itself (VIS_RULE, by a = sigma |v_h| / v.z), 2 points across it. 3 x 3 Gauss-Hermite
        // nodes weighted by visible area missed the weight's tail at grazing view (statistical
        // average up to 33% off at 0.1 to 1 deg elevation; now within 4%, tools/vis_quadrature.py).
        float2 dv, dp;
        float su, beta, sc;
        view_slopes(vt, s2, dv, dp, su, beta, sc);
        float tq = saturate(log2(1.0 + su * length(vt.xy) / vt.z) / 14.0) * 32.0;
        int iq = min(int(tq), 31);
        float4 zn = lerp(VIS_RULE[2 * iq], VIS_RULE[2 * iq + 2], tq - float(iq));
        float4 wn = lerp(VIS_RULE[2 * iq + 1], VIS_RULE[2 * iq + 3], tq - float(iq));
        [ForceUnroll]
        for (int j = 0; j < 4; j++)
        {
            [ForceUnroll]
            for (int ic = -1; ic <= 1; ic += 2)
            {
                float u = zn[j] * su;
                float2 sl = u * dv + (beta * u + float(ic) * sc) * dp;
                float3 nf = normalize(float3(-sl, 1.0));
                float3 rq = reflect(-vt, nf);
                float3 rl = rq.x * t1 + rq.y * t2 + rq.z * nt; // tilted frame -> local
                rl.z = max(rl.z, 0.02);
                float3 rwq = normalize(rl.x * east + rl.y * north + rl.z * n);
                float fq = water_fresnel(dot(vt, nf), n_w) * wn[j] * 0.5;
                f += fq;
                l_sky += fq * sky_radiance(rwq);
            }
        }
        f = min(f, 1.0);
        l_sky = f > 0.0 ? l_sky / f : l_sky;
    }
    // Upwelling: Rrs x downwelling irradiance (Rrs = Lw / Ed); in-water cosines by Snell.
    float cs_w = sqrt(max(1.0 - (1.0 - l.z * l.z) / (n_w * n_w), 0.0));
    float cv_w = sqrt(max(1.0 - (1.0 - v.z * v.z) / (n_w * n_w), 0.0));
    float shore_m = cs.y * 255.0 * lf.region_size.w;
    float depth = max(level - bed_h, min(shore_m * b.bed.x, b.k.w));
    UpwellingSample us;
    us.rrs_deep = b.rrs.rgb;
    us.k = b.k.rgb;
    float3 rrs = water_upwelling_rrs(us, max(depth, 0.01), b.bed.yzw, max(cs_w, 0.05), max(cv_w, 0.05));
    float3 e_d = e_sun * max(l.z, 0.0) + e_sky;
    // STW_LAKES_DEBUG=3 / 4 / 5: glint only / sky reflection only / upwelling only.
    float3 wt = lf.fine.z > 4.5 ? float3(0, 0, 1) : (lf.fine.z > 3.5 ? float3(0, 1, 0) : (lf.fine.z > 2.5 ? float3(1, 0, 0) : float3(1, 1, 1)));
    float3 rad = wt.x * glint * e_sun + wt.y * f * l_sky + wt.z * (1.0 - f) * rrs * e_d;
    // One explicit normal per pixel samples facets by area, but the eye sees them by
    // projected area: weight by vis_weight over its mean for the resolved slopes, the same
    // weighting the statistical path uses, so the block-mean radiance does not change where
    // waves fade from geometry into the BRDF (ocean Decision 4, lakes.lod_radiance_delta).
    if (res.x + res.y > 0.0)
        rad *= vis_weight(v, nt) / vis_mean(v, float3(max(res, float2(1e-6, 1e-6)), s2.z));
    if (lf.fine.z > 1.5 && lf.fine.z < 2.5)
        return float4(lf.grid_size.yzw * e_d * lf.anchor_e.w, a); // STW_LAKES_DEBUG=2: measured reflectance, Lambertian
    if (lf.fine.z > 0.5 && lf.fine.z < 1.5)
        return float4(float3(1.0, 0.0, 1.0) * 1e3 * lf.anchor_e.w, a); // STW_LAKES_DEBUG=1: water fraction in magenta
    return float4(rad * lf.anchor_e.w, a);
}
