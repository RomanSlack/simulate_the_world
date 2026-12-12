// snow-ice: snow cover on the terrain drawn this frame (snow-ice-0001).
//
// Per pixel of vis.depth:
//   1. position (camera-relative, from depth), geodetic lat/lon, and a shading normal from
//      depth differences over SPAN px (terrain triangles are about 4 px, so the 1 px
//      derivative normal is faceted);
//   2. the measured field: region texture (1/120 deg, SNODAS-driven, src/field.rs) inside
//      its box, blended over EDGE_DEG into the global IMS texture outside, both sampled at
//      the mip that matches the pixel footprint (mips are area means: rule 4);
//   3. sub-data cover: covered where the cell's ground fraction F exceeds a threshold
//      t = Phi(z), z = planet-fixed fbm3 (ADR 0009) normalized to unit variance over the
//      octaves the footprint resolves, plus a shedding term on steep ground. Octaves fade
//      out from 4 to 2 footprints per wavelength (ADR 0010); the result is blended toward F
//      by the share of noise variance still resolved, so the footprint mean is F at every
//      distance when t is uniform (tests/cover.rs measures it);
//   4. snow albedo by age (src/albedo.rs) and terrain's Lambert lighting weights:
//      out.rgb = s albedo (S max(n.l, 0) + K (0.6 + 0.4 n.up)), out.a = s, in terrain shade
//      units; the app's resolve mixes it over terrain's shade and applies light.sun_vis.

#include "procgen.slang"

static const uint MAX_OCT = 12u;
static const float E2 = 0.00669437999014; // WGS84 first eccentricity squared
static const float RAD = 0.0174532925;
static const float EARLY_SIGMA = 3.5;
static const float PI_F = 3.14159265;

struct SnowFrame
{
    float4x4 inv_view_proj; // camera-relative clip -> position
    float4 camera;          // xyz: camera ECEF (f32, lat/lon only); w: radians per pixel
    int4 cam_units;         // camera ECEF in 2^-8 m units, integer part
    float4 cam_frac;        // xyz: fractional units of the camera; w: detail on (1)
    float4 sun;             // xyz: unit direction to the sun
    float4 sun_w;           // rgb: terrain's direct weight S
    float4 sky_w;           // rgb: terrain's sky weight K
    float4 region;          // north edge lat, west edge lon (deg), cells per deg, edge blend (deg)
    float4 region_size;     // width, height (cells), south edge lat, east edge lon
    float4 global_;         // north edge lat, west edge lon, cells per deg, south edge lat
    float4 alb_fresh;       // rgb: fresh snow albedo; w: age scale tau (days)
    float4 alb_aged;        // rgb: albedo at F_age = 1; w: noise normalisation 1 / RMS
    float4 shape;           // x: threshold half width, y: shed share at full steepness, z: cos slope start, w: cos slope full
    float4 misc;            // x: SPAN px, y: region cell (m), z: global cell (m), w: number of octaves
    uint4 oct[MAX_OCT];     // per octave: (seed s.xyz, w)
    uint4 off[MAX_OCT];     // per octave: (offset xyz, amplitude as float bits)
    float4 relief;          // x: relief amplitude a at 1 m (m), y: exponent H, z: coarsest octave w used, w: interception days
    int4 relief_off;        // xyz: lattice offset of the relief noise (2^-8 m units)
    float4 egrid;           // grass.emergent: x 1 on, y cell (m), z cells per side, w tail length over height (TAIL_K)
    float4 e_anchor;        // xyz: grass's anchor minus camera (ECEF, m); w: tail cap (m)
    float4 e_basis_e;       // xyz: anchor east (ECEF); w: tail peak depth over height
    float4 e_basis_n;       // xyz: anchor north (ECEF); w: mound depth over height
    float4 wind;            // xy: storm drift wind 1, downwind (east, north); z: its share; w: wind 2's share
    float4 wind2;           // xy: storm drift wind 2, downwind (east, north); z, w: drift fade distances (m)
    float4 drift;           // drift map: x cells per side, y cell (m), z number of grid offsets
    float4 sparkle;         // x: facets per m^2 (0 off), y: facet roughness alpha (GGX), z: Fresnel F0, w: half-vector bin (rad)
    float4 sparkle2;        // x: 1 applies light.sun_vis
};

