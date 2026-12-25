// Include-only. Cloud density, texture backend (clouds-0006): the same function as
// clouds.slang (storage-buffer parity reference) and src/density.rs, with the noise volume
// and the global snapshot in hardware-filtered textures (src/field.rs builds them):
//   1 cl_noise    128^3 Rgba8Unorm, the 4 noise channels, trilinear, repeat
//   3 cl_columns  1440 x 721 x 8 Rgba16Float array, every snapshot node, bilinear,
//                 longitude repeats, latitude clamps. Slices: per layer l, 2l = (cover_lod0,
//                 cover, offset1, offset2), 2l + 1 = (base, top, water path, ice); 6 = (wind
//                 u, v of layers 0 and 1); 7 = (wind u, v of layer 2, land, regional front weight or upslope DEM)
//   4 cl_noise_sampler, 5 cl_column_sampler
// Filtering weights have 8 bits of sub-texel precision on current GPUs (1/256 of a
// 28 km cell, 25 m texel of the finest octave); the CPU parity of this backend is
// measured by `clouds_bench parity`.
//
// For the ray marcher the snapshot lookup is split from the per-sample work: a column
// (`cl_column`, 8 fetches plus the geodetic conversion) is reused for many samples
// (`cl_density_col`).

#define CL_PARAMS_UNIFORM
#include "clouds_common.slang"

[[vk::binding(1, CLOUDS_SET)]] Texture3D<float4> cl_noise;
[[vk::binding(3, CLOUDS_SET)]] Texture2DArray<float4> cl_columns;
[[vk::binding(4, CLOUDS_SET)]] SamplerState cl_noise_sampler;
[[vk::binding(5, CLOUDS_SET)]] SamplerState cl_column_sampler;
// ADR 0098: 128^3 Rgba8Unorm cellular puffs, 8 / 16 / 32 cells per period in r, g, b
[[vk::binding(37, CLOUDS_SET)]] Texture3D<float4> cl_puffs;

static const float CL_NLON = 1440.0;
static const float CL_NLAT = 721.0;

// Trilinear sample of channel ch at y (periods, wraps), decoded to zero-mean noise.
float cl_sample(uint ch, float3 y)
{
    float4 t = cl_noise.SampleLevel(cl_noise_sampler, y, 0.0);
    float v = ch == 0u ? t.x : (ch == 1u ? t.y : (ch == 2u ? t.z : t.w));
    return (v * 255.0 - cl_pf(23u + ch)) / CL_Q_SCALE;
}

// Three cellular octaves at y (0 to 1 each).
float3 cl_puff_tap(float3 y) { return cl_puffs.SampleLevel(cl_noise_sampler, y, 0.0).xyz; }

// Height (km) of the terrain below o over its surroundings (orography.rs).
[[vk::binding(38, CLOUDS_SET)]] Texture2D<float> cl_orography;
float cl_ridge(float3 o)
{
    float3 p = cl_pf3(0u) + o;
    if (dot(p, float3(-0.277857164, -0.705381505, 0.652098404)) <= 0.0) return 0.0;
    float2 m = float2(dot(p, float3(0.930417568, -0.366501227, 0.000000000)), dot(p, float3(0.238994865, 0.606723811, 0.758134336)) + 21138.907);
    return cl_orography.SampleLevel(cl_column_sampler, clamp(m / 1024000.0 + 0.5, 0.0005, 0.9995), 0.0);
}

// ADR 0183: simulated cumulus. R8 atlas, clouds along x, ages along y, 64 x 64 x 48 voxels each,
// square root of cloud water. Behind cl_tables' last quantile table, 4 floats per cloud: radius,
// height, water scale (g/m3 at 1), life (s). Parameter 13: number of clouds, 14: voxel (m).
[[vk::binding(39, CLOUDS_SET)]] Texture3D<float> cl_water;
static const uint CL_TABLE_LIB = 8u + 7u * 1024u;
static const float CL_LIB_N = 4096.0;     // cells along a cube face
static const float CL_LIB_AGES = 8.0;

static const float CL_LIB_SKIN = 0.14;    // edge of the visible cloud in sqrt water

