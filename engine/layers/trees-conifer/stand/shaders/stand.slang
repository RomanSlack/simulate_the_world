// trees-conifer-0015: the stand shader (src/lib.rs for the method and sources).
//
// Per pixel of vis.depth:
//   1. position, a shading normal over SPAN px, the geodetic vertical and the cube-face cell of
//      the point (ecology's lattice), the pixel footprint;
//   2. the community state at the level that matches the footprint (ecology.slang), and per
//      community the woody form and cover (forms buffer, built on the CPU from ecology's table);
//   3. clump membership: planet-fixed fbm3 (ADR 0009) thresholded at the occupancy phi, the
//      unresolved octaves blending it toward phi (ADR 0010, the snow-ice method);
//   4. Li-Strahler fractions in the scaled and rotated frame (Bruneton and Neyret 2012, eq. 2 to
//      6), at the current view and sun and at the measured albedo's reference geometry;
//   5. the ground reflectance solved from terrain's albedo (app.surface_ldr over terrain's own
//      Lambert weights) so the reference geometry returns the measured albedo (rule 4);
//   6. out.rgb = stand radiance in terrain shade units, light.sun_vis applied to the direct
//      parts; out.a = weight of the stand (0: the resolve keeps its own shading).
//
// No `continue` or `break` in loops (they hung the L40S after naga, docs/STATUS.md).

#include "procgen.slang"
#define ECO_SET 1
#include "ecology.slang"
#include "rock_unmix.slang"
#include "aspen_far.slang"

static const uint MAX_OCT = 8u;
static const float E2 = 0.00669437999014; // WGS84 first eccentricity squared
static const float A_WGS = 6378137.0;
static const float PI = 3.14159265;
static const float RIM_BACK_M = 90.0; // mapped trees looked for this far behind a crest (m)
static const uint REF_C = 17u, REF_Z = 8u; // reference table: covers, sun zenith angles (src/pass.rs)
static const uint REF_ROWS = 2u * REF_C * REF_Z;
static const float REF_Z_STEP = 0.17453293; // 10 degrees
static const uint FORM_STRIDE = 8u; // float4 rows per community (src/pass.rs FORM_STRIDE)
// Leaf-off canopy (ADR 0038 point 4): stems and twigs keep LEAF_OFF_COVER of the June cover
// (UNVERIFIED: forest1's estimate; published leafless-aspen woody gap fractions of 0.6 to 0.8
// imply 0.2 to 0.4). Test: the 2013 to 2014 Wasatch lidar was flown leaf-off (WSI project
// plan), so its CHM cover over aspen and maple against the June cover gives the ratio. Bark
// reflectance grey-brown, also an estimate (aspen bark is paler).
static const float LEAF_OFF_COVER = 0.2;
static const float3 LEAF_OFF_BARK = float3(0.15, 0.13, 0.11);

#include "../../../plant-motion/shaders/sway.slang"
#include "../../../materials/shaders/include/veg_aggregate.slang"

struct StandFrame
{
    float4x4 inv_view_proj; // camera-relative clip -> position
    float4 camera;          // xyz: camera ECEF (f32), w: radians per pixel
    int4 cam_units;         // camera ECEF in 2^-8 m units, integer part
    float4 cam_frac;        // xyz: fractional units of the camera; w: number of octaves
    float4 sun;             // xyz: unit direction to the sun; w: 1 applies light.sun_vis
    float4 sun_w;           // rgb: terrain's direct weight S; w: SPAN px
    float4 sky_w;           // rgb: terrain's sky weight K; w: light.sky_vis 0 off, 1 on, 2 with bounce
    float4 refl;            // x: solar declination at the albedo set's window centre (rad), y: 1 deciduous communities leaf-off, z: diffuse share, w: 1 / RMS of gnoise3
    float4 ramp;            // x, y: near fade (m) for every community; z, w: fade for communities drawn as trees nearer
    float4 shape;           // x: edge half width (normalized z), y: max clump cover, z: distance (m) within which the near placement's table decides crown existence, w: crown sky visibility
    float4 limits;          // x, y: ground reflectance min, max; z, w: view-mean factor bounds
    float4 topo;            // x: insolation weight, y: concavity spacing (m), z, w: cliff slope fade (degrees)
    float4 crowns;          // x: cell size (m), y: log2 cell size in 2^-8 m units, z, w: crown radius in px for the crown term 0 and 1
    uint4 crown_seed;       // xyz: crown lattice seed
    float4 dbg;             // x: debug mode (0 off, 1 cover, 2 clump membership, 3 ground reflectance, 4 red: common factor used, 5 r concavity g shade-side insolation b not cliff, 6 crown pixels only, 7 ground pixels only, 8 bare terrain as the stand sees it: albedo x Lambert, 9 membership = area mean, 10 area mean x cliff fade, 11 explicit crowns: white lit crown, red self-shadowed crown, blue lit gap, green shadowed gap, 12 black: what remains is path radiance, 13 white: member ground with luminance factor over w (w < 0: all member ground), 14 white: member crowns; 19 black: the control (white there is sky, not the stand)), y: 1 = clumping on
    float4 unmix;           // x, y: 1 / open-matrix red, green; z: max cover; w: highest clump octave with per-pixel cover (trees-conifer-0018)
    float4 rock_ends[9];    // geology's rock end member per lithology (linear rgb, w 1 where measured; ADR 0025)
    uint4 oct[MAX_OCT];     // per octave: (seed s.xyz, w)
    uint4 off[MAX_OCT];     // per octave: (offset xyz, amplitude as float bits)
    float4 hand;            // x, y: handover to the near conifer instances, outer and inner (m); z: 1 instances on
    float4 rock;            // x: 1 reads geology.rock (ADR 0025); y: 1 class 1 drawn the old way (split composite, clumps; STW_ROCK1_SPLIT=1); z: 1 lidar crown shape on measured class 1 (STW_CROWN_SHAPE=0 off); w: 1 reads snow_ice.ground (ADR 0038)
    float4 plant_snow;
    float4 crowns_v;      // trees-conifer-0091: x direct gain, y share of the sky and fill at the crown foot, z day of year
    // The tree map (ADR 0090, spires.slang)
    float4 map_o;  // xyz: camera from the map's anchor (east, north, up m); w: 1 where a map is up
    float4 map_e;  // east axis; w: the anchor's height
    float4 map_n;
    float4 map_u;
    float4 map_i0; // cell i: constant, e, n, ee
    float4 map_i1; // en, nn
    float4 map_j0;
    float4 map_j1;
    float4 map_rho; // needle crowns' reflectance
    float4 map_tau; // and transmittance
    float4 wind_field[WIND_ROWS]; // layers/wind; all zero holds the crowns still
    float4 rim;     // skyline.slang: rgb terrain shade units to color.hdr, w: crest reach (m)
    int4 map_cell;  // planet-fixed index of the map's first cell
};

[[vk::binding(0, 0)]] ConstantBuffer<StandFrame> F;
[[vk::binding(1, 0)]] Texture2D<float> vis_depth;      // reversed Z, 0 = nothing drawn
[[vk::binding(2, 0)]] Texture2D<float4> surface_ldr;   // terrain's shade (app.surface_ldr, linear)
[[vk::binding(3, 0)]] Texture2D<float> sun_vis;        // light.sun_vis
[[vk::binding(4, 0)]] StructuredBuffer<float4> forms;  // FORM_STRIDE per community id (src/pass.rs forms_table)
[[vk::binding(5, 0)]] [[vk::image_format("rgba16f")]] WTexture2D<float4> out_stand;
[[vk::binding(6, 0)]] Texture2D<float4> sky_vis;       // light.sky_vis: z cosine-weighted sky visibility, w occluders' sun cosine
[[vk::binding(7, 0)]] StructuredBuffer<uint2> tree_map; // the tree cells and skip blocks (src/map.rs GpuMap)

[[vk::binding(8, 0)]] Texture2D<float4> geology_rock;  // geology.rock (ADR 0025); a 1 x 1 stand-in with w 0 without --rock
[[vk::binding(10, 0)]] Texture2D<float4> season_canopy; // season.canopy (ADR 0130): colour of the turned share of the broadleaves, share still green (autumn_over)
[[vk::binding(11, 0)]] Texture2D<float4> season_ground; // season.ground: the ground over its summer albedo
[[vk::binding(9, 0)]] Texture2D<float4> snow_ground;   // snow_ice.ground (ADR 0038): r cover before canopy, g albedo, b depth / 4 m, a interception share

#include "spires.slang"

// Factor on the sky terms from light.sky_vis (lighting-gi-0010; the resolve's sky_term_factor,
// apps/stw/shaders/app.slang): flat-horizon visibility V0 = (1 + n.up) / 2, the occluded part
// V0 - V sees terrain of albedo rho lit by its sun and half the sky. F.sky_w.w: 0 off, 1 on,
// 2 on with that bounce.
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

// How a pixel is shaded: its own ground, or (skyline.slang) the stand of the crest pixel `px` as
// the ray of a pixel above that crest sees it, against whatever lies behind.
struct Rim
{
    bool on;
    bool trees;  // the mapped trees only, not rim_stand
    float3 off;  // the ray at the crest's distance, from the crest point (m)
    float3 v;    // unit direction to the eye
    float back;  // clear way behind the crest along the ray (m)
    float3 dx;   // one pixel right and down at the crest's distance (m)
    float3 dy;
};

// The crowns of a crest pixel that the tree map does not hold.
struct RimStand
{
    float cover;  // map view
    float3 form;  // crown radius, half height, height of the centre (m)
    float dec;    // deciduous share: round crowns
    float weight; // 0 where another layer draws them
    float3 light; // mean radiance of the visible crowns, terrain shade units
};
static RimStand rim_stand;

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

// Logistic approximation of the normal CDF (snow-ice) and its inverse.
float phi_cdf(float z) { return 0.5 + 0.5 * tanh(0.851 * z); }
// Inverse of phi_inv: the share of normalized noise values below z.
float noise_cdf(float z) { return 0.5 * (tanh(0.851 * z) + 1.0); }