[[vk::binding(0, 0)]] ConstantBuffer<SnowFrame> F;
[[vk::binding(1, 0)]] Texture2D<float> vis_depth;    // reversed Z, 0 = nothing drawn
[[vk::binding(2, 0)]] Texture2D<float4> region_tex;  // R f_ground, G 1 - k canopy, B sqrt(d / 4 m) (unused here), A age (quarter days / 255)
[[vk::binding(3, 0)]] Texture2D<float> global_tex;   // IMS snow share
[[vk::binding(4, 0)]] SamplerState lin;
[[vk::binding(5, 0)]] [[vk::image_format("rgba16f")]] WTexture2D<float4> out_snow;
// snow_ice.ground (ADR 0038): r ground cover before canopy hiding, g snow albedo (green),
// b depth / 4 m, a fresh-interception share for crowns. Albedo inputs, no lighting.
[[vk::binding(6, 0)]] [[vk::image_format("rgba16f")]] WTexture2D<float4> out_ground;
// grass.emergent (ADR 0038 amendment 1; layers/grass/src/lib.rs EMERGENT): the tallest
// emergent tuft per cell, packed (height 2 mm) << 22 | (radius 1 cm) << 16 | (x 1/256) << 8 | y.
[[vk::binding(7, 0)]] StructuredBuffer<uint> emergent;

[[vk::binding(8, 0)]] [[vk::image_format("rgba16f")]] WTexture2D<float4> drift_out; // r: height (rgba16f: filterable, write-only storage is core)
[[vk::binding(9, 0)]] Texture2D<float4> drift_map;         // snow surface height (m) over the drift grid
[[vk::binding(10, 0)]] StructuredBuffer<int2> drift_offs;  // emergent cells that can reach a point (src/pass.rs drift_offsets)
[[vk::binding(11, 0)]] Texture2D<float> sun_vis_tex;       // light.sun_vis

// Giles 2010 single-precision erfinv approximation.
float erfinv_approx(float x)
{
    float w = -log(max((1.0 - x) * (1.0 + x), 1e-12));
    float p;
    if (w < 5.0)
    {
        w = w - 2.5;
        p = 2.81022636e-08;
        p = 3.43273939e-07 + p * w;
        p = -3.5233877e-06 + p * w;
        p = -4.39150654e-06 + p * w;
        p = 0.00021858087 + p * w;
        p = -0.00125372503 + p * w;
        p = -0.00417768164 + p * w;
        p = 0.246640727 + p * w;
        p = 1.50140941 + p * w;
    }
    else
    {
        w = sqrt(w) - 3.0;
        p = -0.000200214257;
        p = 0.000100950558 + p * w;
        p = 0.00134934322 + p * w;
        p = -0.00367342844 + p * w;
        p = 0.00573950773 + p * w;
        p = -0.0076224613 + p * w;
        p = 0.00943887047 + p * w;
        p = 1.00167406 + p * w;
        p = 2.83297682 + p * w;
    }
    return p * x;
}

// Poisson draw with mean lam from a uniform u (inverse CDF below 12, normal above).
// No break or continue in loops (they hung the L40S, docs/STATUS.md).
float poisson_inv(float lam, float u)
{
    if (lam > 12.0)
    {
        // Box-Muller would need two uniforms; the probit of u is enough here
        float z = sqrt(2.0) * erfinv_approx(2.0 * u - 1.0);
        return max(round(lam + sqrt(lam) * z), 0.0);
    }
    float p = exp(-lam), c = p, k = 0.0;
    for (uint i = 1u; i < 40u; i++)
    {
        if (c < u)
        {
            p *= lam / float(i);
            c += p;
            k += 1.0;
        }
    }
    return k;
}


