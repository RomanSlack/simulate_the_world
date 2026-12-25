// stw-grass (grass-0002): valley-floor grassland in the live engine.
//
// Three passes, one set of species and profile tables (src/species.rs):
//   place_cs   grass.place   clump candidates on the ecology.clump lattice (level 26, 4 per
//              cell, procgen-core placement), integer survival per profile, frustum and
//              distance cull, explicit fade by hash, appended per LOD bucket.
//   canopy_fs  grass.canopy   ground pixels inside the grass domain: interspace ground plus the
//              residual canopy (clumps not drawn explicitly) as a Boolean gap-fraction mixture,
//              alpha-blended by the grass share over the 8-bit surface (app.surface_ldr).
//   vs_b* / blade_fs   grass.draw   blades and culms of every explicit clump, forward-shaded in
//              terrain's 8-bit convention into the same surface, depth-tested and written
//              into vis.depth (the vegetation.envelope slot's output).
//
// Positions: planet-shape rel_offset from one anchor (face, I0, J0, h_ref) near the camera,
// in the anchor's ENU basis; camera-relative ECEF = anchor_rel + basis * local. No absolute
// f32 position is formed.

#include "procgen.slang"
#include "../../plant-motion/shaders/sway.slang"
import planet_shape;

static const uint BUCKETS = 4u;
static const uint NUM_PROFILES = 5u;
static const uint MAX_SPECIES = 16u;
static const float PI = 3.14159265;

struct Frame
{
    float4x4 view_proj;   // camera-relative ECEF -> clip (reversed Z)
    float4x4 inv_view_proj;
    AnchorGpu anchor;     // grid and placement anchor
    float4 anchor_rel;    // xyz: anchor origin minus camera (ECEF, m); w: px per radian
    float4 basis_e;       // anchor ENU basis columns in ECEF (w unused)
    float4 basis_n;
    float4 basis_u;
    float4 cam_local;     // camera in the anchor basis (m); w unused
    int4 window;          // (camera cell i - anchor cell i, same j, half window in cells, cell units log2)
    float4 sun;           // xyz: unit sun (ECEF); w: 1 if blades get the sun
    float4 sun_w;         // rgb: terrain's direct weight S (sun_intensity x tint)
    float4 sky_w;         // rgb: terrain's sky weight K
    uint4 seed;           // placement layer seed state (ObjectKey, 5 words)
    float4 lod;           // (explicit full radius R0, explicit end R1, cell edge m, grid spacing m)
    int4 grid;            // (texels per side, finest units per texel, first texel dI, first texel dJ)
    int4 eco;             // near ecology window: (texels, finest units per texel log2, first dI, first dJ)
    int4 eco_far;         // far ecology window: same layout
    uint4 cell0;          // (face, anchor cell i at level 26, anchor cell j, layer id of the class)
    float4 wind;          // xy: growth lean; zw unused
    float4 debug; // xy: debug and legacy AA, z: forest floor study, w: anchor altitude
    int4 norm;            // terrain-normal window: (texels, shift, first dI, first dJ)
    float4 l2f;           // anchor-local (east, north) metres -> finest units: row-major 2x2
    float4 snow;          // x: snow depth (m, ADR 0038); yzw unused
    float4 plant_snow;
    float4 bed[2];
    float4 trail[32];
    float4 roots[16];
    float4 woodland_offset;
    uint4 woodland[256];
    float4 shelter[18];
    float4 wind_field[WIND_ROWS]; // layers/wind
};

struct Species
{
    float4 green;     // rgb: green leaf reflectance; w: green leaf transmittance (green channel scale)
    float4 cured;     // rgb: cured leaf reflectance; w: cured share of leaves (late June)
    float4 head;      // rgb: seed head / culm reflectance; w: share of the late June green dried since
    float4 shape;     // (leaf length m, culm length m, blade width m, basal radius m)
    float4 lean;      // (lean min rad, lean max rad, tip droop factor, crown radius m)
    uint4 count;      // (leaves per clump, culms per clump, involute, seed head type)
};

struct Profile
{
    uint4 cum;        // cumulative species weights in 1/65536 for 4 slots (x..w)
    uint4 ids;        // species ids of the 4 slots
    uint4 t24;        // survival threshold (24-bit) of the profile, 0, 0, 0
    float4 ground;    // rgb: interspace ground reflectance; w: clump density per m^2
    float4 canopy;    // rgb: mean visible clump reflectance; w: clump fill (porosity factor)
    float4 geom;      // (mean crown radius m, mean height m, mean transmittance, 0)
    float4 cure;      // rgb: d(canopy reflectance) / d(cured share of leaves); w: share of the late June green dried since
};

struct Clump
{
    float4 pos;  // xyz: root, camera-relative ECEF; w: blade widen factor
    uint4 info;  // x: species | (blades drawn << 8) | (culms drawn << 16); y, z: seeds; w: f32 bits of height scale
};

[[vk::binding(0, 0)]] ConstantBuffer<Frame> fr;
#define DUFF_FRAME fr
#include "../../ground-litter/shaders/stand_density.slang"
#undef DUFF_FRAME
[[vk::binding(1, 0)]] Texture2D<float> heights;   // h_ell - h_ref, grid texels
[[vk::binding(2, 0)]] Texture2D<float4> eco_near;  // stacked RGBA8 planes, profiles 0..3 above montane share
[[vk::binding(3, 0)]] Texture2D<float4> eco_far;
[[vk::binding(11, 0)]] Texture2D<float4> norm_tex; // terrain normals (east, north, up), RGBA8Snorm
[[vk::binding(12, 0)]] Texture2D<float2> wet_tex;    // root exclusion on the height grid (grass-0003), RG8Unorm
[[vk::binding(4, 0)]] SamplerState lin;
[[vk::binding(5, 0)]] RWStructuredBuffer<Clump> clumps;   // BUCKETS x capacity
[[vk::binding(6, 0)]] RWStructuredBuffer<uint> args;      // BUCKETS x (vertex count, instances, 0, 0)
[[vk::binding(7, 0)]] StructuredBuffer<Species> species;
[[vk::binding(8, 0)]] StructuredBuffer<Profile> profiles;
[[vk::binding(9, 0)]] StructuredBuffer<Clump> clumps_ro;
[[vk::binding(17, 0)]] StructuredBuffer<uint> clump_order; // far to near within a bucket (order.slang)
[[vk::binding(10, 0)]] Texture2D<float> depth_tex;
// grass.emergent (ADR 0038 amendment 1): EMERGENT_N^2 cells of EMERGENT_CELL_M in anchor-local
// (east, north) metres, centred on the anchor; per cell the tallest emergent tuft packed as
// (height above the snow, 2 mm) << 22 | (crown radius, 1 cm) << 16 | (offset x, 1/256 cell) << 8
// | offset y. Zero: none. Written under snow only (src/lib.rs EMERGENT_N, EMERGENT_CELL_M).
[[vk::binding(14, 0)]] Texture2D<float4> snow_bed;
[[vk::binding(13, 0)]] RWStructuredBuffer<uint> emergent;
[[vk::binding(15, 0)]] StructuredBuffer<uint> tufts_ro; // grass.emergent, read by the ground between tufts
[[vk::binding(16, 0)]] Texture2D<float2> far_ground; // 600 m window: height above the anchor, root exclusion
[[vk::binding(18, 0)]] Texture2D<float4> trees_surface; // trees_broadleaf.surface: a at least 1 where a near tree is drawn
static const uint EMERGENT_N = 384u;
static const float EMERGENT_CELL_M = 0.25;

static const uint CAPACITY = 262144u;
// Blades and segments per bucket (bucket 0 nearest).
static const uint BUCKET_BLADES[4] = { 128u, 64u, 16u, 6u };
static const uint BUCKET_SEGS[4] = { 6u, 4u, 2u, 1u };
// A drawn instance is a group of this many blades: tufts keep 3 to 128, and empty slots cost
// vertices (order.slang lists the groups, src/lib.rs GROUP_BLADES).
static const uint GROUP_BLADES[4] = { 8u, 8u, 8u, 6u };

// ------------------------------------------------------------------ helpers

float3 to_ecef(float3 l)
{
    return fr.basis_e.xyz * l.x + fr.basis_n.xyz * l.y + fr.basis_u.xyz * l.z;
}

float3 to_local(float3 v)
{
    return float3(dot(v, fr.basis_e.xyz), dot(v, fr.basis_n.xyz), dot(v, fr.basis_u.xyz));
}

// Height relative to the anchor at finest-unit offset (dI, dJ), bilinear in the grid.
// Channel and cliff mask (grass-0003, water-rivers distance_to_water_m < 0), bilinear on the
// height grid: >= 0.5 excludes roots. Second channel is dry-bank influence near mountain lakes.
float2 grid_wet(float di, float dj)
{
    float sx = clamp((di - float(fr.grid.z)) / float(fr.grid.y), 0.0, float(fr.grid.x - 1) - 0.001);
    float sy = clamp((dj - float(fr.grid.w)) / float(fr.grid.y), 0.0, float(fr.grid.x - 1) - 0.001);
    int2 p = int2(floor(float2(sx, sy)));
    float2 f = float2(sx, sy) - float2(p);
    float2 w00 = wet_tex.Load(int3(p, 0));
    float2 w10 = wet_tex.Load(int3(p + int2(1, 0), 0));
    float2 w01 = wet_tex.Load(int3(p + int2(0, 1), 0));
    float2 w11 = wet_tex.Load(int3(p + int2(1, 1), 0));
    return lerp(lerp(w00, w10, f.x), lerp(w01, w11, f.x), f.y);
}

#define WIND_GRID fr.shelter
#include "../../weather/shaders/shelter.slang"
#undef WIND_GRID

float grid_height(float di, float dj)
{
    float sx = (di - float(fr.grid.z)) / float(fr.grid.y);
    float sy = (dj - float(fr.grid.w)) / float(fr.grid.y);
    int n = fr.grid.x;
    sx = clamp(sx, 0.0, float(n - 1) - 0.001);
    sy = clamp(sy, 0.0, float(n - 1) - 0.001);
    int2 p = int2(floor(float2(sx, sy)));
    float2 f = float2(sx, sy) - float2(p);
    float h00 = heights.Load(int3(p, 0));
    float h10 = heights.Load(int3(p + int2(1, 0), 0));
    float h01 = heights.Load(int3(p + int2(0, 1), 0));
    float h11 = heights.Load(int3(p + int2(1, 1), 0));
    return lerp(lerp(h00, h10, f.x), lerp(h01, h11, f.x), f.y);
}

float hashf(uint s)
{
    return float(s >> 8u) * (1.0 / 16777216.0);
}

uint4 hash4(uint a, uint b, uint c, uint d)
{
    return pcg4d(uint4(a, b, c, d));
}

// Cured share gained or lost between the driest and the greenest patch, blades and canopy alike.
static const float PATCH_CURE = 1.8;

// Explicit weight b(d): 1 inside R0, 0 beyond R1.
// Canopy reflectance calibration (v13, rule 4): the residual canopy rendered 9 to 11% darker
// and bluer than the explicit blades at the 60-90 m handoff (south and stand views:
// blades (112,103,53) and (101,93,53) vs canopy (101,94,55) and (93,85,57)); the visible
// mix at grazing views has more seed heads and sunlit tops than the area-weighted mean.
// 2026-12-24: with the new tussock colours the field drifted from linear r/g 1.30, b/g 0.45 at 10 to
// 30 m to 1.08, 0.37 past 100 m; the 17 wide-native-field photos hold r/g 1.23, b/g 0.39 from the
// feet to the far edge and get slightly brighter, so the canopy and the far tufts follow the blades.
static const float3 CANOPY_CAL = float3(1.10, 1.02, 1.03);

// Shrub cover per grass profile (v13; LANDFIRE BpS shrub cover classes: big sagebrush
// steppe 10-25 %, saline flats with greasewood and shadscale, wet bottoms little) and the
// crown reflectance (linear Rec.709, sagebrush canopy spectra shape).
static const float SHRUB_COVER[5] = { 0.15, 0.03, 0.10, 0.20, 0.03 };
static const float3 SHRUB_REFL = float3(0.105, 0.092, 0.058);

// Footprint prefilter (v12): minimum element width in pixels, and for tapered tips.
static const float WMIN_PX = 0.75;
static const float WMIN_TIP_PX = 0.75;

// Pixels per radian of a 40 degree lens at 2160 lines: blade budgets by distance hold up to here.
static const float LENS_REF = 3000.0;

// Under snow (ADR 0038) the explicit stems fade out from SNOW_R0_M to SNOW_R1_M: the far
// field is snow-ice's MODIS-fitted cover, whose mean already holds what pokes through, and
// with no canopy beyond (it is buried) the 60 to 90 m hash fade drew a hard line.
static const float SNOW_R0_M = 5.0;
static const float SNOW_R1_M = 40.0;
// A clump emerges when its leaf length passes SNOW_EMERGE depths (leaves lean, so they stand
// about 0.8 of their length). Snow caught in an emerged tuft caps it SNOW_CAP_M above the
// surface. Both are assumptions to climb against references, not measurements.
static const float SNOW_EMERGE = 1.4;
static const float SNOW_CAP_M = 0.06;
static const float3 SNOW_CAP_ALB = float3(0.86, 0.88, 0.90);

// The June steppe profiles cure later upslope. Evaluate at the root,
// independently of camera height. Share this bias with the far field.
float green_delay(float altitude)
{
    return smoothstep(1750., 2700., altitude);
}

float explicit_weight(float d)
{
    float b = 1.0 - smoothstep(fr.lod.x, fr.lod.y, d);
    if (fr.snow.x > 0.0)
        b *= 1.0 - smoothstep(SNOW_R0_M, SNOW_R1_M, d);
    return b;
}

// ------------------------------------------------------------------ patch field
// Planet-fixed patchiness at 282, 70, 17.6 and 4.4 m (finest-unit shifts 17, 15, 13, 11;
// the two large octaves since v11, so the far field is not one flat colour): integer value
// noise (corner bytes from integer hashes, bilinear with 8-bit fractions), so placement
// decisions are bit-identical everywhere (AGENTS rule 3). Mean 127.5.
uint inoise8(uint2 u, uint shift, uint salt)
{
    uint2 c = u >> shift;
    uint2 fr8 = (u >> (shift - 8u)) & 0xffu;
    uint a = hash4(c.x, c.y, salt, 0x51edu).x & 0xffu;
    uint b = hash4(c.x + 1u, c.y, salt, 0x51edu).x & 0xffu;
    uint d = hash4(c.x, c.y + 1u, salt, 0x51edu).x & 0xffu;
    uint e = hash4(c.x + 1u, c.y + 1u, salt, 0x51edu).x & 0xffu;
    uint top = a * (256u - fr8.x) + b * fr8.x;
    uint bot = d * (256u - fr8.x) + e * fr8.x;
    return (top * (256u - fr8.y) + bot * fr8.y) >> 16u;
}
uint patch8(uint2 u, uint salt)
{
    return (2u * inoise8(u, 17u, salt + 2u) + 2u * inoise8(u, 15u, salt + 3u) + 2u * inoise8(u, 13u, salt) + inoise8(u, 11u, salt + 1u)) / 7u;
}
// Density factor in 1/256 (mean about 256): 0.05 to 1.95 of the profile density, so low
// patches open bare-soil gaps and high ones close the canopy.
uint patch_density256(uint p8) { return 13u + (p8 * 486u) / 255u; }

// The same field in float for the canopy (continuous; within tolerance of the integer one),
// each octave faded to its mean where its cell is under 2 px (ADR 0010).
// Mean of `taps` samples spread over `along` (finest units from the anchor); a tap in the same cell
// as the last one reads the same four corners.
float fnoise_along(float2 f, float2 along, uint taps, uint shift, uint salt)
{
    uint2 cell = uint2(0u);
    float4 h = float4(0.0);
    float n = 0.0;
    for (uint k = 0u; k < taps; k++)
    {
        float2 ft = f + along * ((float(k) + 0.5) / float(taps) - 0.5);
        int2 fi = int2(floor(ft));
        uint2 u = uint2(int2(fr.cell0.yz) * 64 + fi); // absolute finest units (wrapping u32)
        uint2 c = u >> shift;
        if (k == 0u || any(c != cell))
        {
            cell = c;
            h = float4(uint4(hash4(c.x, c.y, salt, 0x51edu).x, hash4(c.x + 1u, c.y, salt, 0x51edu).x,
                             hash4(c.x, c.y + 1u, salt, 0x51edu).x, hash4(c.x + 1u, c.y + 1u, salt, 0x51edu).x) & 0xffu);
        }
        float2 t = (float2(u & ((1u << shift) - 1u)) + (ft - float2(fi))) / float(1u << shift);
        n += lerp(lerp(h.x, h.y, t.x), lerp(h.z, h.w, t.x), t.y);
    }
    return n / float(taps);
}
// Mean over the pixel's length along the view (`along`, finest units; four taps, one where a cell
// is over 16 times longer: the mean of a linear stretch).
float patch_octave(float2 f, float2 along, float along_u, float foot_units, uint shift, uint salt)
{
    float span = float(1u << shift);
    float keep = saturate((span / foot_units - 2.0) / 2.0);
    if (keep <= 0.0) return 127.5;
    return lerp(127.5, fnoise_along(f, along, span > 16.0 * along_u ? 1u : 4u, shift, salt), keep);
}
float patch_f(float2 f, float2 along, float along_u, float foot_units, uint salt)
{
    return (2.0 * patch_octave(f, along, along_u, foot_units, 17u, salt + 2u) + 2.0 * patch_octave(f, along, along_u, foot_units, 15u, salt + 3u)
          + 2.0 * patch_octave(f, along, along_u, foot_units, 13u, salt) + patch_octave(f, along, along_u, foot_units, 11u, salt + 1u)) / 7.0;
}

// ------------------------------------------------------------------ grass.place