float phi_inv(float p) { return atanh(clamp(2.0 * p - 1.0, -0.9999, 0.9999)) / 0.851; }

// S2 quadratic uv -> st (planet-shape cube.rs `quadratic_uv_to_st`).
float uv_to_st(float u)
{
    return u >= 0.0 ? 0.5 * sqrt(1.0 + 3.0 * u) : 1.0 - 0.5 * sqrt(1.0 - 3.0 * u);
}

// Face and finest-unit (i, j) of a unit geodetic normal (planet-shape cube.rs `face_of`,
// `face_xyz_to_uv`). f32: about 256 finest units (0.6 m) of error, far under the field's cells.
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

struct Fr
{
    float gv;     // visible ground
    float kg;     // visible and sunlit ground
    float kc_dir; // crowns, direct (per unit normal irradiance)
    float kc_sky; // crowns, sky
    float dg;     // sky visibility of visible ground
    float kc_fill; // crowns, canopy fill (surroundings that are canopy and ground, not sky)
    float kc_tr;  // crowns, sun transmitted to the far side (per unit normal irradiance)
};

// CPU twin: `clump_occupancy` in src/lib.rs.
float clump_occupancy(float c) { return min(max(pow(max(c, 1e-6), 0.8), c / F.shape.y), 1.0); }

// CPU twin: `surface_cover` in src/lib.rs. Cover per unit of sloped surface from the map-view
// cover c (Boolean model: the crown count per horizontal area is kept, cos_slope = n.up,
// floored like the fractions' ndz).
float surface_cover(float c, float cos_slope)
{
    return 1.0 - pow(1.0 - min(c, 0.999), max(cos_slope, 0.2));
}

// CPU twin: `fractions` in src/lib.rs.
Fr stand_fractions(float cover, float4 form, float3 v, float3 l, float3 n, float3 up)
{
    Fr o;
    VegView w = veg_view(cover, form.xyz, v, l, n, up);
    o.gv = w.gv;
    o.kg = w.kg;
    o.dg = w.dg;
    o.kc_dir = w.kc_dir;
    o.kc_tr = w.kc_tr;
    o.kc_sky = w.kc_sky;
    o.kc_fill = w.kc_fill;
    return o;
}

// Community state of level `level` (12..20) at (face, i, j) finest units, blended bilinearly
// between the four nearest cell centres (ecology's two-community word, eco_interp), so cell
// edges never show as hard lines (the level is picked so a cell spans at least the pixel
// footprint). CPU twin: `state_filtered` in src/pass.rs (trees-conifer-0023).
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

// Explicit crowns (CPU twin: `crown_radii` in src/lib.rs for the radii). Crowns are points of a
// jittered 3D lattice (cell F.crowns.x m, planet-fixed integer units like the clump noise); the
// local terrain plane (p, n) keeps those within half a cell of it, so the plane sees one crown
// per cell area at most, each kept with probability pe. A crown covers a pixel when the test
// point T = p + t (t in the plane) lies in the crown's ellipse: radius rho across, rho / cosa
// along the in-plane axis a. Returns 1 on a hit and the offset of T from the nearest centre.
// CPU twin: `lattice_m` in src/lib.rs (the jittered lattice covers more than Poisson points).
float lattice_m(float target, float pe)
{
    float a = 0.4 * pe;
    return a < 1e-4 ? target : (-1.0 + sqrt(1.0 + 4.0 * a * target)) / (2.0 * a);
}

// Per-crown membership (CPU twin: `member_threshold` in src/lib.rs): a crown in a clump's soft
// edge is drawn whole or not at all; the thinned crowns keep the blend's mean cover occ x c_in.
float member_threshold(float occ, float c_in, float r)
{
    float m = min(-log(1.0 - min(c_in, 0.999)), PI * r * r / (F.crowns.x * F.crowns.x));
    if (m < 1e-6)
        return saturate(occ);
    return min(-log(1.0 - saturate(occ) * min(c_in, 0.999)) / m, 1.0);
}

// CPU twin: `drawn_share` in src/lib.rs. Plane share of the drawn crowns, members kept with tm.
float drawn_share(float pe, float rv, float cosv, float tm)
{
    float m = pe * tm * PI * rv * rv / (max(cosv, 0.05) * F.crowns.x * F.crowns.x);
    return 1.0 - exp(-(m + 0.4 * pe * tm * m * m));
}

// Crowns as volumes (trees-conifer-0091): a ray over the local terrain plane walked through the
// crown lattice. Crowns stand along `axis` (the vertical, bent by the wind) from their base on the
// plane: conifers a cone from the crown base to the top, broadleaf crowns the form's spheroid, both
// scaled by the near instances' seeded height (twin of src/near.rs, `height_m`). A crown is a
// medium of extinction CROWN_EXT: `len` is the path inside all crowns (sun rays), `hit` the first
// crown from the far end of the ray (view rays, the ray starts at the ground and leaves to the eye).
static const float CROWN_EXT = 0.8;    // 1/m, foliage area density about 1.6 m2/m3 x G 0.5
static const float CONE_R = 1.25;      // cone base radius over the form's radius
static const float CONE_BASE = 0.45;   // live crown base over the form's (open slopes keep low limbs)

struct TreeHit
{
    float hit;
    float s;      // ray parameter where the ray leaves the crown toward the eye
    float inside; // path inside that crown (m)
    float zrel;   // height of that point over the tree's height
    float tint;
    float kind_u; // 0 to 1, a broadleaf below the deciduous share
    float tier;   // limb tier brightness, mean 1
    float len;    // path inside every crown (m)
    float cov;    // share of the pixel the crowns cover
};

float hash01(uint3 h) { return float(pcg3d(h).x >> 8u) * (1.0 / 16777216.0); }

