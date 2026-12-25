// shrubs-0002 / shrubs-0004: `shrubs.surface` (src/lib.rs for the method and sources).
//
// Per pixel of vis.depth:
//   1. position, a shading normal over SPAN px, the geodetic vertical, the cube-face key, the
//      pixel footprint;
//   2. ecology's community (thicket, mahogany, sage) and the cell's canopy share s from the
//      lidar cover grid (bilinear between level-18 cell centres), else ecology's strata;
//   3. patch membership: planet-fixed fBm (2 to 64 m) plus a terrain shift (concavity, aspect
//      within the cell), thresholded at the patch share s / c_in; octaves under the
//      footprint blend to the mean (ADR 0010);
//   4. crowns where they resolve: ray against the spheroid crowns of a jittered 3D lattice
//      (2 m), existence by hash against the patch probability at the crown; their shadows on
//      the ground by a second ray toward the sun;
//   5. the gap ground solved from terrain's albedo (rule 4) and the canopy at the measured
//      NEON reflectance; crowns carry a mean-1 shading texture so the patch tone is kept.
//   out.rgb = radiance in terrain shade units (light.sun_vis applied), out.a = weight.
//
// No `continue` or `break` in loops (they hung the L40S after naga, docs/STATUS.md).

#include "procgen.slang"
#define ECO_SET 1
#include "ecology.slang"
#include "rock_unmix.slang"
#include "stand.slang"
#include "lobe.slang"
#include "autumn.slang"
#include "../../wind/shaders/wind.slang"

static const uint MAX_OCT = 8u;
static const float2 ZONE_M = float2(2150.0, 2450.0); // src/lib.rs ZONE_M
static const float FLOOR_M = 1480.0;                 // src/lib.rs FLOOR_M
static const float ZONE_CLOSE = 0.8;                 // src/lib.rs ZONE_CLOSE
static const bool SAGE_ON = false;                   // src/lib.rs SAGE_ON
static const float SAGE_COVER = 0.16;                // src/lib.rs SAGE_COVER
static const float SAGE_OCC = 0.62;                  // src/lib.rs SAGE_OCC
static const float SAGE_H_M = 0.85;                  // src/lib.rs SAGE_H_M
static const float2 NEAR_FADE_M = float2(160.0, 110.0); // src/lib.rs NEAR_FADE_M
static const float2 SAGE_FADE_M = float2(90.0, 60.0);   // src/lib.rs SAGE_FADE_M
static const float2 SAGE_END_M = float2(120.0, 150.0);  // the steppe's sagebrush fades in over the same span
static const float OPEN_Y_MAX = 0.105;               // src/lib.rs OPEN_Y_MAX
static const float OPEN_STRAW = 0.55;                // src/lib.rs OPEN_STRAW
static const float3 SAGE_HUE = float3(0.112, 0.112, 0.080); // between whole crowns from above in summer (0.093, 0.078, 0.049, optics lane) and the leaves the near crowns show
static const float CROWN_LEVEL = 1.10;   // mean direct light of the drawn, lobed crowns over crown_shade_mean's, seen from above at the albedo's sun (Monte Carlo, README log)
static const uint STAND_LEVEL = 17u;     // src/lib.rs STAND_LEVEL
static const int STAND_HEIGHT_Q8 = 90;   // src/lib.rs STAND_HEIGHT_Q8
static const int WALK_MAX = 8;       // stations of the crown walk along a ray
static const float WALK_STEP = 2.4;  // their spacing in crown cells
static const float E2 = 0.00669437999014;
static const float A_WGS = 6378137.0;
static const float PI = 3.14159265;
static const uint FORM_STRIDE = 2u;            // src/lib.rs FORM_STRIDE
static const float COS_REF_SUN = 0.9397;       // albedo reference: June noon, sun zenith about 20 deg
static const float REF_DIRECT = 0.85;          // direct share of the reference irradiance

struct ShrubFrame
{
    float4x4 inv_view_proj; // camera-relative clip -> position
    float4 camera;          // xyz camera ECEF (f32), w radians per pixel
    int4 cam_units;         // camera ECEF in 2^-8 m units, integer part
    float4 cam_frac;        // xyz fractional units; w number of octaves
    float4 sun;             // xyz direction to the sun; w 1 applies light.sun_vis
    float4 sun_w;           // rgb terrain's direct weight S; w SPAN px
    float4 sky_w;           // rgb terrain's sky weight K; w light.sky_vis 0 off, 1 on, 2 with bounce
    uint4 grid;             // cover grid: face, ci0, cj0, ni
    uint4 grid2;            // x nj, y debug mode, z 1 canopy directional term
    float4 crown;           // x cell (m), y log2 cell in 2^-8 m units, z, w crown radius (px) fade-in
    uint4 crown_seed;
    float4 clump;           // x edge half width, y 1 / RMS of gnoise3, z thicket inside cover, w crown radius (cells) at z
    float4 topo;            // x concavity weight (per m), y aspect weight, z concavity spacing (m), w 1 = draw nothing (A/B)
    float4 limits;          // gap ratio min, max; cured share of the grass; free
    float4 rock;            // x 1 reads geology.rock, y snow depth, zw unused
    float4 plant_snow;
    float4 season;          // x day of year
    float4 rock_ends[9];
    uint4 oct[MAX_OCT];
    uint4 off[MAX_OCT];
    float4 shelter[18];
    float4 wind_field[WIND_ROWS]; // layers/wind
};

[[vk::binding(0, 0)]] ConstantBuffer<ShrubFrame> F;
[[vk::binding(1, 0)]] Texture2D<float> vis_depth;
[[vk::binding(2, 0)]] Texture2D<float4> surface_ldr;
[[vk::binding(3, 0)]] Texture2D<float> sun_vis;
[[vk::binding(4, 0)]] StructuredBuffer<float4> forms;
[[vk::binding(5, 0)]] [[vk::image_format("rgba16f")]] WTexture2D<float4> out_shrubs;
[[vk::binding(6, 0)]] Texture2D<float4> sky_vis;
[[vk::binding(7, 0)]] StructuredBuffer<uint> cover_grid;
[[vk::binding(9, 0)]] Texture2D<float4> grass_surface;
[[vk::binding(10, 0)]] Texture2D<float4> season_canopy; // season.canopy (ADR 0130): colour of the turned share, share still green (autumn_over)
[[vk::binding(11, 0)]] Texture2D<float4> season_ground; // season.ground: ground over its summer albedo; plant group and days since its turn
[[vk::binding(8, 0)]] Texture2D<float4> geology_rock;

#define WIND_GRID F.shelter
#include "../../weather/shaders/shelter.slang"
#undef WIND_GRID
#include "../../materials/shaders/include/veg_aggregate.slang"

// As the stand (lighting-gi-0010): factor on the sky terms from light.sky_vis.
float3 sky_factor(int2 px, float nu, float3 rho)
{
    if (F.sky_w.w < 0.5)
        return float3(1.0, 1.0, 1.0);
    float4 sv = sky_vis.Load(int3(px, 0));
    float v0 = max(0.5 * (1.0 + nu), 0.05);
    float3 b = float3(0.0, 0.0, 0.0);
    if (F.sky_w.w > 1.5)
        b = clamp(rho, 0.02, 0.8) * (F.sun_w.rgb * sv.w + 0.5 * F.sky_w.rgb) / max(F.sky_w.rgb, float3(1e-6, 1e-6, 1e-6));
    return clamp((sv.z + max(v0 - sv.z, 0.0) * b) / v0, 0.0, 1.25);
}

float3 rel_at(int2 px, uint2 size)
{
    float d = vis_depth.Load(int3(clamp(px, int2(0, 0), int2(size) - 1), 0));
    float2 ndc = float2((float(px.x) + 0.5) / float(size.x) * 2.0 - 1.0, 1.0 - (float(px.y) + 0.5) / float(size.y) * 2.0);
    float4 wp = mul(F.inv_view_proj, float4(ndc, max(d, 1e-30), 1.0));
    return wp.xyz / wp.w;
}