[shader("compute")]
[numthreads(16, 16, 1)]
void place_cs(uint3 tid : SV_DispatchThreadID)
{
    int half = fr.window.z;
    if (int(tid.x) > 2 * half || int(tid.y) > 2 * half)
        return;
    // cell offset from the anchor cell (level-26 cells)
    int ci = fr.window.x - half + int(tid.x);
    int cj = fr.window.y - half + int(tid.y);
    float cell_m = fr.lod.z;
    // cheap distance reject in lattice cells (cells are close to square here); the exact
    // test is per candidate
    float2 dc = float2(float(ci - fr.window.x), float(cj - fr.window.y)) * cell_m;
    if (length(dc) > fr.lod.y * 1.1 + 2.0 * cell_m)
        return;

    CellKey k;
    k.face = fr.cell0.x;
    k.level = 26u;
    k.i = uint(int(fr.cell0.y) + ci);
    k.j = uint(int(fr.cell0.z) + cj);
    uint3 kw = key_pack(k);

    for (uint idx = 0u; idx < 4u; idx++)
    {
        uint4 s = seed4_object(fr.seed, kw, fr.cell0.w, idx, 0u);
        // procgen-core candidate_offset: level 26, k = 2 (2 x 2 sub-cells of 32 units)
        uint di_in = ((idx & 1u) << 5u) | (s.x & 31u);
        uint dj_in = ((idx >> 1u) << 5u) | (s.y & 31u);
        // finest-unit offset from the anchor
        int dI = ci * 64 + int(di_in);
        int dJ = cj * 64 + int(dj_in);

        // Ecology profile: pick a window texel by integer bilinear weights, then a profile by
        // its integer share, both against this candidate's own hash words (integer only).
        int esz = fr.eco.x;
        int ush = fr.eco.y;
        int ex = (dI - fr.eco.z);
        int ey = (dJ - fr.eco.w);
        // texel centres at (n + 0.5) units: shift by half a texel
        int hx = ex - (1 << (ush - 1));
        int hy = ey - (1 << (ush - 1));
        int tx = hx >> ush;
        int ty = hy >> ush;
        uint fx = uint(hx - (tx << ush)) >> uint(ush - 4); // 0..15
        uint fy = uint(hy - (ty << ush)) >> uint(ush - 4);
        uint r = (s.z & 0xffu);                            // 0..255 corner pick
        uint wx = fx * 16u;                                 // weight of tx + 1 in 1/256
        uint wy = fy * 16u;
        uint pick_x = ((s.z >> 8u) & 0xffu) < wx ? 1u : 0u;
        uint pick_y = r < wy ? 1u : 0u;
        int2 t = clamp(int2(tx + int(pick_x), ty + int(pick_y)), int2(0, 0), int2(esz - 1, esz - 1));
        float4 shares = eco_near.Load(int3(t, 0));
        uint4 sh = uint4(round(shares * 255.0));
        uint pr = (s.z >> 16u) & 0xffu; // 0..255 profile pick
        uint prof = 99u;
        uint acc = 0u;
        for (uint q = 0u; q < 4u; q++)
        {
            acc += sh[q];
            if (prof == 99u && pr < acc)
                prof = q;
        }
        float mountain = eco_near.Load(int3(t + int2(0, esz), 0)).x;
        if (prof == 99u && pr < acc + uint(round(mountain * 255.))) prof = 4u;
        // not grass here: no early `continue` (loops with continue hang the L40S, docs/STATUS.md)
        bool alive = prof != 99u;
        Profile P = profiles[alive ? prof : 3u];
        uint2 absu = uint2(int2(fr.cell0.yz) * 64 + int2(dI, dJ));
        uint pd = patch8(absu, 0x7a11u);
        uint pc = patch8(absu, 0x3c5eu); // cured vs green patches
        alive = alive && ((s.w >> 8u) < min((P.t24.x >> 8u) * patch_density256(pd), 0xffffffu));
        // no roots in a wetted channel (grass-0003, ADR 0033 point 2)
        float2 water = grid_wet(float(dI), float(dJ));
        alive = alive && water.x < 0.5;
        pc = uint(max(0.0, float(pc) - 125.0 * water.y));
        // Sparse, integer-addressed forest candidates in the gaps between
        // grass profiles. Reuse terrain and wetness from the grass grid.
        bool gap = fr.debug.z > .5 && (fr.woodland_offset.w > .0 || fr.roots[0].w > 0.0) && prof == 99u &&
                   water.x < .5 && length(dc) < 21.0 && idx == 0u;
        bool fallen = gap && (s.w & 1023u) == 127u;
        bool forest = gap && (fallen || (s.x >> 24u) < min(80u, 2u * (max(pd,104u) - 104u)));
        // Shrub-steppe crowns in openings. Profile, root and patch are
        // selected on the same integer grid as their distant coverage.
        bool sage = false;
        if (!alive && idx == 0u && (prof == 0u || prof == 3u) && water.x < .5 && length(dc) < 43.)
        {
            uint ps = patch8(absu, 0x5b77u);
            uint chance = (ps * ps * (prof == 0u ? 72u : 80u)) >> 10u;
            sage = (s.x >> 16u) < chance;
        }
        if (alive || forest || sage)
        {
            float h_rel = grid_height(float(dI), float(dJ));
            float3 loc = rel_offset(fr.anchor, dI, dJ, float2(0.0, 0.0), h_rel);
            float3 dl = loc - fr.cam_local.xyz;
            float d = length(dl.xy);
            // explicit fade by an appearance hash (ADR 0010 rule 6): kept iff rank < b(d)
            uint4 a = hash4(s.x, s.y, s.z ^ 0x9e3779b9u, s.w);
            float b = explicit_weight(d);
            float wood = 0.0;
            // A fallen stem lies between two samples of the same terrain
            // grid as grass. Reject paths crossing live wood or a channel.
            float3 span = 0.0;
            if (fallen)
            {
                float az = hashf(a.z) * 2.0 * PI;
                float len = 1.7 + 3.6 * hashf(a.y);
                int2 step = int2(round(float2(cos(az),sin(az)) * (64.0*len / cell_m)));
                int2 end = int2(dI,dJ) + step;
                int2 mid = int2(dI,dJ) + step / 2;
                float h1 = grid_height(float(end.x),float(end.y));
                span = to_ecef(rel_offset(fr.anchor,end.x,end.y,float2(0),h1) - loc);
                if (grid_wet(float(end.x),float(end.y)).x > .0 || grid_wet(float(mid.x),float(mid.y)).x > .0 ||
                    abs(grid_height(float(mid.x),float(mid.y)) - .5*(h_rel+h1)) > .22)
                    b = 0.0;
            }
            if (forest)
            {
                float3 pos = fr.anchor_rel.xyz + to_ecef(loc);
                float room = 1.0;
                [loop] for (int j = 0; j < 16; ++j)
                {
                    float4 stem = fr.roots[j];
                    if (stem.w <= 0.0) break;
                    float3 delta = pos - stem.xyz;
                    float rr = min(7.5, 2.0 + 16.0 * stem.w);
                    float cover = smoothstep(.0,.145,stem.w) * (1.0 - smoothstep(.18,1.0,dot(delta,delta)/(rr*rr)));
                    wood = max(wood, cover);
                    if (fallen) delta += span * saturate(-dot(delta,span)/max(dot(span,span),.01));
                    room = min(room, smoothstep(.95*stem.w, 1.5*stem.w+.15, length(delta)));
                }
                // Keep occupancy independent of the changing contact list.
                // Contacts only suppress intersections with actual trunks.
                if (fr.woodland_offset.w > .0)
                    wood = stand_cover(pos);
                wood *= room * (1.0 - smoothstep(10.0,18.0,length(dl)));
                b *= wood > .02 ? 1.0 : 0.0;
            }
            if (sage) b = 1.0 - smoothstep(15.,36.,d);
            bool rooted = alive; // before the explicit fade: grass.emergent holds every tuft
            // Filtered tufts lose opacity continuously as their projected area
            // moves to the residual canopy. Legacy opaque blades still thin by hash.
            alive = forest || fr.debug.y > .5 ? hashf(a.x) < b : b > 0.0;
            // species from the profile's cumulative integer weights
            uint sp_pick = a.y & 0xffffu;
            uint slot = sp_pick < P.cum.x ? 0u : (sp_pick < P.cum.y ? 1u : (sp_pick < P.cum.z ? 2u : 3u));
            uint sp = P.ids[slot];
            Species S = species[sp];
            float hs = (0.75 + 0.5 * hashf(a.z)) * (1.0 - 0.69 * water.y); // plant size
            if (sage) hs = .65 + hashf(a.z) * .70;
            else if (forest) hs *= wood * (.26 + .50 * hashf(a.y));
            else
            {
                // Neighbouring tussocks share growing conditions over about
                // two metres. A taller patch also keeps more green leaves.
                int growth = int(inoise8(absu, 10u, 0x713bu)) - 127;
                hs *= 1.0 + float(growth) * (.72 / 128.);
                pc = uint(clamp(int(pc) - 3 * growth / 4, 0, 255));
            }
            // Under snow whole clumps emerge or not (ADR 0038): a tuft whose leaves reach past
            // SNOW_EMERGE depths stands out with all its parts above the surface; smaller
            // ones are buried whole, so the field is clumps and open snow, not even stubble.
            alive = alive && !(fr.snow.x > 0.0 && (sage ? .2 : S.shape.x) * hs < SNOW_EMERGE * fr.snow.x);
            // The tallest emergent tuft per grid cell, for snow-ice's mounds and drift tails
            // (atomic max of a packed key: deterministic whatever the thread order).
            // The grid holds every emergent tuft near the anchor whatever the camera distance, so
            // it depends on the anchor only (snow-ice bakes its drift map once per anchor) and
            // snow-ice fades the drifts with the same distance weight as the drawn tufts.
            // Without snow it holds the tallest tuft per cell for the canopy pass: the thatch,
            // shade and shadow round its foot.
            if (rooted && S.shape.x * hs >= SNOW_EMERGE * fr.snow.x)
            {
                float h_e = S.shape.x * hs * 0.8 - fr.snow.x; // leaves stand about 0.8 of their length
                float2 g = loc.xy / EMERGENT_CELL_M + float(EMERGENT_N / 2u);
                if (h_e > 0.01 && all(g >= 0.0) && all(g < float(EMERGENT_N)))
                {
                    uint2 gc = uint2(g);
                    float2 o = g - float2(gc);
                    uint key = (min(uint(h_e / 0.002), 1023u) << 22u) | (min(uint(S.lean.w * hs / 0.01), 63u) << 16u) | (min(uint(o.x * 256.0), 255u) << 8u) | min(uint(o.y * 256.0), 255u);
                    uint old;
                    InterlockedMax(emergent[gc.y * EMERGENT_N + gc.x], key, old);
                }
            }
            float reach = sage ? .40 * hs : fallen ? length(span) + .4 : forest ? .74 * hs : (max(S.shape.x, S.shape.y) * hs + S.lean.w);
            float3 c = to_ecef(loc + float3(0.0, 0.0, 0.5 * reach) - fr.cam_local.xyz);
            // frustum: sphere of radius `reach` against the clip planes
            float4 cp = mul(fr.view_proj, float4(c, 1.0));
            float rr = reach * 1.2;
            bool vis = cp.w > -rr && cp.x > -cp.w - rr * 3.0 && cp.x < cp.w + rr * 3.0 && cp.y > -cp.w - rr * 3.0 && cp.y < cp.w + rr * 3.0;
            if (alive && vis)
            {
                // LOD and footprint prefilter (ADR 0010, v12): no element narrower than
                // WMIN_PX. Thinned elements keep the clump's leaf area (Cook et al. 2007):
                // the survivors widen by n / kept, so coverage and mean colour hold. Kept
                // counts are continuous (the last element shrinks instead of popping).
                // v1-v11 floored the count at the bucket cap, which left blades at 0.1 to
                // 0.6 px from 20 m out: sub-pixel blades toggling on and off was the flicker.
                float dist = max(length(dl), 0.05);
                float ppm = fr.anchor_rel.w / dist; // px per metre
                // Budgets follow what the lens resolves: under a long lens a tuft at 40 m is as
                // large as one at 12 m. No change up to 40 degrees at 2160 lines.
                float lod_d = dist / max(1.0, fr.anchor_rel.w / LENS_REF);
                uint bucket = lod_d < 6.0 ? 0u : (lod_d < 20.0 ? 1u : (lod_d < 60.0 ? 2u : 3u));
                uint nl = S.count.x;
                uint nc = S.count.y;
                float fl = float(nl) * saturate(S.shape.z * ppm / WMIN_PX);
                float fcn = float(nc) * saturate(max(S.shape.z * 0.45, 0.0012) * ppm / WMIN_PX);
                float capf = float(BUCKET_BLADES[bucket]);
                if (fr.debug.y < .5)
                {
                    // Reach the next draw budget before switching topology.
                    if (bucket == 0u) capf = lerp(capf,64.,smoothstep(3.,6.,lod_d));
                    if (bucket == 1u) capf = lerp(capf,16.,smoothstep(12.,20.,lod_d));
                }
                if (fr.debug.y > 0.5)
                {
                    // v11 counts with STW_GRASS_AA=0 (floored at the cap; sub-pixel blades)
                    float keep = saturate(max(S.shape.z * ppm / 1.5, capf / float(nl + nc)));
                    fl = ceil(float(nl) * keep);
                    fcn = nc == 0u ? 0.0 : ceil(float(nc) * keep);
                }
                float over = (fl + fcn) / capf;
                if (over > 1.0)
                {
                    fl /= over;
                    fcn /= over;
                }
                fl = max(fl, 0.5);
                uint dl_n = min(uint(ceil(fl)), nl);
                uint dc_n = nc == 0u ? 0u : min(uint(ceil(fcn)), nc);
                // One bucket across the whole near band keeps stem and leaf
                // topology continuous. Bit 7 is outside the profile ID range.
                if (forest)
                {
                    bucket = 1u;
                    sp = 128u;
                    dl_n = (a.w & 31u) < 2u ? 42u : (a.w & 31u) < 13u ? 14u : 31u;
                    dc_n = 0u;
                    fl = float(dl_n);
                    fcn = 0.0;
                }
                if (sage)
                {
                    // Keep the first four stems stable across the bucket change.
                    bucket = d < 14. ? 0u : 1u;
                    sp = 130u;
                    dl_n = forb_kind(a.z) == 0u ? 16u : d < 14. ? 126u : 56u; // a rosette has at most 16 leaves
                    dc_n = 0u;
                    fl = float(dl_n);
                    fcn = 0.;
                }
                uint slot_i;
                InterlockedAdd(args[bucket * 4u + 1u], 1u, slot_i);
                if (slot_i < CAPACITY)
                {
                    Clump o;
                    // camera-relative root: anchor_rel + basis * loc; w: kept leaves (float)
                    o.pos = float4(fr.anchor_rel.xyz + to_ecef(loc), fl);
                    // Share one wind sample per clump. The bottom byte of
                    // the floating leaf count costs at most 0.003 leaves.
                    uint flow = uint(255. * wind_fraction(o.pos.xyz) + .5);
                    o.pos.w = asfloat((asuint(fl) & 0xffffff00u) | flow);
                    // Shorten only drawn tufts in the footprint of nearby
                    // wood. Keep the placement hash and snow field intact.
                    if (!forest && dist < 27.0 && fr.roots[0].w > 0.0)
                    {
                        float room = 1.0;
                        [loop] for (int j = 0; j < 16; ++j)
                        {
                            float4 stem = fr.roots[j];
                            if (stem.w <= 0.0) break;
                            float3 delta = o.pos.xyz - stem.xyz;
                            float lateral = length(delta - fr.basis_u.xyz * dot(delta, fr.basis_u.xyz));
                            float spread = min(2.0 * stem.w, (S.shape.w + .35 * S.shape.x) * hs);
                            room = min(room, smoothstep(.88 * stem.w, stem.w + spread, lateral));
                        }
                        hs *= max(.02, room);
                    }
                    // w: plant size (1/16384) and kept culms (1/256), 16 bits each
                    o.info = uint4(sp | (dl_n << 8u) | (dc_n << 16u) | (pc << 24u), a.z, a.w, uint(hs * 16384.0 + 0.5) | (min(uint(fcn * 256.0 + 0.5), 0xffffu) << 16u));
                    if (fallen)
                    {
                        // Store span instead of plant counts. The radius
                        // collapses into soil at the edge of the near band.
                        o.pos.w = (.074 + .132 * hashf(a.w)) * wood;
                        o.info = uint4(129u | (a.x & 0xffffff00u), asuint(span));
                    }
                    clumps[bucket * CAPACITY + slot_i] = o;
                }
            }
        }
    }
}

// ------------------------------------------------------------------ grass.place, far tufts
// Past the explicit blades the canopy pass alone turned the field into smooth colour with no
// silhouette. One tuft group per level-24 cell (0.6 m) carries it on to FAR_R1: six wisps (leaf
// fans and stalk bundles) about a pixel wide, alpha-blended over the residual canopy whose mean
// they share.
static const float FAR_R0 = 180.0; // wisps start to fade
static const float FAR_R1 = 285.0;
static const int FAR_UNITS = 2048; // finest units per far_ground texel (4.7 m)
static const int FAR_N = 128;

// Coverage of the far tuft of rank `rank` in [0, 1): all of them to 75 m, then 75 / d of them.
// A sixth of the ranks fade at once; their band starts past the last rank, so 75 m has no seam.
float far_keep(float d, float rank)
{
    float k = min(1.0, 75.0 / d);
    return saturate((k + k * k / 6.0 - rank) * 6.0);
}