// Glint factor k / lambda for a planet-fixed lattice cell of 2^lvl units (2^-8 m) and a
// half-vector bin: k facets of the cell reflect the sun to the eye, lambda expected. Mean 1.
float glint_ratio(int3 lp, uint lvl, int3 hb, float pdir)
{
    float c = exp2(float(lvl)) / 256.0;               // cell edge (m)
    float lam = max(F.sparkle.x * c * c * pdir, 1e-9); // expected facets in the bin
    int3 cell = lp >> int(lvl);
    uint3 h = pcg3d(uint3(cell) ^ pcg3d(uint3(hb) + uint3(lvl * 0x9e3779b9u, 0x85ebca6bu, 0xc2b2ae35u)));
    float u = (float(h.x >> 8u) + 0.5) / 16777216.0;
    return poisson_inv(lam, u) / lam;
}

// Snow surface height (m) at anchor-local x from the emergent tufts that can reach it: per
// tuft a mound round its base and, per storm wind, a tail downwind that rises to its peak at a
// third of its length and tapers (the fence-drift profile shape), widening downwind. Summed
// (drifts merge) and soft-capped.
float drift_height(float2 x)
{
    float cell = F.egrid.y;
    float N = F.egrid.z;
    int2 c0 = int2(floor(x / cell + 0.5 * N));
    float sum = 0.0;
    uint n = uint(F.drift.z);
    for (uint i = 0u; i < n; i++)
    {
        int2 c = c0 + drift_offs[i];
        if (all(c >= 0) && all(c < int(N)))
        {
            uint key = emergent[uint(c.y) * uint(N) + uint(c.x)];
            if (key != 0u)
            {
                float h_e = float(key >> 22u) * 0.002;
                float rb = float((key >> 16u) & 63u) * 0.01;
                float2 tc = (float2(c) + float2(float((key >> 8u) & 255u), float(key & 255u)) / 256.0 - 0.5 * N) * cell;
                float2 d = x - tc;
                float sm = 0.5 * rb + 0.05;
                sum += F.e_basis_n.w * h_e * exp(-dot(d, d) / (2.0 * sm * sm));
                float L = min(F.egrid.w * h_e, F.e_anchor.w);
                for (uint m = 0u; m < 2u; m++)
                {
                    float share = m == 0u ? F.wind.z : F.wind.w;
                    float2 w = m == 0u ? F.wind.xy : F.wind2.xy;
                    float along = dot(d, w), across = dot(d, float2(-w.y, w.x));
                    if (share > 0.0 && along > 0.0 && along < L)
                    {
                        float t = along / L;
                        float sw = 0.5 * rb + 0.05 * along;
                        sum += F.e_basis_e.w * h_e * share * 6.75 * t * (1.0 - t) * (1.0 - t) * exp(-across * across / (2.0 * sw * sw));
                    }
                }
            }
        }
    }
    return 0.3 * (1.0 - exp(-sum / 0.3));
}

// Bakes the drift height map once per grass anchor (src/pass.rs): DRIFT_N^2 cells of
// DRIFT_CELL_M centred on the anchor.
[shader("compute")]
[numthreads(8, 8, 1)]
void drift_bake_cs(uint3 id : SV_DispatchThreadID)
{
    uint dn = uint(F.drift.x);
    if (any(id.xy >= uint2(dn, dn)))
        return;
    float2 x = (float2(id.xy) + 0.5 - 0.5 * float(dn)) * F.drift.y;
    drift_out.Store(id.xy, float4(drift_height(x), 0.0, 0.0, 0.0));
}

float3 rel_at(int2 px, uint2 size)
{
    float d = vis_depth.Load(int3(clamp(px, int2(0, 0), int2(size) - 1), 0));
    float2 ndc = float2((float(px.x) + 0.5) / float(size.x) * 2.0 - 1.0, 1.0 - (float(px.y) + 0.5) / float(size.y) * 2.0);
    float4 wp = mul(F.inv_view_proj, float4(ndc, max(d, 1e-30), 1.0));
    return wp.xyz / wp.w;
}

// One-sided difference toward the neighbour nearer in distance (no smearing across
// silhouettes).
float3 diff_axis(float3 p, float3 a, float3 b)
{
    float3 da = a - p, db = p - b;
    return (dot(da, da) < dot(db, db)) ? da : db;
}