float3 diff_axis(float3 p, float3 a, float3 b)
{
    float3 da = a - p, db = p - b;
    return (dot(da, da) < dot(db, db)) ? da : db;
}

float noise_cdf(float z) { return 0.5 * (tanh(0.851 * z) + 1.0); }
float phi_inv(float p) { return atanh(clamp(2.0 * p - 1.0, -0.9999, 0.9999)) / 0.851; }

float uv_to_st(float u)
{
    return u >= 0.0 ? 0.5 * sqrt(1.0 + 3.0 * u) : 1.0 - 0.5 * sqrt(1.0 - 3.0 * u);
}

// Face and finest-unit (i, j) of a unit geodetic normal (the stand's cube_key).
uint3 cube_key(float3 p)
{
    float3 a = abs(p);
    uint axis = a.x > a.y ? (a.x > a.z ? 0u : 2u) : (a.y > a.z ? 1u : 2u);
    uint face = p[axis] < 0.0 ? axis + 3u : axis;
    float2 uv;
    if (face == 0u) uv = float2(p.y / p.x, p.z / p.x);
    else if (face == 1u) uv = float2(-p.x / p.y, p.z / p.y);
    else if (face == 2u) uv = float2(-p.x / p.z, -p.y / p.z);
    else if (face == 3u) uv = float2(p.z / p.x, p.y / p.x);
    else if (face == 4u) uv = float2(p.z / p.y, -p.x / p.y);
    else uv = float2(-p.y / p.z, -p.x / p.z);
    float2 st = float2(uv_to_st(uv.x), uv_to_st(uv.y));
    uint2 ij = uint2(min(st * 4294967296.0, float2(4294967040.0, 4294967040.0)));
    return uint3(face, ij);
}

// Community word blended between the four nearest cell centres (the stand's state_filtered).
uint state_filtered(uint face, uint i, uint j, uint level)
{
    uint s = 32u - level;
    uint half = 1u << (s - 1u);
    uint ii = max(i, half) - half;
    uint jj = max(j, half) - half;
    uint kx = ii >> s, ky = jj >> s;
    uint fx = (ii >> (s - 8u)) & 255u, fy = (jj >> (s - 8u)) & 255u;
    uint4 corners = uint4(eco_stored_state(level, face, kx, ky), eco_stored_state(level, face, kx + 1u, ky), eco_stored_state(level, face, kx, ky + 1u), eco_stored_state(level, face, kx + 1u, ky + 1u));
    uint4 weights = uint4((256u - fx) * (256u - fy), fx * (256u - fy), (256u - fx) * fy, fx * fy);
    return eco_interp(corners, weights);
}

float4 texel(int ci, int cj)
{
    if (ci < 0 || cj < 0 || ci >= int(F.grid.w) || cj >= int(F.grid2.x))
        return float4(0.0, 0.0, 0.0, 0.0);
    uint t = cover_grid[uint(cj) * F.grid.w + uint(ci)];
    return float4(float(t & 255u), float((t >> 8u) & 255u), float((t >> 16u) & 255u), float(t >> 24u)) / 255.0;
}

// stw-shrubs-cover/2 (tools/build_cover.py): r 0.5-3 m, g 3-6 m, b over 6 m (shares); a bit 7
// lidar, bits 0-6 the 2-3 m share x 127; 0 no data.
float h23_of(float a) { return float(uint(a * 255.0 + 0.5) & 127u) / 127.0; }

struct Cov
{
    float4 v; // shares: 0.5-3 m, 3-6 m, over 6 m, 2-3 m
    float w;  // share of the four corners with data
};

// Cover texel bilinear between level-18 cell centres; w > 0 where the grid has data (its
// share of the four corners with data; data texels are renormalised).
Cov cover_at(uint3 key)
{
    Cov c;
    c.v = float4(0.0, 0.0, 0.0, 0.0);
    c.w = 0.0;
    if (key.x != F.grid.x)
        return c;
    // level-18 coordinate with an 8-bit fraction, minus half a cell (centres)
    int ci = int(key.y >> 14u) - int(F.grid.y);
    int cj = int(key.z >> 14u) - int(F.grid.z);
    float fx = float((key.y >> 6u) & 255u) / 256.0 - 0.5;
    float fy = float((key.z >> 6u) & 255u) / 256.0 - 0.5;
    int ox = fx < 0.0 ? -1 : 0, oy = fy < 0.0 ? -1 : 0;
    fx = fx < 0.0 ? fx + 1.0 : fx;
    fy = fy < 0.0 ? fy + 1.0 : fy;
    float4 t00 = texel(ci + ox, cj + oy), t10 = texel(ci + ox + 1, cj + oy);
    float4 t01 = texel(ci + ox, cj + oy + 1), t11 = texel(ci + ox + 1, cj + oy + 1);
    float w00 = (1.0 - fx) * (1.0 - fy) * step(0.002, t00.w), w10 = fx * (1.0 - fy) * step(0.002, t10.w);
    float w01 = (1.0 - fx) * fy * step(0.002, t01.w), w11 = fx * fy * step(0.002, t11.w);
    float ws = w00 + w10 + w01 + w11;
    if (ws < 1e-4)
        return c;
    float4 a00 = float4(t00.rgb, h23_of(t00.w)), a10 = float4(t10.rgb, h23_of(t10.w));
    float4 a01 = float4(t01.rgb, h23_of(t01.w)), a11 = float4(t11.rgb, h23_of(t11.w));
    c.v = (a00 * w00 + a10 * w10 + a01 * w01 + a11 * w11) / ws;
    c.w = ws;
    return c;
}

// Crown heights of the lidar classes (m): 0.5-2, 2-3, 3-6, over 6 (class means; tall maple and
// box elder about 9 m in the drainages, UNVERIFIED from the CHM's distribution).
static const float4 H_CLASS = float4(1.3, 2.5, 4.5, 9.0);


// CPU twin: `lattice_m`, `crown_radius_cells` in src/lib.rs.
float crown_radius_cells(float c_in)
{
    float target = -log(1.0 - min(c_in, 0.995));
    float m = (-1.0 + sqrt(1.0 + 1.6 * target)) / 0.8;
    return sqrt(m / PI);
}

// Crown hit along a ray: nearest crown of the jittered lattice the ray x + d t (t <= 0 toward
// the origin side, crowns stand above the plane) meets. Crowns: base at the lattice point
// projected on the local plane (kept within half a cell of it), spheroid radius r across,
// half height b, centre b above the base; existence: hash under the patch probability at the
// base (membership extrapolated from the pixel with its gradient).
struct Hit
{
    float hit;
    float t;
    float3 nrm;  // outward normal at the hit
    float3 tint; // rgb factor: clone tone (oak to maple) and crown brightness
    float hk;    // crown height (m)
    float4 season; // autumn of this crown (season_canopy's layout)
};

// The pixel's plant group and its patch's days since the turn (season.ground).
static uint g_kind = 0u;
static float g_days = 0.0;

// A crown turns with its clone, and a few days off it; the clone picks its hue.
float4 crown_season(uint crown, uint clone)
{
    if (g_kind == AUT_NONE)
        return float4(0.0, 0.0, 0.0, 1.0);
    float days = g_days + (float(clone & 1023u) + 0.5 * float(crown & 1023u) - 767.0) / 1023.0 * 8.0;
    float hue = 0.75 * float((clone >> 10u) & 1023u) / 1023.0 + 0.25 * float((crown >> 10u) & 1023u) / 1023.0;
    AutumnPlant a = autumn_plant(g_kind, days, hue);
    return float4(a.rest, a.green);
}