[shader("compute")]
[numthreads(16, 16, 1)]
void place_far_cs(uint3 tid : SV_DispatchThreadID)
{
    float cell_m = fr.lod.z * 4.0;
    int half = int(FAR_R1 / cell_m) + 1;
    int2 cam = int2(fr.window.x >> 2, fr.window.y >> 2);
    int2 c = cam - half + int2(tid.xy);
    float2 dc = float2(c - cam) * cell_m;
    if (int(tid.x) > 2 * half || int(tid.y) > 2 * half || length(dc) > FAR_R1 || length(dc) < fr.lod.x - 2.0 || fr.snow.x > 0.0)
        return;
    uint2 cell = uint2(int2(fr.cell0.yz >> 2u) + c);
    uint4 h = hash4(cell.x, cell.y, fr.cell0.x, 0x8f1bbcdcu);
    int2 u = c * 256 + int2(h.xy & 255u);
    uint2 absu = uint2(int2(fr.cell0.yz) * 64 + u);
    // community at the nearest ecology texel by integer pick
    int2 t = clamp((u + int2(h.zw & 8191u) - 4096 - fr.eco.zw) >> fr.eco.y, int2(0), int2(fr.eco.x - 1));
    uint4 sh = uint4(round(eco_near.Load(int3(t, 0)) * 255.0));
    uint pick = (h.z >> 16u) & 255u;
    uint q = pick < sh.x ? 0u : pick < sh.x + sh.y ? 1u : pick < sh.x + sh.y + sh.z ? 2u : pick < sh.x + sh.y + sh.z + sh.w ? 3u : 99u;
    if (q == 99u && pick < sh.x + sh.y + sh.z + sh.w + uint(round(eco_near.Load(int3(t + int2(0, fr.eco.x), 0)).x * 255.0))) q = 4u;
    if (q == 99u || (h.w >> 16u) > 200u * patch_density256(patch8(absu, 0x7a11u))) return;
    // bilinear ground (height above the anchor, exclusion)
    float2 g = float2(u) / float(FAR_UNITS) + float(FAR_N / 2);
    if (any(g < 0.0) || any(g > float(FAR_N) - 1.01)) return;
    int2 gi = int2(floor(g));
    float2 gf = g - float2(gi);
    float2 e = lerp(lerp(far_ground.Load(int3(gi, 0)), far_ground.Load(int3(gi + int2(1, 0), 0)), gf.x),
                    lerp(far_ground.Load(int3(gi + int2(0, 1), 0)), far_ground.Load(int3(gi + int2(1, 1), 0)), gf.x), gf.y);
    if (e.y > .35) return;
    float3 pos = fr.anchor_rel.xyz + to_ecef(rel_offset(fr.anchor, u.x, u.y, float2(0.0), e.x));
    float d = length(to_local(pos).xy);
    // thin with distance as the rows compress; every survivor fades, none pops
    float rank = hashf(hash4(h.x, h.y, 3u, 5u).x);
    float fade = (1.0 - explicit_weight(d)) * (1.0 - smoothstep(FAR_R0, FAR_R1, d)) * far_keep(d, rank);
    float4 cp = mul(fr.view_proj, float4(pos, 1.0));
    if (fade < .02 || cp.w < 1.0 || abs(cp.x) > cp.w * 1.05 + 1.0 || abs(cp.y) > cp.w * 1.05 + 2.0) return;
    uint slot;
    InterlockedAdd(args[3u * 4u + 1u], 1u, slot);
    if (slot >= CAPACITY) return;
    int growth = int(inoise8(absu, 10u, 0x713bu)) - 127;
    uint pc = uint(clamp(int(patch8(absu, 0x3c5eu)) - 3 * growth / 4, 0, 255));
    Clump o;
    o.pos = float4(pos, fade);
    o.info = uint4(131u | (q << 8u) | (pc << 24u), h.z, h.w, asuint(1.0 + float(growth) * (.72 / 128.)));
    clumps[3u * CAPACITY + slot] = o;
}

[shader("compute")]
[numthreads(4, 1, 1)]
void reset_cs(uint3 tid : SV_DispatchThreadID)
{
    uint b = tid.x;
    if (b < BUCKETS)
    {
        args[b * 4u + 0u] = GROUP_BLADES[b] * BUCKET_SEGS[b] * 6u;
        args[b * 4u + 1u] = 0u;
        args[b * 4u + 2u] = 0u;
        args[b * 4u + 3u] = 0u; // first instance (the vertex shader adds the bucket base)
    }
}

// Clears grass.emergent before placement (under snow only).
[shader("compute")]
[numthreads(256, 1, 1)]
void emergent_clear_cs(uint3 tid : SV_DispatchThreadID)
{
    if (tid.x < EMERGENT_N * EMERGENT_N)
        emergent[tid.x] = 0u;
}

// Clamp instance counts to the capacity (after placement) and write the indexed draws:
// DrawIndexedIndirectArgs per bucket behind the counters. The index buffer (src/lib.rs
// blade_indices) shares the 2 vertices per level of a blade between its segments.
[shader("compute")]
[numthreads(4, 1, 1)]
void clamp_cs(uint3 tid : SV_DispatchThreadID)
{
    uint b = tid.x;
    if (b < BUCKETS)
    {
        uint n = min(args[b * 4u + 1u], CAPACITY);
        args[b * 4u + 1u] = n;
        uint first = 0u;
        for (uint k = 0u; k < b; k++)
            first += GROUP_BLADES[k] * BUCKET_SEGS[k] * 6u;
        uint a = BUCKETS * 4u + b * 5u;
        args[a + 0u] = args[b * 4u];
        args[a + 1u] = 0u; // groups, counted by order_scan_cs
        args[a + 2u] = first;
        args[a + 3u] = 0u;
        args[a + 4u] = 0u;
    }
}

// ------------------------------------------------------------------ grass.draw

struct BladeOut
{
    float4 pos : SV_Position;
    float3 n : NORMAL;
    float3 rel : POSITION_REL;
    float3 refl : REFL;
    float4 misc : MISC; // x: height along the plant 0..1, y: transmittance scale, z: side (-1..1), w: 1 = round (cylinder shading)
    float3 t : TANGENT;
    float aa : AA; // footprint prefilter: true width / geometric width (<= 1, tips and floors)
    float load : LOAD;
    float4 leaf : LEAF; // t, seed, normalized strip width, forest blade type
    float hab : HAB; // height above the clump's base (m), for burial in snow
    float2 motion : MOTION; // NDC, this frame to the last (vis.motion)
    float shine : SHINE; // passing gust, factor on the direct sun
    float4 ext : EXT; // x: signed distance across the strip (m), y: half width (m), z: seed head type or forb kind, w: distance along (m)
};

// Quadratic Bezier.
float3 bez(float3 p0, float3 p1, float3 p2, float t)
{
    float u = 1.0 - t;
    return u * u * p0 + 2.0 * u * t * p1 + t * t * p2;
}

float3 bez_d(float3 p0, float3 p1, float3 p2, float t)
{
    return 2.0 * (1.0 - t) * (p1 - p0) + 2.0 * t * (p2 - p1);
}

// Twelve strips around the bole, two splintered ends and four broken
// lateral branches. Keep a single clump draw, including in dense debris.
BladeOut fallen_vertex(Clump c, uint strip, uint seg, uint2 cs)
{
    BladeOut o;
    o.motion = float2(0.0, 0.0);
    o.shine = 1.0;
    float3 up = fr.basis_u.xyz;
    float3 span = asfloat(c.info.yzw);
    float3 axis = normalize(span);
    float3 side = normalize(cross(up,axis));
    float3 high = cross(axis,side);
    float seed = hashf(c.info.x);
    float decay = hashf(hash4(c.info.x,9u,42u,7u).x);
    float r = c.pos.w;
    float t = float(seg+cs.y) * .25;
    bool cap = strip >= 12u && strip < 36u;
    bool limb = strip >= 36u;
    float u = cap ? (strip < 24u ? 0.0 : 1.0) : t;
    float angle = 2.0*PI*(float(strip % 12u)+float(cs.x)) / 12.0;
    float3 dir = axis;
    float3 radial = side*cos(angle) + high*sin(angle);
    float3 off = 0.0;
    float shape = 1.0 + .075*sin(3.0*angle+seed*22.0) + .045*sin(5.0*angle);
    float chip = sin(5.0*angle+8.0*seed) + .52*cos(3.0*angle);
    if (limb)
    {
        uint j = (strip-36u)/7u;
        uint4 h = hash4(c.info.x,j,0x7efau,17u);
        u = .16 + .21*float(j) + .065*hashf(h.w);
        float az = hashf(h.x)*PI;
        dir = normalize(side*cos(az)+high*sin(az)+axis*(hashf(h.z)-.38));
        angle = 2.0*PI*(float((strip-36u)%7u)+float(cs.x))/7.0;
        float3 across = normalize(cross(axis,dir));
        radial = across*cos(angle) + cross(dir,across)*sin(angle);
        off = dir * (r * (.47 + t*(.85+2.1*hashf(h.y)) * (1.0-.46*decay)));
        shape = (.26-.12*t)*(1.0-.53*decay)*(1.0-smoothstep(.75,1.0,t));
    }
    else
    {
        float tip = 1.0 - smoothstep(0.0,.21,min(u,1.0-u));
        off = axis * (r * chip * tip * (.55+.79*decay));
        if (cap)
        {
            shape *= 1.0-t;
            off *= (1.0-t)*(1.0-.48*sin(PI*t));
            off += axis * ((u < .5 ? 1.0 : -1.0) * r * .49 * sin(PI*t));
        }
    }
    float radius = r*(1.0-.32*u);
    float3 centre = c.pos.xyz + u*span + up * radius * (.50-.27*decay);
    float3 p = centre + off + radial*(shape*radius);
    // A rounded mantle thickens the upper arc before the whole bole
    // vanishes into the pack. Broken ends retain less than the crown.
    float top = smoothstep(.08,.92,dot(radial,up));
    p += up * (min(fr.snow.x*.58,radius*.52)*top*shape*(cap ? .52 : 1.));
    o.hab = dot(p-c.pos.xyz-u*span,up);
    p -= up * fr.snow.x;
    o.pos = mul(fr.view_proj,float4(p,1.0));
    o.rel = p;
    o.n = cap ? (u < .5 ? -axis : axis) : radial;
    o.t = cap ? side : dir;
    o.misc = float4(saturate(o.hab/max(.03,1.5*r)),.0,0.0,.0);
    o.refl = lerp(float3(.042,.021,.013),float3(.096,.066,.041),decay);
    o.leaf = float4(cap ? float2(cos(angle),sin(angle))*(1.0-t) : float2(angle,t), seed, cap ? 5.0 : 4.0);
    o.load = .0;
    o.ext = float4(0.0);
    o.aa = r > .003 ? 2.0 : .0;
    return o;
}

// Seed heads (Species.count.w): 1 spike (wheatgrass, wildrye), 2 open panicle (ricegrass,
// sacaton), 3 awned (needle-and-thread). Envelope width: spikes scale with the stalk.
static const float HEAD_WIDTH[4] = { 0.0, 0.008, 0.10, 0.012 };
// Dead leaves of earlier years after bleaching (standing litter is grey-tan, low chroma).
static const float3 WEATHERED = float3(0.195, 0.155, 0.112);
float tussock_cure(float tone) { return .85 * (smoothstep(.15, .85, tone) - .5); }
float weathered_share(float age) { return .06 + .42 * age * age; } // mean 0.20
// 0 rosette, 1 leafy herb, 2 low silver mat
uint forb_kind(uint seed)
{
    uint k = hash4(seed, 0x510e527fu, 11u, 130u).x & 255u;
    return k < 14u ? 0u : k < 140u ? 1u : 2u;
}

// One wisp of a far tuft: a single tapered quad, four leaf fans and two stalk bundles per tuft.
// Cheatgrass takes the driest patches and cures pinkish rust (measured G/R .68, darker than
// bunchgrass straw). Blades, far tufts and canopy tint by the same planet-fixed cured patches.
float3 drift_tint(float cure_bias)
{
    return lerp(float3(1.0), float3(.90, .78, .77), smoothstep(.0, .32, cure_bias));
}

BladeOut wisp_vertex(Clump c, uint strip, uint2 cs)
{
    BladeOut o;
    Profile P = profiles[(c.info.x >> 8u) & 7u];
    Species S = species[P.ids[(c.info.y & 3u) == 3u ? 2u : 0u]];
    uint4 h = hash4(c.info.y, c.info.z, strip, 0x6a09e667u);
    uint4 k = hash4(h.x, h.y, strip, 0xbb67ae85u);
    float hs = asfloat(c.info.w);
    bool stalk = strip >= 4u;
    float3 up = fr.basis_u.xyz, ea = fr.basis_e.xyz, no = fr.basis_n.xyz;
    float dist = length(c.pos.xyz);
    float fp = dist / fr.anchor_rel.w;
    // leaf fans gather in one or two tussocks; stalks rise out of them
    float2 spot = (float2(hashf(h.x), hashf(h.y)) - .5) * (stalk ? .16 : .30);
    float len = stalk ? S.shape.y * hs * (.38 + .80 * hashf(h.z)) : S.shape.x * hs * (.55 + .65 * hashf(h.z));
    float az = 2.0 * PI * hashf(h.w);
    float lean = stalk ? .05 + .50 * hashf(k.z) : .42;
    // The same wind as the blades it stands for, as a tilt of the whole wisp.
    float shelter = wind_fraction(c.pos.xyz);
    float4 felt = wind_pair(fr.wind_field, c.pos.xyz, .12) * shelter;
    float4 push = felt * float4((.28 / (7. + length(felt.xy))).xx, (.28 / (7. + length(felt.zw))).xx);
    float3 stand = up + lean * (ea * cos(az) + no * sin(az)) + .22 * (ea * fr.wind.x + no * fr.wind.y);
    float3 axis = normalize(stand + ea * push.x + no * push.y);
    float3 was = normalize(stand + ea * push.z + no * push.w);
    float t = float(cs.y);
    float3 pc = c.pos.xyz + ea * spot.x + no * spot.y - up * .05 + axis * (len * t);
    float real = (stalk ? .030 : .13 * (.6 + .8 * hashf(k.x))) * hs;
    float w = max(real, 1.15 * fp) * (stalk ? 1.0 : lerp(1.0, .55, t));
    float wd = w + fp;
    float sgn = float(cs.x) * 2.0 - 1.0;
    float3 across = normalize(cross(axis, c.pos.xyz));
    float3 p = pc + across * (.5 * wd * sgn);
    o.pos = mul(fr.view_proj, float4(p, 1.0));
    o.motion = object_motion(fr.view_proj, p, p + (was - axis) * (len * t));
    o.shine = honami(felt.xy, fr.wind_field[8].z * wind_exposure(fr.wind_field, c.pos.xyz) * shelter);
    o.rel = pc;
    o.n = normalize(cross(axis, across));
    o.t = axis;
    float cure_bias = (float(c.info.x >> 24u) / 255.0 - 0.5) * PATCH_CURE;
    float delay = green_delay(fr.debug.w + dot(c.pos.xyz - fr.anchor_rel.xyz, up));
    float tone = hashf(hash4(c.info.y, c.info.z, 9u, 1u).x);
    float cured = saturate(S.cured.w + (cure_bias + tussock_cure(tone)) * (1.0 - .9 * S.head.w) - .55 * delay);
    float3 rho = lerp(S.green.rgb * 1.1, lerp(S.cured.rgb, WEATHERED, .25) * drift_tint(cure_bias), cured);
    if (stalk) rho = lerp(S.head.rgb * 1.12 * drift_tint(cure_bias), S.green.rgb * 1.35, .79 * delay);
    o.refl = rho * float3(1.07, 1.02, 1.12) * (.74 + .52 * hashf(k.y));
    o.misc = float4(stalk ? .35 + .65 * t : .80 * t, stalk ? .25 : .22, sgn * wd / w, 1.0);
    o.aa = c.pos.w * min(1.0, real / w * (stalk ? 1.0 : lerp(1.0, .55, t))) * (stalk ? .85 : .80);
    o.load = 0.0;
    o.leaf = float4(t, hashf(k.w), 0.0, 0.0);
    // Wider than a pixel or two the wisp is no longer one mark: the fragment shader draws its
    // blades (wisp_cover). z: 8 leaf fan, 9 stalk bundle; w: how far it is resolved.
    float wide = smoothstep(1.5, 4.0, real / fp);
    o.ext = float4(.5 * wd * sgn, .5 * real, stalk ? 9.0 : 8.0, wide);
    if (wide > 0.0) // the quad keeps its full width so the blades can spread toward the top
        o.pos = mul(fr.view_proj, float4(pc + across * (.5 * (max(real, 1.15 * fp) + fp) * sgn), 1.0));
    if (wide > 0.0) o.ext.x = .5 * (max(real, 1.15 * fp) + fp) * sgn;
    o.hab = len * t;
    return o;
}