uint3 cl_pcg(uint3 v)
{
    v = v * 1664525u + 1013904223u;
    v.x += v.y * v.z; v.y += v.z * v.x; v.z += v.x * v.y;
    v ^= v >> 16u;
    v.x += v.y * v.z; v.y += v.z * v.x; v.z += v.x * v.y;
    return v;
}
float3 cl_unit(uint3 h) { return float3(h >> 8u) / 16777216.0; }

// hz: height over the shared base. dcov: offset from the anchor on the coverage sphere, in the
// moving air. air: the same point's own offset, for the fine puffs.
float cl_library_sigma(ClLayer L, uint l, float hz, float3 dcov, float3 air, float fp)
{
    if (hz <= 0.0 || hz > 2900.0 || L.cc <= 0.0) return 0.0;
    // Cube face and equal-angle cell of the air column.
    float3 a = cl_pf3(0u);
    float3 p = a * (CL_R_COV / length(a)) + dcov;
    float3 m = abs(p);
    uint face;
    float2 g;
    float3 au, av, an;
    if (m.x >= m.y && m.x >= m.z) { face = p.x > 0.0 ? 0u : 1u; g = p.yz / m.x; au = float3(0, 1, 0); av = float3(0, 0, 1); an = float3(sign(p.x), 0, 0); }
    else if (m.y >= m.z) { face = p.y > 0.0 ? 2u : 3u; g = p.xz / m.y; au = float3(1, 0, 0); av = float3(0, 0, 1); an = float3(0, sign(p.y), 0); }
    else { face = p.z > 0.0 ? 4u : 5u; g = p.xy / m.z; au = float3(1, 0, 0); av = float3(0, 1, 0); an = float3(0, 0, sign(p.z)); }
    static const float ANG = 1.57079632679 / CL_LIB_N;
    float2 s = atan(g) / ANG + 0.5 * CL_LIB_N;
    int2 c0 = int2(floor(s));
    // Tangents (m per cell) of the cell axes, in 3D for the coverage lookup and in a flat frame.
    float2 g1 = 1.0 + g * g;
    float d2 = 1.0 + dot(g, g);
    float inv = rsqrt(d2);
    float3 u0 = (an + au * g.x + av * g.y) * inv;
    float scale = CL_R_COV * ANG * inv;
    float3 ta = (au - u0 * (g.x * inv)) * (scale * g1.x);
    float3 tb = (av - u0 * (g.y * inv)) * (scale * g1.y);
    float la = length(ta);
    float3 ea = ta / la;
    float3 eb = cross(u0, ea);
    float2 fb = float2(dot(tb, ea), dot(tb, eb));
    float thr = L.cc >= 1.0 ? -1e9 : cl_quantile(CL_TABLE_INV_CU, 1.0 - L.cc) + L.off.y;
    uint oct = CL_OCT + l * 4u * CL_OCT_WORDS;
    // No cloud within reach (2 km) can be alive where the broad field is far below its threshold.
    if (cl_octave(oct, dcov) + cl_octave(oct + CL_OCT_WORDS, dcov) - thr < -0.6) return 0.0;
    float thick = L.z1 - L.z0;
    uint count = uint(cl_pf(13u));
    float voxel = cl_pf(14u);
    float water = 0.0;
    float rise = 1000.0;
    for (int k = 0; k < 9; k++)
    {
        int2 c = c0 + int2(k % 3 - 1, k / 3 - 1);
        uint3 id = uint3(uint(c.x) + 8192u * uint(c.y), face + 8u * l, 183u);
        float3 h0 = cl_unit(cl_pcg(id));
        float2 cell = s - (float2(c) + h0.xy);
        float2 x = float2(la * cell.x, 0.0) + fb * cell.y;
        bool inside = all(c > 0) && all(c < int(CL_LIB_N) - 1);
        if (inside && dot(x, x) < 1900.0 * 1900.0)
        {
            float t = cl_pf(15u) / cl_tables[CL_TABLE_LIB + 3u] + h0.z;
            float gen = floor(t);
            float age = t - gen;
            uint3 r1 = cl_pcg(uint3(id.x, id.y, 1000u + uint(int(gen))));
            float3 h1 = cl_unit(r1);
            float3 h2 = cl_unit(cl_pcg(r1));
            uint n = min(uint(h1.x * float(count)), count - 1u);
            float4 meta = float4(cl_tables[CL_TABLE_LIB + 4u * n], cl_tables[CL_TABLE_LIB + 4u * n + 1u], cl_tables[CL_TABLE_LIB + 4u * n + 2u], 0.0);
            float size = 0.8 + 0.4 * h1.y;
            float tall = size * min(1.0, 0.92 * thick / (meta.y * size));
            if (dot(x, x) < meta.x * meta.x * size * size && hz < meta.y * tall)
            {
                // Is there convection at the cloud's own place?
                float3 at = dcov - ta * cell.x - tb * cell.y;
                float body = cl_octave(oct, at) + cl_octave(oct + CL_OCT_WORDS, at) - thr;
                float live = min(1.6 * cl_smoothstep(-0.12, 0.2, body) - h2.x, 6.0 * min(age, 1.0 - age));
                if (live > 0.0)
                {
                    float si, co;
                    sincos(6.28318530718 * h1.z, si, co);
                    float2 y = float2(co * x.x - si * x.y, si * x.x + co * x.y) / (size * voxel);
                    if (h2.y < 0.5) y.x = -y.x;
                    // Below 150 m the section there goes straight down to the one condensation level.
                    float z = hz / (tall * voxel);
                    float f = age * (CL_LIB_AGES - 1.0);
                    float f0 = min(floor(f), CL_LIB_AGES - 2.0);
                    float3 uvw = float3((y.x + 32.0 + 64.0 * float(n)) / (64.0 * float(count)), (y.y + 32.0 + 64.0 * f0) / (64.0 * CL_LIB_AGES), clamp(z, 3.0, 47.5) / 48.0);
                    float v = lerp(cl_water.SampleLevel(cl_column_sampler, uvw, 0.0), cl_water.SampleLevel(cl_column_sampler, uvw + float3(0.0, 1.0 / CL_LIB_AGES, 0.0), 0.0), f - f0);
                    // A young, old or barely fed cloud is smaller, not paler.
                    v = max(v - 0.9 * (1.0 - cl_smoothstep(0.0, 0.4, live)), 0.0);
                    water += v * v * meta.z;
                    rise = min(rise, 0.7 * meta.y * tall);
                }
            }
        }
    }
    if (water <= 0.0) return 0.0;
    float v = sqrt(water / 2.0);
    // Below the solver's own detail: round puffs push the skin, only where there is a skin.
    float skin = cl_smoothstep(0.0, 0.12, v) * (1.0 - cl_smoothstep(0.35, 0.75, v)) * cl_smoothstep(50.0, 400.0, hz);
    if (skin > 0.0) v += skin * cl_puff_fine(l, air, fp) / 420.0;
    v *= cl_smoothstep(-20.0, 60.0, hz);
    if (v <= CL_LIB_SKIN) return 0.0;
    cl_rise = saturate(hz / max(rise, 350.0));
    return L.sig1 * (2.0 * v * v / 0.6) * cl_smoothstep(CL_LIB_SKIN, CL_LIB_SKIN + 0.10, v);
}