// Rabbitbrush in flower or seed over a canopy of luminance `lum`, `share` of the crowns being rabbitbrush.
static const float BLOOM_COVER = 0.55; // of a bush seen from above, an estimate
static float2 g_bloom = float2(0.0, 0.0);
static float g_sage_lum = 0.1;
float4 bloom_season(float share)
{
    float3 c = RABBITBRUSH_GOLD * g_bloom.x + RABBITBRUSH_SEED * g_bloom.y;
    return float4(c * (0.6 * BLOOM_COVER * share / g_sage_lum), 1.0 - BLOOM_COVER * share * (g_bloom.x + g_bloom.y));
}

struct Patch
{
    float zn;       // resolved membership noise at the pixel, in units of the total noise's SD
    float3 gzn;     // its gradient per metre (ECEF)
    float zt;       // threshold
    float spread;   // SD of what the pixel does not resolve: the unresolved octaves and the
                    // footprint's own spread of the resolved ones (ADR 0010: the edge softens
                    // with distance instead of staying a hard line around the coarse octaves)
};

// P(z_resolved + z_unresolved > zt): the expected membership, exact in the mean at every footprint.
float patch_prob(Patch pa, float3 q)
{
    return noise_cdf((pa.zn + dot(pa.gzn, q) - pa.zt) / pa.spread);
}

// Resolved part of the patch noise at lp: (z, dz) normalised by the total SD; w: resolved
// variance share.
float4 patch_noise(LatticePoint3 lp, float foot, out float keep2)
{
    uint no = uint(F.cam_frac.w);
    float var_all = 0.0, var_kept = 0.0, z = 0.0;
    float3 gz = float3(0.0, 0.0, 0.0);
    for (uint o = 0u; o < no; o++)
    {
        float amp = asfloat(F.off[o].w);
        float mk = saturate((exp2(float(F.oct[o].w) - 8.0) / foot - 2.0) * 0.5);
        var_all += amp * amp;
        var_kept += amp * amp * mk * mk;
        if (mk > 0.0)
        {
            OctaveSeed3 os;
            os.s = F.oct[o].xyz;
            os.off = F.off[o].xyz;
            float4 gn = gnoise3(lp, F.oct[o].w, os);
            z += amp * mk * gn.x;
            gz += amp * mk * gn.yzw;
        }
    }
    keep2 = var_kept / max(var_all, 1e-12);
    float norm = F.clump.y / sqrt(max(var_all, 1e-12));
    return float4(z, gz * 256.0) * norm;
}

LatticePoint3 lattice_at(float3 prel)
{
    float3 u3 = prel * 256.0 + F.cam_frac.xyz;
    float3 ui = floor(u3);
    LatticePoint3 lp;
    lp.p = F.cam_units.xyz + int3(ui);
    lp.sub = u3 - ui;
    return lp;
}

// Shear of the crowns by the wind (the ground plane stays fixed), per unit height.
float3 wind_shear(float3 x, float3 n)
{
    // Stiff twigs: a crown shears as one, so read the wind a crown's width at a time.
    float2 gust = wind_velocity(F.wind_field, x, 0u, 0.4) * wind_fraction(x);
    float3 air = F.wind_field[0].xyz * gust.x + F.wind_field[1].xyz * gust.y;
    return (air - n * dot(n,air)) * (.012 / (1. + .06 * length(air)));
}

// Height factor of the same-age patch (about 70 m, scout-succession's `stand`) a crown stands in;
// q camera-relative. Rust twin: `stand_height`.
float stand_height(float3 q)
{
    float3 a = F.camera.xyz + q;
    float rxy = length(a.xy);
    float lat = atan2(a.z, (1.0 - E2) * rxy);
    uint3 key = cube_key(float3(a.xy * (cos(lat) / rxy), sin(lat)));
    int z = stand_normal_q8(stand_patch(F.crown_seed.x, key.x, key.y, key.z, STAND_LEVEL).y);
    return float(stand_exp2_q8((z * STAND_HEIGHT_Q8) / 256)) / 256.0;
}