BladeOut blade_vertex(uint bucket, uint vid, uint inst)
{
    BladeOut o;
    uint segs = BUCKET_SEGS[bucket];
    // indexed strip (src/lib.rs blade_indices): 2 vertices per level, segs + 1 levels per blade
    uint per_blade = 2u * (segs + 1u);
    uint blade = vid / per_blade;
    uint rest = vid - blade * per_blade;
    uint level = rest >> 1u;
    uint seg = min(level, segs - 1u);
    uint2 cs = uint2(rest & 1u, level - seg); // (side, level within the segment)

    uint group = clump_order[bucket * CAPACITY + inst]; // clump, first blade / GROUP_BLADES << 18
    blade += (group >> 18u) * GROUP_BLADES[bucket];
    Clump c = clumps_ro[bucket * CAPACITY + (group & 0x3ffffu)];
    uint sp = c.info.x & 0xffu;
    uint nl = (c.info.x >> 8u) & 0xffu;
    uint nc = (c.info.x >> 16u) & 0xffu;
    if (sp == 129u) return fallen_vertex(c,blade,seg,cs);
    if (sp == 131u) return wisp_vertex(c, blade, cs);
    bool sage = sp == 130u;
    bool forest = sp == 128u || sage;
    Species S = species[forest ? 0u : sp];
    float hs = float(c.info.w & 0xffffu) / 16384.0;
    float fcn = float(c.info.w >> 16u) / 256.0;
    o.pos = float4(0.0, 0.0, -1.0, 1.0); // degenerate unless written below
    o.n = float3(0.0, 0.0, 1.0);
    o.rel = float3(0.0, 0.0, 0.0);
    o.refl = float3(0.0, 0.0, 0.0);
    o.misc = float4(0.0, 0.0, 0.0, 0.0);
    o.t = float3(0.0, 0.0, 1.0);
    o.aa = 0.0;
    o.load = 0.0;
    o.motion = float2(0.0, 0.0);
    o.shine = 1.0;
    o.hab = 0.0;
    o.leaf = float4(0.0);
    o.ext = float4(0.0);
    if (blade >= nl + nc)
        return o;
    bool culm = blade >= nl;
    // A change in leaf count must not re-seed the surviving culms.
    uint lane = culm ? 0x80000000u | (blade - nl) : blade;
    uint4 h = hash4(c.info.y, c.info.z, lane, 0x6a09e667u);
    float r1 = hashf(h.x), r2 = hashf(h.y), r3 = hashf(h.z), r4 = hashf(h.w);
    uint4 h2 = hash4(h.x, h.y, lane, 0xbb67ae85u);
    float r5 = hashf(h2.x), r6 = hashf(h2.y), r7 = hashf(h2.z), r8 = hashf(h2.w);

    float3 up = fr.basis_u.xyz;
    float3 ea = fr.basis_e.xyz;
    float3 no = fr.basis_n.xyz;
    // base inside the tuft, lean direction mostly outward
    float ang = 2.0 * PI * r1;
    float rad = S.shape.w * sqrt(r2) * hs;
    float3 outw = ea * cos(ang) + no * sin(ang);
    float3 base = c.pos.xyz + outw * rad - up * 0.02;
    float phi = ang + (r3 - 0.5) * 1.2;
    // What the whole tussock shares: age (dead material held from past years), tone, the side it
    // has been pushed to, and how many of its stalks flowered this year.
    uint4 ch = hash4(c.info.y, c.info.z, 0x9b05688cu, 0x1f83d9abu);
    float age = hashf(ch.x), tone = hashf(ch.y), flowered = hashf(ch.w);
    float slump = 2.0 * PI * hashf(ch.z);
    uint4 h3 = hash4(h.z, h2.w, lane, 0x5be0cd19u);
    float r9 = hashf(h3.x), r10 = hashf(h3.y), r11 = hashf(h3.z), r12 = hashf(h3.w);
    uint head_type = 0u;
    float widen = 1.0;
    bool kinked = false;
    // prevailing lean: leaves and culms set toward the prevailing wind (the field 'combs' one way)
    float3 wdir0 = ea * fr.wind.x + no * fr.wind.y;
    float3 dir = normalize(ea * cos(phi) + no * sin(phi) + wdir0 * 0.45 + (ea * cos(slump) + no * sin(slump)) * (.25 + .5 * age) + ea * 1e-4);
    float len, w, lean0;
    float3 refl;
    float trans;
    float tip_cure = 0.0;
    float delay = green_delay(fr.debug.w + dot(c.pos.xyz - fr.anchor_rel.xyz,up));
    float3 head = lerp(S.head.rgb, S.green.rgb*1.35, .79*delay);
    if (culm)
    {
        head_type = S.count.w;
        len = S.shape.y * hs * (0.62 + 0.55 * r4);
        w = clamp(S.shape.z * 0.45, 0.0011, 0.0028) * (.8 + .4 * r6);
        lean0 = 0.04 + 0.62 * r5 * sqrt(r5);
        // Last year's stalks are grey and mostly snapped. This year's ripen from the top.
        bool old = r9 < .10 + .22 * age;
        kinked = r10 < (old ? .55 : .07);
        refl = old ? float3(.215, .188, .142) : lerp(head, head * float3(1.06, .95, .84), tone * .8) * drift_tint((float(c.info.x >> 24u) / 255.0 - 0.5) * PATCH_CURE);
        refl *= 0.75 + 0.5 * r6;
        trans = 0.25;
    }
    else
    {
        len = S.shape.x * hs * (0.38 + 0.84 * r4);
        w = S.shape.z * (0.6 + 0.7 * r6);
        lean0 = lerp(S.lean.x, S.lean.y, r5);
        float cure_bias = (float(c.info.x >> 24u) / 255.0 - 0.5) * PATCH_CURE; // cured vs green patches
        // Whole tussocks differ: some fully alive, some cured, some mixed (mean shift about 0).
        bool cured = r7 < saturate(S.cured.w + (cure_bias + tussock_cure(tone)) * (1.0 - .9 * S.head.w) - .55*delay);
        // Dead leaves of earlier years stay in the crown, bleached grey, and lie outward as a
        // skirt of thatch over the bare ground (reference photos c25124556, c67168535).
        bool dead = r9 < weathered_share(age);
        kinked = r10 < (dead ? .30 : .06);
        if (dead)
        {
            refl = lerp(WEATHERED, WEATHERED * float3(1.22, 1.12, .92), r11);
            lean0 = lerp(.70, 1.45, sqrt(r5));
            len *= .95;
            trans = .22;
        }
        else
        {
            float3 straw = S.cured.rgb * lerp(float3(.88, .79, .72), float3(1.12, 1.14, 1.20), r11 * .75 + .25 * tone) * drift_tint(cure_bias);
            float3 live = S.green.rgb * lerp(float3(.76, .86, .66), float3(1.36, 1.18, .90), r11 * .7 + .3 * hashf(ch.z));
            refl = cured ? straw : live;
            trans = cured ? 0.35 : S.green.w; // canopy: the mean in Profile.geom.z
            tip_cure = cured ? 0.0 : (0.15 + 0.75 * r8)*(1.-.74*delay); // green leaves with cured tips
        }
        refl *= 0.72 + 0.56 * r8;
    }
    // Young multi-stem shrubs, basal rosettes and fine sedge clumps.
    // A branch and its leaves use exactly the same bent stem centreline.
    bool shrub = forest && (sage || nl == 42u);
    bool twig = shrub && blade % 14u == 0u;
    uint forb = forb_kind(c.info.y);
    float stem_up = 0.0;
    float3 stem_out = float3(0.0);
    bool broad = forest && (shrub || nl == 14u);
    float partial_keep = 1.0;
    if (forest)
    {
        base = c.pos.xyz - up * .028;
        dir = outw;
        len = (.16 + .19*r4) * hs;
        w = (broad ? .047 : .0062) * (.64 + .71*r6) * hs;
        lean0 = .32 + .95*r5;
        float age = hashf(c.info.y);
        refl = lerp(float3(.044,.070,.026),float3(.074,.108,.041),.7*age + .3*r2) * (.78+.48*r8);
        if (r7 < .046) refl = lerp(refl, float3(.13,.078,.032), .56 + .4*r8);
        trans = .39;
        tip_cure = 0.0;
        kinked = false;
        if (sage)
        {
            // Small forbs and seedlings of the bunchgrass bench, in centimetres.
            uint stem_id = blade / 14u;
            uint4 h0 = hash4(c.info.y, c.info.z, stem_id, 0x3c6ef372u);
            float az = hashf(h0.x) * 2.0 * PI;
            float3 axis = ea * cos(az) + no * sin(az);
            float spread = sqrt(hashf(h0.z));
            float dried = hashf(ch.w);
            // Broad leaves die back before winter.
            float lush = 1.0 - smoothstep(.0, .02, fr.snow.x);
            if (forb == 0u)
            {
                // Balsamroot type: a rosette of large soft leaves on long petioles, half dry by
                // late June. Leaves 12 to 26 cm (USDA Plant Guide BASA3: blades to 30 cm).
                twig = false;
                if (blade >= 9u + (ch.x & 7u) || lush <= 0.0) return o;
                partial_keep = lush;
                len = (.12 + .14*r4) * hs;
                w = len * (.24 + .10*r6);
                lean0 = .25 + .75*r5;
                dir = normalize(outw + (ea * cos(slump) + no * sin(slump)) * .3);
                base = c.pos.xyz + outw * (.018 * r2) - up * .01;
                refl = lerp(float3(.056,.086,.036), float3(.082,.108,.055), r8);
                if (r7 < .25 + .6*dried) refl = lerp(refl, float3(.175,.115,.058), .55 + .45*r9);
            }
            else
            {
                // Branched stems: 1 a leafy herb (penstemon, phlox, buckwheat stature),
                // 2 a low silver mat of fringed sage or a sagebrush seedling.
                bool mat = forb == 2u;
                if (!mat && !twig) partial_keep = lush; // only its dry stems stand through winter
                float tall = (mat ? .05 + .09*hashf(h0.y) : .13 + .20*hashf(h0.y)) * hs;
                stem_up = tall;
                stem_out = (mat ? .13 : .11) * spread * hs * axis;
                float joint = mat ? .10 + .068*float(blade % 14u) : .16 + .064*float(blade % 14u);
                if (twig)
                {
                    len = length(up * stem_up + stem_out);
                    dir = axis;
                    w = (mat ? .0024 : .0021) * hs;
                    refl = (mat ? float3(.145,.115,.080) : lerp(float3(.115,.120,.052), float3(.165,.105,.060), dried)) * (.8 + .4*r8);
                    trans = 0.0;
                }
                else
                {
                    base = c.pos.xyz - up*.012 + up * (stem_up * joint) + stem_out * (joint * joint);
                    len = (mat ? .010 + .014*r4 : (.020 + .026*r4) * (1.25 - .7*joint)) * hs;
                    w = len * (mat ? .26 : .20 + .12*tone);
                    lean0 = mat ? .25 + .8*r5 : .55 + .75*r5;
                    // leaves of a stem alternate around it
                    float turn = az + 2.4 * float(blade % 14u) + .7*(r3 - .5);
                    dir = ea * cos(turn) + no * sin(turn);
                    refl = mat ? lerp(float3(.125,.132,.092), float3(.170,.172,.128), r8)
                               : lerp(float3(.066,.092,.032), float3(.106,.128,.052), tone) * (.70 + .5*r8);
                    if (r7 < .5*dried*(1.2 - joint)) refl = lerp(refl, float3(.255,.175,.085), .7);
                }
            }
        }
        else if (shrub)
        {
            uint4 h0 = hash4(c.info.y, c.info.z, blade / 14u, 0x3c6ef372u);
            float az = hashf(h0.x) * 2.0 * PI;
            float3 axis = ea * cos(az) + no * sin(az);
            float3 stem = (up * (.18 + .24*hashf(h0.y)) + axis * (.09 + .20*hashf(h0.z))) * hs;
            float joint = .29 + .052 * float(blade % 14u);
            if (twig)
            {
                len = length(stem);
                dir = axis;
                lean0 = acos(saturate(dot(up,stem)/len));
                w = .009 * hs;
                refl = (.45 + .49*r8) * float3(.115,.073,.035);
                trans = 0.0;
            }
            else
            {
                base += stem * joint;
                lean0 = .78 + .72 * r5;
                len *= .37;
                w *= .74;
            }
        }
    }
    // Autumn (proposed ADR 0130): forbs dry brown and curl, young shrubs turn and shed.
    // Each plant and leaf has its own day; the silver mats keep their colour.
    float dried = S.head.w;
    if (forest && !twig && !(sage && forb == 2u) && dried > 0.0)
    {
        float turn = smoothstep(0.0, 0.42, dried * 1.5 - 0.72 * hashf(c.info.y ^ 0x51f15eedu) - 0.30 * r7);
        float3 dry = shrub ? lerp(float3(.235,.128,.030), float3(.150,.058,.026), hashf(c.info.y ^ 0x2545f491u))
                           : lerp(float3(.205,.142,.074), float3(.118,.070,.036), r8);
        refl = lerp(refl, dry * (.72 + .56*r2), turn);
        if (r6 < (shrub ? .72 : .38) * smoothstep(.55, 1.0, dried) * turn) return o;
        len *= 1.0 - .22*turn;
        w *= 1.0 - .48*turn;
        lean0 += .42 * turn * r5;
        trans *= 1.0 - .30*turn;
    }
    // Flexible leaves bow more than hollow stalks. The remaining
    // seed head catches more snow than the narrow stem beneath it.
    float2 storm = fr.plant_snow.yz;
    float scour = smoothstep(2.0, 10.0, length(storm));
    float held = fr.plant_snow.x * (1.0 - fr.plant_snow.w) * (.58 + .42 * r6)
               * (1.0 - scour * (.5 + .4 * dot(outw, (storm.x * ea + storm.y * no) / max(length(storm), .01))));
    if (!twig) lean0 += held * (culm ? .19 : .36);
    // footprint prefilter: widen survivors by n / kept; the last kept element of each kind
    // shrinks with the fractional count (see place_cs)
    float partial;
    if (culm)
    {
        float j = float(blade - nl);
        widen = float(S.count.y) / max(fcn, 1e-3);
        w *= widen;
        partial = saturate(fcn - j) * smoothstep(.0, .12, .30 + 1.1 * flowered - r12);
    }
    else
    {
        if (!forest) w *= float(S.count.x) / max(c.pos.w, 1e-3);
        partial = saturate(c.pos.w - float(blade));
    }
    if (!forest) w *= partial * min(1.,hs);
    if (culm && partial <= 0.0) return o; // did not flower this year
    // Width of the head against its true size: a thinned stalk thins its head. A stem widened to
    // stand for others keeps a head of about its own width (widened alike, spikes became cattails).
    float headScale = culm ? max(partial * (S.count.w == 1u ? min(1.,hs) * max(1.0, .36 * widen) : 1.0), 1e-3) : 1.0;
    float dense = culm && S.count.w == 1u ? smoothstep(.0017, .0022, clamp(S.shape.z * 0.45, 0.0011, 0.0028)) : 0.0;
    float3 localRoot = to_local(c.pos.xyz - fr.anchor_rel.xyz);
    float2 wp = localRoot.xy; // anchor-local position (planet-fixed)
    float2 units = float2(dot(fr.l2f.xy,wp), dot(fr.l2f.zw,wp));
    // The leaves of a tuft are spread across the slope. Place each
    // foot on the same height field used for its parent clump.
    float dz = 0.;
    if (!forest && dot(c.pos.xyz,c.pos.xyz) < 144.)
    {
        float2 offset = float2(cos(ang), sin(ang)) * rad;
        float2 foot = units + float2(dot(fr.l2f.xy,offset), dot(fr.l2f.zw,offset));
        dz = (grid_height(foot.x, foot.y) - localRoot.z) * (1. - smoothstep(8.,12.,length(c.pos.xyz)));
        base += up * dz;
    }
    // wind: the shared field at the clump (layers/wind), this frame and the last. Keep the
    // growing lean fixed; only the exposed span follows the gust, with a springy tremble.
    float shelter = float(asuint(c.pos.w) & 255u) / 255.;
    float4 felt = wind_pair(fr.wind_field, c.pos.xyz, .12) * shelter;
    o.shine = honami(felt.xy, fr.wind_field[8].z * wind_exposure(fr.wind_field, c.pos.xyz) * shelter);
    float2x3 gusts;
    [unroll] for (uint f = 0u; f < 2u; f++)
    {
        float2 air = f == 0u ? felt.xy : felt.zw;
        float speed = length(air);
        float beat = wind_beat(fr.wind_field, f, 1.6 + 1.5*r5, r3).x;
        gusts[f] = (ea * air.x + no * air.y) * (.69 / (7. + speed) * (1. + .17*beat));
    }
    float give = (culm ? 1.3 : 0.8) * (1.0 - .7 * held);
    if (forest) give *= twig ? .0 : .43;
    // control points: base, mid, tip (droop: tip leans 1 + droop times the base lean)
    float sl0 = sin(lean0), cl0 = cos(lean0);
    float lean1 = lean0 * (1.0 + S.lean.z) + 0.1;
    if (forest) lean1 = twig ? lean0 : lean0 + (sage ? .25 + .7*r8 : .55 + .56*r8);
    float sl1 = sin(min(lean1, 2.2)), cl1 = cos(min(lean1, 2.2));
    float3 p0 = base;
    float3 p1 = p0 + (up * cl0 + dir * sl0) * len * 0.5;
    float3 p2 = p1 + (up * cl1 + dir * sl1) * len * 0.5;
    if (!forest) p2 += cross(up, dir) * (len * .30 * (r11 - .5) * (.4 + r12)); // no blade lies in one plane
    if (sage && twig)
    {
        // The curved stem its leaves are attached to: up * H t + out * t^2.
        p0 = c.pos.xyz - up*.012;
        p1 = p0 + up * (.5 * stem_up);
        p2 = p0 + up * stem_up + stem_out;
    }
    // Solve the unbent quadratic height for its first snow crossing. Start
    // the strip there even at one segment, so clipping cannot move its foot.
    float2 relief = 0.;
    if (fr.bed[0].w > 0. && !forest && dot(base,base)<36.)
    {
        float4 root = float4(base,1.);
        float2 uv = float2(dot(fr.bed[0],root),dot(fr.bed[1],root));
        relief = snow_bed.SampleLevel(lin,uv,0.).xy*(1.-smoothstep(4.,6.,length(base)));
    }
    float buried = 0.;
    if (fr.snow.x > 0. && !forest)
    {
        float z = max(0., fr.snow.x + relief.x - .01) / max(len, .001);
        float disc = cl0*cl0 + 2.*(cl1-cl0)*z;
        buried = disc < 0. ? 1. : saturate(2.*z / max(.001, cl0 + sqrt(max(0.,disc))));
    }

    float t = float(seg + cs.y) / float(segs);
    float head0 = head_type == 0u ? 1.0 : head_type == 2u ? .64 : head_type == 3u ? .72 : .84;
    if (head_type != 0u && segs > 1u)
    {
        // Spend the last segments on the seed head.
        uint knot = seg + cs.y;
        uint top = segs > 4u ? 2u : segs > 2u ? 1u : 1u;
        uint below = segs - top;
        t = knot <= below ? head0 * float(knot) / float(below) : lerp(head0, 1.0, float(knot - below) / float(top));
    }
    t = lerp(buried, 1., t);
    float span = t - buried;
    float3 drift = gusts[0] * give * len;
    float3 pc = bez(p0, p1, p2, t) + drift * (span * (.3*(1.-buried) + .2*span));
    float3 before = (gusts[1] - gusts[0]) * (give * len * span * (.3*(1.-buried) + .2*span));
    float3 tg = normalize(bez_d(p0, p1, p2, t) + drift * (.3*(1.-buried) + .4*span) + up * 1e-4);
    if (culm && head_type != 0u)
    {
        // The ripe head bends its stalk: long awns most, a stiff wheatgrass spike least.
        float u = saturate((t - .55) / .45);
        float nod = (head_type == 3u ? .30 : head_type == 2u ? .20 : .09) * (.3 + 1.4 * r12 * r12);
        pc += (dir - up * (.6 * u)) * (nod * .45 * len * u * u);
        tg = normalize(tg + (dir - up * (.9 * u)) * (nod * 2.0 * u));
    }
    if (kinked)
    {
        // Snapped or folded over: beyond the break the blade hangs or lies out along the ground.
        float tk = .28 + .42 * r12;
        if (t > tk)
        {
            float3 pk = bez(p0, p1, p2, tk) + drift * (tk * (.3 + .2*tk));
            float fold = 1.35 + .75 * r11; // from vertical
            float turn = 1.6 * (r9 - .5);
            float3 out2 = dir * cos(turn) + cross(up, dir) * sin(turn);
            float3 dk = up * cos(fold) + out2 * sin(fold);
            pc = pk + dk * ((t - tk) * len * .9);
            pc += up * max(0., .006 + .01 * r8 - dot(pc - base, up));
            before = (gusts[1] - gusts[0]) * (give * len * tk * (.3 + .2*tk));
            tg = normalize(lerp(tg, dk, saturate((t - tk) * 12.)));
        }
    }
    if (shrub)
    {
        // Attached leaves and twigs share one shear, independent of blade
        // seed. Wind cannot move the base or the part buried under snow.
        float exposed = dot(pc - c.pos.xyz, up) - fr.snow.x;
        float3 sway = gusts[0] * .37;
        pc += sway * max(0., exposed);
        before += (gusts[1] - gusts[0]) * (.37 * max(0., exposed));
        if (exposed > 0.) tg = normalize(tg + sway * dot(tg, up));
    }
    float sink = fr.snow.x;
    // Test the exposed stem, including blades leaning into the walker.
    // Use one transform for a woody plant so its leaves stay on the twig.
    float brush = 0.;
    float3 away = 0.;
    float weights = 0.;
    float3 pivot = shrub ? c.pos.xyz - up*.028 : bez(p0,p1,p2,buried);
    if (fr.trail[0].w > 0. && dot(pivot,pivot) < 36.)
    {
        float3 reach = shrub ? float3(0.) : (p2-pivot)*.78;
        reach -= up*dot(up,reach);
        float inv = rcp(max(dot(reach,reach),.00001));
        [loop] for (uint i=0u; i<32u; ++i)
        {
            float4 foot = fr.trail[i];
            if (foot.w <= 0.) break;
            float3 d = pivot - foot.xyz;
            float z = dot(d,up);
            d -= up*z;
            d += reach*saturate(-dot(d,reach)*inv);
            float force = foot.w*(1.-smoothstep(.085,.265,length(d)))
                        * (1.-smoothstep(.32,.68,abs(z-sink)));
            // Blend the push direction across contacts. Picking only the
            // strongest sample flips the stem when adjacent pressures tie.
            float weight = force*force;
            away += weight*d;
            weights += weight;
            brush = max(brush,force);
        }
    }
    float stamp = smoothstep(.02,.65,relief.y);
    float press = max(stamp, brush*(shrub ? .47*brush : culm ? .86 : .98));
    if (press > .001)
    {
        float3 push = away / max(.001,weights) + (shrub ? ea : dir)*.035;
        float3 axis = normalize(push + up*.0001);
        float3 flat = pivot + axis*len*span - up*(.008*span);
        float3 tangent = axis;
        if (shrub)
        {
            flat = pc + (axis-up)*dot(pc-pivot,up);
            tangent = tg + (axis-up)*dot(tg,up);
        }
        pc = lerp(pc,flat,press);
        tg = normalize(lerp(tg,tangent,press));
        held *= 1.-press;
        before *= 1.-press;
    }
    pc -= up * sink;
    float3 side = normalize(cross(up, dir) + ea * 1e-4);
    // a slight twist along the blade so it is not one plane
    float tw = (r8 - 0.5) * 1.5 * t;
    side = normalize(side * cos(tw) + cross(tg, side) * sin(tw));
    float width;
    if (culm)
    {
        // seed head: the strip widens to its envelope, the fragment shader cuts the head out
        width = w;
        if (t >= head0 - 1e-4)
        {
            float awns = awns_resolved(length(pc) / (fr.anchor_rel.w * headScale));
            float head_w = head_type == 2u ? HEAD_WIDTH[2]
                         : head_type == 1u ? lerp(HEAD_WIDTH[1], .014, dense) + .024 * awns
                         : HEAD_WIDTH[3] + .052 * awns;
            width = max(w, head_w * headScale);
        }
    }
    else
    {
        // taper 1 - t^3, kept wider than zero at the tip so 1-segment strips are trapezoids
        width = w * max(1.0 - t * t * t, 0.08);
    }
    if (sage) width = twig ? w : w * smoothstep(0.,.02,t+.01);
    else if (broad) width = w * (twig ? 1.0 - .77*t : .08 + 1.16*sin(PI*t)*(.48+.96*t));
    if (forest) o.leaf = float4(t, r4, width / max(.00001,w), twig ? 3.0 : sage ? 2.5 : broad ? 2.0 : 1.0);
    else o.leaf = float4(t, r4, culm ? 1.0 : 0.0, 0.0);
    o.ext = float4(0.0, .5 * w / headScale, sage ? (twig ? 3.0 : float(forb)) : float(head_type) + .4 * dense, t * len);
    float cap = 0.0;
    if (held > 0.0)
    {
        float head = culm ? smoothstep(.61,.90,t) : .18 + .78 * sin(PI*t);
        cap = smoothstep(.1,.78,held * head * (.92 + .25 * r4)) * (culm ? .5 : 1.0); // awns shed most of it
    }
    width *= 1.0 + cap * (culm ? .25 : 1.25); // a whole snow-loaded head read as a white cone
    // Analytic coverage (v12): tapered tips no narrower than WMIN_TIP_PX geometrically, with
    // opacity times true / geometric width (thin-line prefilter), and the strip drawn half a
    // pixel wider on each side so the fragment shader can fade both edges by distance.
    float fp = length(pc) / fr.anchor_rel.w; // metres per pixel here
    bool legacy = !forest && fr.debug.y > 0.5; // v11 with STW_GRASS_AA=0 (no floor, no margin, opaque)
    bool round = forest ? twig : culm || S.count.z != 0u;
    float3 rasterSide = side;
    if (!legacy && !forest)
    {
        // Keep the antialiasing margin perpendicular to the projected stem.
        // Rolled leaves keep their diameter. Flat leaves keep only their
        // projected width, but still use the twisted normal for lighting.
        float3 across = cross(tg, pc);
        float len2 = dot(across, across);
        if (len2 > 1e-10)
        {
            rasterSide = across * rsqrt(len2);
            if (!round) width *= abs(dot(side, rasterSide));
        }
    }
    float wg = legacy ? width : max(width, WMIN_TIP_PX * fp);
    o.aa = legacy ? 2.0 : (culm || sage) ? 1.0 : width / wg;
    if (!legacy) o.aa *= partial_keep;
    if (sage)
    {
        float d = length(to_local(c.pos.xyz).xy);
        o.aa *= 1.0 - (blade < 56u ? smoothstep(15.,36.,d) : smoothstep(7.,14.,d));
    }
    if (!legacy && !forest)
        o.aa *= explicit_weight(length(to_local(c.pos.xyz).xy));
    float sgn = float(cs.x) * 2.0 - 1.0;
    float wd = legacy ? wg : wg + fp;
    // A stalk just in front of the lens is a brown bar no photographer keeps: it thins to nothing,
    // from 0.45 m at a normal lens, farther out under a long one.
    float lens = legacy ? 1.0 : smoothstep(.12, .45, length(pc) * min(1.0, 1.9 / length(fr.view_proj[1].xyz)));
    float3 p = pc + rasterSide * (0.5 * wd * sgn * lens);
    o.pos = mul(fr.view_proj, float4(p, 1.0));
    o.motion = object_motion(fr.view_proj, p, p + before);
    o.ext.x = 0.5 * wd * sgn / headScale; // at the head's true size
    o.n = normalize(cross(tg, side));
    o.rel = p;
    o.hab = dot(p - c.pos.xyz, up) + sink - relief.x - dz;
    float height = sage ? (forb == 1u ? .22 : .08) : forest ? (shrub ? .56 : .24) : S.shape.x;
    float hfrac = saturate(o.hab / max(height * hs, 0.05));
    // Keep pigmentation independent of canopy occlusion. The fragment
    // shader already applies separate sun and sky visibility by height.
    if (forest) refl *= .86 + .24*t;
    if (!culm && tip_cure > 0.0)
        refl = lerp(refl, S.cured.rgb, smoothstep(1.0 - tip_cure * 0.6, 1.0, t));
    if (culm)
        refl = lerp(refl * lerp(float3(.80,.62,.48), float3(.72,.88,.62), tone * r9), refl, smoothstep(.0, .55, t)); // sheathed, redder or greener foot
    else if (!forest)
    {
        // Old tussocks stand in their own dead: sheaths and stubs turn the lower third grey.
        refl = lerp(refl, WEATHERED * (.70 + .35 * r11), .75 * age * (1.0 - smoothstep(.12, .42, t)));
        refl *= lerp(float3(.86,.74,.62), float3(1.), smoothstep(.0, .22, t));
    }
    if (culm && t >= head0 - 1e-4)
        refl *= lerp(float3(1.22,1.18,1.20),float3(1.1),delay);
    if (!forest && fr.snow.x > .0)
    {
        // Winter straw varies between weathered grey and intact seed heads.
        float grey = dot(refl, float3(.21,.72,.07));
        float cure = smoothstep(.0,.07,fr.snow.x);
        refl = lerp(refl, grey*float3(1.12,.96,.76), cure*(.25+.52*r7));
        refl *= 1. - cure*(.12+.24*r8)*(1.-.6*t);
    }
    o.load = cap * (.9 + .1 * r3);
    trans *= 1.0 - .8 * cap;
    o.refl = refl;
    // culms and involute (rolled, thread-like) leaves are round: cylinder shading
    // z: across the strip, +-1 at the geometric edges (beyond 1 in the AA margin)
    o.misc = float4(hfrac, trans, sgn * wd / wg, round ? 1.0 : 0.0);
    o.t = tg;
    return o;
}