struct CloudCol
{
    ClLayer L[3];
    float land;
    float front;
};

// Snapshot column at the point at offset o from the anchor (bilinear on the 0.25 deg grid).
CloudCol cl_column(float3 o)
{
    float2 ll = cl_lat_lon(o);
    float lat = ll.x;
    float lon = ll.y;
    float lon_deg = degrees(lon);
    if (lon_deg < 0.0) lon_deg += 360.0;
    float2 uv = float2((lon_deg / 0.25 + 0.5) / CL_NLON, ((90.0 - degrees(lat)) / 0.25 + 0.5) / CL_NLAT);
    float4 s[8];
    [ForceUnroll]
    for (uint k = 0u; k < 8u; k++)
        s[k] = cl_columns.SampleLevel(cl_column_sampler, float3(uv, float(k)), 0.0);
    float sl = sin(lat), cl = cos(lat), so = sin(lon), co = cos(lon);
    float3 e = float3(-so, co, 0.0);
    float3 nn = float3(-sl * co, -sl * so, cl);
    float dt = cl_pf(15u);
    CloudCol c;
    c.land = s[7].z;
    bool regional = cl_pf(29u) != 0.0 && cl_pf(31u) == 0.0;
    c.front = regional ? s[7].w : 0.0;
    float deck = regional ? lerp(1.0, cl_pf(28u), c.front) : cl_pf(28u);
    float r_liq = lerp(cl_pf(21u), cl_pf(20u), c.land);
    float r_ice = cl_pf(22u);
    float3 wind_below = 0.0;
    float2 wind[3] = { s[6].xy, s[6].zw, s[7].xy };
    [ForceUnroll]
    for (uint l = 0u; l < 3u; l++)
    {
        float4 a = s[2u * l];
        float4 b = s[2u * l + 1u];
        // Keep the same wind and noise phase as the deck builds or clears.
        a.xy *= deck;
        b.z *= deck;
        float v[10] = { a.x, a.y, a.z, a.w, b.x, b.y, b.z, b.w, wind[l].x, wind[l].y };
        c.L[l] = cl_layer_from_fields(v, r_liq, r_ice, e, nn, dt, l, c.land, wind_below);
    }
    cl_deck_shear(c.L[0], c.L[1]);
    return c;
}