// First crown along the ray x + d t, t <= 0 (d points down into the ground plane through x).
// (P, sub) is the lattice position of p0; the crowns stand on the plane through p0 with normal n.
// Per crown: height class by hash against the cumulative class shares `cum` (xyz), shared by
// most crowns of a 16 m clone cell (ragged: each crown reads the cell of a jittered point), so
// clones differ in height and tone; crowns shrink toward the patch edge. Radius r sqrt(h / hbar).
// The lattice is walked along the ray from the crown tops down (K stations of 27 cells).
Hit crowns_along(int3 P, float3 sub, float3 p0, float3 x, float3 ray, float3 shear, float3 n, float r, float3 cum, float hbar, float h0, float hmax, Patch pa0, float foot, bool sage)
{
    Hit h;
    h.hit = 0.0;
    h.t = -1e9;
    h.nrm = n;
    h.season = float4(0.0, 0.0, 0.0, 1.0);
    h.tint = float3(1.0, 1.0, 1.0);
    h.hk = hbar;
    float dn = min(dot(ray, n), -0.03);
    float3 dt = (ray - n * dot(ray, n)) / -dn; // lateral run per metre of height
    int sh = int(F.crown.y);
    float cell = F.crown.x;
    // stations 2.4 cells apart cover the ray (each sees 3 cells); a longer run is cut at the
    // bottom for the view ray (h0 < 0: it meets the canopy from above) and at the top for a sun ray
    float lo = max(h0, 0.0);
    float slope = length(dt);
    int K = int(clamp(ceil((hmax - lo) * slope / (WALK_STEP * cell)), 1.0, h0 < 0.0 ? float(WALK_MAX) : 4.0)); // a sun ray 4 stations up has met what shades it
    float span = min(hmax - lo, WALK_STEP * cell * float(K) / max(slope, 1e-3));
    float dh = span / float(K); // height per station
    float hb = h0 < 0.0 ? hmax - span : lo;
    float3 e1 = normalize(cross(float3(0.0, 0.0, 1.0), n) + float3(1e-6, 0.0, 0.0)); // as near.slang's crown frame
    float3 e2 = cross(n, e1);
    float best = 1e9;
    for (int st = 0; st < K; st++)
    {
        if (best > 1e8)
        {
            float3 cs = x - dt * (hb + dh * (float(K - st) - 0.5));
            float3 u = sub + (cs - p0) * 256.0;
            float3 uf = floor(u);
            int3 PT = P + int3(uf);
            int3 c = PT >> sh;
            float3 in_cell = (float3(PT - (c << sh)) + (u - uf)) / 256.0; // m, from the cell origin
            float3 off = cs - in_cell; // cell origin relative to the camera (m)
            Patch pa = pa0; // membership around this station
            // the pixel's own noise and gradient serve within 6 m, less than the smallest strong octave's half wave
            bool away = pa.zt > -9.0 && dot(cs - p0, cs - p0) > 36.0;
            if (away)
            {
                float keep2;
                float4 zz = patch_noise(lattice_at(cs), foot, keep2);
                pa.zn = zz.x;
                pa.gzn = zz.yzw;
            }
            for (int k = 0; k < 27; k++)
            {
                int3 dd = int3(k % 3, (k / 3) % 3, k / 9) - int3(1, 1, 1);
                int3 cc = c + dd;
                float hc = dot(off + (float3(dd) + 0.5) * cell - p0, n);
                if (abs(hc) < 1.37 * cell)
                {
                    uint3 hs = pcg3d(asuint(cc) ^ F.crown_seed.xyz);
                    uint3 h2 = pcg3d(hs ^ F.crown_seed.zxy);
                    float3 j = float3(h2 >> 8u) * (1.0 / 16777216.0);
                    float3 q = off + (float3(dd) + j) * cell; // lattice point, camera-relative
                    float hn = dot(q - p0, n);
                    float3 base = q - n * hn;
                    float pp = patch_prob(pa, base - (away ? cs : p0));
                    // near crowns are drawn leaf by leaf (shrubs.near); their shadows stay here
                    bool leaves = F.grid2.w > 0u && h0 < 0.0 && float(((h2.x & 255u) << 8u) | (h2.y & 255u)) / 65536.0 < 1.0 - (sage ? smoothstep(SAGE_FADE_M.y, SAGE_FADE_M.x, length(base)) : smoothstep(NEAR_FADE_M.y, NEAR_FADE_M.x, length(base)));
                    if (!leaves && abs(hn) < 0.5 * cell && float(hs.x >> 8u) * (1.0 / 16777216.0) < pp)
                    {
                        uint3 cl = pcg3d(asuint((cc + int3(h2 & 7u)) >> 3) ^ F.crown_seed.yzx);
                        float uh = float(((h2.y >> 3u) & 255u) < 170u ? cl.x >> 8u : hs.z >> 8u) * (1.0 / 16777216.0);
                        float hk = uh < cum.x ? H_CLASS.x : uh < cum.y ? H_CLASS.y : uh < cum.z ? H_CLASS.z : H_CLASS.w;
                        hk *= (0.75 + 0.5 * float(hs.y & 1023u) / 1023.0) * lerp(0.45, 1.0, smoothstep(0.3, 0.9, pp));
                        // the thicket domes: tallest in the middle of a clone, low at its rim
                        if (pa.zt > -9.0)
                            hk *= lerp(0.70, 1.20, smoothstep(0.0, 1.6, pa.zn + dot(pa.gzn, base - (away ? cs : p0)) - pa.zt));
                        float rk = min(r * sqrt(hk / max(hbar, 0.5)), 1.4 * cell);
                        if (!sage)
                            hk *= stand_height(base); // height only: young and old brush close alike
                        if (sage)
                        {
                            hk = SAGE_H_M * (0.55 + 0.9 * float(hs.z >> 8u) * (1.0 / 16777216.0));
                            rk = hk * (0.55 + 0.25 * (0.75 + 0.5 * float(hs.y & 1023u) / 1023.0));
                        }
                        bool lobed = !sage;
                        // lobed crowns: the spheroid is the bound of the lobes
                        float b = (lobed ? 0.75 : 0.5) * hk;
                        float rs_ = lobed ? 1.25 * rk : rk;
                        float s = rs_ / b;
                        // ray against the spheroid in the space where it is a sphere of radius rk
                        float3 rel = x - (base + n * (0.5 * hk));
                        float3 rs = rel + n * (dot(rel, n) * (s - 1.0));
                        float3 ds = ray + n * (dot(ray, n) * (s - 1.0));
                        float aa = dot(ds, ds);
                        float bq = dot(rs, ds);
                        float cq = dot(rs, rs) - rs_ * rs_;
                        float disc = bq * bq - aa * cq;
                        float t = (-bq - sqrt(max(disc, 0.0))) / aa;
                        bool met = disc > 0.0 && t < best && t < 0.05;
                        if (met && lobed)
                        {
                            float3 h0 = float3(pcg3d(uint3(hs.y ^ h2.z, 77u, (hs.y ^ h2.z) ^ 0x5bd1e995u)) >> 8u) * (1.0 / 16777216.0); // near.slang's rnd3(seed, 77)
                            float tl = min(best, 0.05);
                            float3 pl = float3(0.0, 0.0, 0.0);
                            float sl = 1.0;
                            met = false;
                            for (uint q = 0u; q < OAK_LOBES; q++)
                            {
                                float4 lb = crown_lobe(h0, q, OAK_LOBES, 0u);
                                float ra = lb.w * rk;
                                float sq = ra / (LOBE_FLAT * lb.w * hk);
                                float3 re = x - (base + (e1 * lb.x + e2 * lb.y) * rk + n * (lb.z * hk));
                                float3 rq = re + n * (dot(re, n) * (sq - 1.0));
                                float3 dq = ray + n * (dot(ray, n) * (sq - 1.0));
                                float qa = dot(dq, dq);
                                float qb = dot(rq, dq);
                                float qd = qb * qb - qa * (dot(rq, rq) - ra * ra);
                                float tq = (-qb - sqrt(max(qd, 0.0))) / qa;
                                if (qd > 0.0 && tq < tl)
                                {
                                    tl = tq;
                                    pl = (rq + dq * tq) / ra;
                                    sl = sq;
                                    met = true;
                                }
                            }
                            t = tl;
                            rs = pl * rs_ - ds * t; // the hit's unit sphere point, as below
                            s = sl;
                        }
                        if (met)
                        {
                            best = t;
                            float3 ps = (rs + ds * t) / rs_; // unit sphere point
                            float pn = dot(ps, n);
                            h.hit = 1.0;
                            h.t = t;
                            h.nrm = normalize(ps + n * (pn * (s - 1.0) - dot(ps, shear)));
                            float tone = float(cl.y >> 8u) * (1.0 / 16777216.0);            // 0 maple .. 1 oak
                            float lum = (0.80 + 0.40 * float(cl.z >> 8u) * (1.0 / 16777216.0)) * (0.86 + 0.28 * float((hs.y >> 10u) & 1023u) / 1023.0);
                            h.tint = lum * float3(0.90 + 0.20 * tone, 0.98 + 0.04 * tone, 1.04 - 0.10 * tone);
                            if (sage) // one in four is rabbitbrush
                                h.tint = (hs.y >> 30u) == 0u ? lum * float3(0.80, 0.93, 0.70) : float3(lum, lum, lum);
                            h.hk = hk;
                            h.season = sage ? ((hs.y >> 30u) == 0u ? bloom_season(1.0) : float4(0.0, 0.0, 0.0, 1.0)) : crown_season(hs.z, cl.x ^ cl.z);
                        }
                    }
                }
            }
        }
    }
    return h;
}

// Linear Rec.709 reflectance from band 1 / 4 / 3 means: the optics lane's shared matrix (ADR 0117,
// materials/shaders/include/bands.slang; rows sum to 1, so grey stays grey). For the canopy table
// only: the terrain's albedo is not converted here.
float3 veg_rgb(float3 b)
{
    return max(float3(dot(b, float3(0.8376, 0.3125, -0.1501)), dot(b, float3(0.0600, 0.7085, 0.2315)), dot(b, float3(-0.1376, -0.0546, 1.1922))), 0.0);
}

// Canopy colour: converted, then red up and blue down between three measurements of the same
// oak: vv014's lower slopes (r/g 0.67 to 0.70, b/g 0.46 through 3 km of air), refs/olympus/ascent-05
// (0.93, 0.43) and whole oak crowns from the air (0.043, 0.041, 0.018; optics lane).
float3 canopy_hue(float3 b)
{
    return veg_rgb(b) * float3(0.95, 0.96, 0.72);
}

// Mounds of a thicket (clones 8 to 32 m wide, domed) where single crowns are under a pixel:
// xyz gradient per unit wavelength, w value. Filtered by the footprint like every noise here.
float4 mound_relief(LatticePoint3 lp, float foot)
{
    float4 g = float4(0.0, 0.0, 0.0, 0.0);
    for (uint o = 0u; o < 3u; o++)
    {
        uint w = 11u + o;
        float lam = exp2(float(w) - 8.0);
        float mk = saturate((lam / foot - 2.0) * 0.5);
        if (mk > 0.0)
        {
            OctaveSeed3 os;
            os.s = F.oct[0].xyz + (o + 9u) * 0x9e3779b9u;
            os.off = F.off[0].xyz;
            float4 gn = gnoise3(lp, w, os);
            g += mk * (1.0 - 0.2 * float(o)) * float4(gn.yzw * 256.0 * lam, gn.x);
        }
    }
    return g;
}

