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
    float4 wind2;           // xy: storm drift wind 2, downwind (east, north)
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

// Snow surface height (m) and its gradient (east, north) from the emergent tufts near the
// anchor-local point x: per tuft a mound round its base and a tail downwind of it (one per
// storm wind), the highest wins (overlapping drifts merge). Footprint-faded (ADR 0010).
float3 drift_at(float2 x, float foot, float2 w, float share)
{
    float3 best = float3(0.0, 0.0, 0.0);
    float cell = F.egrid.y;
    float N = F.egrid.z;
    float2 pp = float2(-w.y, w.x);
    int kup = int(ceil(F.e_anchor.w / cell));
    for (int k = -1; k <= kup; k++)
    {
        for (int a = -1; a <= 1; a++)
        {
            float2 q = x - w * (float(k) * cell) + pp * (float(a) * cell);
            int2 c = int2(floor(q / cell + 0.5 * N));
            if (all(c >= 0) && all(c < int(N)))
            {
                uint key = emergent[uint(c.y) * uint(N) + uint(c.x)];
                if (key != 0u)
                {
                    float h_e = float(key >> 22u) * 0.002;
                    float rb = float((key >> 16u) & 63u) * 0.01;
                    float2 tc = (float2(c) + float2(float((key >> 8u) & 255u), float(key & 255u)) / 256.0 - 0.5 * N) * cell;
                    float2 d = x - tc;
                    // mound
                    float sm = 1.5 * rb + 0.03;
                    float km = saturate((2.0 * sm / foot - 2.0) * 0.5);
                    float hm = F.e_basis_n.w * h_e * exp(-dot(d, d) / (2.0 * sm * sm)) * km;
                    if (hm > best.x)
                        best = float3(hm, -hm * d / (sm * sm));
                    // tail: rises to its peak at a third of its length, then tapers (fence
                    // drift profile shape), widening downwind
                    float L = min(F.egrid.w * h_e, F.e_anchor.w);
                    float along = dot(d, w), across = dot(d, pp);
                    if (along > 0.0 && along < L)
                    {
                        float t = along / L;
                        float gt = 6.75 * t * (1.0 - t) * (1.0 - t);
                        float dg = 6.75 * (1.0 - t) * (1.0 - 3.0 * t) / L;
                        float sw = rb + 0.15 * along;
                        float kt = saturate((2.0 * sw / foot - 2.0) * 0.5);
                        float lat = exp(-across * across / (2.0 * sw * sw));
                        float amp = F.e_basis_e.w * h_e * share * kt;
                        float ht = amp * gt * lat;
                        if (ht > best.x)
                        {
                            float da = amp * lat * (dg + gt * across * across / (sw * sw * sw) * 0.15);
                            float dc = -ht * across / (sw * sw);
                            best = float3(ht, da * w + dc * pp);
                        }
                    }
                }
            }
        }
    }
    return best;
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
    // Mounds and drift tails behind emergent grass tufts (ADR 0038 amendment 1).
    if (F.egrid.x > 0.5 && f_ground > 0.0 && foot < 0.05)
    {
        float3 q = p - F.e_anchor.xyz;
        float2 x = float2(dot(q, F.e_basis_e.xyz), dot(q, F.e_basis_n.xyz));
        float3 d1 = F.wind.z > 0.0 ? drift_at(x, foot, F.wind.xy, F.wind.z) : float3(0.0, 0.0, 0.0);
        float3 d2 = F.wind.w > 0.0 ? drift_at(x, foot, F.wind2.xy, F.wind.w) : float3(0.0, 0.0, 0.0);
        float3 dr = d2.x > d1.x ? d2 : d1;
        if (dr.x > 0.0)
        {
            float3 g3 = dr.y * F.e_basis_e.xyz + dr.z * F.e_basis_n.xyz;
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
    out_snow.Store(id.xy, float4(s * alb * L, s));
    // Interception: crowns hold new snow for about 2 days after a snowfall of at least 3 mm
    // SWE (the field's age resets there), unloading linearly (Hedstrom and Pomeroy 1998:
    // most intercepted snow unloads or sublimates within days). No temperature yet.
    float load = saturate(1.0 - age / F.relief.w);
    out_ground.Store(id.xy, float4(s_ground, alb.g, depth4, load * float(s_ground > 0.0)));
}