// Extinction at offset o with a column fetched near it. `icef`: extinction-weighted ice
// fraction; `hn`: normalized height in the layer that contributes most (0 where empty).
// Layer l of a column with constant indices only (clouds-0011: c.L[l] with a runtime l made
// every inlined copy of the column a spilled, zero-initialised local array).
ClLayer cl_col_layer(CloudCol c, uint l)
{
    if (l == 0u) return c.L[0];
    if (l == 1u) return c.L[1];
    return c.L[2];
}

// Terrain stays fixed while moisture and small billows cross the range.
// A synthetic warm inflow moistens, then dries during a 20 minute event.
float cl_upslope(ClLayer low, float3 o, float h, float fp, out float hn)
{
    hn = 0.0;
    float2 ll = degrees(cl_lat_lon(o));
    float2 tile = float2(ll.y - cl_pf(29u), cl_pf(30u) - ll.x);
    float margin = min(min(tile.x, tile.y), min(1.0 - tile.x, 1.0 - tile.y));
    if (margin <= 0.0) return 0.0;
    float2 metres = float2(111320.0 * cos(radians(ll.x)), -111320.0);
    float2 wind = float2(dot(low.d, cl_pf3(6u)), dot(low.d, cl_pf3(9u))) / max(cl_pf(15u), 0.01);
    float2 uv = 720.0 / float2(CL_NLON, CL_NLAT);
    float ground = cl_columns.SampleLevel(cl_column_sampler, float3(tile * uv, 7.0), 0.0).w;
    float2 upstream = clamp(tile - wind * 480.0 / metres, 0.001, 0.999);
    float before = cl_columns.SampleLevel(cl_column_sampler, float3(upstream * uv, 7.0), 0.0).w;
    // Mean vertical velocity over eight minutes. Air descending the lee
    // warms and loses the excess displacement over a shorter interval.
    float ascent = clamp((ground - before) / 480.0, -2.5, 2.5);
    float t = cl_pf(15u);
    float humid = smoothstep(0.0, 540.0, t) * (1.0 - smoothstep(780.0, 1200.0, t));
    // Adjacent parcels have different dew points. Carry the anomaly with
    // the flow, using the same filtered coverage field seen from above.
    float3 air = cl_dcov(o) - low.d;
    float moisture = cl_octave(CL_OCT, air) + cl_octave(CL_OCT + CL_OCT_WORDS, air)
                   + cl_octave(CL_OCT + 2u * CL_OCT_WORDS, air) * cl_weight(2000.0, fp);
    float depression = lerp(26.0, 8.0, humid) + humid * clamp(2.8 - 8.0 * moisture, -1.0, 9.0);
    float lcl = cl_pf(31u) + 125.0 * depression;
    float coarse;
    float billow = cl_billow(0u, o - low.d, fp, coarse);
    float top = ground + 280.0 + 265.0 * ascent + billow;
    float base = lcl - 0.36 * coarse;
    float depth = top - base;
    if (depth <= 0.0) return 0.0;
    hn = saturate((h - base) / depth);
    float edge = smoothstep(0.0, max(90.0, 2.0 * fp), min(h - base, top - h));
    return edge * smoothstep(0.0, 0.06, margin) * smoothstep(-0.45, 0.9, ascent)
         * smoothstep(0.0, 650.0, depth) * (0.004 + 0.021 * hn);
}