// Foliage relief on a crown surface: noise of 1 m to 0.125 m over the footprint. xyz gradient
// (per unit wavelength), w value.
float4 leaf_relief(LatticePoint3 lp, float foot)
{
    float4 g = float4(0.0, 0.0, 0.0, 0.0);
    for (uint o = 0u; o < 4u; o++)
    {
        uint w = 8u - o;
        float lam = exp2(float(w) - 8.0);
        float mk = saturate(lam / foot - 2.0); // full from 3 px a wavelength, gone at 2 (ADR 0010)
        if (mk > 0.0)
        {
            OctaveSeed3 os;
            os.s = F.oct[0].xyz + (o + 1u) * 0x9e3779b9u;
            os.off = F.off[0].xyz;
            float4 gn = gnoise3(lp, w, os);
            g += mk * (0.85 + 0.12 * float(o)) * float4(gn.yzw * 256.0 * lam, gn.x);
        }
    }
    return g;
}

// Crown shading relative to its mean over the visible disc (mean-1 texture): direct and sky.
// Lower parts of a crown are shaded by the neighbours inside the thicket (w: height on the
// crown, 0 at the rim, 1 at the top of the visible disc).
float2 crown_shade(float3 nc, float3 n, float3 l, float c_in)
{
    float w = saturate(dot(nc, n) * 0.5 + 0.5);
    float occl = 1.0 - 0.8 * c_in * (1.0 - w);
    return float2(max(dot(nc, l), 0.0) * occl, (0.55 + 0.45 * dot(nc, n)) * (1.0 - 0.5 * c_in * (1.0 - w)));
}

// Visibility of a crown point of normal nc from v through the neighbours in front: low parts are
// hidden at oblique views (they are not seen in shade; the explicit ray test hides them by geometry).
float crown_seen(float3 nc, float3 v, float3 n, float c_in)
{
    float w = saturate(dot(nc, n) * 0.5 + 0.5);
    return 1.0 - c_in * (1.0 - w) * (1.0 - saturate(dot(v, n)));
}

float2 crown_shade_mean(float3 v, float3 n, float3 l, float c_in)
{
    // 7-point quadrature over the disc the camera sees (sphere seen along -v), weighted by
    // what the neighbours leave visible.
    float3 e1 = normalize(cross(v, abs(v.z) < 0.9 ? float3(0.0, 0.0, 1.0) : float3(1.0, 0.0, 0.0)));
    float3 e2 = cross(v, e1);
    float wv = crown_seen(v, v, n, c_in);
    float2 m = crown_shade(v, n, l, c_in) * wv;
    float ws = wv;
    for (int k = 0; k < 6; k++)
    {
        float a = float(k) * 1.0471976;
        float3 uu = 0.75 * (cos(a) * e1 + sin(a) * e2);
        float3 nc = normalize(uu + v * sqrt(1.0 - 0.5625));
        float wk = crown_seen(nc, v, n, c_in);
        m += crown_shade(nc, n, l, c_in) * wk;
        ws += wk;
    }
    return max(m / max(ws, 1e-3), float2(1e-3, 1e-3));
}