TreeHit tree_trace(int3 P, float3 sub, float3 t0, float3 d, float3 n, float3 axis, float4 form, float dec, float pe, float tm, float foot)
{
    TreeHit r;
    r.hit = 0.0; r.s = 0.0; r.inside = 0.0; r.zrel = 0.0; r.tint = 1.0; r.kind_u = 1.0; r.tier = 1.0; r.len = 0.0; r.cov = 0.0;
    float cell = F.crowns.x;
    int sh = int(F.crowns.y);
    float an = max(dot(axis, n), 0.2);
    float hmax = (form.z + form.y) * 1.25;
    float z0 = max(dot(t0, n) / an, 0.0);
    float dz = max(dot(d, n) / an, 0.02);
    float3 g = d - axis * (dot(d, n) / an);
    float3 G0 = t0 - axis * (dot(t0, n) / an);
    float s_end = max(hmax - z0, 0.0) / dz;
    float3 ag = abs(g);
    int m = ag.x > ag.y ? (ag.x > ag.z ? 0 : 2) : (ag.y > ag.z ? 1 : 2);
    int m1 = (m + 1) % 3, m2 = (m + 2) % 3;
    float gm = max(ag[m], 1e-4);
    int dir = g[m] < 0.0 ? -1 : 1;
    float3 u = sub + G0 * 256.0;
    float3 uf = floor(u);
    int3 PT = P + int3(uf);
    int3 c0 = PT >> sh;
    float3 f0 = (float3(PT - (c0 << sh)) + (u - uf)) / 256.0;
    // Slabs of cells across the ray's dominant axis m: three columns beside its ground track, in
    // each the three cells the terrain plane can cross (along mt, the axis nearest its normal).
    // The view ray walks from the eye down, so a hit ends it one slab later.
    int mt = abs(n[m1]) > abs(n[m2]) ? m1 : m2;
    int mo = mt == m1 ? m2 : m1;
    float nt = abs(n[mt]) > 1e-3 ? n[mt] : 1e-3;
    int ns = min(int(ceil(s_end * gm / cell)) + 2, 12);
    // A ray stands for a pixel: crowns (and their shadows) grow by half of it and fade across it, so
    // one narrower than a pixel keeps its mean share instead of flickering in and out.
    float grow = min(0.5 * abs(foot), 0.6 * form.x);
    float rmax = form.x * CONE_R * 1.25 * 1.17 + grow;
    float3 lat = cross(n, g);
    lat = lat / max(length(lat), 1e-4);
    float lat_max = rmax + 0.5 * cell * (abs(lat.x) + abs(lat.y) + abs(lat.z));
    float hn_max = 0.5 * cell * (1.0 + abs(n.x) + abs(n.y) + abs(n.z));
    float best = 0.0;
    float dzv = dot(d, axis);
    float dzs = abs(dzv) < 1e-3 ? 1e-3 : dzv;
    float3 dh = d - axis * dzv;
    float dh2 = max(dot(dh, dh), 1e-5);
    bool eye = foot > 0.0;
    foot = abs(foot);
    int stop = ns * 9;
    for (int i = 0; i < stop; i++)
    {
        int k = (eye ? ns - 1 - i / 9 : i / 9) - 1;
        int ab = i % 9;
        float along = (float(k) + 0.5) * cell - (dir > 0 ? f0[m] : cell - f0[m]);
        float3 Gk = f0 + g * clamp(along / gm, 0.0, s_end);
        int3 dc;
        dc[m] = k * dir;
        dc[mo] = int(floor(Gk[mo] / cell)) + ab % 3 - 1;
        float3 mid = (float3(dc) + 0.5) * cell - f0;
        dc[mt] = int(floor((f0[mt] - (n[m] * mid[m] + n[mo] * mid[mo]) / nt) / cell)) + ab / 3 - 1;
        int3 cc = c0 + dc;
        float3 cen = (float3(dc) + 0.5) * cell - f0;
        bool reach_in = abs(dot(cen, n)) < hn_max && abs(dot(cen, lat)) < lat_max;
        uint3 h = uint3(0xffffffffu, 0u, 0xffffffffu);
        if (reach_in)
            h = pcg3d(asuint(cc) ^ F.crown_seed.xyz);
        if (reach_in && float(h.x >> 8u) * (1.0 / 16777216.0) < pe && float(h.z >> 8u) * (1.0 / 16777216.0) < tm)
        {
            uint3 h2 = pcg3d(h ^ F.crown_seed.zxy);
            float3 q = (float3(dc) + float3(h2 >> 8u) * (1.0 / 16777216.0)) * cell - f0;
            float hn = dot(q, n);
            float3 base = q - n * hn; // from G0
            bool exists = abs(hn) < 0.5 * cell;
            float3 Oq = t0 - G0 - base;
            float3 Oqh = Oq - axis * dot(Oq, axis);
            float scq = -dot(Oqh, dh) / dh2;
            float3 near_q = Oqh + dh * scq;
            if (exists && dot(near_q, near_q) < rmax * rmax)
            {
                float sz = 0.45 + 0.8 * float((h.y >> 8u) & 65535u) / 65536.0;
                float H = (form.z + form.y) * sz;
                bool cone = float(h.y & 255u) >= dec * 256.0;
                float hb = max(form.z - form.y, 0.0) * sz * (cone ? CONE_BASE : 1.0);
                float3 O = t0 - G0 - base;
                float oz = dot(O, axis);
                float3 Oh = O - axis * oz;
                float sc = -dot(Oh, dh) / dh2; // closest approach to the stem
                float zc = clamp(oz + dzv * sc, hb, H);
                // Limb tiers: each side of the crown reaches out by its own amount per tier.
                float tier_m = max(H * 0.07, 0.35);
                float side = dot(cross(axis, dh), Oh + dh * sc) > 0.0 ? 1.0 : 0.0;
                uint3 th = pcg3d(uint3(h.z, uint(zc / tier_m), uint(side)));
                float vis_t = saturate(2.0 * tier_m / foot - 0.5);
                float reach = 1.0 + vis_t * (0.45 * float(th.x >> 8u) * (1.0 / 16777216.0) - 0.28);
                float R = form.x * sz * reach * (cone ? CONE_R : 1.0);
                float hc2 = max(0.5 * (H - hb), 0.1);
                float zn = (zc - hb) / hc2 - 1.0; // -1 base, 1 top
                float Rt = R * (cone ? 0.5 - 0.5 * zn : sqrt(max(1.0 - zn * zn, 0.0)));
                float cov = saturate(0.5 + 0.5 * (Rt - length(Oh + dh * sc)) / max(grow, 1e-3));
                R += grow;
                H += grow;
                float sa, sb;
                bool ok;
                if (cone)
                {
                    float kk = R / max(H - hb, 0.1);
                    float w = H - oz;
                    float A = dh2 - kk * kk * dzv * dzv;
                    A = abs(A) < 1e-5 ? 1e-5 : A;
                    float B = dot(Oh, dh) + kk * kk * w * dzv;
                    float C = dot(Oh, Oh) - kk * kk * w * w;
                    float D = B * B - A * C;
                    float sq = sqrt(max(D, 0.0));
                    float r1 = (-B - sq) / A, r2 = (-B + sq) / A;
                    float b1 = (hb - oz) / dzs, b2 = (H - oz) / dzs;
                    if (A > 0.0)
                    {
                        sa = r1; sb = r2;
                        ok = D > 0.0 && w - dzv * (-B / A) > 0.0;
                    }
                    else
                    {
                        // steep ray: inside the lower nappe on one side of its root
                        float rr = w - dzv * r1 > 0.0 ? r1 : r2;
                        sa = dzv > 0.0 ? -1e4 : rr;
                        sb = dzv > 0.0 ? rr : 1e4;
                        ok = true;
                    }
                    sa = max(sa, min(b1, b2));
                    sb = min(sb, max(b1, b2));
                }
                else
                {
                    float hh = max(0.5 * (H - hb), 0.1);
                    float w = oz - (H - hh);
                    float rz = R / hh;
                    float A = dh2 + rz * rz * dzv * dzv;
                    float B = dot(Oh, dh) + rz * rz * w * dzv;
                    float C = dot(Oh, Oh) + rz * rz * w * w - R * R;
                    float D = B * B - A * C;
                    float sq = sqrt(max(D, 0.0));
                    sa = (-B - sq) / A; sb = (-B + sq) / A;
                    ok = D > 0.0;
                }
                sa = max(sa, 0.0);
                float in_m = ok ? max(sb - sa, 0.0) : 0.0;
                r.len += in_m * cov;
                if (in_m > 0.0)
                    r.cov = 1.0 - (1.0 - r.cov) * (1.0 - cov);
                if (in_m > 0.25 && sb > best && (cov > 0.5 || r.hit < 0.5))
                {
                    best = sb;
                    r.hit = 1.0;
                    r.s = sb;
                    r.inside = in_m;
                    r.zrel = saturate((oz + dzv * sb) / H);
                    r.tint = 0.85 + 0.3 * float(h.y >> 8u) * (1.0 / 16777216.0);
                    r.kind_u = float(h.y & 255u) * (1.0 / 256.0);
                    r.tier = 1.0 + vis_t * (0.7 * float(th.y >> 8u) * (1.0 / 16777216.0) - 0.35);
                    if (eye && r.cov > 0.9)
                        stop = min(stop, (i / 9 + 2) * 9);
                }
                if (!eye && r.len > 4.0)
                    stop = i;
            }
        }
    }
    return r;
}

Fr lerp_fr(Fr a, Fr b, float t)
{
    Fr o;
    o.gv = lerp(a.gv, b.gv, t); o.kg = lerp(a.kg, b.kg, t); o.dg = lerp(a.dg, b.dg, t);
    o.kc_dir = lerp(a.kc_dir, b.kc_dir, t); o.kc_sky = lerp(a.kc_sky, b.kc_sky, t);
    o.kc_fill = lerp(a.kc_fill, b.kc_fill, t); o.kc_tr = lerp(a.kc_tr, b.kc_tr, t);
    return o;
}

// `stand_fractions` at the reference geometry (level ground seen from above, sun at zenith angle
// z0) of community `id` at cover c, from the table behind the forms (src/pass.rs reference_rows).
Fr reference_fractions(uint id, float c, float z0)
{
    uint n, stride;
    forms.GetDimensions(n, stride);
    uint first = n / (FORM_STRIDE + REF_ROWS) * FORM_STRIDE + id * REF_ROWS;
    float x = clamp(c / F.shape.y, 0.0, 1.0) * float(REF_C - 1u);
    float y = clamp(z0 / REF_Z_STEP, 0.0, float(REF_Z - 1u) - 1e-3);
    uint i = min(uint(x), REF_C - 2u), j = uint(y);
    uint a = first + 2u * (j * REF_C + i), b = a + 2u * REF_C;
    float fx = x - float(i), fy = y - float(j);
    float4 p = lerp(lerp(forms[a], forms[a + 2u], fx), lerp(forms[b], forms[b + 2u], fx), fy);
    float4 q = lerp(lerp(forms[a + 1u], forms[a + 3u], fx), lerp(forms[b + 1u], forms[b + 3u], fx), fy);
    Fr o;
    o.gv = p.x; o.kg = p.y; o.dg = p.z; o.kc_dir = p.w;
    o.kc_sky = q.x; o.kc_fill = q.y; o.kc_tr = q.z;
    return o;
}

// Stand on rock (ADR 0025 rest class 1, trees-conifer-0024): the cover at which community
// `id`'s crowns over rock ground `a_r` average to the canopy end member `a_c` at the
// reference geometry (the luminance the cover table uses), by bisection on the same clumped
// four-part model as the ground solve below. CPU twin: `rock_stand_cover` in src/lib.rs.
float rock_stand_cover(uint id, float3 a_c, float3 a_r, float3 up, float lat)
{
    if (forms[id * FORM_STRIDE].x <= 0.0)
        return 0.0; // barren ground has no crowns: the solve would leave a trace of them, and NaN
    float3 rho = forms[id * FORM_STRIDE + 1u].rgb;
    float3 tau = forms[id * FORM_STRIDE + 2u].rgb;
    float z0 = abs(lat - F.refl.x);
    float mu0 = cos(z0);
    float d = F.refl.z;
    float s0 = (1.0 - d) / mu0;
    float rt0 = s0 * mu0 + d;
    float target = a_c.r * F.unmix.x + a_c.g * F.unmix.y;
    float lo = 0.0, hi = F.unmix.z;
    float ylo = a_r.r * F.unmix.x + a_r.g * F.unmix.y, yhi = target;
    for (int it = 0; it < 6; it++)
    {
        float c = 0.5 * (lo + hi);
        float occ = F.rock.y < 0.5 ? 1.0 : clump_occupancy(c); // on rock no clumps (ADR 0025 amendment)
        Fr fr = reference_fractions(id, min(c / max(occ, 1e-6), F.shape.y), z0);
        float3 qg = fr.kg * s0 * mu0 + fr.gv * fr.dg * d + fr.gv * (1.0 - fr.dg) * a_c;
        float3 qc = fr.kc_dir * s0 + fr.kc_sky * d + fr.kc_fill * a_c;
        float3 qct = rho * qc + tau * (fr.kc_tr * s0);
        float3 A = (a_r * (occ * qg + (1.0 - occ) * rt0) + occ * qct) / rt0;
        float y = A.r * F.unmix.x + A.g * F.unmix.y;
        bool above = y > target;
        lo = above ? c : lo;
        ylo = above ? y : ylo;
        hi = above ? hi : c;
        yhi = above ? yhi : y;
    }
    return yhi < target ? lerp(lo, hi, saturate((ylo - target) / max(ylo - yhi, 1e-6))) : 0.5 * (lo + hi);
}

// CPU twin: `pixel_cover` in src/lib.rs. Cover of a pixel of albedo `alb` from community
// `id`'s table (rows 3..6): 0 where at least as bright as the open matrix.
// CPU twin: `aspect_within` in src/lib.rs. The aspect term of normal n minus that of the
// 30 m cell's plane n30.
float aspect_within(float3 n, float3 n30, float3 south, float lat)
{
    return tan(clamp(lat, -1.4, 1.4)) * dot(n - n30, south);
}

