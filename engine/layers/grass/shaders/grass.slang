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
    float4 head;      // rgb: seed head / culm reflectance; w: culm share of blades
    float4 shape;     // (leaf length m, culm length m, blade width m, basal radius m)
    float4 lean;      // (lean min rad, lean max rad, tip droop factor, crown radius m)
    uint4 count;      // (leaves per clump, culms per clump, 0, 0)
};

struct Profile
{
    uint4 cum;        // cumulative species weights in 1/65536 for 4 slots (x..w)
    uint4 ids;        // species ids of the 4 slots
    uint4 t24;        // survival threshold (24-bit) of the profile, 0, 0, 0
    float4 ground;    // rgb: interspace ground reflectance; w: clump density per m^2
    float4 canopy;    // rgb: mean visible clump reflectance; w: clump fill (porosity factor)
    float4 geom;      // (mean crown radius m, mean height m, mean transmittance, 0)
    float4 cure;      // rgb: d(canopy reflectance) / d(cured share of leaves); w: 0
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
[[vk::binding(10, 0)]] Texture2D<float> depth_tex;
// grass.emergent (ADR 0038 amendment 1): EMERGENT_N^2 cells of EMERGENT_CELL_M in anchor-local
// (east, north) metres, centred on the anchor; per cell the tallest emergent tuft packed as
// (height above the snow, 2 mm) << 22 | (crown radius, 1 cm) << 16 | (offset x, 1/256 cell) << 8
// | offset y. Zero: none. Written under snow only (src/lib.rs EMERGENT_N, EMERGENT_CELL_M).
[[vk::binding(14, 0)]] Texture2D<float4> snow_bed;
[[vk::binding(13, 0)]] RWStructuredBuffer<uint> emergent;
static const uint EMERGENT_N = 384u;
static const float EMERGENT_CELL_M = 0.25;

static const uint CAPACITY = 262144u;
// Blades and segments per bucket (bucket 0 nearest).
static const uint BUCKET_BLADES[4] = { 128u, 64u, 16u, 6u };
static const uint BUCKET_SEGS[4] = { 6u, 4u, 2u, 1u };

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

// Explicit weight b(d): 1 inside R0, 0 beyond R1.
// Canopy reflectance calibration (v13, rule 4): the residual canopy rendered 9 to 11% darker
// and bluer than the explicit blades at the 60-90 m handoff (south and stand views:
// blades (112,103,53) and (101,93,53) vs canopy (101,94,55) and (93,85,57)); the visible
// mix at grazing views has more seed heads and sunlit tops than the area-weighted mean.
static const float3 CANOPY_CAL = float3(1.10, 1.095, 0.945);

// Shrub cover per grass profile (v13; LANDFIRE BpS shrub cover classes: big sagebrush
// steppe 10-25 %, saline flats with greasewood and shadscale, wet bottoms little) and the
// crown reflectance (linear Rec.709, sagebrush canopy spectra shape).
static const float SHRUB_COVER[5] = { 0.15, 0.03, 0.10, 0.20, 0.03 };
static const float3 SHRUB_REFL = float3(0.10, 0.11, 0.075);

// Footprint prefilter (v12): minimum element width in pixels, and for tapered tips.
static const float WMIN_PX = 0.75;
static const float WMIN_TIP_PX = 0.75;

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
float fnoise(int2 ci, float2 fr2, uint shift, uint salt)
{
    // ci: absolute finest units (wrapping u32 as int), fr2: sub-unit fraction
    uint2 u = uint2(ci);
    uint2 c = u >> shift;
    float2 t = (float2(u & ((1u << shift) - 1u)) + fr2) / float(1u << shift);
    float a = float(hash4(c.x, c.y, salt, 0x51edu).x & 0xffu);
    float b = float(hash4(c.x + 1u, c.y, salt, 0x51edu).x & 0xffu);
    float d = float(hash4(c.x, c.y + 1u, salt, 0x51edu).x & 0xffu);
    float e = float(hash4(c.x + 1u, c.y + 1u, salt, 0x51edu).x & 0xffu);
    return lerp(lerp(a, b, t.x), lerp(d, e, t.x), t.y);
}
float patch_f(float2 f, float foot_units, uint salt)
{
    int2 fi = int2(floor(f));
    float2 fr2 = f - float2(fi);
    int2 absu = int2(fr.cell0.yz) * 64 + fi;
    float k17 = saturate((131072.0 / foot_units - 2.0) / 2.0);
    float k15 = saturate((32768.0 / foot_units - 2.0) / 2.0);
    float k13 = saturate((8192.0 / foot_units - 2.0) / 2.0);
    float k11 = saturate((2048.0 / foot_units - 2.0) / 2.0);
    float n17 = lerp(127.5, fnoise(absu, fr2, 17u, salt + 2u), k17);
    float n15 = lerp(127.5, fnoise(absu, fr2, 15u, salt + 3u), k15);
    float n13 = lerp(127.5, fnoise(absu, fr2, 13u, salt), k13);
    float n11 = lerp(127.5, fnoise(absu, fr2, 11u, salt + 1u), k11);
    return (2.0 * n17 + 2.0 * n15 + 2.0 * n13 + n11) / 7.0;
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
        bool forest = gap && (fallen || (s.x >> 24u) < min(191u, 5u * (max(pd,104u) - 104u)));
        // Shrub-steppe crowns in openings. Profile, root and patch are
        // selected on the same integer grid as their distant coverage.
        bool sage = false;
        if (!alive && idx == 0u && (prof == 0u || prof == 3u) && water.x < .5 && length(dc) < 43.)
        {
            uint ps = patch8(absu, 0x5b77u);
            uint chance = (ps * ps * (prof == 0u ? 14u : 18u)) >> 10u;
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
            if (sage) hs = 1.10 + hashf(a.z) * 1.57;
            else if (forest) hs *= wood * (.42 + .79 * hashf(a.y));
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
            alive = alive && !(fr.snow.x > 0.0 && (sage ? .47 : S.shape.x) * hs < SNOW_EMERGE * fr.snow.x);
            // The tallest emergent tuft per grid cell, for snow-ice's mounds and drift tails
            // (atomic max of a packed key: deterministic whatever the thread order).
            // The grid holds every emergent tuft near the anchor whatever the camera distance, so
            // it depends on the anchor only (snow-ice bakes its drift map once per anchor) and
            // snow-ice fades the drifts with the same distance weight as the drawn tufts.
            if (rooted && fr.snow.x > 0.0 && S.shape.x * hs >= SNOW_EMERGE * fr.snow.x)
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
            float reach = sage ? .78 * hs : fallen ? length(span) + .4 : forest ? .74 * hs : (max(S.shape.x, S.shape.y) * hs + S.lean.w);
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
                uint bucket = dist < 6.0 ? 0u : (dist < 20.0 ? 1u : (dist < 60.0 ? 2u : 3u));
                uint nl = S.count.x;
                uint nc = S.count.y;
                float fl = float(nl) * saturate(S.shape.z * ppm / WMIN_PX);
                float fcn = float(nc) * saturate(max(S.shape.z * 0.45, 0.0012) * ppm / WMIN_PX);
                float capf = float(BUCKET_BLADES[bucket]);
                if (fr.debug.y < .5)
                {
                    // Reach the next draw budget before switching topology.
                    if (bucket == 0u) capf = lerp(capf,64.,smoothstep(3.,6.,dist));
                    if (bucket == 1u) capf = lerp(capf,16.,smoothstep(12.,20.,dist));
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
                    dl_n = d < 14. ? 126u : 56u;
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

[shader("compute")]
[numthreads(4, 1, 1)]
void reset_cs(uint3 tid : SV_DispatchThreadID)
{
    uint b = tid.x;
    if (b < BUCKETS)
    {
        args[b * 4u + 0u] = BUCKET_BLADES[b] * BUCKET_SEGS[b] * 6u;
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

// Clamp instance counts to the capacity (after placement).
[shader("compute")]
[numthreads(4, 1, 1)]
void clamp_cs(uint3 tid : SV_DispatchThreadID)
{
    uint b = tid.x;
    if (b < BUCKETS)
        args[b * 4u + 1u] = min(args[b * 4u + 1u], CAPACITY);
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
    o.aa = r > .003 ? 2.0 : .0;
    return o;
}

BladeOut blade_vertex(uint bucket, uint vid, uint inst)
{
    BladeOut o;
    uint segs = BUCKET_SEGS[bucket];
    uint per_blade = segs * 6u;
    uint blade = vid / per_blade;
    uint rest = vid - blade * per_blade;
    uint seg = rest / 6u;
    uint corner = rest - seg * 6u;
    // triangles (0,1,2) (2,1,3) of the segment quad: (side, level)
    uint2 cs = corner == 0u ? uint2(0u, 0u) : corner == 1u ? uint2(1u, 0u) : corner == 2u ? uint2(0u, 1u) : corner == 3u ? uint2(0u, 1u) : corner == 4u ? uint2(1u, 0u) : uint2(1u, 1u);

    Clump c = clumps_ro[bucket * CAPACITY + inst];
    uint sp = c.info.x & 0xffu;
    uint nl = (c.info.x >> 8u) & 0xffu;
    uint nc = (c.info.x >> 16u) & 0xffu;
    if (sp == 129u) return fallen_vertex(c,blade,seg,cs);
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
    // prevailing lean: leaves and culms set toward the prevailing wind (the field 'combs' one way)
    float3 wdir0 = ea * fr.wind.x + no * fr.wind.y;
    float3 dir = normalize(ea * cos(phi) + no * sin(phi) + wdir0 * 0.7);
    float len, w, lean0;
    float3 refl;
    float trans;
    float tip_cure = 0.0;
    float delay = green_delay(fr.debug.w + dot(c.pos.xyz - fr.anchor_rel.xyz,up));
    float3 head = lerp(S.head.rgb, S.green.rgb*1.35, .79*delay);
    if (culm)
    {
        len = S.shape.y * hs * (0.8 + 0.4 * r4);
        w = max(S.shape.z * 0.45, 0.0012);
        lean0 = 0.12 + 0.2 * r5;
        refl = head * (0.85 + 0.3 * r6);
        trans = 0.25;
    }
    else
    {
        len = S.shape.x * hs * (0.5 + 0.7 * r4);
        w = S.shape.z * (0.75 + 0.5 * r6);
        lean0 = lerp(S.lean.x, S.lean.y, r5);
        float cure_bias = (float(c.info.x >> 24u) / 255.0 - 0.5) * 1.2; // cured vs green patches
        bool cured = r7 < saturate(S.cured.w + cure_bias - .55*delay);
        refl = cured ? S.cured.rgb : S.green.rgb;
        refl *= 0.8 + 0.4 * r8;
        trans = cured ? 0.35 : S.green.w;
        tip_cure = cured ? 0.0 : (0.25 + 0.5 * r8)*(1.-.74*delay); // green leaves with cured tips
    }
    // Young multi-stem shrubs, basal rosettes and fine sedge clumps.
    // A branch and its leaves use exactly the same bent stem centreline.
    bool shrub = forest && (sage || nl == 42u);
    bool twig = shrub && blade % 14u == 0u;
    bool broad = forest && (shrub || nl == 14u);
    if (forest)
    {
        base = c.pos.xyz - up * .028;
        dir = outw;
        len = (.16 + .19*r4) * hs;
        w = (broad ? .047 : .0062) * (.64 + .71*r6) * hs;
        lean0 = .32 + .95*r5;
        float age = hashf(c.info.y);
        refl = lerp(float3(.056,.102,.029),float3(.099,.163,.047),.7*age + .3*r2) * (.78+.48*r8);
        if (r7 < .046) refl = lerp(refl, float3(.13,.078,.032), .56 + .4*r8);
        trans = .39;
        tip_cure = 0.0;
        if (shrub)
        {
            uint4 h0 = hash4(c.info.y, c.info.z, blade / 14u, 0x3c6ef372u);
            float az = hashf(h0.x) * 2.0 * PI;
            float3 axis = ea * cos(az) + no * sin(az);
            float3 stem = (up * (.18 + .24*hashf(h0.y)) + axis * (.09 + .20*hashf(h0.z))) * hs;
            float joint = .29 + .052 * float(blade % 14u);
            if (sage)
            {
                // A common woody base fans out into upright silver sprays.
                float radius = sqrt(hashf(h0.z));
                stem = (up * (.34 - .19*radius*radius + .14*hashf(h0.y)) + axis * (.38*radius)) * hs;
                joint = .09 + .070 * float(blade % 14u);
            }
            if (twig)
            {
                len = length(stem);
                dir = axis;
                lean0 = acos(saturate(dot(up,stem)/len));
                w = (sage ? .012 : .009) * hs;
                refl = (.45 + .49*r8) * float3(.115,.073,.035);
                trans = 0.0;
            }
            else
            {
                base += stem * joint;
                lean0 = .78 + .72 * r5;
                len *= .37;
                w *= .74;
                if (sage)
                {
                    refl = SHRUB_REFL * (1.12 + 1.57*r8) * lerp(float3(.86,.98,1.14),float3(1.23,1.14,.90),age);
                    len = (.10 + .13*r4) * hs;
                    w = (.025 + .029*r6) * hs;
                    lean0 = .07 + .68*r5;
                    dir = normalize(outw + .54*axis);
                }
            }
        }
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
        w *= float(S.count.y) / max(fcn, 1e-3);
        partial = saturate(fcn - j);
    }
    else
    {
        if (!forest) w *= float(S.count.x) / max(c.pos.w, 1e-3);
        partial = saturate(c.pos.w - float(blade));
    }
    if (!forest) w *= partial * min(1.,hs);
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
    if (forest) lean1 = twig ? lean0 : lean0 + .55 + .56*r8;
    float sl1 = sin(min(lean1, 2.2)), cl1 = cos(min(lean1, 2.2));
    float3 p0 = base;
    float3 p1 = p0 + (up * cl0 + dir * sl0) * len * 0.5;
    float3 p2 = p1 + (up * cl1 + dir * sl1) * len * 0.5;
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
    t = lerp(buried, 1., t);
    float span = t - buried;
    float3 drift = gusts[0] * give * len;
    float3 pc = bez(p0, p1, p2, t) + drift * (span * (.3*(1.-buried) + .2*span));
    float3 before = (gusts[1] - gusts[0]) * (give * len * span * (.3*(1.-buried) + .2*span));
    float3 tg = normalize(bez_d(p0, p1, p2, t) + drift * (.3*(1.-buried) + .4*span) + up * 1e-4);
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
        // seed head: the top 18% is a spike or panicle, wider
        width = t > 0.82 ? w * 3.2 * (1.0 - smoothstep(0.92, 1.0, t) * 0.7) : w;
    }
    else
    {
        // taper 1 - t^3, kept wider than zero at the tip so 1-segment strips are trapezoids
        width = w * max(1.0 - t * t * t, 0.08);
    }
    if (broad) width = w * (twig ? 1.0 - .77*t : .08 + 1.16*sin(PI*t)*(.48+.96*t));
    if (forest) o.leaf = float4(t, r4, width / max(.00001,w), twig ? 3.0 : sage ? 2.5 : broad ? 2.0 : 1.0);
    else o.leaf = float4(t, r4, culm ? 1.0 : 0.0, 0.0);
    float cap = 0.0;
    if (held > 0.0)
    {
        float head = culm ? smoothstep(.61,.90,t) : .18 + .78 * sin(PI*t);
        cap = smoothstep(.1,.78,held * head * (.92 + .25 * r4));
    }
    width *= 1.0 + cap * 1.25;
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
    o.aa = legacy ? 2.0 : width / wg;
    if (sage)
    {
        float d = length(to_local(c.pos.xyz).xy);
        o.aa *= 1.0 - (blade < 56u ? smoothstep(15.,36.,d) : smoothstep(7.,14.,d));
    }
    if (!legacy && !forest)
        o.aa *= explicit_weight(length(to_local(c.pos.xyz).xy));
    float sgn = float(cs.x) * 2.0 - 1.0;
    float wd = legacy ? wg : wg + fp;
    float3 p = pc + rasterSide * (0.5 * wd * sgn);
    o.pos = mul(fr.view_proj, float4(p, 1.0));
    o.motion = object_motion(fr.view_proj, p, p + before);
    o.n = normalize(cross(tg, side));
    o.rel = p;
    o.hab = dot(p - c.pos.xyz, up) + sink - relief.x - dz;
    float height = forest ? (shrub ? .56 : .24) : S.shape.x;
    float hfrac = saturate(o.hab / max(height * hs, 0.05));
    // Keep pigmentation independent of canopy occlusion. The fragment
    // shader already applies separate sun and sky visibility by height.
    if (forest) refl *= .86 + .24*t;
    if (!culm && tip_cure > 0.0)
        refl = lerp(refl, S.cured.rgb, smoothstep(1.0 - tip_cure * 0.6, 1.0, t));
    if (culm && t > 0.82)
        refl = head * lerp(float3(1.34,1.32,1.48),float3(1.1),delay);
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
float cyl_lambert(float alpha)
{
    return ((PI - alpha) * cos(alpha) + sin(alpha)) * 0.25;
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

// One leaf or culm element in terrain's forward-shade units: S (direct weight) times the
// element's response plus K (sky weight) times its sky response. n: ribbon normal (either
// side), t: axis, v: to the eye, R reflectance, T transmittance scale, round: cylinder.
float3 leaf_shade(float3 n, float3 t, float3 v, float3 R, float T, float vis_sun, float vis_sky, bool round)
{
    float3 L = normalize(fr.sun.xyz);
    float3 up = fr.basis_u.xyz;
    float3 Tc = R * T * float3(0.9, 1.25, 0.6); // transmitted light is greener
    float3 direct;
    float3 sky;
    if (round)
    {
        float tl = dot(t, L), tv = dot(t, v);
        float sl = sqrt(max(1.0 - tl * tl, 0.0));
        float3 lp = L - t * tl, vp = v - t * tv;
        float c = dot(lp, vp) / max(length(lp) * length(vp), 1e-6);
        float alpha = acos(clamp(c, -1.0, 1.0));
        direct = R * (sl * cyl_lambert(alpha)) + Tc * (0.3 * sl * cyl_lambert(PI - alpha));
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
    return fr.sun_w.rgb * vis_sun * direct + fr.sky_w.rgb * vis_sky * sky;
}

// Same, also returning the direct-sun part (for grass.surface's direct share).
float3 leaf_shade2(float3 n, float3 t, float3 v, float3 R, float T, float vis_sun, float vis_sky, bool round, out float3 direct_part)
{
    float3 total = leaf_shade(n, t, v, R, T, vis_sun, vis_sky, round);
    direct_part = total - leaf_shade(n, t, v, R, T, 0.0, vis_sky, round);
    return total;
}

// Self-shading inside a tuft by height fraction (stand-in for a derived visibility; ADR
// 0010 rule 9 path in the README).
float tuft_vis_sun(float hf) { return lerp(0.23, 1.0, smoothstep(0.0, 0.72, hf)); }
float tuft_vis_sky(float hf) { return lerp(0.32, 1.0, smoothstep(0.0, 0.78, hf)); }

// Two targets: app.surface_ldr (terrain's forward-shade convention, blades alpha-blended by
// their coverage) and grass.surface, the contract with the material resolve: r = blade
// coverage of the pixel, g = blade coverage times the direct sun's share of the blade shade
// (light.sun_vis scales that share), b = the same share for the canopy's own shade (weighted
// by the pixel share blades leave, 1 - r), a = canopy coverage of the ground under the blades (the
// canopy writes it; ground detail is held back by it). rgb of app.surface_ldr is the shade.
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
float weather(float2 q)
{
    float width = max(length(ddx(q)),length(ddy(q)));
    uint2 c = uint2(int2(floor(q)));
    float2 f = smoothstep(0.0,1.0,frac(q));
    float a = hashf(hash4(c.x,c.y,7u,131u).x);
    float b = hashf(hash4(c.x+1u,c.y,7u,131u).x);
    float d = hashf(hash4(c.x,c.y+1u,7u,131u).x);
    float e = hashf(hash4(c.x+1u,c.y+1u,7u,131u).x);
    return (lerp(lerp(a,b,f.x),lerp(d,e,f.x),f.y)-.5)*(1.0-smoothstep(.27,.68,width));
}

[shader("fragment")]
BladeTargets blade_fs(BladeOut i)
{
    // The terrain depth test clips the buried geometry. A second
    // horizontal cut here leaves detached stems on the downhill side.
    float3 v = -normalize(i.rel);
    float hf = i.misc.x;
    float3 refl = i.refl;
    // Snow cap: the tuft holds snow just above the surface, thinning upward, and on the
    // upward faces of its leaves.
    if (fr.snow.x > 0.0)
    {
        float cap = 1.0 - smoothstep(0.0, SNOW_CAP_M, i.hab - fr.snow.x);
        if (i.leaf.w == 0.) cap *= .32 + .68*fr.plant_snow.x;
        float face = 0.5 * saturate(abs(dot(normalize(i.n), fr.basis_u.xyz)) * 2.0 - 0.6);
        refl = lerp(refl, SNOW_CAP_ALB, max(cap, face * fr.plant_snow.x * (1.0 - fr.plant_snow.w)));
    }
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
        float ridge = across * (1.0 - smoothstep(.015,.081+fwidth(z),abs(z)));
        float vein = fade * pow(saturate(.5 + .5*fold), 8.0) * (1.0-abs(z));
        float2 uv = float2(z*5.0,t*19.0)+seed*64.0;
        float fleck = weather(uv);
        float grain = weather(uv*4.8);
        float tint = .84 + .14*sin(3.0*t + seed*6.28 + .5*z) + .26*fleck + .16*grain;
        refl = lerp(refl,float3(.14,.085,.036), smoothstep(.35,.55,fleck+.27*grain)*seed);
        if (i.leaf.w > 1.5)
        {
            float edge = .97 + fade*.033*fold + .13*fleck;
            float shape = (.018 + sin(PI*t) * (.48+.96*t)) * edge / max(.05,i.leaf.z);
            if (i.leaf.w > 2.25)
            {
                // Uneven clusters along a narrow twig. Use the filtered
                // leaf fields so fine gaps close as the spray recedes.
                float tuft = 1.42*fleck + .91*grain;
                shape *= clamp(.80 + tuft + .32*z, .10, 1.42);
                tint *= 1.0 + .53*tuft;
                vein = 0.;
                ridge *= .38;
            }
            margin = saturate((shape - abs(z))/max(.001,fwidth(z)) + .5);
            z /= max(.15, shape);
        }
        float3 n = normalize(i.n);
        float3 side = normalize(cross(n,i.t));
        float slope = .24*grain + .30*fleck + .32*clamp(z*6.0,-1.0,1.0) + .16*sin(t*9.0+seed*8.0) + .10*fade*fold;
        n = normalize(n + side * (across*slope));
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
        float3 n = normalize(i.n);
        bool round = i.misc.w > .5;
        float z = clamp(i.misc.z, -1., 1.);
        float width = fwidth(i.misc.z);
        float resolved = 1. - smoothstep(.28, 1.25, width);
        float3 base = refl;
        if (i.leaf.w == 0.)
        {
            // Blade-local coordinates move with bending straw. Narrow
            // longitudinal ribs and irregular nodes fade with resolution.
            float phase = i.leaf.x * (4.0 + i.leaf.y * 2.0) + i.leaf.y;
            float node = (1.-smoothstep(.015,.048,abs(frac(phase)-.5)))
                       * (1.-smoothstep(.01,.05,fwidth(phase))) * i.leaf.z;
            float fibre = weather(float2(z * 3.5, i.leaf.x * 18.) + i.leaf.y * 47.);
            float pale = weather(float2(z * .8, i.leaf.x * 12.) - i.leaf.y * 83.);
            base *= 1. + .45 * fibre + .36 * pale - .28 * node;
        }
        lit = leaf_shade2(n, axis, v, base, i.misc.y, tuft_vis_sun(hf), tuft_vis_sky(hf), round, dp);
        if (round && resolved > .0 && i.leaf.w == 0.)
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
        if (i.leaf.w == 0. && fr.snow.x > 0.)
        {
            // Diffuse light from the lower hemisphere fills vertical
            // straw. Restrict this approximation to the explicit near field.
            float fill = smoothstep(.01,.08,fr.snow.x) * (1.-smoothstep(4.,13.,length(i.rel)));
            float ground = round ? .5 : .5-.5*dot(n*sign(dot(n,v)),fr.basis_u.xyz);
            float3 reflected = fr.sky_w.rgb + fr.sun_w.rgb * saturate(dot(fr.sun.xyz,fr.basis_u.xyz));
            lit += base * reflected * (.66 * fill * ground * tuft_vis_sky(hf));
        }
    }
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
    // coverage: distance to the strip's geometric edge in pixels (z is +-1 there), box filter
    float z = i.misc.z;
    float dpx = (1.0 - abs(z)) / max(fwidth(z), 1e-5);
    float alpha = i.aa > 1.5 ? 1.0 : saturate(dpx + 0.5) * saturate(i.aa);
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

float4 canopy_main(FsIn i, out float share)
{
    share = 0.0;
    int2 px = int2(i.pos.xy);
    float depth = depth_tex.Load(int3(px, 0));
    if (depth <= 0.0)
        return float4(0.0, 0.0, 0.0, 0.0); // sky: blended out (alpha 0 keeps the destination)
    uint2 size;
    depth_tex.GetDimensions(size.x, size.y);
    float2 ndc = float2((float(px.x) + 0.5) / float(size.x) * 2.0 - 1.0, 1.0 - (float(px.y) + 0.5) / float(size.y) * 2.0);
    float4 wp = mul(fr.inv_view_proj, float4(ndc, depth, 1.0));
    float3 p = wp.xyz / wp.w;           // camera-relative ECEF
    float3 loc = to_local(p - fr.anchor_rel.xyz); // anchor basis
    float3 rel_l = loc - fr.cam_local.xyz;
    float d = length(rel_l);
    float dh = length(rel_l.xy);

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
    if (grass_share < 1.0 / 255.0)
        return float4(0.0, 0.0, 0.0, 0.0);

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
    float3 vdir = normalize(p);
    float3 v = -vdir;
    float mu_v = max(dot(v, gn), 0.02);    // cos view zenith over the local ground
    float tan_v = sqrt(max(1.0 - mu_v * mu_v, 0.0)) / mu_v;
    float3 L = normalize(fr.sun.xyz);
    float b = explicit_weight(dh);

    // Mean shade of the visible clump surface: leaf_shade (the blades' own function)
    // averaged over leaf azimuths and the profile's lean, at the heights a view at this
    // zenith sees (grazing views see the upper part of the tufts).
    float hv = lerp(0.45, 0.75, saturate(tan_v / 4.0));
    float3 ea = fr.basis_e.xyz, no = fr.basis_n.xyz;

    // Clump-scale patchiness of the residual canopy: the placement's own patch field (same
    // integer hashes, float bilinear), prefiltered by footprint so far pixels keep the mean.
    float patch;
    float cure_bias;
    float shrub_f;
    float bank = 0.0;
    float support = 1.;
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
        float pd = 0.0, pc = 0.0, ps = 0.0;
        for (uint t = 0u; t < 4u; t++)
        {
            float2 ft = fl + vdu * (along_m * ((float(t) + 0.5) / 4.0 - 0.5));
            pd += patch_f(ft, foot_u, 0x7a11u);
            pc += patch_f(ft, foot_u, 0x3c5eu);
            ps += patch_f(ft, foot_u, 0x5b77u);
            // Same clump height field, averaged over the grazing footprint.
            int2 cell = int2(floor(ft));
            growth += fnoise(int2(fr.cell0.yz) * 64 + cell, frac(ft), 10u, 0x713bu) - 127.5;
        }
        pd *= 0.25;
        pc *= 0.25;
        growth *= .25 * (1.0 - smoothstep(256.,512.,foot_u));
        pc = clamp(pc - .75 * growth, 0.,255.);
        ps *= 0.25;
        patch = (13.0 + pd * 486.0 / 255.0) / 256.0 - 1.0; // density factor minus 1, mean 0
        // cured vs green patches: the blades' per-clump bias (placement), linear in the share
        // Match blade height and curing across the handoff to canopy.
        // The broad ecology window alone stretches the ground colour
        // over a cliff. Match roots locally, fading before the grid edge.
        float2 mask = grid_wet(fl.x, fl.y);
        // Measure the fade from the camera rather than its snapped
        // anchor. Leave one full 16-texel anchor shift as guard space.
        float2 offset = abs(float2(dot(fr.l2f.xy, rel_l.xy), dot(fr.l2f.zw, rel_l.xy)));
        float extent = max(offset.x, offset.y) / float(fr.grid.y);
        float local = 1. - smoothstep(.30, .43, extent / float(fr.grid.x));
        support = 1. - smoothstep(.08, .64, mask.x) * local;
        bank = mask.y * (1.0 - smoothstep(38.0, 58.0, d));
        cure_bias = (max(pc - 125.0 * bank, 0.0) / 255.0 - 0.5) * 1.2;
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
        tuft += vnoise(x,origin >> shift) * (1.0 - smoothstep(.25,.50,footprint/span));
    }
    float delay = green_delay(fr.debug.w + loc.z);
    float shade_sun = exp(-0.35 * patch) * clamp(1.0 + .54 * tuft, .22, 1.78);
    // Passing gusts, as on the blades; gone where a wave spans only a few pixels.
    float calm = fr.wind_field[8].z;
    if (calm > .01)
    {
        float span = d / fr.anchor_rel.w / max(.02, mu_v);
        float wave = honami(wind_velocity(fr.wind_field, p, 0u, .12), calm * wind_exposure(fr.wind_field, p));
        shade_sun *= lerp(wave, 1., smoothstep(6., 25., span));
    }
    float3 ground = float3(0.0, 0.0, 0.0);
    float cover = 0.0;
    float3 canopy_lit = float3(0.0, 0.0, 0.0);
    float3 canopy_sun = float3(0.0, 0.0, 0.0); // the direct sun's part of canopy_lit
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
            float A = (PI * r * r + 2.0 * r * hh * tan_v) * P.canopy.w;
            float cq = 1.0 - exp(-lam * A);
            float3 m = float3(0.0, 0.0, 0.0);
            float3 md = float3(0.0, 0.0, 0.0);
            // Include the greener culms in the residual mean. Retain a
            // pigment floor in wet profiles that were already green.
            float3 rho = max(P.canopy.rgb + P.cure.rgb * cure_bias, 0.);
            rho = lerp(rho, max(rho - .65*P.cure.rgb, float3(.071,.111,.052)),delay);
            float lean = P.geom.w;
            // Weighted by each element's projected area toward the eye (|n.v| for flat leaves,
            // the cylinder's silhouette width for round ones), so a leaf turning edge-on fades
            // out continuously. v1-v9 flipped flat leaves to face the eye at equal weight: with
            // 8 azimuths the front/back switch drew straight seams on the ground (100 m view).
            float wsum = 0.0;
            for (uint k = 0u; k < 16u; k++)
            {
                float phi = (float(k) + 0.5) * (2.0 * PI / 16.0);
                float3 dir = ea * cos(phi) + no * sin(phi);
                float3 tg = gn * cos(lean) + dir * sin(lean);
                float3 side = normalize(cross(up, dir));
                float3 nn = normalize(cross(tg, side));
                bool round = (k & 1u) == 1u && P.t24.y != 0u;
                float tv = dot(tg, v);
                float wk = round ? sqrt(max(1.0 - tv * tv, 0.0)) : abs(dot(nn, v));
                float3 dk;
                m += wk * leaf_shade2(nn, tg, v, rho * CANOPY_CAL, P.geom.z, tuft_vis_sun(hv) * shade_sun, tuft_vis_sky(hv), round, dk);
                md += wk * dk;
                wsum += wk;
            }
            canopy_lit += wq * cq * m / max(wsum, 1e-4);
            canopy_sun += wq * cq * md / max(wsum, 1e-4);
            cover += wq * cq;
            ground += wq * P.ground.rgb;
        }
    }
    // interspace ground: soil, crust and litter, planet-fixed variation prefiltered by footprint
    float foot = d / fr.anchor_rel.w; // metres per pixel
    // Octaves under 2 px fade to their mean (ADR 0010), so the far ground keeps the near
    // ground's mean: crust and litter enter as (fraction - mean) times the fade, plus the mean.
    float nv = 0.0;
    float crust = 0.0;
    float litter = 0.0;
    float2 grad = float2(0.0, 0.0);
    float amp = 0.5;

    for (uint o = 0u; o < 11u; o++)
    {
        uint shift = 13u - o;
        uint2 cell = origin >> shift;
        float span = float(1u << shift);
        float wl = span / length(fr.l2f.xy);
        float keep = saturate((wl / foot - 2.0) / 2.0);
        float2 x = (gp + float2(origin & ((1u << shift) - 1u))) / span + float2(float(o) * 17.3, float(o) * 9.1);
        float nz = vnoise(x,cell);
        nv += amp * keep * nz;
        if (o >= 2u && o <= 5u) // biological crust patches, 0.3 to 3 m
            crust += 0.25 * (keep * (smoothstep(0.15, 0.55, nz) - 0.26) + 0.26);
        if (o >= 6u && o <= 9u) // straw litter, 3 to 30 cm
            litter += 0.25 * (keep * (smoothstep(-0.1, 0.4, nz) - 0.38) + 0.38);
        if (o >= 5u && keep > 0.0)
        {
            // micro-relief: a height field of amplitude 0.12 x wavelength per octave
            float e = 0.05;
            float gx = (vnoise(x + float2(e, 0.0),cell) - nz) / e;
            float gy = (vnoise(x + float2(0.0, e),cell) - nz) / e;
            grad += keep * 0.12 * float2(gx, gy);
        }

        amp *= 0.8;
    }
    float3 straw = float3(0.30, 0.235, 0.09); // litter: cured grass, a little darker
    float3 gcol = lerp(ground, straw, saturate(litter) * 0.5) * (1.0 + 0.22 * nv) * (1.0 - 0.5 * saturate(crust));
    gn = normalize(gn - (fr.basis_e.xyz * grad.x + fr.basis_n.xyz * grad.y));
    // ground under residual clumps sits in their shade near the bases: Boolean sun gap
    float3 ground_lit = gcol * (fr.sun_w.rgb * max(dot(gn, L), 0.0) + fr.sky_w.rgb * (0.6 + 0.4 * dot(gn, up)));
    // Shrubs (v13, sagebrush and other steppe shrubs; the shrubs layer will draw them as
    // geometry): a second Boolean layer with its own cover per profile, beyond the blade
    // range only (residual weight 1 - b), competing with the grass for the view ray by
    // projected area, and casting shadows on the grass and ground it does not hide.
    float3 c;
    float opacity;
    {
        float sc = 0.0;
        for (uint q2 = 0u; q2 < NUM_PROFILES; q2++)
            sc += (q2 == 4u ? montane : sh[min(q2,3u)]) / grass_share * SHRUB_COVER[q2];
        // Sparse twig crowns give way to the same steppe mix at distance.
        float far = smoothstep(fr.lod.y, 4.0 * fr.lod.y, dh);
        float near = .20 * (sh.x * SHRUB_COVER[0] + sh.w * SHRUB_COVER[3]) / grass_share;
        float cs = grass_share * min(lerp(near * smoothstep(15.,36.,dh),sc,far) * shrub_f, 0.6);
        float rs = 0.4, hs = 0.7;
        float lam_s = -log(1.0 - cs) / (PI * rs * rs);
        float mu_s = max(dot(gn, L), 0.05);
        float As = lam_s * (PI * rs * rs + 2.0 * rs * hs * tan_v);
        float Ag = -log(max(1.0 - cover, 1e-4));
        float hit = 1.0 - exp(-(As + Ag));
        float fs = As / max(As + Ag, 1e-6) * hit;  // view hits a shrub
        float fg = Ag / max(As + Ag, 1e-6) * hit;  // view hits grass
        float f0 = 1.0 - hit;                       // view hits the ground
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
        // The sun's share of that shade, as the blades export theirs: upright leaves under a
        // high sun take a larger part of their light from the sky than level ground does, so a
        // shadow scaled by the ground's split went black where the blades hand over (light-01).
        // Shrub shadows (S) hide the sun only.
        float3 yw = float3(0.2126, 0.7152, 0.0722);
        float sun = dot((f0 * grass_share * gcol * fr.sun_w.rgb * max(dot(gn, L), 0.0) + fg * canopy_sun / max(cover, 1e-4)) * (1.0 - S)
                        + fs * SHRUB_REFL * fr.sun_w.rgb * 0.45 * max(dot(up, L), 0.0), yw);
        float sky = dot(f0 * grass_share * gcol * fr.sky_w.rgb * (0.6 + 0.4 * dot(gn, up)) + fg * (canopy_lit - canopy_sun) / max(cover, 1e-4)
                        + fs * SHRUB_REFL * fr.sky_w.rgb * 0.55, yw);
        share = saturate(sun / max(sun + sky, 1e-6));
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