[numthreads(8, 8, 1)]
void shrubs_main(uint3 id : SV_DispatchThreadID)
{
    uint2 size;
    vis_depth.GetDimensions(size.x, size.y);
    if (any(id.xy >= size))
        return;
    int2 px = int2(id.xy);
    float depth = vis_depth.Load(int3(px, 0));
    float4 outv = float4(0.0, 0.0, 0.0, 0.0);
    // The resolve mixes this pass in by (1 - r), and not at all where the grass canopy (a) holds the
    // ground within 15 m: nothing to find there.
    float4 gb = grass_surface.Load(int3(px, 0));
    if (depth > 0.0 && F.topo.w < 0.5 && gb.r < 1.0)
    {
        float3 p = rel_at(px, size);
        float dist = length(p);
        float3 a = F.camera.xyz + p;
        float rxy = length(a.xy);
        float lon = atan2(a.y, a.x);
        float lat = atan2(a.z, (1.0 - E2) * rxy);
        float sl = sin(lat);
        float nn = A_WGS / sqrt(1.0 - E2 * sl * sl);
        float hh = rxy / cos(lat) - nn;
        lat = atan2(a.z, rxy * (1.0 - E2 * nn / (nn + hh)));
        float3 up = float3(cos(lat) * cos(lon), cos(lat) * sin(lon), sin(lat));
        float foot = max(dist * F.camera.w, 1e-3);
        uint3 key = cube_key(up);
        int lev = clamp(21 - int(ceil(log2(max(foot / 4.2, 1.0)))), 12, 20);
        uint wd = state_filtered(key.x, key.y, key.z, uint(lev));
        uint id0 = wd & 1023u, id1 = (wd >> 10u) & 1023u;
        float w0 = float((wd >> 20u) & 255u) / 255.0;
        if (id0 < ECO_W_WATER)
        {
            float4 f0 = forms[id0 * FORM_STRIDE];
            float4 f1 = id1 < ECO_W_WATER ? forms[id1 * FORM_STRIDE] : f0;
            float3 rgb0 = forms[id0 * FORM_STRIDE + 1u].rgb;
            float3 rgb1 = id1 < ECO_W_WATER ? forms[id1 * FORM_STRIDE + 1u].rgb : rgb0;
            float any0 = f0.z > 0.5 ? 1.0 : 0.0, any1 = f1.z > 0.5 ? 1.0 : 0.0;
            float wsum = w0 * any0 + (1.0 - w0) * any1; // share of shrub communities
            float thicket = w0 * f0.x + (1.0 - w0) * f1.x;
            // Canopy share s of the cell (map view): the lidar grid inside its box, else ecology.
            Cov cov = cover_at(key);
            float4 cv = float4(cov.v.xyz, cov.w);
            // Thicket communities: this layer draws all their woody canopy (the stand leaves
            // them), tall maple and box elder over 6 m included; elsewhere 0.5 to 3 m only.
            float thk = thicket / max(wsum, 1e-3);
            // Foothill zone (ADR 0095): below about 2,300 m the 0.5 to 6 m canopy is oak, maple and
            // chokecherry in every community (vv014, whose BpS there is mixed conifer), and it
            // closes further than the 2013 flight measured.
            float zone = (1.0 - smoothstep(ZONE_M.x, ZONE_M.y, hh)) * lerp(thicket, 1.0, saturate(cov.w)); // without lidar: the thicket communities
            float tall = max(thk, zone);
            float s_lidar = min(cv.r + cv.g * tall + cv.b * thk, 1.0);
            s_lidar = 1.0 - pow(1.0 - min(s_lidar, 0.98), 1.0 + ZONE_CLOSE * zone);
            // Outside the lidar box only the thicket communities draw from ecology's strata: its
            // sagebrush classes are potential vegetation, and on the valley floor that is the
            // city (trees-conifer-0023's lesson); sage there waits for measured cover (shrubs-0007).
            float s_eco = w0 * f0.y * f0.x + (1.0 - w0) * f1.y * f1.x;
            s_eco = 1.0 - pow(1.0 - min(s_eco, 0.98), 1.0 + ZONE_CLOSE * zone);
            float vw = saturate(cv.w);
            // the lidar measures every shrub; ecology only the shrub communities
            float s = lerp(s_eco, s_lidar, vw);
            float present = lerp(thicket, 1.0, vw);
            float3 A_c = (w0 * any0 * rgb0 + (1.0 - w0) * any1 * rgb1) / max(wsum, 1e-3);
            if (wsum < 1e-3)
                A_c = float3(0.025, 0.050, 0.024); // shrubs measured by lidar outside a shrub community: thicket tone
            // height classes: shares of the drawn canopy, cumulative, the mean and the
            // shadow-weighted height (crown area grows with height: E[h^2] / E[h])
            float4 qh = cv.w > 0.0 ? float4(max(cv.r - cov.v.w, 0.0), cov.v.w, cv.g * tall, cv.b * thk)
                                   : float4(1.0 - thicket, 0.0, thicket, 0.0);
            float sg = w0 * step(2.5, f0.z) + (1.0 - w0) * step(2.5, f1.z);
            qh /= max(qh.x + qh.y + qh.z + qh.w, 1e-4);
            float3 cum = float3(qh.x, qh.x + qh.y, qh.x + qh.y + qh.z);
            float hbar = dot(qh, H_CLASS);
            float hshadow = dot(qh, H_CLASS * H_CLASS) / max(hbar, 0.1);
            float bmax = 0.5 * (qh.w > 0.01 ? H_CLASS.w : qh.z > 0.01 ? H_CLASS.z : qh.y > 0.01 ? H_CLASS.y : H_CLASS.x);
            A_c = lerp(A_c, float3(0.025, 0.050, 0.024), 0.9 * zone);
            float3 hue_c = canopy_hue(A_c);
            // Open sagebrush and rabbitbrush where the community holds it and the lidar box (a
            // city in 2013) has less: scattered single plants, the ground between them untouched.
            bool on_floor = sg > 0.5 && hh < FLOOR_M; // its lidar canopy is street trees
            bool sagey = SAGE_ON && (s < SAGE_COVER * sg || on_floor);
            if (on_floor && !sagey)
                s = 0.0;
            if (sagey)
            {
                s = SAGE_COVER;
                present = 1.0;
                hue_c = SAGE_HUE;
                hbar = SAGE_H_M;
                hshadow = SAGE_H_M;
                bmax = 0.65 * SAGE_H_M;
            }
            if (s > 0.005 && present > 0.01)
            {
                int k = int(F.sun_w.w);
                float3 dx = diff_axis(p, rel_at(px + int2(k, 0), size), rel_at(px - int2(k, 0), size));
                float3 dy = diff_axis(p, rel_at(px + int2(0, k), size), rel_at(px - int2(0, k), size));
                float3 n = cross(dx, dy);
                float nl = length(n);
                n = nl > 0.0 && nl < 1e18 ? n / nl : up; // a summit pixel: both side neighbours are sky
                if (dot(n, p) > 0.0)
                    n = -n;
                float3 l = F.sun.xyz;
                float sky_n = 0.6 + 0.4 * dot(n, up);
                float ndl = max(dot(n, l), 0.0);
                float3 up_flat = F.sun_w.rgb * max(dot(up, l), 0.0) + F.sky_w.rgb;
                float3 den = max(F.sun_w.rgb * ndl + F.sky_w.rgb * sky_n, 0.25 * up_flat);
                float3 alb = surface_ldr.Load(int3(px, 0)).rgb / max(den, float3(1e-6, 1e-6, 1e-6));
                // Where the steppe's weight in the resolve is exactly 0: past its end on flat ground, and
                // under the grass canopy.
                bool skip = sagey && F.grid2.y == 0u && ((F.rock.y <= 0.0 && dist >= SAGE_END_M.y && dot(n, up) >= 0.990) || (gb.a >= 0.25 && dist <= 15.0));
                if (!skip && F.rock.x > 0.5)
                {
                    // Only rock itself is left to the stand in class 1 cells: the soil in their pockets
                    // carries the same brush, litter and grass as the ground beyond the cell.
                    float4 rk = geology_rock.Load(int3(px, 0));
                    uint code = uint(rk.z * 255.0 + 0.5);
                    if (rk.x < 0.5)
                        rk.z = float(code & 127u) / 255.0;
                    RockMix rm = rock_unmix(rk, alb, F.rock_ends);
                    if (rm.valid)
                    {
                        alb = rm.a_rest;
                        skip = rm.stand_on_rock; // rest class 1: conifer crowns over rock (the stand's)
                    }
                }
                if (!skip)
                {
                    float3 sky_k = F.sky_w.rgb * sky_factor(px, dot(n, up), alb);
                    float vis = F.sun.w > 0.5 ? saturate(sun_vis.Load(int3(px, 0))) : 1.0;
                    // Patch share and canopy cover inside a patch: thickets dense patches
                    // (c_in), other shrubland scattered (sqrt s, as the stand's clumps).
                    float c_th = F.clump.z;
                    float occ_mean = clamp(lerp(sqrt(s), s / c_th, max(saturate(thicket / max(wsum, 1e-3)), zone)), s, 1.0);
                    if (sagey)
                        occ_mean = SAGE_OCC;
                    float c_in = min(s / occ_mean, 0.995);

                    // Terrain shift (noise standard deviations): concavity at the spacing, and
                    // the aspect within the cell (pixel normal against the ring's plane).
                    float tshift = 0.0;
                    if (!sagey) // steppe does not use it
                    {
                        float spm = max(F.topo.z, 4.0 * foot); // ring radius (m): 12 m near, 4 px far
                        int sp = int(clamp(spm / foot, 2.0, 48.0));
                        float3 ring = float3(0.0, 0.0, 0.0);
                        float r2 = 0.0;
                        bool ok = true;
                        float3 qa[4];
                        for (int kk = 0; kk < 8; kk++)
                        {
                            float ang = float(kk) * 0.7853982;
                            int2 o = int2(round(float(sp) * float2(cos(ang), sin(ang))));
                            float3 q = rel_at(px + o, size);
                            float dq = length(q);
                            ok = ok && dq > 0.7 * dist && dq < 1.43 * dist;
                            ring += q;
                            r2 += dot(q - p, q - p);
                            if (kk % 2 == 0)
                                qa[kk / 2] = q;
                        }
                        ring *= 0.125;
                        r2 *= 0.125;
                        float conc = dot(n, ring - p) * (F.topo.z * F.topo.z) / max(r2, 1.0); // m at the spacing
                        float3 nr = cross(qa[2] - qa[0], qa[3] - qa[1]);
                        float lr = length(nr);
                        nr = lr > 0.0 ? nr / lr : n;
                        if (dot(nr, n) < 0.0)
                            nr = -nr;
                        float3 south = -normalize(float3(0.0, 0.0, 1.0) - up * up.z);
                        float ins = tan(clamp(lat, -1.4, 1.4)) * dot(n - nr, south);
                        tshift = ok ? clamp(F.topo.x * conc * F.topo.z / spm, -2.0, 2.0) - F.topo.y * ins : 0.0; // concavity as depth / spacing
                    }
                    float zt0 = phi_inv(1.0 - occ_mean);
                    Patch pa;
                    pa.zn = 0.0;
                    pa.gzn = float3(0.0, 0.0, 0.0);
                    pa.zt = occ_mean < 0.999 ? zt0 - (sagey ? 0.0 : tshift) : -10.0; // steppe has no thicket shift: near.rs and this agree exactly
                    pa.spread = 1.0;
                    float3 u3 = p * 256.0 + F.cam_frac.xyz;
                    float3 ui = floor(u3);
                    LatticePoint3 lp;
                    lp.p = F.cam_units.xyz + int3(ui);
                    lp.sub = u3 - ui;
                    if (occ_mean < 0.999)
                    {
                        float keep2;
                        float4 zz = patch_noise(lp, foot, keep2);
                        pa.zn = zz.x;
                        pa.gzn = zz.yzw;
                        float fw = 0.5 * length(pa.gzn) * foot;
                        pa.spread = sqrt(max(1.0 - keep2, 0.0) + fw * fw + F.clump.x * F.clump.x * keep2);
                    }
                    float occ = patch_prob(pa, float3(0.0, 0.0, 0.0));
                    float thp = saturate(thicket / max(wsum, 1e-3));
                    float own = sagey ? 0.0 : max(thp, zone); // mapped conifers draw over it whatever this says; the stand's average cover would paint the groves flat
                    float cs = occ * c_in; // canopy share of the pixel (statistics)

                    // Rule 4: gap ground from terrain's albedo at the reference geometry.
                    float3 v = p / dist; // from the camera
                    float3 sdir = l - n * dot(l, n);
                    float sdl = length(sdir);
                    sdir = sdl > 1e-4 ? sdir / sdl : normalize(dx);
                    float3 l_ref = n * COS_REF_SUN + sdir * sqrt(1.0 - COS_REF_SUN * COS_REF_SUN);
                    float rc = sagey ? 0.5 : crown_radius_cells(c_in) * F.crown.x;
                    float3 form = float3(max(rc, 0.2), max(0.5 * hbar, 0.1), max(0.5 * hbar, 0.1));
                    VegView at_ref = veg_view(clamp(s, 1e-3, 0.995), form, n, l_ref, n, n);
                    float k_ref = REF_DIRECT * at_ref.kg / at_ref.gv + (1.0 - REF_DIRECT) * at_ref.dg;
                    // The canopy keeps its measured hue; the cell sets its brightness only.
                    float3 a_gap, a_can;
                    float3 lumw = float3(0.2126, 0.7152, 0.0722);
                    // solved in luminance: per channel, a small mismatch of A_c became a hue (pink ground)
                    float y_alb = max(dot(alb, lumw), 1e-4);
                    a_gap = s < 0.999 ? alb * clamp((y_alb - s * dot(A_c, lumw)) / ((1.0 - s) * k_ref * y_alb), F.limits.x, lerp(F.limits.y, 1.1, zone)) : alb;
                    a_gap.g = max(a_gap.g, 0.78 * a_gap.r); // litter and cured grass, not bare red rock
                    if (!sagey)
                    {
                        // the gaps inside a thicket hold oak and maple litter: its hue at the ground's level
                        float3 litter = float3(0.150, 0.108, 0.066);
                        a_gap = lerp(a_gap, litter * (dot(a_gap, lumw) / dot(litter, lumw)), 0.65 * occ);
                    }
                    float y_can = dot(alb - (1.0 - s) * k_ref * a_gap, lumw) / max(s, 1e-3);
                    a_can = sagey ? hue_c : hue_c * clamp(y_can / dot(A_c, lumw), 0.7, lerp(1.6, 1.1, zone)); // the albedo reads closed thickets 24 to 39% too bright (NEON, README log)
                    if (!sagey)
                    {
                        // Openings on oak slopes are grass and litter: at most about 2.5 times the
                        // canopy (the solve and the 30 m albedo reach white and lime), and straw in
                        // summer (ADR 0122). Soft ceiling, so the ground's own pattern stays.
                        float yg = max(dot(a_gap, lumw), 1e-4);
                        float q = yg / OPEN_Y_MAX;
                        float yn = yg * pow(1.0 + q * q * q * q, -0.25);
                        float3 straw = float3(0.099, 0.075, 0.043);
                        a_gap = lerp(a_gap * (yn / yg), straw * (yn / dot(straw, lumw)), OPEN_STRAW * F.limits.z);
                    }

                    // Autumn (ADR 0130), after the summer solve: the patch's mean here, each crown's
                    // own days and hue in crowns_along. Sagebrush stays; its rabbitbrush flowers.
                    float4 season = season_canopy.Load(int3(px, 0));
                    float3 a_summer = a_can;
                    if (sagey)
                    {
                        g_bloom = rabbitbrush_bloom(F.season.x, hh, 0.5);
                        g_sage_lum = dot(a_can, lumw);
                        season = bloom_season(0.25);
                    }
                    else
                        g_kind = autumn_unpack(season_ground.Load(int3(px, 0)).a, g_days);
                    a_can = autumn_over(a_can, season.rgb, season.a);
                    a_gap = autumn_floor(a_gap, F.season.x, hh);

                    // Statistics. The canopy's directional term (shrubs-0002 r3): the crowns'
                    // mean shading over the disc the camera sees, relative to the albedo's
                    // reference geometry (nadir view, June noon sun), where rule 4 pins the cell
                    // mean; F.grid2.z 0 drops it (canopy Lambertian at the terrain normal, A/B).
                    float2 m_ref = crown_shade_mean(n, n, l_ref, c_in); // of the drawn crowns below
                    m_ref.x *= CROWN_LEVEL;
                    bool dir_on = F.grid2.z > 0u;
                    float cos_v = max(dot(-v, n), 0.05);
                    float wc = smoothstep(F.crown.z, F.crown.w, rc / foot);
                    float hmax = 1.25 * (qh.w > 0.12 ? H_CLASS.w : qh.z + qh.w > 0.08 ? H_CLASS.z : qh.y > 0.05 ? H_CLASS.y : H_CLASS.x);
                    if (sagey)
                        hmax = 1.45 * SAGE_H_M;
                    float run = hmax * sqrt(max(1.0 - cos_v * cos_v, 0.0)) / cos_v;
                    float past = saturate(1.0 - float(WALK_MAX) * WALK_STEP * F.crown.x / max(run, 1.0)); // share of the ray beyond the walk
                    // Where every crown is traced the statistics have no weight.
                    bool stats = wc < 1.0 || past > 0.0 || sagey || F.rock.y > 0.0;
                    VegView seen = at_ref;
                    if (stats)
                        seen = veg_view(clamp(cs, 1e-3, 0.995), form, -v, l, n, up);
                    float cs_v = dir_on ? 1.0 - seen.gv : cs; // gaps hide at oblique views
                    float cos_s = max(dot(n, l), 0.0);
                    float gsun = seen.kg / max(seen.gv, 1e-6);
                    // Patch-scale cast shadows: the ground lies in shadow where the point a shadow
                    // length toward the sun (h cot(sun elevation over the slope)) is canopy; so
                    // every thicket has its dark band downslope of the sun, and height reads at range.
                    if (stats && occ_mean < 0.999 && cs < 0.995 && cos_s > 0.02)
                    {
                        float L_sh = min(hshadow * sqrt(max(1.0 - cos_s * cos_s, 0.0)) / max(cos_s, 0.1), 60.0);
                        if (L_sh > 0.5 * foot)
                        {
                            float keep2s;
                            float4 z2 = patch_noise(lattice_at(p + sdir * L_sh), foot, keep2s);
                            float fw2 = 0.5 * length(z2.yzw) * foot;
                            float sp2 = sqrt(max(1.0 - keep2s, 0.0) + fw2 * fw2 + F.clump.x * F.clump.x * keep2s);
                            float occ2 = noise_cdf((z2.x - pa.zt) / sp2);
                            gsun = min(gsun, 1.0 - occ2 * c_in);
                        }
                    }
                    float3 direct = F.sun_w.rgb * ndl * vis;
                    // Mean sun on a visible crown, light through its leaves included (0.35 of the
                    // reflectance, measured oak), over the same at the albedo's geometry.
                    float seen_dir = (seen.kc_dir + 0.35 * seen.kc_tr) / max(1.0 - seen.gv, 1e-4);
                    float ref_dir = (at_ref.kc_dir + 0.35 * at_ref.kc_tr) / max(1.0 - at_ref.gv, 1e-4);
                    float3 can_dir = dir_on ? F.sun_w.rgb * vis * (seen_dir * COS_REF_SUN / max(ref_dir, 1e-3)) : direct;
                    float can_sky = dir_on ? (seen.kc_sky * (1.0 - at_ref.gv)) / max(at_ref.kc_sky * (1.0 - seen.gv), 1e-5) : 1.0;
                    float3 L_can = a_can * (can_dir + sky_k * sky_n * can_sky);
                    if (dir_on && !sagey && wc < 1.0)
                    {
                        // height past the crowns: mounds with a lit and a shaded side
                        float4 mr = mound_relief(lp, foot);
                        float3 gm = mr.xyz - n * dot(mr.xyz, n);
                        float3 nm = normalize(n - 0.42 * gm);
                        float side = clamp((dot(nm, l) + 0.12) / (max(dot(n, l), 0.0) + 0.12), 0.2, 2.2);
                        float3 clone = max(1.0 + mr.w * float3(0.58, 0.33, 0.07), 0.3);
                        L_can = a_can * clone * (can_dir * side + sky_k * sky_n * can_sky * (1.0 + 0.5 * mr.w));
                    }
                    float3 L_gap = a_gap * (direct * gsun + sky_k * sky_n * seen.dg);
                    // In snow the ground pass owns gaps. Return canopy
                    // radiance and its projected coverage separately.
                    float load = F.plant_snow.x * (1.0 - F.plant_snow.w);
                    float scour = smoothstep(2.0, 10.0, length(F.plant_snow.yz));
                    float3 snow_alb = float3(.82,.87,.92);
                    float3 cap_light = snow_alb * (direct + sky_k * sky_n);
                    L_can = lerp(L_can, cap_light, .49 * load * (1.0 - .48 * scour));
                    float exposed = smoothstep(.0, .5, 1.0 - F.rock.y / max(.1, hbar * (1.0 - .25*load)));
                    float share = cs_v * exposed;
                    float3 L = cs_v * L_can + (1.0 - cs_v) * L_gap;
                    float3 only_crown = L_can * share;
                    float crown_px = -1.0;

                    // Explicit crowns where they resolve.
                    float cover_a = cs_v; // what a sage pixel hides of the ground
                    if (wc > 0.0)
                    {
                        float3 shear = wind_shear(p, n);
                        // where every crown on the ray is drawn as leaves, only the shadow is left to find
                        Hit hv;
                        hv.hit = 0.0;
                        hv.t = -1e9;
                        hv.nrm = n;
                        hv.tint = float3(1.0, 1.0, 1.0);
                        hv.hk = hbar;
                        hv.season = float4(0.0, 0.0, 0.0, 1.0);
                        if (F.grid2.w == 0u || dist > (sagey ? SAGE_FADE_M.y : NEAR_FADE_M.y) - 3.0)
                        {
                            // foliage has no clean outline: bend the ray's foot by the leaf relief (to about 0.3 m)
                            float3 rag = leaf_relief(lp, foot).xyz;
                            rag -= n * dot(rag, n);
                            float3 foot_p = p + rag * (sagey ? 0.05 : 0.14);
                            hv = crowns_along(lp.p, lp.sub, p, foot_p, v - shear * dot(v, n), shear, n, rc, cum, hbar, -1.0, hmax, pa, foot, sagey);
                        }
                        float3 dsun = -l + shear * ndl;
                        float3 Le;
                        if (hv.hit > 0.5)
                        {
                            // hit point and its height; the sun ray through it, followed down to the
                            // plane so the same walk finds the canopy above it. Beer's law over the
                            // depth inside the canopy: foliage passes and scatters light.
                            float3 X = p + (v - shear * dot(v, n)) * hv.t;
                            float hh = max(dot(X - p, n), 0.0);
                            float lit = 0.0;
                            if (ndl > 0.04)
                            {
                                Hit hs = crowns_along(lp.p, lp.sub, p, X + dsun * (hh / ndl), dsun, shear, n, rc, cum, hbar, hh, hmax, pa, foot, sagey);
                                lit = hs.hit > 0.5 ? exp(-0.65 * max(-hh / ndl - hs.t - 0.12, 0.0)) : 1.0;
                            }
                            float4 lr = leaf_relief(lattice_at(X), foot);
                            float3 gt = lr.xyz - hv.nrm * dot(lr.xyz, hv.nrm);
                            float3 nc = normalize(hv.nrm - 0.55 * gt);
                            float cav = clamp(1.0 + 0.75 * lr.w, 0.4, 1.55);
                            float up_h = saturate(hh / max(hv.hk, 0.3));
                            float ao = lerp(1.0, lerp(0.82, 1.0, up_h), c_in) * min(cav, 1.15);
                            float2 shp;
                            shp.x = saturate((dot(nc, l) + 0.3) / 1.3) * lit * cav;
                            shp.y = (0.55 + 0.45 * dot(nc, n)) * ao;
                            float3 a_own = autumn_over(a_summer, hv.season.rgb, hv.season.a) * hv.tint;
                            Le = a_own * (F.sun_w.rgb * vis * (shp.x * COS_REF_SUN / m_ref.x) + sky_k * sky_n * (shp.y / m_ref.y));
                            // light that already met leaves reaches the shaded ones: a thicket's darks are 0.3 of its mean
                            Le += a_own * F.sun_w.rgb * vis * (0.16 * (1.0 - lit) * ao);
                            if (load > .0)
                            {
                                float3 east = normalize(float3(-up.y, up.x, 0.0));
                                float3 wind = F.plant_snow.y * east + F.plant_snow.z * cross(up, east);
                                float lee = dot(hv.nrm, wind) / max(length(wind), .01);
                                float retention = 1.0 - scour * (.54 - .43 * lee);
                                float upward = saturate(dot(hv.nrm, up));
                                float cap = load * retention * smoothstep(.06,.79,upward + .14*pa.zn);
                                float3 light = F.sun_w.rgb * vis * shp.x + sky_k * sky_n * shp.y;
                                Le = lerp(Le, snow_alb * hv.tint * light, cap);
                            }
                            crown_px = 1.0;
                        }
                        else
                        {
                            // ground: is the sun ray blocked by a crown?
                            Hit hs = crowns_along(lp.p, lp.sub, p, p, dsun, shear, n, rc, cum, hbar, 0.0, hmax, pa, foot, sagey);
                            float lit = 1.0 - 0.92 * hs.hit;
                            // under the crowns: less sky, and the green light that came through the leaves
                            Le = a_gap * (direct * lit + sky_k * sky_n * (1.0 - 0.55 * c_in * occ)) + a_can * F.sun_w.rgb * vis * (0.12 * hs.hit);
                            Le = lerp(Le, L_can, past * occ_mean * c_in);
                            crown_px = lit > 0.5 ? 0.0 : 0.5;
                        }
                        cover_a = lerp(cover_a, hv.hit > 0.5 ? 1.0 : (crown_px > 0.25 ? 0.72 : 0.0), wc);
                        L = lerp(L, Le, wc);
                        only_crown = lerp(only_crown, hv.hit * exposed * Le, wc);
                        share = lerp(share, hv.hit * exposed, wc);
                    }
                    float wout = present * smoothstep(0.005, 0.03, s);
                    if (F.rock.y > 0.0)
                    {
                        // The lidar crown envelope contains gaps between
                        // bare winter shoots. Snow bridges some of them.
                        float density = (.28 + .31 * load * (1.0 - .5 * scour))
                            * (.88 + .12 * tanh(pa.zn));
                        float winter = smoothstep(0.0, .03, F.rock.y);
                        float cover = lerp(1.0, share * density, winter);
                        float3 radiance = lerp(L, only_crown * density, winter);
                        outv = float4(radiance / max(cover, 1e-5), wout * cover);
                    }
                    else
                    {
                        // on flat ground the materials' steppe (ADR 0103) draws the sagebrush from here on
                        if (sagey)
                            cover_a *= 1.0 - smoothstep(SAGE_END_M.x, SAGE_END_M.y, dist) * smoothstep(0.985, 0.990, dot(n, up));
                        outv = sagey ? float4(lerp(L_can, L, wc), cover_a) : float4(L, wout > 0.999 ? 1.0 + own : wout);
                    }
                    uint dbg = F.grid2.y;
                    if (dbg > 0u)
                    {
                        float3 shade = F.sun_w.rgb * ndl + F.sky_w.rgb * sky_n;
                        float3 dv = dbg == 1u ? float3(s, vw, thicket) : dbg == 2u ? float3(occ, occ, occ) : dbg == 3u ? float3(cs, cs, cs)
                                  : dbg == 4u ? a_gap * 4.0 : float3(crown_px > 0.75 ? 1.0 : 0.0, crown_px > 0.25 && crown_px < 0.75 ? 1.0 : 0.0, crown_px < -0.5 ? 0.3 : 0.0);
                        outv = float4(0.3 * dv * shade, 1.0);
                    }
                }
            }
        }
    }
    out_shrubs.Store(id.xy, outv);
}