// Return precipitation extinction for the low layer, or an edge mask
// for the shelf and the leading ice shield.
float cl_front(ClLayer L, ClLayer shelf, uint l, float3 o, float h, float fp, float3 dcov)
{
    // Signed distance to the reference meridian. Only evaluated
    // inside the regional storm, so no longitude wrap or polar seam.
    float lon0 = radians(cl_pf(29u));
    float3 world = cl_pf3(0u) + o;
    float east = dot(world.xy, float2(-sin(lon0), cos(lon0)));
    // Sample the parent shelf at the source of the falling water.
    // In its moving frame the drops drift with the wind difference,
    // growing from zero at cloud base to the full shear below.
    float fall = saturate((L.z1 - h) / (L.z1 - L.z0));
    float3 air = dcov - L.d;
    if (l == 0u)
    {
        float seconds = (L.z1 - h) / 5.8;
        air = dcov - shelf.d + shelf.shear * (.5 * seconds * fall);
    }
    float center = east + 13.0 * cl_pf(15u);
    // Broader bends follow the shelf rather than the camera. Suppress
    // subpixel folds on long paths from space.
    float bend = cl_sample(0u, (world - shelf.d) / (16.0 * 56000.0));
    // Anchor the broad bend to the sounding latitude where the
    // initial front position is prescribed. Retain local folds there.
    float lat0 = radians(cl_pf(30u));
    float sl = sin(lat0), cl = cos(lat0);
    float3 north = float3(-cos(lon0) * sl, -sin(lon0) * sl, cl);
    float along = dot(world, north) + CL_A * CL_E2 * sl * cl * rsqrt(1.0 - CL_E2 * sl * sl);
    // Intermediate lobes share the shelf's travel. Keep the sounding
    // neighbourhood fixed and discard the shorter mode before it aliases.
    float flank = smoothstep(10000., 36000., abs(along));
    center += (26000. + 12000. * flank) * bend * smoothstep(0., 54000., abs(along));
    // Decoded noise is bounded by 128/106. Bound both fold octaves
    // and the intermediate lobe before sampling them. The shelf tilts
    // forward with height, while ice leads by several kilometres.
    float amp = 3700. + 3100. * flank;
    float lower = l == 0u ? -1800. : (l == 1u ? -3800. - .8 * (h - L.z0) : -15000.);
    float upper = l == 2u ? -3500. : 1600.;
    float range = 1.94 * amp;
    float lobeAmp = 14000. * flank * cl_weight(26000., fp);
    if (center < lower - range - 1.21 * lobeAmp) return 0.;
    if (l > 0u && center > upper + range + 1.21 * lobeAmp) return 1.;
    if (lobeAmp > 0.)
        center += lobeAmp * cl_sample(1u, (world - shelf.d) / (16.0 * 26000.0));
    float fold = cl_weight(8000., fp) * cl_octave(CL_OCT, air)
               + cl_weight(4000., fp) * cl_octave(CL_OCT + CL_OCT_WORDS, air);
    // Resolve detached wisps at the flanks without moving local onset.
    float inside = center + amp * fold;
    if (l == 0u)
    {
        if (inside < -1800.0 || shelf.sigma_l <= 0.0) return 0.0;
        uint source = CL_OCT + 4u * CL_OCT_WORDS;
        float cell = cl_octave(source, air) + cl_octave(source + CL_OCT_WORDS, air);
        float strand = cl_octave(source + 2u * CL_OCT_WORDS, air)
                     + cl_weight(1000.0, fp) * cl_octave(source + 3u * CL_OCT_WORDS, air);
        // Weak shafts evaporate aloft. Dense cores retain narrower
        // streamers down to the valley. Shadow rays use the same field.
        float core = smoothstep(-.16, .44, cell + strand);
        float edge = smoothstep(-1800., 1600., inside);
        float reach = lerp(.42, 1.05, core);
        float shaft = smoothstep(.0, .18, fall) * (1. - smoothstep(reach - .29, reach, fall));
        return edge * shaft * core * core * .00115 * cl_pf(28u);
    }
    float edge = l == 1u ? smoothstep(-3800.0, 1600.0, inside + 0.8 * (h - L.z0))
                         : smoothstep(-15000.0, -3500.0, inside);
    return edge;
}