[shader("vertex")]
BladeOut vs_b0(uint vid : SV_VulkanVertexID, uint inst : SV_VulkanInstanceID) { return blade_vertex(0u, vid, inst); }
[shader("vertex")]
BladeOut vs_b1(uint vid : SV_VulkanVertexID, uint inst : SV_VulkanInstanceID) { return blade_vertex(1u, vid, inst); }
[shader("vertex")]
BladeOut vs_b2(uint vid : SV_VulkanVertexID, uint inst : SV_VulkanInstanceID) { return blade_vertex(2u, vid, inst); }
[shader("vertex")]
BladeOut vs_b3(uint vid : SV_VulkanVertexID, uint inst : SV_VulkanInstanceID) { return blade_vertex(3u, vid, inst); }

// Diffuse Lambert cylinder seen across its axis: mean of max(n.l, 0) over the visible half,
// weighted by n.v, for light and view at azimuth difference alpha around the axis:
// ((pi - alpha) cos alpha + sin alpha) / 4 (pi/4 when they coincide, 0 when opposite).
// ca: cos alpha. x: for alpha, y: for pi - alpha (the light through the stem).
float2 cyl_lambert(float ca)
{
    float a = acos(ca), sa = sqrt(max(1.0 - ca * ca, 0.0));
    return float2((PI - a) * ca + sa, sa - a * ca) * 0.25;
}

// GGX specular of the leaf cuticle (alpha 0.35, n 1.5: F0 0.04; S8's hero blade).
float cuticle_spec(float3 n, float3 v, float3 L)
{
    float3 h = normalize(v + L);
    float nh = max(dot(n, h), 0.0), nv = max(dot(n, v), 1e-3), nl = max(dot(n, L), 0.0);
    float a2 = 0.35 * 0.35;
    float dd = nh * nh * (a2 - 1.0) + 1.0;
    float D = a2 / (PI * dd * dd);
    float k = 0.35 * 0.5;
    float G = (nv / (nv * (1.0 - k) + k)) * (nl / (nl * (1.0 - k) + k));
    float F = 0.04 + 0.96 * pow(1.0 - max(dot(v, h), 0.0), 5.0);
    // radiance per irradiance is D G F / (4 n.l n.v); times n.l, and times pi for terrain's
    // shade units (diffuse R n.l stands for R / pi)
    return PI * D * G * F / (4.0 * nv);
}

static const float3 LEAF_TINT = float3(0.9, 1.25, 0.6); // transmitted light is greener
#include "../../lighting-gi/shaders/foliage_light.slang"
// Where the pixel sits in its tuft, and how far lighting.sun's contact rays and lighting.local
// resolve single blades there (1) instead of the stand's mean (0). Set by the entry points.
static float tuft_h = 1.0;
static float tuft_near = 0.0;

// One leaf or culm element in terrain's forward-shade units: S (direct weight) times the
// element's response plus K (sky weight) times its sky response. n: ribbon normal (either
// side), t: axis, v: to the eye, R reflectance, T transmittance scale, round: cylinder.
// direct_part: the direct-sun part alone (for grass.surface's direct share).
float3 leaf_shade2(float3 n, float3 t, float3 v, float3 R, float T, float vis_sun, float vis_sky, bool round, out float3 direct_part)
{
    float3 L = normalize(fr.sun.xyz);
    float3 up = fr.basis_u.xyz;
    float3 Tc = R * T * LEAF_TINT;
    float3 direct;
    float3 sky;
    if (round)
    {
        float tl = dot(t, L), tv = dot(t, v);
        float sl = sqrt(max(1.0 - tl * tl, 0.0));
        float3 lp = L - t * tl, vp = v - t * tv;
        float c = dot(lp, vp) / max(length(lp) * length(vp), 1e-6);
        float2 lam = cyl_lambert(clamp(c, -1.0, 1.0));
        direct = R * (sl * lam.x) + Tc * (0.3 * sl * lam.y);
        float tu = abs(dot(t, up));
        sky = R * (0.55 + 0.15 * tu) + Tc * 0.1;
    }
    else
    {
        if (dot(n, v) < 0.0)
            n = -n;
        float ndl = dot(n, L);
        // At grazing angles a folded blade exposes both sides within
        // the pixel. Approach the same response from either side.
        float face = smoothstep(.0,.28,abs(dot(n,v)));
        float3 diffuse = ndl > 0.0 ? R : Tc;
        direct = lerp(.5*(R + Tc), diffuse, face) * abs(ndl);
        if (ndl > 0.0) direct += face * cuticle_spec(n, v, L);
        float nu = dot(n, up) * face;
        sky = R * (0.6 + 0.4 * nu) + Tc * 0.3 * (1.0 - nu);
    }
    // lighting.local brings the first bounce where it sees the neighbours: keep half here.
    float3 gain = lerp(foliage_gain(R + Tc, float3(0.20, 0.16, 0.11), tuft_h), 1.0, 0.5 * tuft_near);
    direct_part = fr.sun_w.rgb * vis_sun * direct * gain;
    return direct_part + fr.sky_w.rgb * vis_sky * sky * gain;
}

// Self-shading inside a tuft by height fraction (stand-in for a derived visibility; ADR
// 0010 rule 9 path in the README).
float tuft_vis_sun(float hf) { return lerp(foliage_sun(hf, dot(fr.sun.xyz, fr.basis_u.xyz)), 1.0, tuft_near); }
float tuft_vis_sky(float hf) { return lerp(foliage_sky(hf), 1.0, tuft_near); }

// Two targets: app.surface_ldr (terrain's forward-shade convention, blades alpha-blended by
// their coverage) and grass.surface, the contract with the material resolve: r = blade
// coverage of the pixel, g = blade coverage times the direct sun's share of the blade shade
// (light.sun_vis scales that share), a = canopy coverage of the ground under the blades (the
// canopy writes it; ground detail is held back by it), b = the direct sun's share of the canopy
// and ground shade under the blades (divide by 1 - r). rgb of app.surface_ldr is the shade.
struct GrassTargets
{
    float4 ldr : SV_Target0;
    float4 surf : SV_Target1;
}

// Blades also write vis.motion.
struct BladeTargets
{
    float4 ldr : SV_Target0;
    float4 surf : SV_Target1;
    float2 motion : SV_Target2;
}

// Continuous weathering on a leaf or a fallen bole. Attenuate each
// octave before its lattice spacing drops below two pixels.
float weather(float2 q) { return weather(q, max(length(ddx(q)),length(ddy(q)))); }
float weather(float2 q, float width) // width: change per pixel
{
    if (width >= .68) return 0.0;
    uint2 c = uint2(int2(floor(q)));
    float2 f = smoothstep(0.0,1.0,frac(q));
    float a = hashf(hash4(c.x,c.y,7u,131u).x);
    float b = hashf(hash4(c.x+1u,c.y,7u,131u).x);
    float d = hashf(hash4(c.x,c.y+1u,7u,131u).x);
    float e = hashf(hash4(c.x+1u,c.y+1u,7u,131u).x);
    return (lerp(lerp(a,b,f.x),lerp(d,e,f.x),f.y)-.5)*(1.0-smoothstep(.27,.68,width));
}

// Exact box-filtered coverage of the strip |x| < half by a pixel f wide.
float strip_cover(float x, float hw, float f)
{
    return saturate((min(x + .5*f, hw) - max(x - .5*f, -hw)) / max(f, 1e-7));
}

// How far the fine awns of a head are resolved; past it the strip is not widened for them.
float awns_resolved(float f) { return 1.0 - smoothstep(.0008, .0022, f); }