float pixel_cover(uint id, float3 alb)
{
    float y = 0.5 * (alb.r * F.unmix.x + alb.g * F.unmix.y);
    float prev = forms[id * FORM_STRIDE + 3u].x;
    if (y >= prev)
        return 0.0;
    for (uint k = 1u; k < 16u; k++)
    {
        float tk = forms[id * FORM_STRIDE + 3u + k / 4u][k % 4u];
        if (y >= tk)
            return (float(k) - 1.0 + (prev - y) / max(prev - tk, 1e-9)) / 15.0 * F.unmix.z;
        prev = tk;
    }
    return F.unmix.z;
}

// Direct light on a tree of pixel px. On a crest seen from its shaded side the trees stand up into
// the light the slope below them does not get: only the clouds' share of the shadow counts there.
float stand_sun(int2 px, float ndl, bool rim)
{
    if (F.sun.w < 0.5)
        return 1.0;
    float s = saturate(sun_vis.Load(int3(px, 0)));
    return rim ? lerp(max(s, F.sky_w.w > 0.5 ? sky_vis.Load(int3(px, 0)).y : 1.0), s, smoothstep(0.0, 0.2, ndl)) : s;
}

// The stand at pixel px. With rim.on: rgb the mapped trees' radiance times alpha, a their opacity,
// and the other crowns' stand in rim_stand.
float4 stand_pixel(int2 px, uint2 size, Rim rim)
{
    float4 rim_o = float4(0.0, 0.0, 0.0, 0.0);
    rim_stand.cover = 0.0;
    rim_stand.weight = 0.0;
    float depth = vis_depth.Load(int3(px, 0));
    float4 outv = float4(0.0, 0.0, 0.0, 0.0);
    if (depth > 0.0)
    {
        float3 p = rel_at(px, size);
        float dist = length(p);
        float near_w = smoothstep(F.ramp.x, F.ramp.y, dist);
        if (near_w > 0.0 || F.hand.z > 0.5)
        {
            int k = int(F.sun_w.w);
            float3 dx = diff_axis(p, rel_at(px + int2(k, 0), size), rel_at(px - int2(k, 0), size));
            float3 dy = diff_axis(p, rel_at(px + int2(0, k), size), rel_at(px - int2(0, k), size));
            float3 n = cross(dx, dy);
            float nl = length(n);
            n = nl > 0.0 ? n / nl : -p / dist;
            if (dot(n, p) > 0.0)
                n = -n;
            // Geodetic vertical with one height correction (exact to centimetres at 3 km).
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

            // Community at the footprint's level: 4.2 m leaves at 21; the crop stops at 20.
            uint3 key = cube_key(up);
            int lev = clamp(21 - int(ceil(log2(max(foot / 4.2, 1.0)))), 12, 20);
            uint wd = state_filtered(key.x, key.y, key.z, uint(lev));
            uint id0 = wd & 1023u, id1 = (wd >> 10u) & 1023u;
            // Conifers come from the tree map where it reaches and a tree still spans a pixel's
            // height; block by block, so the change is ragged (ADR 0090).
            MapPoint mp = map_point(p);
            float2 edge = min(mp.cell, float(MAP_N) - mp.cell);
            float mh = float(pcg3d(uint3(uint2(int2(floor(mp.cell)) >> 3), 77u)).x >> 8u) / 16777216.0;
            bool mapped = F.map_o.w > 0.5 && min(edge.x, edge.y) > 30.0 + 90.0 * mh && foot < 3.5 + 2.5 * mh;
            float w0 = float((wd >> 20u) & 255u) / 255.0;
            // Terrain albedo from its shade over its Lambert weights at this normal.
            float3 l = F.sun.xyz;
            float sky_n = 0.6 + 0.4 * dot(n, up);
            float ndl = max(dot(n, l), 0.0);
            float3 up_flat = F.sun_w.rgb * max(dot(up, l), 0.0) + F.sky_w.rgb;
            float3 den = max(F.sun_w.rgb * ndl + F.sky_w.rgb * sky_n, 0.25 * up_flat);
            float3 alb = surface_ldr.Load(int3(px, 0)).rgb / max(den, float3(1e-6, 1e-6, 1e-6));
            // Rock (ADR 0025): the stand covers the non-rock part of the pixel, whose albedo is
            // the cell's without its rock fraction; the resolve composites rock and the rest.
            bool rock_field = false;
            bool on_rock = false; // rest class 1: crowns over rock ground (gap_rock)
            float3 gap_rock = float3(0.0, 0.0, 0.0);
            bool rock_cover_measured = false; // class 1: lidar tree cover (ADR 0025 decision 7)
            float rock_cover = 0.0;
            if (F.rock.x > 0.5)
            {
                RockMix rm = rock_unmix(geology_rock.Load(int3(px, 0)), alb, F.rock_ends);
                if (rm.valid)
                {
                    alb = rm.a_rest;
                    rock_field = true;
                    on_rock = rm.stand_on_rock;
                    gap_rock = rm.gap;
                    rock_cover_measured = rm.cover_measured;
                    rock_cover = rm.cover;
                    // ADR 0025 amendment (class 1): the crowns stand over rock filling the whole
                    // pixel and match the cell's albedo f a_rock + (1 - f) a_rest. The cell's f,
                    // not the pixel's e: the crowns' existence, size and spacing must not change
                    // from pixel to pixel, or a crown breaks into pixel-grid speckle (per-pixel e
                    // did that, gallery 1102).
                    if (on_rock && F.rock.y < 0.5)
                        alb = rm.f * rm.gap + (1.0 - rm.f) * rm.a_rest;
                }
            }
            // Sky light now, occluded by the horizons (the albedo estimate above uses the plain
            // weights, as the resolve divides terrain's shade by them).
            float3 sky_k = F.sky_w.rgb * sky_factor(px, dot(n, up), alb);
            if (id0 < ECO_W_WATER)
            {
                // Aspen groves by clone (ADR 0113): the June albedo of a grove or its glade.
                AspenFar asp;
                asp.grove = 0.0;
                asp.season = float3(1.0, 1.0, 1.0);
                float asp_share = max(-forms[id0 * FORM_STRIDE + 7u].w, 0.0) * w0 + (id1 < ECO_W_WATER ? max(-forms[id1 * FORM_STRIDE + 7u].w, 0.0) * (1.0 - w0) : 0.0);
                if (asp_share > 0.0 && !on_rock)
                {
                    asp = aspen_far(key, asp_share, foot, F.crowns_v.z, hh);
                    alb = lerp(alb, ASPEN_JUNE, 0.8 * asp.grove);
                }
                float4 f0 = forms[id0 * FORM_STRIDE];
                float4 f1 = id1 < ECO_W_WATER ? forms[id1 * FORM_STRIDE] : float4(f0.xyz, 0.0);
                float4 c0 = forms[id0 * FORM_STRIDE + 1u];
                float4 c1 = id1 < ECO_W_WATER ? forms[id1 * FORM_STRIDE + 1u] : float4(c0.rgb, c0.w);
                // Per-pixel cover (trees-conifer-0018): unmixed from this pixel's albedo with
                // the gap fixed at the open matrix, where the June table has the community.
                float cv0 = fmod(forms[id0 * FORM_STRIDE + 2u].w, 2.0) > 0.5 ? pixel_cover(id0, alb) : f0.w;
                float cv1 = id1 < ECO_W_WATER ? (fmod(forms[id1 * FORM_STRIDE + 2u].w, 2.0) > 0.5 ? pixel_cover(id1, alb) : f1.w) : 0.0;
                bool own_shape = true; // the community's crowns, which the reference table holds
                // On rock: the cover whose crowns and rock gaps average to the canopy member.
                if (on_rock)
                {
                    cv0 = rock_stand_cover(id0, alb, gap_rock, up, lat);
                    cv1 = id1 < ECO_W_WATER ? rock_stand_cover(id1, alb, gap_rock, up, lat) : 0.0;
                    // ADR 0025 decision 7: where lidar measured the cell's tree cover (map view,
                    // trees over 3 m), that is the cover; the solve above only where it did not.
                    // The crowns' colour then carries the cell's albedo (kc below, the mean pin).
                    if (rock_cover_measured && F.rock.y < 0.5)
                    {
                        cv0 = min(rock_cover, F.unmix.z);
                        cv1 = cv0;
                        // trees-conifer-0028: crown shape measured from the 2013 lidar's 1 m CHM
                        // (tools/crown_shape_chm.py; 31,299 segmented crowns on class 1 cells of
                        // five face tiles), as a function of the cell's measured cover c: radius
                        // 1.4 to 2.3 m, r / b 0.94 to 0.66, hc / b 2.15 to 1.70 from c 0.05 to 0.6.
                        // The community forms (crown base 10 to 13 m) overshaded by 0.10 above c 0.25.
                        if (F.rock.z > 0.5)
                        {
                            float c = saturate(rock_cover);
                            float r = 1.3 + 1.6 * c;
                            float b = r / (0.94 - 0.5 * c);
                            f0.xyz = float3(r, b, b * (2.15 - 0.8 * c));
                            f1.xyz = f0.xyz;
                            own_shape = false;
                        }
                    }
                }
                // Communities another layer draws in full (forms row 7 y, shrubs-0002) keep no stand cover.
                float drawn0 = rim.on ? 0.0 : forms[id0 * FORM_STRIDE + 7u].y;
                float drawn1 = rim.on || id1 >= ECO_W_WATER ? 0.0 : forms[id1 * FORM_STRIDE + 7u].y;
                float map0 = mapped && (on_rock || forms[id0 * FORM_STRIDE + 7u].w > 0.5) ? 0.0 : 1.0;
                float map1 = mapped && (on_rock || (id1 < ECO_W_WATER && forms[id1 * FORM_STRIDE + 7u].w > 0.5)) ? 0.0 : 1.0;
                float m0 = map0 * w0 * cv0 * (1.0 - drawn0);
                float m1 = map1 * (id1 < ECO_W_WATER ? (1.0 - w0) * cv1 * (1.0 - drawn1) : (1.0 - w0) * cv1);
                // deciduous shares (leaf-off below, after the June solve)
                float dec0 = forms[id0 * FORM_STRIDE + 7u].z;
                float dec1 = id1 < ECO_W_WATER ? forms[id1 * FORM_STRIDE + 7u].z : dec0;
                bool per_pixel = fmod(forms[id0 * FORM_STRIDE + 2u].w, 2.0) > 0.5;
                // shrub thicket share of the pixel's stand (no explicit crowns there)
                float thicket0 = !on_rock && forms[id0 * FORM_STRIDE + 2u].w > 1.5 ? 1.0 : 0.0;
                float thicket1 = !on_rock && id1 < ECO_W_WATER && forms[id1 * FORM_STRIDE + 2u].w > 1.5 ? 1.0 : 0.0;
                float cover = rim.trees ? 0.0 : m0 + m1;
                if (cover > 1e-3)
                {
                    // Cover-weighted form and crown colour of the two communities.
                    float t1 = m1 / cover;
                    float4 form = float4(lerp(f0.xyz, f1.xyz, t1), 0.0);
                    float3 rho_c = lerp(c0.rgb, c1.rgb, t1);
                    float3 tau0 = forms[id0 * FORM_STRIDE + 2u].rgb;
                    float3 tau_c = lerp(tau0, id1 < ECO_W_WATER ? forms[id1 * FORM_STRIDE + 2u].rgb : tau0, t1);
                    float near_flag = lerp(c0.w, c1.w, t1);
                    float w = near_w * lerp(1.0, smoothstep(F.ramp.z, F.ramp.w, dist), near_flag);
                    // The canopy closes behind the drawn aspen stems, which thin with distance.
                    w = max(w, asp.grove * smoothstep(240.0, 700.0, dist));

                    // Clumps (step 3).
                    // On rock too (ADR 0091): the lidar cover is a 38 m mean, and within it the
                    // trees root in the hollows and draws, not evenly over the slabs.
                    float occ_mean = clump_occupancy(cover);

                    // Terrain moves the clumps (step 3b): stands favour slopes facing away from
                    // the sun and concave ground (gullies, draws), thin on sunny faces and
                    // ridges, and stop on cliffs. T shifts the clump threshold in units of the
                    // noise's standard deviation, so fbm stays the residual.
                    //  - insolation: the aspect part of the slope's equinox-noon irradiance over
                    //    level ground, tan(lat) n.south (30 degree north face -0.43, south +0.43
                    //    at 40.7 N; east and west 0);
                    //  - concavity: depth of the ground below the 30 m neighbours along n,
                    //    from vis.depth at 30 m ground spacing (3 m counts as 1);
                    //  - cliffs: slopes past F.topo.z..w degrees carry no stand.
                    float3 south = -normalize(float3(0.0, 0.0, 1.0) - up * up.z);
                    // Aspect part only (CPU twin: aspect_insolation): zero mean over aspects,
                    // so steepness alone does not thicken the stands (owner view, trees-conifer-0017).
                    float ins = tan(clamp(lat, -1.4, 1.4)) * dot(n, south);
                    float conc = 0.0;
                    {
                        // Ring of 8 taps at the 30 m spacing against a centre averaged over 4
                        // taps at an eighth of it: single-pixel relief (materials, terrain_micro)
                        // no longer speckles the measure (trees-conifer-0016).
                        int sp = int(clamp(F.topo.y / foot, 2.0, 64.0));
                        int sc = max(sp / 8, 1);
                        float3 ring = float3(0.0, 0.0, 0.0), ctr = float3(0.0, 0.0, 0.0);
                        float r2 = 0.0;
                        bool ok = true;
                        float3 qa[4];
                        for (int k = 0; k < 8; k++)
                        {
                            float ang = float(k) * 0.7853982;
                            int2 o = int2(round(float(sp) * float2(cos(ang), sin(ang))));
                            float3 q = rel_at(px + o, size);
                            float dq = length(q);
                            ok = ok && dq > 0.7 * dist && dq < 1.43 * dist;
                            ring += q;
                            r2 += dot(q - p, q - p);
                            if (k % 2 == 0)
                            {
                                qa[k / 2] = q;
                                int2 oc = int2(round(float(sc) * float2(cos(ang), sin(ang))));
                                ctr += rel_at(px + oc, size);
                            }
                        }
                        ring *= 0.125;
                        ctr *= 0.25;
                        r2 *= 0.125;
                        // Height of the ring's mean over the centre along n, scaled to 30 m.
                        float h = dot(n, ring - ctr) * (F.topo.y * F.topo.y) / max(r2, 1.0);
                        conc = ok ? clamp(h / 3.0, -2.0, 2.0) : 0.0;
                        // Where the measured June cover sets the stand, the 30 m albedo already
                        // shows the denser north faces: keep only the aspect within the cell (the
                        // pixel's normal against the plane through the 30 m taps), zero mean over
                        // it (rule 4, trees-conifer-0018).
                        if (per_pixel)
                        {
                            float3 n30 = cross(qa[2] - qa[0], qa[3] - qa[1]);
                            float l30 = length(n30);
                            n30 = l30 > 0.0 ? n30 / l30 : n;
                            if (dot(n30, n) < 0.0)
                                n30 = -n30;
                            ins = ok && l30 > 0.0 ? aspect_within(n, n30, south, lat) : 0.0;
                        }
                    }
                    float tshift = -F.topo.x * ins + conc;
                    if (on_rock && foot < 3.5)
                    {
                        // Cracks and ledge feet: on the rock faces the 2013 lidar's crowns stand 3.6 times
                        // denser in the 7 m hollows than on the ribs (README, 0029).
                        int s7 = int(clamp(7.0 / foot, 2.0, 32.0));
                        float3 r7 = 0.25 * (rel_at(px + int2(s7, 0), size) + rel_at(px - int2(s7, 0), size) + rel_at(px + int2(0, s7), size) + rel_at(px - int2(0, s7), size));
                        if (length(r7 - p) < 20.0)
                            tshift += clamp(dot(n, r7 - p) / 0.7, -2.0, 2.0) * (1.0 - smoothstep(2.0, 3.5, foot));
                    }
                    if (foot > 1.0)
                    {
                        // Draws: forest fills the gullies and leaves the ribs between them bare. Ring of 8
                        // taps at 120 m against the pixel; 8 m of depth is one noise standard deviation.
                        int sd = int(clamp(120.0 / foot, 2.0, 120.0));
                        float3 rd = float3(0.0, 0.0, 0.0);
                        float rr = 0.0, okd = smoothstep(1.0, 1.5, foot);
                        for (int kd = 0; kd < 8; kd++)
                        {
                            float ad = float(kd) * 0.7853982;
                            float3 qd = rel_at(px + int2(round(float(sd) * float2(cos(ad), sin(ad)))), size);
                            float dd = length(qd) / dist;
                            okd *= smoothstep(0.88, 0.92, dd) * (1.0 - smoothstep(1.10, 1.14, dd));
                            rd += 0.125 * qd;
                            rr += 0.125 * dot(qd - p, qd - p);
                        }
                        tshift += okd * clamp(dot(up, rd - p) * (14400.0 / max(rr, 1.0)) / 8.0, -3.75, 3.75);
                    }
                    float slope_deg = degrees(acos(clamp(dot(n, up), -1.0, 1.0)));
                    // the slope fade only where geology.rock has no data (outside its box)
                    float rock = rock_field ? 1.0 : 1.0 - smoothstep(F.topo.z, F.topo.w, slope_deg);
                    float zt0 = phi_inv(1.0 - occ_mean);
                    float occ = occ_mean < 0.999 ? noise_cdf(tshift - zt0) : occ_mean;
                    if (F.dbg.y > 0.5 && occ_mean < 0.999)
                    {
                        float3 u = p * 256.0 + F.cam_frac.xyz;
                        float3 ui = floor(u);
                        LatticePoint3 lp;
                        lp.p = F.cam_units.xyz + int3(ui);
                        lp.sub = u - ui;
                        uint no = uint(F.cam_frac.w);
                        float var_all = 0.0, var_kept = 0.0, z = 0.0;
                        float3 gz = float3(0.0, 0.0, 0.0);
                        for (uint o = 0u; o < no; o++)
                        {
                            float amp = asfloat(F.off[o].w);
                            float mk = saturate((exp2(float(F.oct[o].w) - 8.0) / foot - 2.0) * 0.5);
                            // Per-pixel cover already carries the measured pattern above 30 m.
                            if (per_pixel && F.oct[o].w > uint(F.unmix.w))
                                mk = 0.0;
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
                        float keep = sqrt(var_kept / max(var_all, 1e-12));
                        if (keep > 1e-3)
                        {
                            float norm = F.refl.w / sqrt(var_kept);
                            float zn = z * norm;
                            float zt = zt0 - tshift;
                            // Edge no sharper than the pixel: the normalized noise changes by
                            // |grad| x footprint across one pixel (gradient per 2^-8 m unit).
                            float hw = max(F.shape.x, 0.5 * length(gz) * norm * 256.0 * foot);
                            float fine = smoothstep(zt - hw, zt + hw, zn);
                            occ = lerp(occ, fine, keep);
                        }
                    }
                    if (uint(F.dbg.x) == 9u) occ = occ_mean; // debug: no terrain or clump shift
                    if (uint(F.dbg.x) == 10u) occ = occ_mean; // debug: cliffs only (bare terrain on them, below)
                    float c_in = min(cover / occ_mean, F.shape.y);
                    // The cover is per map-view (horizontal) area, as the satellites measure it;
                    // crowns stand per horizontal area, so per unit of sloped surface there are
                    // cos(slope) as many (CPU twin: surface_cover). The statistics and the crown
                    // lattice count per surface area, so they take c_s; the level reference
                    // (albedo solve) keeps c_in.
                    float c_s = surface_cover(c_in, dot(n, up));

                    // Fractions now and at the reference geometry (step 4).
                    float3 v = -p / dist;
                    // Reference sun: noon of the albedo composite at this latitude.
                    float z0 = abs(lat - F.refl.x);
                    float mu0 = cos(z0);
                    Fr fr = stand_fractions(c_s, form, v, l, n, up);
                    // Reference: level ground (terrain's albedo is a community mean without a
                    // slope term), horizontal irradiance 1, diffuse share d.
                    Fr f0r;
                    if (own_shape)
                    {
                        f0r = reference_fractions(id0, c_in, z0);
                        if (t1 > 0.0)
                            f0r = lerp_fr(f0r, reference_fractions(id1, c_in, z0), t1);
                    }
                    else
                    {
                        float3 north = normalize(float3(0.0, 0.0, 1.0) - up * up.z);
                        f0r = stand_fractions(c_in, form, up, mu0 * up - sign(lat - F.refl.x) * sin(z0) * north, up, up);
                    }
                    float d = F.refl.z;
                    float s0 = (1.0 - d) / mu0;
                    float rt0 = s0 * mu0 + d;

                    float vis = stand_sun(px, ndl, false);

                    // Canopy fill (CPU twin: canopy_fill): one bounce off the surrounding stand,
                    // at the reference (horizontal irradiance 1) and now.
                    float3 qg = f0r.kg * s0 * mu0 + f0r.gv * f0r.dg * d + f0r.gv * (1.0 - f0r.dg) * alb;
                    float3 qc = f0r.kc_dir * s0 + f0r.kc_sky * d + f0r.kc_fill * alb;
                    float3 qct = rho_c * qc + tau_c * (f0r.kc_tr * s0); // crowns at the reference, transmission included
                    float3 fill = alb * (F.sun_w.rgb * max(dot(up, l), 0.0) * vis + sky_k);

                    // Ground reflectance solved per channel (step 5), then the radiance (step 6).
                    // Solved over the area-mean occupancy (the albedo is a 500 m mean); the
                    // radiance below uses the local membership occ.
                    float3 mden = max(occ_mean * qg + (1.0 - occ_mean) * rt0, float3(1e-6, 1e-6, 1e-6));
                    float3 rg_raw = (alb * rt0 - occ_mean * qct) / mden;
                    float3 rg = clamp(rg_raw, float3(F.limits.x, F.limits.x, F.limits.x), float3(F.limits.y, F.limits.y, F.limits.y));
                    if (on_rock)
                    {
                        // The ground is the rock; the crowns' colour carries the rest of the
                        // canopy member per channel (the cover matched its luminance).
                        rg = gap_rock;
                        float3 kc = clamp((alb * rt0 - rg * mden) / max(occ_mean * qct, float3(1e-9, 1e-9, 1e-9)), float3(0.85, 0.85, 0.85), float3(2.0, 2.0, 2.0));
                        rho_c *= kc;
                        tau_c *= kc;
                        qct *= kc;
                    }
                    // A per-channel subtraction can leave green below both red
                    // and blue in a gap. Use the cell chromaticity where that
                    // solve is unstable, retaining the solved ground luminance.
                    // The common factor below still pins the reference RGB mean.
                    if (!on_rock)
                    {
                        float3 y = float3(0.2126, 0.7152, 0.0722);
                        float gy = dot(rg, y);
                        float3 anchor = clamp(alb * (gy / max(dot(alb, y), 1e-6)), F.limits.x, F.limits.y);
                        float deficit = 0.5 * (rg.r + rg.b) - rg.g;
                        rg = lerp(rg, anchor, smoothstep(0.0, 0.25 * gy, deficit));
                    }
                    // Past the bounds a common factor carries the mean (CPU twin: stand_radiance).
                    float3 kfix = alb * rt0 / max(rg * mden + occ_mean * qct, float3(1e-9, 1e-9, 1e-9));
                    rg *= kfix;
                    rho_c *= kfix;
                    tau_c *= kfix;
                    float3 tg = fr.kg * F.sun_w.rgb * ndl * vis + fr.gv * fr.dg * sky_k * sky_n + fr.gv * (1.0 - fr.dg) * fill;
                    float3 tc = fr.kc_dir * F.sun_w.rgb * vis + fr.kc_sky * sky_k + fr.kc_fill * fill;
                    float3 lin = rg * tg + rho_c * tc + tau_c * (fr.kc_tr * F.sun_w.rgb * vis);
                    // Rule 4 at this geometry too (CPU twin: view_mean_factor): the clump-mean
                    // radiance equals the bare terrain's, one factor on ground and crowns.
                    float3 tgap = F.sun_w.rgb * ndl * vis + sky_k * sky_n;
                    float3 kv = clamp(alb * tgap / max(occ_mean * lin + (1.0 - occ_mean) * rg * tgap, float3(1e-9, 1e-9, 1e-9)), float3(F.limits.z, F.limits.z, F.limits.z), float3(F.limits.w, F.limits.w, F.limits.w));
                    rg *= kv;
                    rho_c *= kv;
                    tau_c *= kv;
                    lin *= kv;

                    // Leaf-off (ADR 0038 point 4): solved and pinned above on the June canopy (the
                    // albedo is June's); the deciduous share then keeps LEAF_OFF_COVER of its
                    // cover as bare stems at bark reflectance (not scaled by the June pins),
                    // opaque. The solved ground stays.
                    if (asp.grove > 0.0 && F.refl.y < 0.5)
                    {
                        float3 k = lerp(float3(1.0, 1.0, 1.0), asp.season, asp.grove);
                        rho_c *= k;
                        tau_c *= k;
                        rg *= lerp(float3(1.0, 1.0, 1.0), k, 0.6); // litter and small stems
                        lin = rg * tg + rho_c * tc + tau_c * (fr.kc_tr * F.sun_w.rgb * vis);
                    }
                    float dec = lerp(dec0, dec1, t1);
                    // Autumn (ADR 0130): the deciduous share turns, thins to the leaf-off cover and
                    // drops its leaves on the solved ground. A grove's clones have turned above.
                    float4 season = season_canopy.Load(int3(px, 0));
                    float4 season_g = season_ground.Load(int3(px, 0));
                    uint aut_kind = AUT_NONE;
                    float aut_days = 0.0;
                    float3 aut_summer = rho_c, aut_mean = rho_c;
                    if (F.refl.y < 0.5 && (season.a < 0.996 || any(abs(season_g.rgb - 1.0) > 0.004)))
                    {
                        aut_kind = autumn_unpack(season_g.a, aut_days);
                        dec += dec > 0.004 ? (1.0 - dec) * autumn_aspen_share(alb, hh) : 0.0;
                        float keep = autumn_mean(aut_kind, aut_days, 3.0, 0.5, 1.0).keep;
                        aut_summer = rho_c;
                        c_in *= 1.0 - dec * (1.0 - LEAF_OFF_COVER) * (1.0 - keep);
                        c_s = surface_cover(c_in, dot(n, up));
                        fr = stand_fractions(c_s, form, v, l, n, up);
                        float other = dec * (1.0 - asp.grove);
                        rho_c = lerp(rho_c, autumn_over(rho_c, season.rgb, season.a), other);
                        tau_c = lerp(tau_c, autumn_over(tau_c, season.rgb, season.a) * keep, other);
                        aut_mean = rho_c;
                        // The ground takes the terrain's hue at its own brightness: the per-channel
                        // solve above can leave a gap far greener than the terrain.
                        float3 lum = float3(0.2126, 0.7152, 0.0722);
                        rg = lerp(rg, alb * (dot(rg, lum) / max(dot(alb, lum), 1e-5)), (1.0 - season.a) * (1.0 - asp.grove));
                        rg = autumn_floor(rg, F.crowns_v.z, hh);
                        tg = fr.kg * F.sun_w.rgb * ndl * vis + fr.gv * fr.dg * sky_k * sky_n + fr.gv * (1.0 - fr.dg) * fill;
                        tc = fr.kc_dir * F.sun_w.rgb * vis + fr.kc_sky * sky_k + fr.kc_fill * fill;
                        lin = rg * tg + rho_c * tc + tau_c * (fr.kc_tr * F.sun_w.rgb * vis);
                    }
                    if (F.refl.y > 0.5 && dec > 0.0)
                    {
                        c_in *= 1.0 - dec * (1.0 - LEAF_OFF_COVER);
                        c_s = surface_cover(c_in, dot(n, up));
                        fr = stand_fractions(c_s, form, v, l, n, up);
                        rho_c = lerp(rho_c, LEAF_OFF_BARK, dec);
                        tau_c *= 1.0 - dec;
                        tg = fr.kg * F.sun_w.rgb * ndl * vis + fr.gv * fr.dg * sky_k * sky_n + fr.gv * (1.0 - fr.dg) * fill;
                        tc = fr.kc_dir * F.sun_w.rgb * vis + fr.kc_sky * sky_k + fr.kc_fill * fill;
                        lin = rg * tg + rho_c * tc + tau_c * (fr.kc_tr * F.sun_w.rgb * vis);
                    }

                    // Snow (ADR 0038): solved and pinned snow-free above (the June albedo); the
                    // snow then covers every ground term by its cover r before canopy hiding (the
                    // crowns here do the hiding) and loads the crowns' upward share, about half
                    // their surface as seen (k_load 0.5), for the interception share a.
                    float3 alb_g = alb; // the bare (cliff) ground, snow included
                    if (F.rock.w > 0.5)
                    {
                        float4 sg = snow_ground.Load(int3(px, 0));
                        float r_s = saturate(sg.r);
                        float k_load = 0.5 * saturate(sg.a);
                        if (F.plant_snow.x >= 0.0)
                        {
                            float scour = smoothstep(1.0, 10.0, length(F.plant_snow.yz));
                            k_load = 0.5 * F.plant_snow.x * (1.0 - .57 * scour) * (1.0 - .67 * F.plant_snow.w);
                        }
                        // Class 1 (crowns over rock, drawn through the resolve's rock composite): the
                        // resolve already puts snow_ice.surface on the rock, so the stand's ground
                        // keeps the rock (only the crowns take the load); else snow twice.
                        bool cls1 = on_rock && uint(F.dbg.x) == 0u && w * rock > 0.999 && F.rock.y < 0.5;
                        if (cls1)
                            r_s = 0.0;
                        if (r_s > 0.0 || k_load > 0.0)
                        {
                            float3 a_s = float3(sg.g, sg.g, sg.g);
                            rg = lerp(rg, a_s, r_s);
                            rho_c = lerp(rho_c, a_s, k_load);
                            tau_c *= 1.0 - k_load;
                            alb_g = lerp(alb, a_s, r_s);
                            fill = alb_g * (F.sun_w.rgb * max(dot(up, l), 0.0) * vis + sky_k);
                            tg = fr.kg * F.sun_w.rgb * ndl * vis + fr.gv * fr.dg * sky_k * sky_n + fr.gv * (1.0 - fr.dg) * fill;
                            tc = fr.kc_dir * F.sun_w.rgb * vis + fr.kc_sky * sky_k + fr.kc_fill * fill;
                            lin = rg * tg + rho_c * tc + tau_c * (fr.kc_tr * F.sun_w.rgb * vis);
                        }
                    }

                    // Explicit crowns where they resolve (crown radius over the footprint), the
                    // statistics above everywhere else: the same fractions drawn as crowns, so the
                    // expected value stays the statistical one (src/lib.rs `crown_radii`).
                    float3 lgap = rg * tgap;
                    float3 L = occ * lin + (1.0 - occ) * lgap;
                    float gk = -1.0; // debug 13: the member ground's luminance factor before its clamp
                    float crown_px = -1.0; // debug: 1 crown pixel, 0 ground pixel, -1 statistics
                    float3 lp_rock = float3(0.0, 0.0, 0.0); // class 1: the explicit pixel's crown radiance x alpha
                    float a_exp = 0.0; // class 1: its alpha over the rock (1 crown, ds shadowed rock, 0 lit rock)
                    // Class 1: shares of the rock's own radiance (direct ds, sky 1 - ds) that the
                    // stand's ground terms keep: a crown's shadow removes the direct light, the
                    // crowns occlude the sky (1 - dg), and the canopy fill (green, scattered by the
                    // crowns) comes in instead, so shadows are dark green-grey, not sky blue.
                    float ds = 0.0;
                    {
                        float3 sdir = F.sun_w.rgb * ndl * vis;
                        float3 Yw = float3(0.2126, 0.7152, 0.0722);
                        ds = dot(sdir, Yw) / max(dot(sdir + sky_k * sky_n, Yw), 1e-9);
                    }
                    float3 fill_g = rg * (1.0 - fr.dg) * fill; // the ground's canopy fill radiance
                    float3 dbg_cls = float3(0.0, 0.0, 0.0); // debug 11: crown lit / crown self-shadowed / gap lit / gap shadowed
                    float wc = F.dbg.z > 0.5 ? smoothstep(F.crowns.z, F.crowns.w, form.x / foot) : 0.0;
                    // Shrub thickets (oak, maple) are one continuous low-relief canopy: no crowns.
                    wc *= 1.0 - lerp(thicket0, thicket1, t1);
                    float3 lin_stat = lin; // class 1 output: the statistics before the explicit crowns
                    if (rim.on)
                    {
                        rim_stand.cover = min(occ * c_in, 0.95);
                        rim_stand.form = form.xyz;
                        rim_stand.dec = dec;
                        rim_stand.weight = saturate(w * rock);
                        // Seen edge-on a crown is no brighter than the canopy with its shaded gaps.
                        rim_stand.light = min(max(lin_stat - rg * tg, float3(0.0, 0.0, 0.0)) / max(1.0 - fr.gv, 1e-3), lin_stat);
                        wc = 0.0;
                    }
                    if (wc > 0.0 && occ > 0.0)
                    {
                        float cv = dot(v, n), cl = dot(l, n);
                        // Project the same bent crown centre into both rays.
                        // The search point moves, the hashed base cells stay put.
                        float3 crownCenter = form.z * up + stand_sway(F.wind_field, p, form.z);
                        float lam = min(-log(1.0 - min(c_s, 0.999)) / (PI * form.x * form.x), 1.0 / (F.crowns.x * F.crowns.x));
                        float pe = lam * F.crowns.x * F.crowns.x;
                        float tm = member_threshold(occ, c_s, form.x);
                        float cva = max(cv, 0.05);
                        float3 uu = p * 256.0 + F.cam_frac.xyz;
                        float3 ufl = floor(uu);
                        int3 P = F.cam_units.xyz + int3(ufl);
                        float3 sub = uu - ufl;
                        // Volume crowns (ADR 0091): the view ray from the ground to the eye, then the sun
                        // ray from the point one extinction length inside the crown, or from the
                        // ground.
                        float dec_c = dec; // the drawn cones and domes match the autumn colours
                        float3 axis = normalize(crownCenter);
                        // equivalent disc of the crown's projection along the view, for drawn_share
                        float Rb = form.x * lerp(CONE_R, 1.0, dec_c);
                        float cu = abs(dot(v, axis));
                        float side_a = Rb * 2.0 * form.y * lerp(1.0, 0.5 * PI, dec_c);
                        float rv = sqrt(sqrt(side_a * side_a * (1.0 - cu * cu) + PI * PI * Rb * Rb * Rb * Rb * cu * cu) / PI);
                        TreeHit tv;
                        tv.hit = 0.0; tv.s = 0.0; tv.inside = 0.0; tv.zrel = 0.0; tv.tint = 1.0; tv.kind_u = 1.0; tv.tier = 1.0; tv.len = 0.0; tv.cov = 0.0;
                        float lit = cl > 0.02 ? 1.0 : 0.0; // sun left after the crowns on its way
                        if (pe * tm > 1e-3)
                        {
                            tv = tree_trace(P, sub, float3(0.0, 0.0, 0.0), v, n, axis, form, dec_c, pe, tm, foot);
                            if (cl > 0.02)
                            {
                                float3 o_s = v * (tv.hit * (tv.s - min(1.0 / CROWN_EXT, 0.5 * tv.inside)));
                                lit = exp(-CROWN_EXT * tree_trace(P, sub, o_s, l, n, axis, form, dec_c, pe, tm, -foot).len);
                            }
                        }
                        float edge = tv.hit * tv.cov;
                        crown_px = tv.hit;
                        // The stand's ground keeps the shadows of the whole statistical canopy. Beside a
                        // crown (not traced) half of it is taken as shaded.
                        float lit_g = lit * (1.0 - 0.5 * tv.hit);
                        float3 lg = rg * (F.sun_w.rgb * ndl * vis * lit_g + fr.dg * sky_k * sky_n + (1.0 - fr.dg) * fill);
                        // Thinning is not linear in the drawn cover (Boolean model): the ground
                        // takes up the difference so the pixel mean stays the clump blend's
                        // occ [s1 crown + (1 - s1) ground] + (1 - occ) gap (CPU twins:
                        // drawn_share, member_ground).
                        float s1 = drawn_share(pe, rv, cva, 1.0);
                        float sm = drawn_share(pe, rv, cva, tm);
                        float3 cs = max(lin - rg * tg, float3(0.0, 0.0, 0.0)) / max(1.0 - fr.gv, 1e-4);
                        // Luminance only: the ground keeps its colour (per channel, sparse ground
                        // turned magenta).
                        float3 Y = float3(0.2126, 0.7152, 0.0722);
                        float wg = occ * (1.0 - s1);
                        float3 base = (wg * lg + (1.0 - occ) * lgap) / max(wg + 1.0 - occ, 1e-4);
                        float target = (occ * s1 * dot(cs, Y) + wg * dot(lg, Y) + (1.0 - occ) * dot(lgap, Y) - sm * dot(cs, Y)) / max(1.0 - sm, 1e-4);
                        gk = target / max(dot(base, Y), 1e-6);
                        float3 lp = base * clamp(gk, 0.25, 1.2);
                        // class 1: the rock keeps lit x ds + dg (1 - ds) of its radiance, plus the fill
                        a_exp = 1.0 - (lit_g * ds + lerp(1.0, fr.dg, occ) * (1.0 - ds));
                        lp_rock = occ * fill_g;
                        dbg_cls = lit > 0.5 ? float3(0.0, 0.0, 1.0) : float3(0.0, 1.0, 0.0);
                        if (tv.hit > 0.5)
                        {
                            dbg_cls = lit > 0.3 ? float3(1.0, 1.0, 1.0) : float3(1.0, 0.0, 0.0);
                            float up_open = F.crowns_v.y + (1.0 - F.crowns_v.y) * 2.0 * tv.zrel; // sky and fill reach the tops
                            float3 lc = tv.tint * tv.tier * (F.sun_w.rgb * vis * F.crowns_v.x * lit * (rho_c + tau_c) + up_open * rho_c * (sky_k * fr.kc_sky + fill * fr.kc_fill) / max(1.0 - fr.gv, 1e-4));
                            if (aut_kind != AUT_NONE)
                            {
                                // Each crown is one tree: an evergreen cone, or a broadleaf with its
                                // own days and hue. Their mean stays the statistics' colour.
                                float dark = lerp(1.0, 0.7, 1.0 - season.a);
                                float3 own = aut_summer * dark;
                                if (tv.kind_u < dec)
                                {
                                    float u = (tv.tint - 0.85) / 0.3;
                                    AutumnPlant a = autumn_plant(aut_kind, aut_days + (u - 0.5) * 12.0, frac(u * 7.0));
                                    own = autumn_over(aut_summer, a.rest, a.green) * min((1.0 - (1.0 - dec) * dark) / dec, 1.6);
                                    // The satellite's canopy colour holds the soil, shade and conifers between
                                    // the crowns; a crown by itself is purer (an estimate).
                                    own *= lerp(float3(1.0, 1.0, 1.0), float3(1.20, 1.12, 0.55), a.turned * a.keep);
                                }
                                lc *= lerp(own / max(aut_mean, float3(1e-4, 1e-4, 1e-4)), float3(1.0, 1.0, 1.0), asp.grove);
                            }
                            lp = lerp(lp, lc, edge);
                            lp_rock = lerp(lp_rock, lc, edge); // a_exp already weighs the ground's fill
                            a_exp = lerp(a_exp, 1.0, edge);
                        }
                        // Membership is per crown here: the pixel is a crown or the ground.
                        L = lerp(L, lp, wc);
                    }
                    // Cliffs carry no stand: bare terrain there, as without the forest (the
                    // solved gap ground is the stand's matrix, not rock).
                    L = lerp(alb_g * tgap, L, rock);
                    uint mode = uint(F.dbg.x);
                    if (mode == 1u) L = float3(cover, cover, cover) * up_flat;
                    else if (mode == 2u) L = float3(occ, occ, occ) * up_flat;
                    else if (mode == 8u) L = alb * tgap;
                    else if (mode == 11u) L = dbg_cls * up_flat;
                    else if (mode == 12u) L = float3(0.0, 0.0, 0.0);
                    else if (mode == 13u) L = (gk >= 0.0 && wc > 0.5 && gk > F.dbg.w) ? float3(1e3, 1e3, 1e3) : float3(0.0, 0.0, 0.0);
                    else if (mode == 14u) L = (crown_px > 0.5 && wc > 0.5) ? float3(1e3, 1e3, 1e3) : float3(0.0, 0.0, 0.0);
                    else if (mode == 19u) L = float3(0.0, 0.0, 0.0); // control for 13 and 14: what stays white is not the stand (sky)
                    else if (mode == 6u) L = crown_px > 0.5 ? L : float3(0.0, 0.0, 0.0);
                    else if (mode == 7u) L = (crown_px > -0.5 && crown_px < 0.5) ? L : float3(0.0, 0.0, 0.0);
                    else if (mode == 5u) L = float3(saturate(0.5 + 0.5 * conc), saturate(0.5 - 0.5 * F.topo.x * ins), rock) * up_flat;
                    else if (mode == 3u) L = rg * up_flat;
                    else if (mode == 4u) L = float3(any(abs(kfix - 1.0) > 0.01) ? 1.0 : 0.0, 0.0, 0.0) * up_flat;
                    outv = float4(L, w);
                    if (on_rock && mode == 0u && w * rock > 0.999 && F.rock.y < 0.5)
                    {
                        // ADR 0025 amendment (class 1): crowns and their shadows over the rock,
                        // which the resolve shades with its material (lerp(T_rock, S, a)). The
                        // statistics: visible crowns (1 - gv) at their radiance, visible shadowed
                        // ground (gv - kg) losing the direct share ds; the explicit pixel: a crown
                        // (alpha 1) or rock, shadowed (alpha ds, black) or lit (alpha 0).
                        float3 sa_stat = lin_stat - rg * tg;
                        float a_stat = 1.0 - (fr.kg * ds + fr.gv * fr.dg * (1.0 - ds));
                        sa_stat = occ * (sa_stat + fr.gv * fill_g);
                        a_stat *= occ;
                        float wce = (wc > 0.0 && occ > 0.0) ? wc : 0.0;
                        float a = lerp(a_stat, a_exp, wce);
                        float3 sa = lerp(sa_stat, lp_rock, wce);
                        // Marked for the resolve as alpha -1 - a (its old split, below full weight,
                        // keeps the near fade and the cliff fade as they were).
                        outv = float4(sa / max(a, 1e-6), -1.0 - a);
                    }
                }
            }
            if (mapped)
            {
                // The mapped trees (ADR 0090): the spire the view ray meets first, lit where the
                // sun ray from it is clear, else the ground under the trees' shadows.
                float3 v = rim.on ? rim.v : -p / dist;
                float3x3 enu = float3x3(F.map_e.xyz, F.map_n.xyz, F.map_u.xyz);
                float3 ve = mul(enu, v), le = mul(enu, l);
                float vis = stand_sun(px, ndl, rim.on);
                float3 fill = alb * (F.sun_w.rgb * max(dot(up, l), 0.0) * vis + sky_k);
                bool sunlit = vis > 0.01 && le.z > 0.02;
                SpireHit c;
                float seen = 1.0;
                if (rim.on)
                {
                    // Four rays over the pixel: against the sky one ray would show as teeth.
                    seen = 0.0;
                    for (int q = 0; q < 4; q++)
                    {
                        float2 o = float2(float(q & 1) - 0.5, float(q >> 1) - 0.5) * 0.5;
                        o = float2(o.x + 0.5 * o.y, o.y - 0.5 * o.x);
                        MapPoint mq = map_point(p + rim.off - v * min(rim.back, RIM_BACK_M) + rim.dx * o.x + rim.dy * o.y);
                        SpireHit cq = spire_trace(mq, 0.0, ve, true, foot, uint2(0u, 0u));
                        if (cq.hit > 0.5 || q == 0)
                        {
                            c = cq;
                            mp = mq;
                        }
                        seen += 0.25 * cq.hit;
                    }
                    c.hit = seen;
                }
                else
                    c = spire_trace(mp, 0.0, ve, true, foot, uint2(0u, 0u));
                if (c.hit > (rim.on ? 0.0 : 0.5))
                {
                    float2 e = ve.xy / max(length(ve.xy), 1e-4);
                    MapPoint at = mp;
                    at.cell += (mp.je * e.x + mp.jn * e.y) * c.s;
                    at.h += c.s * ve.z / max(length(ve.xy), 0.04);
                    float lit = 1.0;
                    if (sunlit)
                        lit = 1.0 - spire_trace(at, 0.0, le, false, foot, c.w).hit;
                    // Boughs: lit tips over shaded undersides, uneven from tier to tier.
                    uint3 hs = pcg3d(uint3(c.w.y, uint(c.t * 24.0), 5u));
                    float3 jt = float3(hs >> 8u) / 16777216.0 - 0.5;
                    float3 nc = normalize(c.n + 0.4 * jt + float3(0.0, 0.0, 0.9 * c.inside - 0.35));
                    float ndc = dot(nc, le);
                    uint kind = c.w.y >> 29u;
                    float value = 0.72 + 0.08 * float((c.w.y >> 26u) & 7u);
                    float3 hue = kind == 0u ? float3(1.0, 1.0, 0.9) : (kind == 1u ? float3(1.02, 1.0, 1.25) : (kind == 2u ? float3(0.85, 0.92, 1.0) : float3(0.88, 0.95, 1.12)));
                    float3 rho = F.map_rho.rgb * hue * value;
                    float3 tau = F.map_tau.rgb * value;
                    if (kind == 4u)
                    {
                        rho = float3(0.14, 0.125, 0.11) * value;
                        tau = float3(0.0, 0.0, 0.0);
                    }
                    if (F.rock.w > 0.5 || F.plant_snow.x >= 0.0)
                    {
                        float4 sg = snow_ground.Load(int3(px, 0));
                        float load = 0.5 * saturate(sg.a);
                        if (F.plant_snow.x >= 0.0)
                            load = 0.5 * F.plant_snow.x * (1.0 - 0.57 * smoothstep(1.0, 10.0, length(F.plant_snow.yz))) * (1.0 - 0.67 * F.plant_snow.w);
                        rho = lerp(rho, sg.ggg, load * smoothstep(-0.2, 0.6, nc.z));
                        tau *= 1.0 - load;
                    }
                    // Light sinks into the crown at its tips and thins toward the stem's foot.
                    float tall = smoothstep(3.0, 11.0, float((c.w.x >> 16u) & 255u) * 0.125);
                    float depth = lerp(0.45, 1.0, c.inside) * lerp(lerp(0.8, 0.45, tall), 1.0, smoothstep(0.05, 0.75, c.t));
                    // Shoots shade one another inside a bough, which the smooth cone does not show:
                    // 0.82 brings its sunlit side to the photo's and to the instances' level.
                    // Deep in a band the neighbours take the sky; the tips stand clear.
                    float open = sky_open(at, c.w);
                    float3 sun = 0.82 * F.sun_w.rgb * vis * lit;
                    float3 lc = sun * depth * (rho * max(ndc, 0.0) + tau * max(-ndc, 0.0))
                              + rho * sqrt(depth) * open * (sky_k * (0.42 + 0.28 * nc.z) + fill * 0.4);
                    rim_o = float4(lc, 1.0) * seen;
                    outv = float4(lc, -4.0);
                }
                else if (!rim.on)
                {
                    float lit = 1.0;
                    if (sunlit)
                        lit = 1.0 - spire_trace(mp, 0.2, le, false, foot, uint2(0u, 0u)).hit;
                    float3 Yw = float3(0.2126, 0.7152, 0.0722);
                    float3 sdir = F.sun_w.rgb * ndl * vis;
                    float ds = dot(sdir, Yw) / max(dot(sdir + sky_k * sky_n, Yw), 1e-9);
                    // Close by, the instances' own shadow map draws their shadows.
                    float dark = smoothstep(180.0, 250.0, dist) * (1.0 - (lit * ds + sky_open(mp, uint2(0u, 0u)) * (1.0 - ds)));
                    if (outv.a > 0.0)
                        outv.rgb *= 1.0 - dark;
                    else
                        outv = float4(0.0, 0.0, 0.0, -1.0 - clamp(dark, on_rock ? 0.001 : 0.0, 0.98));
                }
            }
        }
    }
    return rim.on ? rim_o : outv;
}

#ifndef SKYLINE
[numthreads(8, 8, 1)]
void stand_main(uint3 id : SV_DispatchThreadID)
{
    uint2 size;
    vis_depth.GetDimensions(size.x, size.y);
    if (any(id.xy >= size))
        return;
    Rim rim;
    rim.on = false;
    rim.trees = false;
    rim.off = float3(0.0, 0.0, 0.0);
    rim.v = float3(0.0, 0.0, 0.0);
    rim.back = 0.0;
    rim.dx = float3(0.0, 0.0, 0.0);
    rim.dy = float3(0.0, 0.0, 0.0);
    out_stand.Store(id.xy, stand_pixel(int2(id.xy), size, rim));
}
#endif