float cl_front_share(CloudCol c, ClLayer L, uint l)
{
    // In a clear background every occupied column came from the
    // injected sounding, even halfway through the regional taper.
    float localCover = l == 0u ? .82 : (l == 1u ? .96 : .45);
    float deck = lerp(1.0, cl_pf(28u), c.front);
    return saturate(c.front * localCover * deck / max(L.cc, .0001));
}

// View, bake and shadow rays all resolve the same regional transition.
// Only the low layer in the taper needs both a cloud and a rain sample.
float cl_weather_sigma(CloudCol c, uint l, float h, float3 o, float3 dcov, float fp, out float ice)
{
    ClLayer L = cl_col_layer(c, l);
    ice = L.icef;
    if (h <= L.z0 || h >= L.z1 || L.sigma_l <= 0.0) return 0.0;
    float front = 1.0;
    if (c.front > 0.0)
    {
        front = cl_front(L, c.L[1], l, o, h, fp, dcov);
        if (c.front >= 1.0 && (l == 0u || front <= 0.0)) return front;
    }
    float sigma = cl_layer_sigma(L, l, h, o, dcov, fp, ice);
    if (c.front == 0.0) return sigma;
    float share = cl_front_share(c, L, l);
    if (l == 0u) return sigma * (1.0 - share) + c.front * front;
    return sigma * lerp(1.0, front, share);
}

float cl_density_col(CloudCol c, float3 o, float fp, out float icef, out float hn)
{
    icef = 0.0;
    hn = 0.0;
    cl_openness = 1.0;
    cl_rise = -1.0;
    float h = cl_height(o);
    // Most primary and sun probes cross just one layer. Keep a
    // single density call site, but skip empty leading and trailing layers.
    bool low = c.L[0].sigma_l > 0.0 && h > c.L[0].z0 && h < c.L[0].z1;
    bool mid = c.L[1].sigma_l > 0.0 && h > c.L[1].z0 && h < c.L[1].z1;
    bool high = c.L[2].sigma_l > 0.0 && h > c.L[2].z0 && h < c.L[2].z1;
    if (!(low || mid || high)) return 0.0;
    uint first = low ? 0u : (mid ? 1u : 2u);
    uint end = high ? 3u : (mid ? 2u : 1u);
    if (cl_pf(31u) != 0.0) return cl_upslope(c.L[0], o, h, fp, hn);
    float3 dcov_geom = cl_dcov(o);
    float sigma = 0.0;
    float ice_acc = 0.0;
    float best = 0.0;
    for (uint l = first; l < end; l++)
    {
        float icl;
        ClLayer L = cl_col_layer(c, l);
        float val = cl_weather_sigma(c, l, h, o, dcov_geom, fp, icl);
        sigma += val;
        ice_acc += val * icl;
        if (val > best)
        {
            best = val;
            hn = l < 2u && cl_rise >= 0.0 ? cl_rise : (h - L.z0) / (L.z1 - L.z0);
        }
    }
    icef = sigma > 0.0 ? ice_acc / sigma : 0.0;
    return sigma;
}

// Cloud density at offset o (metres, ECEF axes) from the anchor, footprint fp (metres).
CloudSample cloud_density(float3 o, float fp)
{
    CloudSample res;
    float hn;
    res.sigma_t = cl_density_col(cl_column(o), o, fp, res.ice_fraction, hn);
    return res;
}