// Seed heads (m): x across the stem, s along it. tone: brightness of the spikelet hit.
float stalk_cover(BladeOut i, float f, inout float tone)
{
    float x = i.ext.x, hw = i.ext.y;
    float stem = strip_cover(x, hw * (1.15 - .4*i.leaf.x), f);
    uint type = uint(i.ext.z + .05);
    float head0 = type == 2u ? .64 : type == 3u ? .72 : .84;
    float t = (i.leaf.x - head0) / (1.0 - head0);
    float s = i.ext.w, ax = abs(x);
    float f2 = max(f, length(float2(ddx(s), ddy(s))));
    float len = s / max(i.leaf.x, 1e-3);
    if (t < 0.0) return stem;
    bool right = x > 0.0;
    uint seed = uint(i.leaf.y * 65535.0 + .5); // rounded: the interpolated value differs in its last bits
    float s0 = head0 * len, room = len - s0;
    if (type == 1u || type == 3u)
    {
        // Spikelets on alternate sides, each a slim body leaving the stem at a small angle, with an
        // awn that spreads (wheatgrass) or trails as a long curved thread (needle-and-thread).
        // Bluebunch: spike 8 to 15 cm, 3 to 8 mm wide, spikelets 8 to 22 mm, awns to 25 mm (FNA).
        // Needle-and-thread: glumes 16 to 35 mm, awns 65 to 225 mm (FNA). Wildrye: 10 to 29 cm by
        // 8 to 17 mm (OregonFlora).
        bool needle = type == 3u;
        float dense = saturate((i.ext.z - float(type)) * 2.5); // thick stems (wildrye): a dense heavy spike
        float pitch = needle ? .019 : lerp(.0105, .0064, dense);
        float body = needle ? .024 : lerp(.0125, .0155, dense);
        float half_w = needle ? .0007 : lerp(.00115, .0021, dense);
        float splay = needle ? .10 : lerp(.17, .24, dense);
        stem = strip_cover(x, min(hw * .6, half_w) * (1.0 - .7*t), f);
        float keep = 1.0 - smoothstep(.25, .6, f2 / pitch);
        float env = smoothstep(-.02, .10, t) * (1.0 - .75*t*t*t);
        float mean = (needle ? .0011 : lerp(.0015, .0052, dense)) * env;
        float cover = strip_cover(x, mean, f);
        if (keep > 0.0)
        {
            float q = (s - s0) / pitch + (right ? .5 : .0);
            int top = int(floor(q));
            float fine = 0.0, lit = 1.0, awn_on = awns_resolved(f);
            [loop] for (int j = 0; j < 8; ++j)
            {
                int id = top - j;
                uint4 h = hash4(uint(id + 4096), right ? 7u : 3u, seed, 0x71c3u);
                float foot = (float(id) - (right ? .5 : .0)) * pitch;
                float size = (.72 + .5 * hashf(h.x)) * (1.0 - .35 * saturate(foot / room));
                float L = body * size;
                float on = (id >= 0 && foot + L < room * 1.02) ? 1.0 : 0.0;
                float u = (s - s0 - foot) / L;
                float out_x = hw * .4 + splay * L * min(u, 1.0);
                float v = saturate(u);
                float shape = 2.6 * sqrt(v) * (1.0 - v); // widest a third of the way up, pointed
                float c = strip_cover(ax - out_x, half_w * size * shape, f) * step(0.0, u) * step(u, 1.0);
                float A = needle ? min(.065 + .09 * hashf(h.y), room - foot - L) : (.006 + .016 * hashf(h.y)) * (1.0 - .7 * dense);
                float w = (s - s0 - foot - L) / max(A, 1e-4);
                float sweep = needle ? .006 + .020 * hashf(h.z) : A * lerp(.18, .75, hashf(h.z));
                float bend = needle ? w * w + .22 * sin(7.0 * w + 6.28 * hashf(h.w)) * w : w;
                float line = strip_cover(ax - out_x - sweep * bend, needle ? .00014 : .00010, f)
                           * step(0.0, w) * step(w, 1.0) * awn_on * step(.001, A);
                c = max(c, line) * on;
                if (c > fine) { fine = c; lit = .74 + .52 * hashf(h.w) - .22 * v * dense; }
            }
            cover = lerp(cover, fine, keep);
            tone = lerp(1.0, lit, keep);
        }
        return max(stem, cover);
    }
    // Branches leave the axis at a pitch, alternating sides.
    float pitch = .021;
    float rise = 1.25;
    float q = (s - ax * rise) / pitch + (right ? .5 : .0);
    float id = floor(q), k = q - id;
    uint4 hb = hash4(uint(int(id) + 4096), right ? 7u : 3u, seed, 0x3c5eu);
    float reach = .046 * (.35 + .65*hashf(hb.x)) * (1.0 - .78*t) * smoothstep(.0,.06,t);
    float on = 1.0 - smoothstep(reach - f, reach + 1e-4, ax);
    float slope = rcp(sqrt(1.0 + rise*rise));
    float d = abs(k - .5) * pitch * slope;
    float hair = strip_cover(d, .00022, f2) * on;
    float cover = hair;
    float2 e = float2(d, (ax - reach * (.55 + .45*hashf(hb.y))) / slope * .5);
    cover = max(cover, saturate((.0017 - length(e)) / f2 + .5) * min(1.0, .0034 / f2) * on);
    float mean = .16 * on;
    return max(stem, lerp(cover, mean, smoothstep(.12, .45, f2 / pitch)));
}

// Blades of a resolved wisp: (coverage, tone). Each runs straight from the foot to its own height
// and spread; stalks end in a slim head. Constant trip count, no early exit.
float2 wisp_cover(BladeOut i, float f, float ft)
{
    bool stalk = i.ext.z > 8.5;
    float x = i.ext.x / max(i.ext.y, 1e-4);
    float t = i.leaf.x;
    float clear = 1.0, tone = 0.0, sum = 1e-4;
    uint count = stalk ? 5u : 12u;
    [loop] for (uint j = 0u; j < count; ++j)
    {
        uint4 h = hash4(asuint(i.leaf.y), j, 0x77a1u, 0x3c5eu);
        float top = stalk ? .55 + .45 * hashf(h.x) : .30 + .70 * hashf(h.x);
        float foot = (hashf(h.y) * 2.0 - 1.0) * .45;
        float tip = (hashf(h.z) * 2.0 - 1.0) * .95;
        float u = t / top;
        float half_w = stalk ? (u > .80 ? .0022 : .0010) : .0030 * (1.0 - .85 * u * u);
        float bow = foot + (tip - foot) * (stalk ? u : u * u);
        float on = (stalk && j > 4u) ? 0.0 : saturate((top - t) / ft + .5);
        float c = strip_cover((x - bow) * i.ext.y, half_w, f) * on;
        clear *= 1.0 - c;
        tone += c * (.62 + .76 * hashf(h.w));
        sum += c;
    }
    return float2(1.0 - clear, tone / sum);
}

// Snow on a blade or stem, and the direct sun's share of the finished shade.
float blade_finish(BladeOut i, float hf, inout float3 lit, float3 dp)
{
    lit += dp * (i.shine - 1.);
    dp *= i.shine;
    if (i.load > .0)
    {
        // The snow above a cylindrical stem sees the sky, even where
        // the viewer sees the shaded side of the stem underneath.
        float3 axis = normalize(i.t);
        float3 up = fr.basis_u.xyz;
        float3 ns = normalize(up - .52 * axis * dot(axis, up) + .14 * i.n * clamp(i.misc.z, -1.0, 1.0));
        float3 cap_sun = SNOW_CAP_ALB * fr.sun_w.rgb * saturate(dot(ns, fr.sun.xyz)) * tuft_vis_sun(hf);
        float3 cap_sky = SNOW_CAP_ALB * fr.sky_w.rgb * (.6 + .4 * dot(ns, up)) * tuft_vis_sky(hf);
        lit = lerp(lit, cap_sun + cap_sky, i.load);
        dp = lerp(dp, cap_sun, i.load);
    }
    float ls = dot(lit, float3(0.2126, 0.7152, 0.0722));
    float share = ls > 1e-6 ? saturate(dot(dp, float3(0.2126, 0.7152, 0.0722)) / ls) : 0.0;
    return share;
}

float3 snow_on(BladeOut i, float3 refl)
{
    // The tuft holds snow just above the surface, thinning upward, and on the upward faces of its
    // leaves.
    float cap = 1.0 - smoothstep(0.0, SNOW_CAP_M, i.hab - fr.snow.x);
    if (i.leaf.w == 0.) cap *= .32 + .68*fr.plant_snow.x;
    float face = 0.5 * saturate(abs(dot(normalize(i.n), fr.basis_u.xyz)) * 2.0 - 0.6);
    return lerp(refl, SNOW_CAP_ALB, max(cap, face * fr.plant_snow.x * (1.0 - fr.plant_snow.w)));
}

float length_px(float2 a, float2 b) { return max(length(float2(a.x, b.x)), length(float2(a.y, b.y))); }

// Leaves, stalks and far tufts: nearly every pixel of the pass. Coverage first, so the empty part
// of a strip is not lit; every screen derivative is taken before the discard.
BladeTargets straw(BladeOut i)
{
    // coverage: distance to the strip's geometric edge in pixels (z is +-1 there), box filter
    float width = fwidth(i.misc.z);
    float z = clamp(i.misc.z, -1., 1.);
    float2 dz = float2(ddx(z), ddy(z)), dt = float2(ddx(i.leaf.x), ddy(i.leaf.x));
    float phase = i.leaf.x * (4.0 + i.leaf.y * 2.0) + i.leaf.y;
    float phase_px = fwidth(phase);
    bool stalk = i.leaf.z > .5;
    bool wisp = i.ext.z > 7.5;
    float strand_tone = 1.0;
    float alpha;
    if (i.aa > 1.5) alpha = 1.0;
    else if (stalk) alpha = saturate(i.aa) * stalk_cover(i, max(fwidth(i.ext.x), 1e-6), strand_tone);
    else alpha = saturate((1.0 - abs(i.misc.z)) / max(width, 1e-5) + 0.5) * saturate(i.aa);
    if (wisp && i.ext.w > 0.0)
    {
        float2 c = wisp_cover(i, max(fwidth(i.ext.x), 1e-6), max(fwidth(i.leaf.x), 1e-4));
        // aa without the wisp's own mean cover: the tuft's fade alone
        float fade = saturate(i.aa / (i.ext.z > 8.5 ? .85 : .80 * lerp(1.0, .55, i.leaf.x)));
        alpha = lerp(alpha, fade * c.x, i.ext.w);
        strand_tone = lerp(1.0, c.y, i.ext.w);
    }
    if (alpha < (stalk ? .08 : 1.0 / 255.0))
        discard;
    // The terrain depth test clips the buried geometry. A second
    // horizontal cut here leaves detached stems on the downhill side.
    float3 v = -normalize(i.rel);
    float hf = i.misc.x;
    tuft_h = hf;
    tuft_near = 1.0 - smoothstep(0.002, 0.012, length(i.rel) / fr.anchor_rel.w);
    float3 refl = i.refl;
    if (fr.snow.x > 0.0) refl = snow_on(i, refl);
    refl *= strand_tone;
    float3 dp;
    float3 lit;
    float3 axis = normalize(i.t);
    float3 n = normalize(i.n);
    bool round = i.misc.w > .5;
    float resolved = wisp ? 0.0 : 1. - smoothstep(.28, 1.25, width);
    float3 base = refl;
    if (!wisp)
    {
        // Blade-local coordinates move with bending straw. Narrow
        // longitudinal ribs and irregular nodes fade with resolution.
        float node = (1.-smoothstep(.015,.048,abs(frac(phase)-.5)))
                   * (1.-smoothstep(.01,.05,phase_px)) * i.leaf.z * step(i.leaf.x, .6);
        float fibre = weather(float2(z * 3.5, i.leaf.x * 18.) + i.leaf.y * 47., length_px(dz * 3.5, dt * 18.));
        float pale = weather(float2(z * .8, i.leaf.x * 12.) - i.leaf.y * 83., length_px(dz * .8, dt * 12.));
        base *= 1. + .45 * fibre + .36 * pale - .12 * node;
    }
    lit = leaf_shade2(n, axis, v, base, i.misc.y, tuft_vis_sun(hf), tuft_vis_sky(hf), round, dp);
    if (round && resolved > .0)
    {
        // The unresolved cylinder model is an average over the strip.
        // Resolve its lit and shaded sides only once several pixels wide.
        float3 side = cross(v,axis);
        if (dot(side,side) > 1e-6)
        {
            side = normalize(side);
            n = normalize(cross(axis,side)*sqrt(max(.0,1.-z*z)) + side*z);
            float3 sun;
            float3 face = leaf_shade2(n, axis, v, base, i.misc.y, tuft_vis_sun(hf), tuft_vis_sky(hf), false, sun);
            lit = lerp(lit, face, resolved);
            dp = lerp(dp, sun, resolved);
        }
    }
    if (fr.snow.x > 0.)
    {
        // Diffuse light from the lower hemisphere fills vertical
        // straw. Restrict this approximation to the explicit near field.
        float fill = smoothstep(.01,.08,fr.snow.x) * (1.-smoothstep(4.,13.,length(i.rel)));
        float ground = round ? .5 : .5-.5*dot(n*sign(dot(n,v)),fr.basis_u.xyz);
        float3 reflected = fr.sky_w.rgb + fr.sun_w.rgb * saturate(dot(fr.sun.xyz,fr.basis_u.xyz));
        lit += base * reflected * (.66 * fill * ground * tuft_vis_sky(hf));
    }
    float share = blade_finish(i, hf, lit, dp);
    BladeTargets o;
    o.ldr = float4(lit, alpha);
    o.surf = float4(1.0, share, 0.0, alpha);
    o.motion = i.motion;
    return o;
}

// Past the near buckets nothing else is drawn (forest plants, forbs and fallen wood end there).
[shader("fragment")]
BladeTargets straw_fs(BladeOut i) { return straw(i); }

[shader("fragment")]
BladeTargets blade_fs(BladeOut i)
{
    if (i.leaf.w == 0.) return straw(i);
    // The terrain depth test clips the buried geometry. A second
    // horizontal cut here leaves detached stems on the downhill side.
    float3 v = -normalize(i.rel);
    float hf = i.misc.x;
    tuft_h = hf;
    tuft_near = 1.0 - smoothstep(0.002, 0.012, length(i.rel) / fr.anchor_rel.w);
    float3 refl = i.refl;
    if (fr.snow.x > 0.0) refl = snow_on(i, refl);
    float3 dp;
    float3 lit;
    float margin = 1.0;
    if (i.leaf.w > 3.5)
    {
        bool cap = i.leaf.w > 4.5;
        float2 uv = i.leaf.xy * (cap ? float2(5,5) : float2(3,32)) + i.leaf.z * 27.0;
        float scar = weather(uv);
        float chips = weather(uv*float2(5.2,2.9)+.65*scar);
        float grain = weather(uv*float2(17,6)+chips);
        float crack = smoothstep(.20,.49,abs(chips)+.22*grain);
        float split = smoothstep(.24,.41,scar+.38*chips);
        float3 bark = i.refl * float3(.85,.96,1.04) * (.77 + .83*chips);
        float3 bare = lerp(float3(.079,.043,.023),float3(.19,.136,.084),.48+.82*grain);
        float3 rho = lerp(bark,bare,cap ? .64+.34*scar : split);
        rho *= max(.09, .88+.74*grain+.47*scar-.48*crack);
        float3 n = normalize(i.n + cross(i.n,i.t)*(.72*chips+.37*grain) + i.t*(.63*scar));
        if (fr.snow.x > 0.)
        {
            float3 up = fr.basis_u.xyz;
            float hold = dot(i.n,up) + .16*scar + .09*chips;
            float rim = .71 - .48*smoothstep(.0,.067,fr.snow.x);
            float deposit = smoothstep(rim-.14,rim+.14,hold) * smoothstep(.0,.009,fr.snow.x);
            float edge = 1.0 - smoothstep(.0,.025,i.hab-fr.snow.x);
            float snow = max(deposit,edge * smoothstep(.0,.008,fr.snow.x));
            rho = lerp(rho,SNOW_CAP_ALB*(.94+.08*grain-.14*fr.plant_snow.w),snow);
            n = normalize(lerp(n,normalize(i.n+.43*up+.11*chips*i.t),snow));
        }
        float mu = saturate(dot(n,fr.sun.xyz));
        float nh = saturate(dot(n,normalize(v+fr.sun.xyz)));
        float cut = 1.5*chips;
        dp = (rho + .022*pow(nh,10.0+6.0*cut)) * mu * fr.sun_w.rgb;
        lit = dp + rho*fr.sky_w.rgb*(.54+.43*dot(n,fr.basis_u.xyz))*(.14+.76*hf);
    }
    else if (i.leaf.w > .5 && i.leaf.w < 2.75)
    {
        // A subpixel vein tends to the surrounding leaf. Use continuous
        // strip coordinates so pigment and folded normals bend in the wind.
        float t = i.leaf.x, seed = i.leaf.y;
        float z = i.misc.z;
        float rib = t * (7.0+4.0*seed) - 1.18*abs(z) + .16*z*z;
        float fade = 1.0 - smoothstep(.13,.65,fwidth(rib));
        float fold = sin(2.0 * PI * rib);
        float across = 1.0 - smoothstep(.17,.84,fwidth(z));
        bool forb = i.leaf.w > 2.25;
        float ridge = across * (1.0 - smoothstep(.015,.081+fwidth(z),abs(z)));
        float vein = fade * pow(saturate(.5 + .5*fold), 8.0) * (1.0-abs(z));
        float2 uv = float2(z*5.0,t*19.0)+seed*64.0;
        float fleck = weather(uv);
        float grain = weather(uv*4.8);
        float tint = .84 + .14*sin(3.0*t + seed*6.28 + .5*z) + .26*fleck + .16*grain;
        refl = lerp(refl,float3(.14,.085,.036), smoothstep(.35,.55,fleck+.27*grain)*seed);
        if (i.leaf.w > 1.5 && !forb)
        {
            float edge = .97 + fade*.033*fold + .13*fleck;
            float shape = (.018 + sin(PI*t) * (.48+.96*t)) * edge / max(.05,i.leaf.z);
            margin = saturate((shape - abs(z))/max(.001,fwidth(z)) + .5);
            z /= max(.15, shape);
        }
        float3 n = normalize(i.n);
        float3 side = normalize(cross(n,i.t));
        float slope = .24*grain + .30*fleck + .32*clamp(z*6.0,-1.0,1.0) + .16*sin(t*9.0+seed*8.0) + .10*fade*fold;
        n = normalize(n + side * (across*slope));
        if (forb)
        {
            // Smooth outline from its own width in metres; a keel along the midrib, a slightly
            // wavy blade and paired veins only where a pixel resolves them.
            float x = i.ext.x / max(i.ext.y, 1e-5);
            float px = fwidth(x);
            bool rosette = i.ext.z < .5;
            float outline = rosette
                ? max(.055, smoothstep(.24,.40,t) * pow(saturate((1.0-t)/.62), .52) * (1.0 + .05*sin(t*31.+seed*30.) + .03*sin(t*83.)))
                : pow(saturate(sin(PI*pow(t,.82))), .75);
            margin = strip_cover(x, outline, px);
            float fineness = 1.0 - smoothstep(.2, .8, px);
            float rel = x / max(outline, .05);
            float mid = fineness * (1.0 - smoothstep(.05, .11 + px, abs(x)));
            float veins = rosette ? fineness * (sin(2.0*PI*(9.0*t - 2.2*abs(x))) * .5) * (1.0 - mid) : 0.0;
            n = normalize(normalize(i.n) + side * (fineness * (.34*clamp(rel*3.0,-1.,1.) + .16*sin(9.0*t+seed*17.0))) + normalize(i.t) * (.10*veins + .12*sin(5.0*t + 3.0*rel + seed*9.0)));
            refl = lerp(refl, float3(.27,.19,.095), .75 * smoothstep(.55, 1.0, max(t, abs(rel)*.92) + .35*seed - .25) * seed);
            tint = 1.0 + .10*sin(3.0*t + seed*6.28) + .05*veins;
            ridge = mid; vein = 0.0; z = rel;
        }
        if (dot(n,v)<.0) n = -n;
        refl *= tint * (1.0 + .42*ridge + .28*vein - .18*across*saturate(z*z));
        float nl = dot(n,fr.sun.xyz);
        float nh = saturate(dot(n,normalize(v + fr.sun.xyz)));
        float wax = (.034 + .014*seed) * pow(nh, 14.0+14.0*seed);
        float face = smoothstep(.0,.28,abs(dot(n,v)));
        float3 through = refl * float3(.34,.52,.19);
        float3 sun = lerp(.5*(refl+through)*abs(nl),
                          (refl+wax)*max(nl,.0) + through*max(-nl,.0), face);
        dp = sun * fr.sun_w.rgb * lerp(.13,1.0,smoothstep(.08,.88,hf));
        // Thin foliage receives sky through the reverse face as well.
        // Integrate both projected hemispheres before shadowing the beam.
        float upper = .5 + .5*dot(n,fr.basis_u.xyz)*face;
        float3 transmitted = refl * float3(.48,.67,.31);
        float3 sky = lerp(transmitted, refl, upper);
        sky += .16 * lerp(refl, transmitted, upper);
        lit = dp + sky * fr.sky_w.rgb * lerp(.58,1.0,sqrt(hf));
    }
    else
    {
        float3 axis = normalize(i.t);
        lit = leaf_shade2(normalize(i.n), axis, v, refl, i.misc.y, tuft_vis_sun(hf), tuft_vis_sky(hf), i.misc.w > .5, dp);
    }
    float share = blade_finish(i, hf, lit, dp);
    // coverage: distance to the strip's geometric edge in pixels (z is +-1 there), box filter
    float z = i.misc.z;
    float dpx = (1.0 - abs(z)) / max(fwidth(z), 1e-5);
    float alpha = i.aa > 1.5 ? 1.0 : saturate(dpx + 0.5) * saturate(i.aa);
    float across_px = max(fwidth(i.ext.x), 1e-6);
    if (i.leaf.w > 2.25 && i.leaf.w < 3.5)
        alpha = saturate(i.aa) * (i.leaf.w > 2.75 ? strip_cover(i.ext.x, i.ext.y * (1. - .55*i.leaf.x), across_px) : 1.0);
    alpha *= margin;
    if (alpha < 1.0 / 255.0)
        discard;
    BladeTargets o;
    o.ldr = float4(lit, alpha);
    o.surf = float4(1.0, share, 0.0, alpha);
    o.motion = i.motion;
    return o;
}