// Logistic approximation of the normal CDF (max error 0.0095).
float phi(float z) { return 0.5 + 0.5 * tanh(0.851 * z); }

[numthreads(8, 8, 1)]
void snow_main(uint3 id : SV_DispatchThreadID)
{
    uint2 size;
    vis_depth.GetDimensions(size.x, size.y);
    if (any(id.xy >= size))
        return;
    int2 px = int2(id.xy);
    float depth = vis_depth.Load(int3(px, 0));
    if (depth <= 0.0)
    {
        out_snow.Store(id.xy, float4(0.0, 0.0, 0.0, 0.0));
        out_ground.Store(id.xy, float4(0.0, 0.0, 0.0, 0.0));
        return;
    }
    float3 p = rel_at(px, size);
    int k = int(F.misc.x);
    float3 dx = diff_axis(p, rel_at(px + int2(k, 0), size), rel_at(px - int2(k, 0), size));
    float3 dy = diff_axis(p, rel_at(px + int2(0, k), size), rel_at(px - int2(0, k), size));
    float3 n = cross(dx, dy);
    float nl = length(n);
    n = nl > 0.0 ? n / nl : float3(0.0, 0.0, 0.0);
    if (dot(n, p) > 0.0)
        n = -n;

    // Geodetic latitude of the point (exact on the ellipsoid; arc-seconds off at km heights).
    float3 a = F.camera.xyz + p;
    float lon = atan2(a.y, a.x);
    float lat = atan2(a.z, (1.0 - E2) * length(a.xy));
    float3 up = float3(cos(lat) * cos(lon), cos(lat) * sin(lon), sin(lat));
    float latd = lat / RAD, lond = lon / RAD;
    float dist = length(p);
    float foot = max(dist * F.camera.w, 1e-3);

    // Measured field at the footprint's mip.
    float g = 0.0;
    if (latd > F.global_.w)
    {
        float2 uv = float2((lond - F.global_.y) * F.global_.z / 7200.0, (F.global_.x - latd) * F.global_.z / 1800.0);
        g = global_tex.SampleLevel(lin, uv, max(log2(foot / F.misc.z), 0.0));
    }
    float f_ground = g;
    float vis = 1.0;
    float age = 12.0; // outside the region: no age data, a week and a half
    float depth4 = 0.0; // depth / 4 m (region only; outside it, unknown: 0)
    float edge = min(min(latd - F.region_size.z, F.region.x - latd), min(lond - F.region.y, F.region_size.w - lond));
    if (edge > 0.0)
    {
        float2 uv = float2((lond - F.region.y) * F.region.z / F.region_size.x, (F.region.x - latd) * F.region.z / F.region_size.y);
        float4 r = region_tex.SampleLevel(lin, uv, max(log2(foot / F.misc.y), 0.0));
        float wb = saturate(edge / F.region.w);
        f_ground = lerp(g, r.x, wb);
        vis = lerp(1.0, r.y, wb);
        age = r.w < 0.999 ? r.w * 255.0 * 0.25 : 12.0;
        depth4 = r.z * r.z * wb; // B = sqrt(d / 4 m)
    }

    // Planet-fixed lattice point of the pixel (2^-8 m units).
    float3 u = p * 256.0 + F.cam_frac.xyz;
    float3 ui = floor(u);
    LatticePoint3 lp;
    lp.p = F.cam_units.xyz + int3(ui);
    lp.sub = u - ui;

    // Snow surface micro-relief (snow-ice-0002): drift undulations, wind ripples and
    // sastrugi as a height field h = sum a(lambda) gnoise3, wavelengths RELIEF_W (0.25 to
    // 16 m), a = RELIEF_A lambda^RELIEF_H m; the shading normal tilts by its tangential
    // gradient. Octaves fade out from 4 to 2 footprints per wavelength (ADR 0010), so the
    // relief never aliases; the lattice is offset from the cover noise's (decorrelated).
    float3 n_snow = n;
    if (F.cam_frac.w > 0.5 && F.relief.x > 0.0)
    {
        LatticePoint3 lr = lp;
        lr.p += int3(F.relief_off.xyz);
        float3 grad = float3(0.0, 0.0, 0.0);
        uint no = uint(F.misc.w);
        for (uint o = 0u; o < no; o++)
        {
            uint w = F.oct[o].w;
            float lambda = exp2(float(w) - 8.0);
            float m = saturate((lambda / foot - 2.0) * 0.5);
            if (w <= uint(F.relief.z) && m > 0.0)
            {
                OctaveSeed3 os;
                os.s = F.oct[o].xyz;
                os.off = F.off[o].xyz;
                float4 g = gnoise3(lr, w, os);
                grad += (F.relief.x * pow(lambda, F.relief.y) * m / lambda) * g.yzw;
            }
        }
        grad -= dot(grad, up) * up;
        n_snow = normalize(n - grad);
    }
    // Mounds and drift tails behind emergent grass tufts (ADR 0038 amendment 1): the baked
    // height map, central differences one cell apart, faded with distance like the drawn tufts.
    if (F.egrid.x > 0.5 && f_ground > 0.0)
    {
        float3 q = p - F.e_anchor.xyz;
        float2 x = float2(dot(q, F.e_basis_e.xyz), dot(q, F.e_basis_n.xyz));
        float dn = F.drift.x, dc = F.drift.y;
        float2 uv = x / (dn * dc) + 0.5;
        float fade = 1.0 - smoothstep(F.wind2.z, F.wind2.w, dist);
        if (all(uv > 2.0 / dn) && all(uv < 1.0 - 2.0 / dn) && fade > 0.0)
        {
            float2 du = float2(1.0 / dn, 0.0);
            float ge = (drift_map.SampleLevel(lin, uv + du.xy, 0.0).r - drift_map.SampleLevel(lin, uv - du.xy, 0.0).r) / (2.0 * dc);
            float gn = (drift_map.SampleLevel(lin, uv + du.yx, 0.0).r - drift_map.SampleLevel(lin, uv - du.yx, 0.0).r) / (2.0 * dc);
            float3 g3 = (ge * F.e_basis_e.xyz + gn * F.e_basis_n.xyz) * fade;
            g3 -= dot(g3, up) * up;
            n_snow = normalize(n_snow - g3);
        }
    }

    // Sub-data cover (planet-fixed noise, band-limited by the footprint).
    // Shedding (snow-ice-0002): steep ground keeps only part of the cell's cover, at any F
    // (before, a fully covered cell stayed white on cliffs): the expected cover is
    // f_ground (1 - SHED steep), and the noise threshold below distributes it.
    float steep = saturate((F.shape.z - dot(n, up)) / (F.shape.z - F.shape.w));
    float f_eff = f_ground * (1.0 - F.shape.y * steep);
    float s = f_eff;
    if (F.cam_frac.w > 0.5 && f_eff > 0.0 && f_eff < 1.0)
    {
        // Octaves are ordered coarse to fine (src/lib.rs). The threshold in z for this F is
        // zf = phi^-1(F) - shed; once the octaves left cannot move z across it by more than
        // EARLY_SIGMA of their spread, the pixel is decided and the rest is skipped (tail
        // probability 5e-4 per pixel; the CPU twin evaluates every octave).
        uint no = uint(F.misc.w);
        float var_all = 0.0, var_kept = 0.0;
        for (uint o = 0u; o < no; o++)
        {
            float amp = asfloat(F.off[o].w);
            float m = saturate((exp2(float(F.oct[o].w) - 8.0) / foot - 2.0) * 0.5);
            var_all += amp * amp;
            var_kept += amp * amp * m * m;
        }
        float keep = sqrt(var_kept / max(var_all, 1e-12));
        if (keep > 1e-3)
        {
            float fc = clamp(f_eff, 0.001, 0.999);
            float zf = atanh(2.0 * fc - 1.0) / 0.851; // in normalized units
            float scale = F.alb_aged.w / sqrt(var_kept);                  // raw z -> normalized
            // No `continue` or `break` in loops: they hung the L40S (docs/STATUS.md).
            float z = 0.0, var_left = var_kept;
            bool open = true;
            for (uint o = 0u; o < no; o++)
            {
                float amp = asfloat(F.off[o].w);
                uint w = F.oct[o].w;
                float m = saturate((exp2(float(w) - 8.0) / foot - 2.0) * 0.5);
                if (open && m > 0.0)
                {
                    OctaveSeed3 os;
                    os.s = F.oct[o].xyz;
                    os.off = F.off[o].xyz;
                    z += amp * m * gnoise3(lp, w, os).x;
                    var_left -= amp * amp * m * m;
                    open = abs(z * scale - zf) <= EARLY_SIGMA * sqrt(max(var_left, 0.0) / var_kept) + 0.2;
                }
            }
            float t = phi(z * scale);
            float fine = smoothstep(t - F.shape.x, t + F.shape.x, f_eff);
            s = lerp(f_eff, fine, keep);
        }
    }
    float s_ground = s;
    s *= vis;

    float fa = age / (age + F.alb_fresh.w);
    float3 alb = lerp(F.alb_fresh.rgb, F.alb_aged.rgb, fa);
    float3 L = F.sun_w.rgb * max(dot(n_snow, F.sun.xyz), 0.0) + F.sky_w.rgb * (0.6 + 0.4 * dot(n_snow, up));
    float3 rad = alb * L;
    // Sparkle: ice facets that mirror the sun to the eye. A GGX lobe of facet normals round
    // the snow normal gives the mean specular; a pixel sees k ~ Poisson(lambda) facets of its
    // planet-fixed cell (cell at the footprint scale, two levels blended) in the half-vector
    // bin, so radiance = lobe x k / lambda: the mean is the smooth lobe at every distance
    // (ADR 0010), the variance is the glints. No glints in shadow (light.sun_vis).
    float nl = dot(n_snow, F.sun.xyz);
    if (F.sparkle.x > 0.0 && nl > 0.0 && s > 0.0)
    {
        float3 v = -p / dist;
        float nv = max(dot(n_snow, v), 1e-3);
        float3 hv = normalize(F.sun.xyz + v);
        float nh = saturate(dot(n_snow, hv));
        float a2 = F.sparkle.y * F.sparkle.y;
        float dd = nh * nh * (a2 - 1.0) + 1.0;
        float D = a2 / (PI_F * dd * dd);
        float vh = saturate(dot(v, hv));
        float Fr = F.sparkle.z + (1.0 - F.sparkle.z) * pow(1.0 - vh, 5.0);
        // Smith-GGX separable masking
        float gl = 2.0 * nl / (nl + sqrt(a2 + (1.0 - a2) * nl * nl));
        float gv = 2.0 * nv / (nv + sqrt(a2 + (1.0 - a2) * nv * nv));
        float fs = Fr * D * gl * gv / (4.0 * nl * nv);
        // P(a facet's normal is in the bin) = D (n.h) x bin solid angle
        float bin = F.sparkle.w;
        float pdir = D * nh * bin * bin;
        int3 hb = int3(floor(hv / bin));
        float lf = log2(max(foot * 256.0, 1.0)); // cell edge 2^lf units = the footprint
        uint l0 = uint(floor(lf));
        float g = lerp(glint_ratio(lp.p, l0, hb, pdir), glint_ratio(lp.p, l0 + 1u, hb, pdir), lf - float(l0));
        float sv = F.sparkle2.x > 0.5 ? saturate(sun_vis_tex.Load(int3(px, 0))) : 1.0;
        // terrain's weights are irradiance / pi: the BRDF fs times pi n.l
        rad += F.sun_w.rgb * (PI_F * fs * nl * g * sv);
    }
    out_snow.Store(id.xy, float4(s * rad, s));
    // Interception: crowns hold new snow for about 2 days after a snowfall of at least 3 mm
    // SWE (the field's age resets there), unloading linearly (Hedstrom and Pomeroy 1998:
    // most intercepted snow unloads or sublimates within days). No temperature yet.
    float load = saturate(1.0 - age / F.relief.w);
    out_ground.Store(id.xy, float4(s_ground, alb.g, depth4, load * float(s_ground > 0.0)));
}
