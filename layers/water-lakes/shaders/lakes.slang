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
//      facet's mirror direction (3 x 3 quadrature over the unresolved slopes), explicit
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

// Mean of vis_weight over Gaussian slopes s (along, across the wind, azimuth s.z), 3 x 3
// Gauss-Hermite.
float vis_mean(float3 v, float3 s)
{
    float2 sd = sqrt(s.xy) * 1.7320508;
    float cw = cos(s.z), sw = sin(s.z);
    float m = 0.0;
    [ForceUnroll]
    for (int iu = -1; iu <= 1; iu++)
    {
        [ForceUnroll]
        for (int ic = -1; ic <= 1; ic++)
        {
            float wq = (iu == 0 ? 0.6666667 : 0.1666667) * (ic == 0 ? 0.6666667 : 0.1666667);
            float zu = float(iu) * sd.x, zc = float(ic) * sd.y;
            m += wq * vis_weight(v, normalize(float3(-(zu * cw - zc * sw), -(zu * sw + zc * cw), 1.0)));
        }
    }
    return m;
}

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
    float m = max(1.0 + lf.wind.w * g, 0.2);

    // Explicit waves (water-lakes-0005 step B): slopes of the three cascades, each faded out
    // by footprint before its shortest waves reach 2 px (cascades 0 and 1 keep waves of 4
    // texels and longer, cascade 2 of 2 texels; ADR 0010), so nothing aliases. The faded
    // share of slope variance stays in the BRDF (ocean Decision 4): residual = total minus
    // sum w_c^2 var_c, and the zero-mean gust modulation acts on the residual only.
    float2 slope = float2(0.0, 0.0);
    float2 res = float2(0.0, 0.0);
    if (lf.waves.x > 0.5 && uint(lf.waves.x) == id)
    {
        float3 qw = lf.wave_rel.xyz + rel;
        float2 pw = float2(dot(qw, lf.wave_e.xyz), dot(qw, lf.wave_n.xyz));
        float var_up[3] = { lf.wave_var0.x, lf.wave_var0.z, lf.wave_var1.x };
        float var_cr[3] = { lf.wave_var0.y, lf.wave_var0.w, lf.wave_var1.y };
        [ForceUnroll]
        for (uint c = 0; c < 3; c++)
        {
            float tex_m = lf.wave_tile[c] / 256.0;
            float shortest = (c == 2 ? 2.0 : 4.0) * tex_m;
            float wc = 1.0 - smoothstep(0.25 * shortest, 0.5 * shortest, foot);
            if (wc > 0.0)
            {
                float2 sc = wave_slopes.SampleLevel(wave_lin, float3(pw / lf.wave_tile[c], float(c)), 0.0).xy;
                slope += wc * sc;
                res += wc * wc * float2(var_up[c], var_cr[c]);
            }
        }
    }
    s2.xy = max(max(s2.xy - res, float2(0.0, 0.0)) * m, float2(1e-3, 1e-3));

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
    // Sky reflection over the unresolved slopes: 3 x 3 Gauss-Hermite quadrature of facet
    // Fresnel x sky radiance in the facet's mirror direction, each facet weighted by its
    // projected area and Smith masking (as the explicit normal is below), so the statistical
    // and the explicit paths average the same integrand (ocean Decision 4). Replaces the
    // single mirror direction with Bruneton's mean-Fresnel fit (water-lakes-0005 step B).
    float f = 0.0;
    float3 l_sky = float3(0.0, 0.0, 0.0);
    {
        float2 sd = sqrt(s2.xy) * 1.7320508;
        float cw = cos(s2.z), sw = sin(s2.z);
        float wsum = 0.0;
        [ForceUnroll]
        for (int iu = -1; iu <= 1; iu++)
        {
            [ForceUnroll]
            for (int ic = -1; ic <= 1; ic++)
            {
                float wq = (iu == 0 ? 0.6666667 : 0.1666667) * (ic == 0 ? 0.6666667 : 0.1666667);
                float zu = float(iu) * sd.x, zc = float(ic) * sd.y;
                float3 nf = normalize(float3(-(zu * cw - zc * sw), -(zu * sw + zc * cw), 1.0));
                float vis_q = vis_weight(vt, nf);
                float3 rq = reflect(-vt, nf);
                float3 rl = rq.x * t1 + rq.y * t2 + rq.z * nt; // tilted frame -> local
                rl.z = max(rl.z, 0.02);
                float3 rwq = normalize(rl.x * east + rl.y * north + rl.z * n);
                float fq = water_fresnel(dot(vt, nf), n_w) * wq * vis_q;
                f += fq;
                l_sky += fq * sky_radiance(rwq);
                wsum += wq * vis_q;
            }
        }
        // Normalize by the quadrature's own visible area (its estimate of 1 + Lambda).
        float norm = 1.0 / max(wsum, 1e-4);
        f *= norm;
        l_sky *= norm;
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
    float3 rad = glint * e_sun + f * l_sky + (1.0 - f) * rrs * e_d;
    // One explicit normal per pixel samples facets by area, but the eye sees them by
    // projected area: weight by vis_weight over its mean for the resolved slopes, the same
    // weighting the statistical path uses, so the block-mean radiance does not change where
    // waves fade from geometry into the BRDF (ocean Decision 4, lakes.lod_radiance_delta).
    if (res.x + res.y > 0.0)
        rad *= vis_weight(v, nt) / vis_mean(v, float3(max(res, float2(1e-6, 1e-6)), s2.z));
    if (lf.fine.z > 1.5)
        return float4(lf.grid_size.yzw * e_d * lf.anchor_e.w, a); // STW_LAKES_DEBUG=2: measured reflectance, Lambertian
    if (lf.fine.z > 0.5)
        return float4(float3(1.0, 0.0, 1.0) * 1e3 * lf.anchor_e.w, a); // STW_LAKES_DEBUG=1: water fraction in magenta
    return float4(rad * lf.anchor_e.w, a);
}