// ------------------------------------------------------------------ grass.canopy

struct FsIn
{
    float4 pos : SV_Position;
};

[shader("vertex")]
FsIn fs_vs(uint vid : SV_VulkanVertexID)
{
    float2 p = float2(float((vid << 1) & 2u), float(vid & 2u));
    FsIn o;
    o.pos = float4(p * 2.0 - 1.0, 0.0, 1.0);
    return o;
}

// Planet-fixed value noise in the anchor plane, for ground albedo variation, faded by the
// pixel footprint (ADR 0010: octaves under 2 px are replaced by their mean).
float vnoise(float2 x, uint2 origin)
{
    float2 i = floor(x);
    float2 f = x - i;
    float2 u = f * f * (3.0 - 2.0 * f);
    int2 ii = int2(origin + uint2(int2(i)));
    float a = hashf(hash4(uint(ii.x), uint(ii.y), 17u, 1u).x);
    float b = hashf(hash4(uint(ii.x + 1), uint(ii.y), 17u, 1u).x);
    float c = hashf(hash4(uint(ii.x), uint(ii.y + 1), 17u, 1u).x);
    float d = hashf(hash4(uint(ii.x + 1), uint(ii.y + 1), 17u, 1u).x);
    return lerp(lerp(a, b, u.x), lerp(c, d, u.x), u.y) * 2.0 - 1.0;
}

#include "../../ground-litter/shaders/steppe_floor.slang"
#include "../../ground-litter/shaders/forest_floor.slang"

// Tufts standing round a ground point (anchor-local metres): x sun reaching it through their
// crowns, y open sky, z dead leaves and litter held round their feet.
float3 tuft_foot(float2 at, float3 sun_l)
{
    float2 g = at / EMERGENT_CELL_M + float(EMERGENT_N / 2u);
    if (any(g < 3.0) || any(g > float(EMERGENT_N) - 3.0)) return float3(.80, .86, .32);
    int2 c0 = int2(floor(g));
    float2 low = sun_l.xy / max(sun_l.z, .35); // long shadows end inside the searched cells
    float depth = 0.0, sky = 1.0, thatch = 0.0;
    [unroll] for (int k = 0; k < 25; ++k)
    {
        int2 c = c0 + int2(k % 5 - 2, k / 5 - 2);
        uint key = tufts_ro[uint(c.y) * EMERGENT_N + uint(c.x)];
        if (key != 0u)
        {
            float h = float(key >> 22u) * .002;
            float r = max(float((key >> 16u) & 63u) * .01, .02);
            float2 root = (float2(c) + float2(float((key >> 8u) & 255u), float(key & 255u)) / 256.0 - float(EMERGENT_N / 2u)) * EMERGENT_CELL_M;
            float2 d = root - at;
            float l = length(d);
            thatch = max(thatch, 1.0 - smoothstep(.2, 1.35, l / r));
            sky *= 1.0 - .45 * exp(-l * l / (.30 * r * r)) * saturate(h * 8.0);
            // The crown is a loose fan of blades, not a solid: a soft density about its middle,
            // seen along the sun ray at closest approach, broken into streaks by azimuth.
            float2 to_axis = d - low * clamp(dot(d, low) / max(dot(low, low), 1e-4), .12 * h, .8 * h);
            float q = dot(to_axis, to_axis) / (.40 * r * r);
            if (q < 12.0) // e^-12: no shade left
            {
                float az = atan2(d.y, d.x) * (32.0 / (2.0 * PI)) + float(key & 63u); // 32 streaks close the circle
                float ia = floor(az), fa = az - ia;
                uint i0 = uint(int(ia) + 64) & 31u, i1 = (i0 + 1u) & 31u;
                float streak = lerp(hashf(hash4(i0, key, 1u, 2u).x), hashf(hash4(i1, key, 1u, 2u).x), fa * fa * (3.0 - 2.0 * fa));
                depth += exp(-q) * (.35 + 1.1 * streak) * saturate(h * 6.0);
            }
        }
    }
    return float3(lerp(.24, 1.0, exp(-.9 * depth)), max(sky, .42), thatch);
}

// leaf_shade2 averaged over 16 leaf azimuths at one lean, each weighted by its projected area
// toward the eye, without the pigment: sun = (reflected, transmitted, gloss), sky = (reflected,
// transmitted). Every vector is reduced to its products with the eye, the sun and up, once.
struct LeafMean { float3 sun; float2 sky; };
LeafMean leaf_mean(float3 gn, float3 v, float3 L, float3 up, float3 ea, float3 no, float lean, bool stems)
{
    float cl = cos(lean), sl = sin(lean);
    float3x3 e = float3x3(v, L, up); // rows: products with the eye, the sun, up
    float3 g = mul(e, gn), x = mul(e, ea), y = mul(e, no);
    // leaf axis = cl gn + sl dir, dir = ea c + no s; its side = no c - ea s (level);
    // cross(axis, side) = cl (c cross(gn, no) - s cross(gn, ea)) + sl up
    float3 a = mul(e, cross(gn, no)), b = mul(e, cross(gn, ea)), u = mul(e, up);
    float2 gd = float2(dot(gn, ea), dot(gn, no));
    float lv = dot(L, v);
    float3 h = normalize(v + L);
    float3 hc = float3(dot(cross(gn, no), h), dot(cross(gn, ea), h), dot(up, h));
    float F = 0.04 + 0.96 * pow(1.0 - max(dot(v, h), 0.0), 5.0);
    LeafMean o;
    o.sun = float3(0.0);
    o.sky = float2(0.0);
    float sum = 0.0;
    float2 turn = float2(.98078528, .19509032); // pi / 16, then steps of pi / 8
    for (uint k = 0u; k < 16u; k++)
    {
        float c = turn.x, s = turn.y;
        turn = float2(c * .92387953 - s * .38268343, c * .38268343 + s * .92387953);
        float w;
        if (stems && (k & 1u) == 1u)
        {
            float3 t = cl * g + sl * (c * x + s * y);
            float across = cl * cl + sl * sl + 2.0 * cl * sl * (gd.x * c + gd.y * s); // squared length of the axis
            float sv = sqrt(max(1.0 - t.x * t.x, 0.0)), sL = sqrt(max(1.0 - t.y * t.y, 0.0));
            // the parts of eye and sun across the axis (the axis is a unit vector only on level ground)
            float lp = sqrt(max(1.0 - t.y * t.y * (2.0 - across), 0.0)), vp = sqrt(max(1.0 - t.x * t.x * (2.0 - across), 0.0));
            float2 lam = cyl_lambert(clamp((lv - t.x * t.y * (2.0 - across)) / max(lp * vp, 1e-6), -1.0, 1.0));
            w = sv;
            o.sun.xy += w * sL * float2(lam.x, 0.3 * lam.y);
            o.sky += w * float2(0.55 + 0.15 * abs(t.z), 0.1);
        }
        else
        {
            float3 n = cl * (c * a - s * b) + sl * u;
            float gs = gd.y * c - gd.x * s; // gn . side
            float inv = rsqrt(max(cl * cl + sl * sl + 2.0 * cl * sl * (gd.x * c + gd.y * s) - cl * cl * gs * gs, 1e-8));
            if (n.x < 0.0) inv = -inv; // the side toward the eye
            n *= inv;
            w = n.x;
            float face = smoothstep(.0, .28, n.x);
            float lit = abs(n.y), both = .5 * (1.0 - face);
            o.sun.xy += w * lit * (both + face * (n.y > 0.0 ? float2(1.0, 0.0) : float2(0.0, 1.0)));
            if (n.y > 0.0) // cuticle_spec, its half vector shared by all leaves
            {
                float nh = max((cl * (c * hc.x - s * hc.y) + sl * hc.z) * inv, 0.0), nv = max(n.x, 1e-3), nl = n.y;
                float a2 = 0.35 * 0.35, dd = nh * nh * (a2 - 1.0) + 1.0, q = 0.35 * 0.5;
                o.sun.z += w * face * a2 / (dd * dd) * nl * F / (4.0 * (nv * (1.0 - q) + q) * (nl * (1.0 - q) + q));
            }
            float nu = n.z * face;
            o.sky += w * float2(0.6 + 0.4 * nu, 0.3 * (1.0 - nu));
        }
        sum += w;
    }
    o.sun /= max(sum, 1e-4);
    o.sky /= max(sum, 1e-4);
    return o;
}

// leaf_shade2's light on that mean leaf (same light, gain and units).
float3 mean_leaf_shade(LeafMean lm, float3 R, float T, float vis_sun, float vis_sky, out float3 direct_part)
{
    float3 Tc = R * T * LEAF_TINT;
    float3 gain = lerp(foliage_gain(R + Tc, float3(0.20, 0.16, 0.11), tuft_h), 1.0, 0.5 * tuft_near);
    direct_part = fr.sun_w.rgb * vis_sun * (R * lm.sun.x + Tc * lm.sun.y + lm.sun.z) * gain;
    return direct_part + fr.sky_w.rgb * vis_sky * (R * lm.sky.x + Tc * lm.sky.y) * gain;
}

