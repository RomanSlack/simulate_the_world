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
//      (prefiltered by footprint, ADR 0010), mean Fresnel times the sky radiance in the
//      mirror direction (Bruneton et al. 2010 eq. for the mean Fresnel of a rough
//      surface), upwelling Rrs x downwelling irradiance with the Lee et al. 1999 shallow
//      term over the body's bed (synthesized where the data bed is flattened DEM water).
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

// Mean Fresnel reflectance of a rough water surface seen at cos_v (Bruneton, Neyret and
// Holzschuch 2010, "Real-time realistic ocean lighting using seamless transitions from
// geometry to BRDF", eq. 12 fit), sigma2 the isotropic slope variance.
float mean_fresnel(float cos_v, float sigma2)
{
    float s = sqrt(sigma2);
    return pow(1.0 - clamp(cos_v, 0.0, 1.0), 5.0 * exp(-2.69 * s)) / (1.0 + 22.7 * pow(s, 1.5));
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
    s2.xy = max(s2.xy * m, float2(1e-3, 1e-3));

    // Light.
    float vis = lf.sun.w > 0.5 ? saturate(sun_vis.Load(int3(px, 0))) : 1.0;
    float3 e_sun = sun_radiance(rel) * vis;
    float3 e_sky = sky_irradiance(n);
    float n_w = b.rrs.w;
    float glint = l.z > 0.0 ? water_brdf_glint(n_w, s2, l, v) * l.z : 0.0;
    float3 r = float3(-v.x, -v.y, v.z); // mirror direction in the local frame (up stays up)
    r.z = max(r.z, 0.02);
    float3 rw = normalize(r.x * east + r.y * north + r.z * n);
    float f = mean_fresnel(v.z, 0.5 * (s2.x + s2.y));
    float3 l_sky = sky_radiance(rw);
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
    if (lf.fine.z > 1.5)
        return float4(lf.grid_size.yzw * e_d * lf.anchor_e.w, a); // STW_LAKES_DEBUG=2: measured reflectance, Lambertian
    if (lf.fine.z > 0.5)
        return float4(float3(1.0, 0.0, 1.0) * 1e3 * lf.anchor_e.w, a); // STW_LAKES_DEBUG=1: water fraction in magenta
    return float4(rad * lf.anchor_e.w, a);
}