float4 canopy_main(FsIn i, out float share)
{
    share = 0.0;
    int2 px = int2(i.pos.xy);
    float depth = depth_tex.Load(int3(px, 0));
    if (depth <= 0.0)
        return float4(0.0, 0.0, 0.0, 0.0); // sky: blended out (alpha 0 keeps the destination)
    if (trees_surface.Load(int3(px, 0)).a >= 1.0) // the resolve shows the tree, not the ground's colour
        return float4(0.0, 0.0, 0.0, 0.0);
    uint2 size;
    depth_tex.GetDimensions(size.x, size.y);
    float2 ndc = float2((float(px.x) + 0.5) / float(size.x) * 2.0 - 1.0, 1.0 - (float(px.y) + 0.5) / float(size.y) * 2.0);
    float4 wp = mul(fr.inv_view_proj, float4(ndc, depth, 1.0));
    float3 p = wp.xyz / wp.w;           // camera-relative ECEF
    float3 loc = to_local(p - fr.anchor_rel.xyz); // anchor basis
    float3 rel_l = loc - fr.cam_local.xyz;
    float d = length(rel_l);
    float dh = length(rel_l.xy);
    if (d >= 8500.0) // fully faded below: same output, none of the work (ADR 0111)
        return float4(0.0, 0.0, 0.0, 0.0);

    // ecology shares: near window if inside, else far window (bilinear, continuous)
    float montane = 0.;
    float4 sh = float4(0.0, 0.0, 0.0, 0.0);
    {
        // local metres -> finest units (the lattice axes are not east and north)
        float2 f = float2(dot(fr.l2f.xy, loc.xy), dot(fr.l2f.zw, loc.xy));
        float2 tn = (f - float2(fr.eco.zw)) / float(1 << fr.eco.y);
        float2 tf = (f - float2(fr.eco_far.zw)) / float(1 << fr.eco_far.y);
        float nsz = float(fr.eco.x);
        float fsz = float(fr.eco_far.x);
        float2 uvn = tn / nsz * float2(1., .5);
        float2 uvf = tf / fsz * float2(1., .5);
        float4 sn = eco_near.SampleLevel(lin, uvn, 0.);
        float4 sf = eco_far.SampleLevel(lin, uvf, 0.);
        float mn = eco_near.SampleLevel(lin, uvn + float2(0.,.5), 0.).x;
        float mf = eco_far.SampleLevel(lin, uvf + float2(0.,.5), 0.).x;
        bool in_near = all(tn > 1.0) && all(tn < nsz - 1.0);
        bool in_far = all(tf > 1.0) && all(tf < fsz - 1.0);
        float nb = in_near ? saturate(min(min(tn.x, tn.y), min(nsz - tn.x, nsz - tn.y)) / 16.0) : 0.0;
        montane = in_far ? lerp(mf, mn, nb) : mn * nb;
        sh = in_far ? lerp(sf, sn, nb) : sn * nb;
    }
    float grass_share = sh.x + sh.y + sh.z + sh.w + montane;
    // Bare ground still has a direct share: layers after this one (flowers' far drifts) blend
    // theirs over it, and over 0 they kept the sun in shade.
    const float3 luma = float3(0.2126, 0.7152, 0.0722);
    float s = dot(fr.sun_w.rgb, luma) * max(dot(fr.basis_u.xyz, normalize(fr.sun.xyz)), 0.0);
    float bare = s / max(s + dot(fr.sky_w.rgb, luma), 1e-9);
    if (grass_share < 1.0 / 255.0)
    {
        share = bare;
        return float4(0.0, 0.0, 0.0, 0.0);
    }
    // The broad ecology window alone stretches the ground colour over a cliff. Match roots
    // locally, fading before the grid edge. Measure the fade from the camera rather than its
    // snapped anchor. Leave one full 16-texel anchor shift as guard space.
    float support = 1.0;
    float bank = 0.0;
    {
        float2 offset = abs(float2(dot(fr.l2f.xy, rel_l.xy), dot(fr.l2f.zw, rel_l.xy)));
        float extent = max(offset.x, offset.y) / float(fr.grid.y);
        float local = 1. - smoothstep(.30, .43, extent / float(fr.grid.x));
        if (local > 0.0 || d < 58.0)
        {
            float2 mask = grid_wet(dot(fr.l2f.xy, loc.xy), dot(fr.l2f.zw, loc.xy));
            support = 1. - smoothstep(.08, .64, mask.x) * local;
            bank = mask.y * (1.0 - smoothstep(38.0, 58.0, d));
        }
    }
    if (support <= 0.0) // water, channels, cliffs: alpha 0 (last line)
    {
        share = bare;
        return float4(0.0, 0.0, 0.0, 0.0);
    }
    float b = explicit_weight(dh);
    // Inside the blades' full range nothing below draws residual clumps or shrubs, only ground.
    bool stand = b < 1.0 || dh > 15.0;

    // Ground normal: terrain's own smooth normals (height_at_key at level 20, 35 m texels,
    // an 18 km window), bilinear. Depth-derivative normals (v2-v6) showed the terrain mesh's
    // facets. Outside the window: local up, and the canopy fades out (below).
    float3 up = fr.basis_u.xyz;
    float3 gn = up;
    float nw = 0.0;
    float wet = 0.0;
    {
        float2 f = float2(dot(fr.l2f.xy, loc.xy), dot(fr.l2f.zw, loc.xy));
        float2 tq = (f - float2(fr.norm.zw)) / float(1 << fr.norm.y);
        float nsz = float(fr.norm.x);
        if (all(tq > 1.0) && all(tq < nsz - 1.0))
        {
            float3 ne = norm_tex.SampleLevel(lin, tq / nsz, 0.0).xyz;
            float3 nl = normalize(to_ecef(ne) + up * 1e-4);
            nw = saturate(min(min(tq.x, tq.y), min(nsz - tq.x, nsz - tq.y)) / 24.0);
            gn = normalize(lerp(up, nl, nw));
            // Wetness from the lidar microtopography (v13): concave ground (normals turning
            // inward, divergence < 0 over +-1 texel, 70 m) collects water: swales and
            // channels. Lattice axes are not east/north, but divergence is axis-span enough
            // for a wetness proxy.
            float ex1 = norm_tex.SampleLevel(lin, (tq + float2(1.0, 0.0)) / nsz, 0.0).x;
            float ex0 = norm_tex.SampleLevel(lin, (tq - float2(1.0, 0.0)) / nsz, 0.0).x;
            float ny1 = norm_tex.SampleLevel(lin, (tq + float2(0.0, 1.0)) / nsz, 0.0).y;
            float ny0 = norm_tex.SampleLevel(lin, (tq - float2(0.0, 1.0)) / nsz, 0.0).y;
            float div = 0.5 * ((ex1 - ex0) + (ny1 - ny0));
            wet = nw * saturate(-div * 15.0);
        }
    }
    if (nw <= 0.0) // outside the normal window the canopy's alpha is 0 (last line)
        return float4(0.0, 0.0, 0.0, 0.0);
    float3 vdir = normalize(p);
    float3 v = -vdir;
    float mu_v = max(dot(v, gn), 0.02);    // cos view zenith over the local ground
    float tan_v = sqrt(max(1.0 - mu_v * mu_v, 0.0)) / mu_v;
    float3 L = normalize(fr.sun.xyz);

    // Mean shade of the visible clump surface: leaf_shade (the blades' own function)
    // averaged over leaf azimuths and the profile's lean, at the heights a view at this
    // zenith sees (grazing views see the upper part of the tufts).
    float hv = lerp(0.45, 0.75, saturate(tan_v / 4.0));
    tuft_h = hv;
    float3 ea = fr.basis_e.xyz, no = fr.basis_n.xyz;

    // Clump-scale patchiness of the residual canopy: the placement's own patch field (same
    // integer hashes, float bilinear), prefiltered by footprint so far pixels keep the mean.
    float patch = 0.0;
    float cure_bias = 0.0;
    float shrub_f = 0.0;
    float growth = 0.0;
    {
        // Anisotropic footprint (v13): a pixel at a grazing view covers foot across the view
        // and foot / sin(elevation) along it. Four taps spread along the view direction over
        // that length, each with octaves kept down to max(across, along / 4): the far field
        // keeps its patches as the streaks a camera sees instead of one flat colour, and
        // nothing finer than the taps resolve survives (no shimmer).
        float2 fl = float2(dot(fr.l2f.xy, loc.xy), dot(fr.l2f.zw, loc.xy));
        float ul = length(fr.l2f.xy);                     // finest units per metre
        float foot_m = d / fr.anchor_rel.w;               // across, metres per px
        float sin_e = max(abs(dot(v, gn)), 0.02);
        float along_m = foot_m / sin_e;
        float2 vd = normalize(rel_l.xy + float2(1e-6, 0.0));
        float2 vdu = float2(dot(fr.l2f.xy, vd), dot(fr.l2f.zw, vd)); // view direction, units per metre
        float foot_u = max(max(foot_m, along_m * 0.25) * ul, 1e-3);
        float2 along = vdu * along_m;
        float along_u = along_m * ul;
        float pd = 127.5, pc = 127.5, ps = 127.5;
        if (stand)
        {
            pd = patch_f(fl, along, along_u, foot_u, 0x7a11u);
            pc = patch_f(fl, along, along_u, foot_u, 0x3c5eu);
            ps = patch_f(fl, along, along_u, foot_u, 0x5b77u);
            // Same clump height field, averaged over the grazing footprint.
            float gk = 1.0 - smoothstep(256.,512.,foot_u);
            if (gk > 0.0) growth = gk * (fnoise_along(fl, along, 4u, 10u, 0x713bu) - 127.5);
            pc = clamp(pc - .75 * growth, 0.,255.);
        }
        patch = (13.0 + pd * 486.0 / 255.0) / 256.0 - 1.0; // density factor minus 1, mean 0
        // cured vs green patches: the blades' per-clump bias (placement), linear in the share
        // Match blade height and curing across the handoff to canopy.
        cure_bias = (max(pc - 125.0 * bank, 0.0) / 255.0 - 0.5) * PATCH_CURE;
        // swales: greener and denser (canopy only; see README)
        cure_bias -= 0.45 * wet;
        patch += 0.3 * wet;
        // shrub cover factor: strongly patchy (lognormal-like, mean about 1)
        shrub_f = exp(3.0 * (ps / 255.0 - 0.5) * 2.0) * 0.83 * (1.0 - wet);
    }
    // Mutual shadowing of the visible tops by density (v13): at grazing views the cover
    // saturates and density patches would vanish; denser stands shade more of what is seen
    // (mean about 1 over the patch field), so the far field keeps the clump pattern.
    // Unresolved tussocks. Vary both projected area and light intercepted
    // by the tops. Average each band out before it drops below two pixels.
    float2 gp = float2(dot(fr.l2f.xy, loc.xy), dot(fr.l2f.zw, loc.xy));
    uint2 origin = fr.cell0.yz * 64u;
    float footprint = d / fr.anchor_rel.w * length(fr.l2f.xy) / max(.25,mu_v);
    float tuft = 0.0;
    for (uint j = 0u; j < 3u; ++j)
    {
        uint shift = 9u - 2u * j;
        float span = float(1u << shift);
        float2 x = (gp + float2(origin & ((1u << shift) - 1u))) / span;
        float keep = 1.0 - smoothstep(.25,.50,footprint/span);
        if (stand && keep > 0.0) tuft += vnoise(x,origin >> shift) * keep;
    }
    float delay = green_delay(fr.debug.w + loc.z);
    float shade_sun = exp(-0.35 * patch) * clamp(1.0 + lerp(.22, .54, smoothstep(FAR_R0, FAR_R1, d)) * tuft, .22, 1.78);
    // Blades shade each other in the traced shadows; past them the canopy stands alone and was
    // lit as if every blade saw the sun, a pale strip under a low sun. Same loss, by sun height.
    shade_sun *= lerp(lerp(.60, .84, smoothstep(.15, .75, dot(fr.sun.xyz, up))), 1.0,
                      max(explicit_weight(d), smoothstep(300.0, 900.0, d))); // far slopes were balanced without it
    // Passing gusts, as on the blades; gone where a wave spans only a few pixels.
    float calm = fr.wind_field[8].z;
    float span = d / fr.anchor_rel.w / max(.02, mu_v);
    if (calm > .01 && b < 1.0 && span < 25.0) // shade_sun lights the residual clumps only
    {
        float wave = honami(wind_velocity(fr.wind_field, p, 0u, .12), calm * wind_exposure(fr.wind_field, p));
        shade_sun *= lerp(wave, 1., smoothstep(6., 25., span));
    }
    float3 ground = float3(0.0, 0.0, 0.0);
    float cover = 0.0;
    float tau = 0.0; // optical depth of the grass along the view ray
    float3 canopy_lit = float3(0.0, 0.0, 0.0);
    float3 canopy_sun = float3(0.0, 0.0, 0.0); // the direct part of canopy_lit
    for (uint q = 0u; q < NUM_PROFILES; q++)
    {
        float wq = (q == 4u ? montane : sh[min(q,3u)]) / grass_share;
        if (wq > 0.)
        {
            Profile P = profiles[q];
            // Boolean model: residual clumps (1 - b) of density lambda, projected area of a
            // cylinder (radius r, height h) at view zenith theta: pi r^2 + 2 r h tan per unit
            // ground, times the fill factor; coverage of the ground pixel = 1 - exp(-lambda A).
            float lam = grass_share * P.ground.w * (1.0 - b) * (1.0 + patch) * max(.08, 1.0 + .64 * tuft);
            float size_scale = (1.0 - 0.69 * bank) * (1.0 + growth * (.72 / 128.));
            float r = P.geom.x * size_scale, hh = P.geom.y * size_scale;
            // Fill matches the blades at the handoff. Far slopes keep the old closed cover: with the
            // sparse fill the reddish terrain albedo showed through on Olympus (b7, 2026-12-24).
            float A = (PI * r * r + 2.0 * r * hh * tan_v) * lerp(P.canopy.w, 0.5, smoothstep(150.0, 600.0, d));
            float cq = 1.0 - exp(-lam * A);
            float3 m = float3(0.0, 0.0, 0.0);
            // Include the greener culms in the residual mean. Retain a
            // pigment floor in wet profiles that were already green.
            // Strong drifts belong to the bench. Far mountain slopes keep the calmer patches: at
            // full strength they turned rust red on Olympus (b10, 2026-12-24).
            float calm = q == 0u ? smoothstep(300.0, 900.0, d) : q == 4u ? 1.0 : smoothstep(150.0, 600.0, d);
            float cb = cure_bias * lerp(1.0, .67, calm) * (1.0 - .9 * P.cure.w);
            float3 rho = max(P.canopy.rgb + P.cure.rgb * cb, 0.) * lerp(drift_tint(cb), float3(1.0), calm);
            rho = lerp(rho, max(rho - .65*P.cure.rgb, float3(.071,.111,.052)),delay);
            float lean = P.geom.w;
            // Weighted by each element's projected area toward the eye (|n.v| for flat leaves,
            // the cylinder's silhouette width for round ones), so a leaf turning edge-on fades
            // out continuously. v1-v9 flipped flat leaves to face the eye at equal weight: with
            // 8 azimuths the front/back switch drew straight seams on the ground (100 m view).
            float3 ms = float3(0.0);
            if (cq > 0.0) // else no residual clumps here (inside the blades' full range): the mean leaf is unused
            {
                LeafMean lm = leaf_mean(gn, v, L, up, ea, no, lean, P.t24.y != 0u);
                m = mean_leaf_shade(lm, rho * CANOPY_CAL, P.geom.z, tuft_vis_sun(hv) * shade_sun, tuft_vis_sky(hv), ms);
            }
            canopy_lit += wq * cq * m;
            canopy_sun += wq * cq * ms;
            cover += wq * cq;
            tau += wq * lam * A;
            ground += wq * P.ground.rgb;
        }
    }
    // Shrubs (v13, sagebrush and other steppe shrubs; the shrubs layer will draw them as
    // geometry): a second Boolean layer with its own cover per profile, beyond the blade
    // range only (residual weight 1 - b), competing with the grass for the view ray by
    // projected area, and casting shadows on the grass and ground it does not hide.
    float sc = 0.0;
    for (uint q2 = 0u; q2 < NUM_PROFILES; q2++)
        sc += (q2 == 4u ? montane : sh[min(q2,3u)]) / grass_share * SHRUB_COVER[q2];
    // Sparse twig crowns give way to the same steppe mix at distance.
    float far = smoothstep(fr.lod.y, 4.0 * fr.lod.y, dh);
    float near = .20 * (sh.x * SHRUB_COVER[0] + sh.w * SHRUB_COVER[3]) / grass_share;
    float cs = grass_share * min(lerp(near * smoothstep(15.,36.,dh),sc,far) * shrub_f, 0.6);
    float rs = 0.4, hs = 0.7;
    float lam_s = -log(1.0 - cs) / (PI * rs * rs);
    float As = lam_s * (PI * rs * rs + 2.0 * rs * hs * tan_v);
    float Ag = tau; // not -log(1 - cover): its clamp gave shrubs half of every grazing ray
    float hit = 1.0 - exp(-(As + Ag));
    float fs = As / max(As + Ag, 1e-6) * hit;  // view hits a shrub
    float fg = Ag / max(As + Ag, 1e-6) * hit;  // view hits grass
    float f0 = 1.0 - hit;                       // view hits the ground
    float3 ground_sun = float3(0.0), ground_lit = float3(0.0);
    if (f0 * grass_share > 1.0 / 1024.0) // most far rays end in the grass
    {
        // interspace ground: soil, crust and litter, planet-fixed variation prefiltered by footprint
        float foot = d / fr.anchor_rel.w; // metres per pixel
        // Octaves under 2 px fade to their mean (ADR 0010), so the far ground keeps the near
        // ground's mean: crust and litter enter as (fraction - mean) times the fade, plus the mean.
        float nv = 0.0;
        float amp = 0.5;
        for (uint o = 0u; o < 6u; o++) // 19 m down to 0.6 m; finer relief is steppe_floor's
        {
            uint shift = 13u - o;
            float span = float(1u << shift);
            float keep = saturate((span / length(fr.l2f.xy) / foot - 2.0) / 2.0);
            float2 x = (gp + float2(origin & ((1u << shift) - 1u))) / span + float2(float(o) * 17.3, float(o) * 9.1);
            if (keep > 0.0) nv += amp * keep * vnoise(x, origin >> shift);
            amp *= 0.8;
        }
        const float3 foot_mean = float3(.80, .86, .32);
        float3 foot_light = foot_mean;
        float3 sun_l = to_local(L);
        if (d < 26.0 && fr.snow.x <= 0.0)
        {
            // Seen flat, each round shade shrinks to a level dark dash like a ripple on water, while
            // real tufts hide their own feet: keep less of it at grazing views.
            float seen = (1.0 - smoothstep(7.0, 20.0, d)) * lerp(.3, 1.0, smoothstep(.10, .45, mu_v));
            float3 near_foot = tuft_foot(loc.xy, sun_l);
            foot_light = lerp(foot_mean, near_foot, float3(seen, seen, 1.0 - smoothstep(9.0, 26.0, d)));
        }
        float per_m = length(fr.l2f.xy);
        float2 low2 = float2(dot(fr.l2f.xy, sun_l.xy), dot(fr.l2f.zw, sun_l.xy)) / (per_m * max(sun_l.z, .3));
        // Average across and along the footprint: thin things vanish at grazing views first.
        float fu = max(foot * per_m * lerp(1.0, rsqrt(mu_v), .8), .05);
        float wood = montane / grass_share;
        SteppeFloor fl0;
        fl0.rho = float3(0.0);
        fl0.slope = float2(0.0);
        fl0.open = 1.0;
        if (wood < 1.0) fl0 = steppe_floor(gp, origin, fu, ground, foot_light.z, low2);
        if (wood > 0.0)
        {
            SteppeFloor fl1 = forest_floor(gp, origin, fu);
            fl0.rho = lerp(fl0.rho, fl1.rho, wood);
            fl0.slope = lerp(fl0.slope, fl1.slope, wood);
            fl0.open = lerp(fl0.open, fl1.open, wood);
        }
        float3 gcol = fl0.rho * (1.0 + 0.16 * nv);
        // slope is per finest-unit axis; the lattice axes are not east and north
        float2 sl = float2(dot(float2(fr.l2f.x, fr.l2f.z), fl0.slope), dot(float2(fr.l2f.y, fr.l2f.w), fl0.slope)) / per_m;
        gn = normalize(gn - (ea * sl.x + no * sl.y));
        ground_sun = gcol * fr.sun_w.rgb * (max(dot(gn, L), 0.0) * foot_light.x * fl0.open);
        ground_lit = ground_sun + gcol * (fr.sky_w.rgb * ((0.6 + 0.4 * dot(gn, up)) * foot_light.y * lerp(1.0, fl0.open, .55)));
    }
    float3 c;
    float opacity;
    {
        float mu_s = max(dot(gn, L), 0.05);
        // shadow of shrubs on what is seen (0.6: shadows behind shrubs are partly hidden)
        float S = 0.6 * (1.0 - exp(-lam_s * (PI * rs * rs + 2.0 * rs * hs * sqrt(max(1.0 - mu_s * mu_s, 0.0)) / mu_s)));
        float3 skyk = fr.sky_w.rgb * 0.8;
        float3 sunk = fr.sun_w.rgb * mu_s;
        float ksky = dot(skyk, float3(0.2126, 0.7152, 0.0722)) / max(dot(skyk + sunk, float3(0.2126, 0.7152, 0.0722)), 1e-6);
        float sh_dark = 1.0 - S * (1.0 - ksky);
        float3 grass_col = canopy_lit / max(cover, 1e-4);
        // crown: grey-green (Artemisia tridentata, about 0.07 / 0.11 / 0.10 at 450 / 550 /
        // 650 nm), half its visible crown sunlit on average, self-shaded sky
        float3 shrub_col = SHRUB_REFL * (fr.sun_w.rgb * 0.45 * max(dot(up, L), 0.0) + fr.sky_w.rgb * 0.55);
        // Placement samples ecology per tuft. Apply that probability to
        // density before projection. Only uncovered soil mixes by land share.
        opacity = hit + f0 * grass_share;
        c = ((f0 * grass_share * ground_lit + fg * grass_col) * sh_dark + fs * shrub_col) / max(opacity,1e-5);
        // Shrub shadows (S) hide the sun only.
        float3 direct = (f0 * grass_share * ground_sun + fg * canopy_sun / max(cover, 1e-4)) * (1.0 - S)
                      + fs * SHRUB_REFL * fr.sun_w.rgb * 0.45 * max(dot(up, L), 0.0);
        share = saturate(dot(direct, float3(0.2126, 0.7152, 0.0722)) / max(dot(c, float3(0.2126, 0.7152, 0.0722)) * opacity, 1e-6));
    }
    // debug views (STW_GRASS_DEBUG=N): 1 profiles, 2 grass share, 3 cover, 4 normal (ENU),
    // 5 interspace ground only, 6 canopy only
    float dm = fr.debug.x;
    if (dm > 1.5)
    {
        float3 o = dm < 2.5 ? float3(grass_share, grass_share, grass_share)
                 : dm < 3.5 ? float3(cover, cover, cover)
                 : dm < 4.5 ? to_local(gn) * 0.5 + 0.5
                 : dm < 5.5 ? ground_lit : canopy_lit;
        return float4(o, 1.0);
    }
    if (fr.debug.x > 0.5)
        c = (montane * float3(.12,.5,.42) + sh.x * float3(0.6, 0.6, 0.2) + sh.y * float3(0.1, 0.6, 0.2) + sh.z * float3(0.7, 0.7, 0.7) + sh.w * float3(0.6, 0.3, 0.1)) / grass_share;
    // Fade out by distance 6.5 to 8.5 km (inside the normal window): beyond, terrain's own
    // colour remains (v1-v6 lit everything with a level normal and flattened the Wasatch).
    float fade = (1.0 - smoothstep(6500.0, 8500.0, d)) * nw;
    // ADR 0104: past the tufts, slopes keep terrain's slope cover (the same weight, slope_weight in
    // slope_cover.slang); this canopy is one pigment per community and painted them flat.
    fade *= 1.0 - smoothstep(0.010, 0.030, 1.0 - dot(gn, up)) * smoothstep(70.0, 200.0, d);
    return float4(c, opacity * fade * support);
}

[shader("fragment")]
GrassTargets canopy_fs(FsIn i)
{
    GrassTargets o;
    float share;
    o.ldr = canopy_main(i, share);
    o.surf = float4(0.0, 0.0, share, o.ldr.a);
    return o;
}
