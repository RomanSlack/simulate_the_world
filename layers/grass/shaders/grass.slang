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
import planet_shape;

static const uint BUCKETS = 4u;
static const uint NUM_PROFILES = 4u;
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
    float4 cam_local;     // camera in the anchor basis (m); w: time (s)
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
    float4 wind;          // xy: wind direction (east, north); z: gust amplitude rad; w: unused
    float4 debug;
    int4 norm;            // terrain-normal window: (texels, shift, first dI, first dJ)
    float4 l2f;           // anchor-local (east, north) metres -> finest units: row-major 2x2
    float4 snow;          // x: snow depth at the camera (m; ADR 0038): blade parts below it are buried         // x: 1 shows profiles as flat colours
};

struct Species
{
    float4 green;     // rgb: green leaf reflectance; w: green leaf transmittance (green channel scale)
    float4 cured;     // rgb: dry leaf reflectance today; w: share of leaves dry today (world date, grass-0004)
    float4 head;      // rgb: seed head / culm reflectance (forbs: stem); w: unused
    float4 shape;     // (leaf length m, culm or stem length m, blade width m, basal radius m)
    float4 lean;      // (lean min rad, lean max rad, tip droop factor, crown radius m)
    uint4 count;      // (leaves, culms or flowering stems, involute (forbs: stems up x 1000), kind: 0 grass, 1 forb | head code << 4)
    float4 bloom;     // forbs (stw-flowers): rgb petal; w share of stems in flower
    float4 disc;      // forbs: rgb flower centre; w head diameter or spike length (m)
    float4 seed;      // forbs: rgb seed head; w share of stems gone to seed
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
    float4 carpet;    // rgb: slot-0 clump reflectance; w: carpet threshold on the patch field
    uint4 forb_cum;   // forbs: cumulative weights in 1/65536
    uint4 forb_ids;   // forbs: species ids
    float4 forb;      // rgb: mean visible forb plant reflectance; w: head area per forb plant (m^2)
    float4 forb_head; // rgb: mean head reflectance; w: forb share of clumps
};

struct Clump
{
    float4 pos;  // xyz: root, camera-relative ECEF; w: blade widen factor
    uint4 info;  // x: species | (blades drawn << 8) | (culms drawn << 16); y, z: seeds; w: f32 bits of height scale
};

[[vk::binding(0, 0)]] ConstantBuffer<Frame> fr;
[[vk::binding(1, 0)]] Texture2D<float> heights;   // h_ell - h_ref, grid texels
[[vk::binding(2, 0)]] Texture2D<float4> eco_near;  // profile shares (rgba = profiles 0..3), RGBA8Unorm
[[vk::binding(3, 0)]] Texture2D<float4> eco_far;
[[vk::binding(11, 0)]] Texture2D<float4> norm_tex; // terrain normals (east, north, up), RGBA8Snorm
[[vk::binding(12, 0)]] Texture2D<float> wet_tex;    // wetted channel on the height grid (grass-0003), R8Unorm
[[vk::binding(4, 0)]] SamplerState lin;
[[vk::binding(5, 0)]] RWStructuredBuffer<Clump> clumps;   // BUCKETS x capacity
[[vk::binding(6, 0)]] RWStructuredBuffer<uint> args;      // BUCKETS x (vertex count, instances, 0, 0)
[[vk::binding(7, 0)]] StructuredBuffer<Species> species;
[[vk::binding(8, 0)]] StructuredBuffer<Profile> profiles;
[[vk::binding(9, 0)]] StructuredBuffer<Clump> clumps_ro;
[[vk::binding(10, 0)]] Texture2D<float> depth_tex;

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
// Wetted-channel mask (grass-0003, water-rivers distance_to_water_m < 0), bilinear on the
// height grid: >= 0.5 is in the channel. Zero everywhere without --rivers.
float grid_wet(float di, float dj)
{
    float sx = clamp((di - float(fr.grid.z)) / float(fr.grid.y), 0.0, float(fr.grid.x - 1) - 0.001);
    float sy = clamp((dj - float(fr.grid.w)) / float(fr.grid.y), 0.0, float(fr.grid.x - 1) - 0.001);
    int2 p = int2(floor(float2(sx, sy)));
    float2 f = float2(sx, sy) - float2(p);
    float w00 = wet_tex.Load(int3(p, 0));
    float w10 = wet_tex.Load(int3(p + int2(1, 0), 0));
    float w01 = wet_tex.Load(int3(p + int2(0, 1), 0));
    float w11 = wet_tex.Load(int3(p + int2(1, 1), 0));
    return lerp(lerp(w00, w10, f.x), lerp(w01, w11, f.x), f.y);
}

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
static const float SHRUB_COVER[4] = { 0.15, 0.03, 0.10, 0.20 };
static const float3 SHRUB_REFL = float3(0.10, 0.11, 0.075);

// Footprint prefilter (v12): minimum element width in pixels, and for tapered tips.
static const float WMIN_PX = 1.5;
static const float WMIN_TIP_PX = 0.75;

float explicit_weight(float d)
{
    return 1.0 - smoothstep(fr.lod.x, fr.lod.y, d);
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
// Four octaves at chosen shifts (coarse to fine, weights 2, 2, 2, 1): the gap field
// (shifts 12, 10, 9, 8: 8.8, 2.2, 1.1, 0.55 m), the carpet field (13, 11, 10, 9) and the
// forb field (14, 12, 10, 9). Standard deviation FIELD_SD (species.rs).
static const float FIELD_SD = 25.3;
uint field8(uint2 u, uint salt, uint4 sh)
{
    return (2u * inoise8(u, sh.x, salt) + 2u * inoise8(u, sh.y, salt + 1u) + 2u * inoise8(u, sh.z, salt + 2u) + inoise8(u, sh.w, salt + 3u)) / 7u;
}
static const uint4 GAP_SH = uint4(12u, 10u, 9u, 8u);
static const uint4 CARPET_SH = uint4(13u, 11u, 10u, 9u);
static const uint4 FORB_SH = uint4(14u, 12u, 10u, 9u);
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
// field8 in float for the canopy: octaves under 2 px fade to the mean; `var_lost` is the
// variance the fading removed (the canopy turns thresholds into expected fractions with it).
float field_f(float2 f, float foot_units, uint salt, uint4 sh, out float var_lost)
{
    int2 fi = int2(floor(f));
    float2 fr2 = f - float2(fi);
    int2 absu = int2(fr.cell0.yz) * 64 + fi;
    float o = 0.0;
    var_lost = 0.0;
    float wts[4] = { 2.0, 2.0, 2.0, 1.0 };
    for (uint k = 0u; k < 4u; k++)
    {
        uint shk = k == 0u ? sh.x : (k == 1u ? sh.y : (k == 2u ? sh.z : sh.w));
        float kk = saturate((float(1u << shk) / foot_units - 2.0) / 2.0);
        o += wts[k] * lerp(127.5, fnoise(absu, fr2, shk, salt + k), kk);
        float sdk = 49.0 * wts[k] / 7.0;
        var_lost += sdk * sdk * (1.0 - kk * kk);
    }
    return o / 7.0;
}
// Standard normal CDF (Abramowitz and Stegun 7.1.26 on erf, |error| < 1.5e-7).
float phi_cdf(float x)
{
    float z = abs(x) * 0.70710678;
    float t = 1.0 / (1.0 + 0.3275911 * z);
    float e = 1.0 - (((((1.061405429 * t - 1.453152027) * t) + 1.421413741) * t - 0.284496736) * t + 0.254829592) * t * exp(-z * z);
    return x >= 0.0 ? 0.5 + 0.5 * e : 0.5 - 0.5 * e;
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
        for (uint q = 0u; q < NUM_PROFILES; q++)
        {
            acc += sh[q];
            if (prof == 99u && pr < acc)
                prof = q;
        }
        // not grass here: no early `continue` (loops with continue hang the L40S, docs/STATUS.md)
        bool alive = prof != 99u;
        Profile P = profiles[min(prof, NUM_PROFILES - 1u)];
        uint2 absu = uint2(int2(fr.cell0.yz) * 64 + int2(dI, dJ));
        uint pd = patch8(absu, 0x7a11u);
        uint pc = patch8(absu, 0x3c5eu); // cured vs green patches
        alive = alive && ((s.w >> 8u) < min((P.t24.x >> 8u) * patch_density256(pd), 0xffffffu));
        // bare openings (grass-0004): no clumps where the gap field is under the profile's
        // threshold, with an 8-unit soft edge decided by the candidate's own hash bits
        uint4 hb = hash4(s.x ^ 0x2545f491u, s.y, s.z, s.w);
        uint gv = field8(absu, 0x6a3du, GAP_SH);
        alive = alive && (int(gv) * 11 - int(P.t24.w) * 11 + 128 > int(hb.x & 0xffu)); // 24-unit soft edge
        // no roots in a wetted channel (grass-0003, ADR 0033 point 2)
        alive = alive && grid_wet(float(dI), float(dJ)) < 0.5;
        if (alive)
        {
            float h_rel = grid_height(float(dI), float(dJ));
            float3 loc = rel_offset(fr.anchor, dI, dJ, float2(0.0, 0.0), h_rel);
            float3 dl = loc - fr.cam_local.xyz;
            float d = length(dl.xy);
            // explicit fade by an appearance hash (ADR 0010 rule 6): kept iff rank < b(d)
            uint4 a = hash4(s.x, s.y, s.z ^ 0x9e3779b9u, s.w);
            float b = explicit_weight(d);
            alive = hashf(a.x) < b;
            // Species (grass-0004): forbs first (share x forb patch factor 0 to 3, mean about
            // 1), then slot 0 where the carpet field is above its threshold (patches of
            // cheatgrass, not an even sprinkle), else slots 1 to 3 renormalised. Integer.
            uint fv = field8(absu, 0x4f1bu, FORB_SH);
            uint fq = uint(clamp(256 + (int(fv) - 128) * 15, 0, 768)); // 1/256, factor (fv - 127.5) x 1.5 / 25.3 + 1
            bool forb = ((hb.y & 0xffffu) * 256u) < P.t24.z * fq;
            uint cv = field8(absu, 0x1d7cu, CARPET_SH);
            uint sp_pick = a.y & 0xffffu;
            uint slot;
            if (float(cv) + (float(hb.z & 0xfu) - 7.5) >= P.carpet.w)
                slot = 0u;
            else
            {
                // renormalise slots 1 to 3
                uint lo = P.cum.x;
                uint pick = lo + ((sp_pick * (65536u - lo)) >> 16u);
                slot = pick < P.cum.y ? 1u : (pick < P.cum.z ? 2u : 3u);
            }
            uint fpick = (hb.w & 0xffffu);
            uint fslot = fpick < P.forb_cum.x ? 0u : (fpick < P.forb_cum.y ? 1u : (fpick < P.forb_cum.z ? 2u : 3u));
            uint sp = forb ? P.forb_ids[fslot] : P.ids[slot];
            Species S = species[sp];
            float hs = 0.75 + 0.5 * hashf(a.z); // plant size
            float reach = (max(S.shape.x, S.shape.y) * hs + S.lean.w);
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
                if (fr.debug.y > 0.5)
                {
                    // v11 counts unless STW_GRASS_AA=1 (floored at the cap; sub-pixel blades)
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
                uint slot_i;
                InterlockedAdd(args[bucket * 4u + 1u], 1u, slot_i);
                if (slot_i < CAPACITY)
                {
                    Clump o;
                    // camera-relative root: anchor_rel + basis * loc; w: kept leaves (float)
                    o.pos = float4(fr.anchor_rel.xyz + to_ecef(loc), fl);
                    // w: plant size (1/16384) and kept culms (1/256), 16 bits each
                    o.info = uint4(sp | (dl_n << 8u) | (dc_n << 16u) | (pc << 24u), a.z, a.w, uint(hs * 16384.0 + 0.5) | (min(uint(fcn * 256.0 + 0.5), 0xffffu) << 16u));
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
    float hab : HAB; // height above the clump's base (m), for burial in snow
    float4 fl : FLOWER; // forb heads (flowers-0002): x across the head along (-1..1), y kind (0 none, 1 disc, 2 spike, 3 umbel), z ray florets, w disc radius share
    float3 refl2 : REFL2; // forb heads: centre (disc) reflectance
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
    Species S = species[sp];
    float hs = float(c.info.w & 0xffffu) / 16384.0;
    float fcn = float(c.info.w >> 16u) / 256.0;
    o.pos = float4(0.0, 0.0, -1.0, 1.0); // degenerate unless written below
    o.n = float3(0.0, 0.0, 1.0);
    o.rel = float3(0.0, 0.0, 0.0);
    o.refl = float3(0.0, 0.0, 0.0);
    o.misc = float4(0.0, 0.0, 0.0, 0.0);
    o.t = float3(0.0, 0.0, 1.0);
    o.aa = 0.0;
    o.hab = 0.0;
    o.fl = float4(0.0, 0.0, 0.0, 0.0);
    o.refl2 = float3(0.0, 0.0, 0.0);
    if (blade >= nl + nc)
        return o;
    bool is_forb = (S.count.w & 15u) == 1u;
    uint head_code = S.count.w >> 4u;
    bool culm = blade >= nl;
    uint4 h = hash4(c.info.y, c.info.z, blade, 0x6a09e667u);
    float r1 = hashf(h.x), r2 = hashf(h.y), r3 = hashf(h.z), r4 = hashf(h.w);
    uint4 h2 = hash4(h.x, h.y, blade, 0xbb67ae85u);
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
    // forb flowering stems: in flower, gone to seed or in bud by hash against today's shares
    // (stw-flowers state); stems not up yet are not drawn
    uint fstate = 0u; // 1 flower, 2 seed, 3 bud
    if (culm && is_forb)
    {
        float up = float(S.count.z) / 1000.0;
        fstate = r6 < S.bloom.w ? 1u : (r6 < S.bloom.w + S.seed.w ? 2u : (r6 < up ? 3u : 0u));
    }
    if (culm)
    {
        len = S.shape.y * hs * (0.8 + 0.4 * r4);
        w = is_forb ? 0.004 : max(S.shape.z * 0.45, 0.0012);
        lean0 = 0.12 + 0.2 * r5;
        refl = S.head.rgb * (0.85 + 0.3 * r6);
        trans = 0.25;
        if (is_forb && fstate == 0u)
            w = 0.0;
    }
    else
    {
        len = S.shape.x * hs * (0.5 + 0.7 * r4);
        w = S.shape.z * (0.75 + 0.5 * r6);
        lean0 = lerp(S.lean.x, S.lean.y, r5);
        float cure_bias = is_forb ? 0.0 : (float(c.info.x >> 24u) / 255.0 - 0.5) * 1.2; // cured vs green patches
        bool cured = r7 < saturate(S.cured.w + cure_bias);
        refl = cured ? S.cured.rgb : S.green.rgb;
        refl *= 0.8 + 0.4 * r8;
        trans = cured ? 0.35 : S.green.w;
        tip_cure = (cured || is_forb) ? 0.0 : 0.25 + 0.5 * r8; // green leaves with cured tips
    }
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
        w *= float(S.count.x) / max(c.pos.w, 1e-3);
        partial = saturate(c.pos.w - float(blade));
    }
    w *= partial;
    // wind: planet-fixed travelling gusts (continuous in time), bending in the wind direction
    float3 wdir = ea * fr.wind.x + no * fr.wind.y;
    float2 wp = to_local(c.pos.xyz - fr.anchor_rel.xyz).xy; // anchor-local position (planet-fixed)
    float phase = dot(wp, fr.wind.xy) * 0.35 - fr.cam_local.w * 1.9;
    float gust = fr.wind.z * (0.6 + 0.4 * sin(phase) + 0.25 * sin(phase * 2.3 + 1.7 + r1 * 6.0) + 0.15 * sin(fr.cam_local.w * 5.0 + r3 * 40.0));
    float bend = gust * (culm ? 1.3 : 0.8);
    // control points: base, mid, tip (droop: tip leans 1 + droop times the base lean)
    float sl0 = sin(lean0), cl0 = cos(lean0);
    float lean1 = lean0 * (1.0 + S.lean.z) + 0.1;
    float sl1 = sin(min(lean1, 2.2)), cl1 = cos(min(lean1, 2.2));
    float3 p0 = base;
    float3 p1 = p0 + (up * cl0 + dir * sl0) * len * 0.5;
    float3 p2 = p1 + (up * cl1 + dir * sl1) * len * 0.5 + wdir * bend * len * 0.5;
    p1 += wdir * bend * len * 0.15;

    float t = float(seg + cs.y) / float(segs);
    float3 pc = bez(p0, p1, p2, t);
    float3 tg = normalize(bez_d(p0, p1, p2, t) + up * 1e-4);
    float3 side = normalize(cross(up, dir) + ea * 1e-4);
    // a slight twist along the blade so it is not one plane
    float tw = (r8 - 0.5) * 1.5 * t;
    side = normalize(side * cos(tw) + cross(tg, side) * sin(tw));
    float width;
    uint head_kind = head_code & 0xffu; // 0 disc, 1 spike, 2 umbel
    bool spike = is_forb && culm && head_kind == 1u && fstate != 0u;
    if (culm && !is_forb)
    {
        // seed head: the top 18% is a spike or panicle, wider
        width = t > 0.82 ? w * 3.2 * (1.0 - smoothstep(0.92, 1.0, t) * 0.7) : w;
    }
    else if (spike)
    {
        // raceme (lupine, globemallow): the top third carries the flowers, head_m long
        float hd = S.disc.w * (fstate == 3u ? 0.4 : 1.0);
        float t0 = 1.0 - min(hd / max(len, 0.05), 0.6);
        width = t > t0 - 0.01 ? max(w, hd * 0.25 * (1.0 - 0.6 * smoothstep(t0, 1.0, t))) : w;
    }
    else if (culm)
        width = w;
    else if (is_forb)
    {
        // broad forb leaf: ovate to lanceolate, widest at about 40 % of its length
        width = w * max(sin(PI * pow(t, 0.75)), 0.08);
    }
    else
    {
        // taper 1 - t^3, kept wider than zero at the tip so 1-segment strips are trapezoids
        width = w * max(1.0 - t * t * t, 0.08);
    }
    // Analytic coverage (v12): tapered tips no narrower than WMIN_TIP_PX geometrically, with
    // opacity times true / geometric width (thin-line prefilter), and the strip drawn half a
    // pixel wider on each side so the fragment shader can fade both edges by distance.
    float fp = length(pc) / fr.anchor_rel.w; // metres per pixel here
    bool legacy = fr.debug.y > 0.5; // v11 unless STW_GRASS_AA=1 (no floor, no margin, opaque)
    float wg = legacy ? width : max(width, WMIN_TIP_PX * fp);
    o.aa = legacy ? 2.0 : width / wg;
    float sgn = float(cs.x) * 2.0 - 1.0;
    float wd = legacy ? wg : wg + fp;
    float3 p = pc + side * (0.5 * wd * sgn);
    // Flat heads (composites, mallow cups, yarrow umbels): the stem's last segment becomes a
    // square around the tip, facing up and east (balsamroot and sunflower heads face east),
    // cut to a disc with ray florets in the fragment shader (flowers-0002).
    bool flat_head = is_forb && culm && head_kind != 1u && fstate != 0u && seg + 1u == segs;
    if (flat_head)
    {
        float hr = 0.5 * S.disc.w * (fstate == 1u ? 1.0 : (fstate == 2u ? 0.6 : 0.3));
        float3 tip = bez(p0, p1, p2, 1.0);
        float3 nh = normalize(up + ea * (0.35 + 0.3 * (r2 - 0.5)) + no * (r3 - 0.5) * 0.5);
        float3 ax = normalize(cross(nh, no + ea * 0.01));
        float3 ay = cross(nh, ax);
        float hm = max(hr, 0.5 * WMIN_TIP_PX * fp); // never under the footprint floor
        float along = float(cs.y) * 2.0 - 1.0;
        p = tip + ax * (sgn * (hm + 0.5 * fp)) + ay * (along * (hm + 0.5 * fp));
        tg = ay;
        side = ax;
        // x: along the head, +-1 at the rim; w: radius of the centre (disc florets), sqrt of
        // its area share; seed heads and buds are one colour
        o.fl = float4(along * (hm + 0.5 * fp) / hm, head_kind == 2u ? 3.0 : 1.0, fstate == 1u ? float(head_code >> 8u) : 0.0, fstate == 1u ? sqrt(S.head.w) : 1.0);
        wg = 2.0 * hm;
        wd = 2.0 * hm + fp;
        o.aa = hr / hm;
    }
    o.pos = mul(fr.view_proj, float4(p, 1.0));
    o.n = normalize(cross(tg, side));
    o.rel = p;
    o.hab = dot(p - c.pos.xyz, up);
    float hfrac = saturate(o.hab / max(S.shape.x * hs, 0.05));
    if (!culm && tip_cure > 0.0)
        refl = lerp(refl, S.cured.rgb, smoothstep(1.0 - tip_cure * 0.6, 1.0, t));
    if (culm && !is_forb && t > 0.82)
        refl = S.head.rgb * 1.1;
    o.refl2 = refl;
    if (flat_head || spike)
    {
        float3 open = S.bloom.rgb * (0.9 + 0.2 * r7);
        float3 head_c = fstate == 1u ? open : (fstate == 2u ? S.seed.rgb : S.green.rgb);
        float3 ctr = fstate == 1u ? S.disc.rgb : head_c;
        if (flat_head)
        {
            refl = head_c;
            o.refl2 = ctr;
        }
        else
        {
            float hd = S.disc.w * (fstate == 3u ? 0.4 : 1.0);
            float t0 = 1.0 - min(hd / max(len, 0.05), 0.6);
            if (t >= t0 - 0.01)
                refl = head_c;
            o.fl.y = t >= t0 - 0.01 ? 2.0 : 0.0;
            o.fl.x = (t - t0) / max(1.0 - t0, 1e-3); // 0..1 up the raceme
        }
    }
    o.refl = refl;
    // culms and involute (rolled, thread-like) leaves are round: cylinder shading
    // z: across the strip, +-1 at the geometric edges (beyond 1 in the AA margin)
    o.misc = float4(hfrac, flat_head ? 0.15 : trans, sgn * wd / wg, (!flat_head && (culm || (!is_forb && S.count.z != 0u))) ? 1.0 : 0.0);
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
    float a2 = 0.35 * 0.35 * 0.35 * 0.35;
    float dd = nh * nh * (a2 - 1.0) + 1.0;
    float D = a2 / (PI * dd * dd);
    float k = 0.35 * 0.35 * 0.5;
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
        direct = ndl > 0.0 ? R * ndl + cuticle_spec(n, v, L) : Tc * (-ndl);
        float nu = dot(n, up);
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
// grass-0004: the dated bench photos have 16 to 27 % of near-ground pixels at L* < 25 (the
// gaps inside and between tufts) against 1 to 6 % in the engine. Inside a bunchgrass tuft the
// leaf area index is about 3 to 5, so the direct beam at the base is exp(-0.5 x 4 / cos) of a
// few percent; the base now gets 0.12 of the sun and 0.3 of the sky (was 0.55 and 0.60).
float tuft_vis_sun(float hf) { return lerp(0.12, 1.0, smoothstep(0.0, 0.7, hf)); }
float tuft_vis_sky(float hf) { return lerp(0.30, 1.0, smoothstep(0.0, 0.8, hf)); }

// Two targets: app.surface_ldr (terrain's forward-shade convention, blades alpha-blended by
// their coverage) and grass.surface, the contract with the material resolve: r = blade
// coverage of the pixel, g = blade coverage times the direct sun's share of the blade shade
// (light.sun_vis scales that share), a = canopy coverage of the ground under the blades (the
// canopy writes it; ground detail is held back by it). rgb of app.surface_ldr is the shade.
struct GrassTargets
{
    float4 ldr : SV_Target0;
    float4 surf : SV_Target1;
}

[shader("fragment")]
GrassTargets blade_fs(BladeOut i)
{
    // ADR 0038: under snow only what stands above its surface shows (culms and seed heads
    // of the taller bunchgrasses through 30 cm; the leaves of short ones are buried).
    if (fr.snow.x > 0.0 && i.hab < fr.snow.x)
        discard;
    float3 v = -normalize(i.rel);
    float hf = i.misc.x;
    float3 dp;
    float3 R = i.refl;
    float head_alpha = 1.0;
    if (i.fl.y > 0.5 && i.fl.y < 1.5 || i.fl.y > 2.5)
    {
        // flat head (flowers-0002): disc of radius 1 in (z, x); ray florets as petals around
        // the centre; umbels (yarrow) a dense dotted cluster
        float2 q = float2(i.misc.z, i.fl.x);
        float r = length(q);
        float fw = max(fwidth(r), 1e-4);
        float rim = 1.0;
        if (i.fl.z > 0.5)
        {
            // ray florets: rays petals, each a lobe reaching the rim, a little gap between
            float a = atan2(q.y, q.x);
            float lobe = 0.5 + 0.5 * cos(a * i.fl.z);
            rim = lerp(0.72, 1.0, sqrt(lobe));
        }
        head_alpha = saturate((rim - r) / fw + 0.5);
        if (i.fl.y > 2.5)
            head_alpha *= 0.55 + 0.45 * step(0.35, frac(sin(dot(floor(q * 6.0), float2(12.9898, 78.233))) * 43758.5453));
        R = r < i.fl.w ? i.refl2 : i.refl;
    }
    else if (i.fl.y > 1.5)
    {
        // raceme: whorls of flowers with gaps between, up the top of the stem
        head_alpha = 0.6 + 0.4 * step(0.3, frac(i.fl.x * 7.0));
    }
    float3 lit = leaf_shade2(normalize(i.n), normalize(i.t), v, R, i.misc.y, tuft_vis_sun(hf), tuft_vis_sky(hf), i.misc.w > 0.5, dp);
    float ls = dot(lit, float3(0.2126, 0.7152, 0.0722));
    float share = ls > 1e-6 ? saturate(dot(dp, float3(0.2126, 0.7152, 0.0722)) / ls) : 0.0;
    // coverage: distance to the strip's geometric edge in pixels (z is +-1 there), box filter
    float z = i.misc.z;
    float dpx = (1.0 - abs(z)) / max(fwidth(z), 1e-5);
    float alpha = i.aa > 1.5 ? 1.0 : saturate(dpx + 0.5) * saturate(i.aa);
    if (i.fl.y > 0.5 && i.fl.y < 1.5 || i.fl.y > 2.5)
        alpha = head_alpha * (i.aa > 1.5 ? 1.0 : saturate(i.aa * i.aa)); // heads: area share under the footprint floor
    else
        alpha *= head_alpha;
    if (alpha < 1.0 / 255.0)
        discard;
    GrassTargets o;
    o.ldr = float4(lit, alpha);
    o.surf = float4(1.0, share, 0.0, alpha);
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
float vnoise(float2 x)
{
    float2 i = floor(x);
    float2 f = x - i;
    float2 u = f * f * (3.0 - 2.0 * f);
    int2 ii = int2(i);
    float a = hashf(hash4(uint(ii.x), uint(ii.y), 17u, 1u).x);
    float b = hashf(hash4(uint(ii.x + 1), uint(ii.y), 17u, 1u).x);
    float c = hashf(hash4(uint(ii.x), uint(ii.y + 1), 17u, 1u).x);
    float d = hashf(hash4(uint(ii.x + 1), uint(ii.y + 1), 17u, 1u).x);
    return lerp(lerp(a, b, u.x), lerp(c, d, u.x), u.y) * 2.0 - 1.0;
}

float4 canopy_main(FsIn i)
{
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
    float4 sh = float4(0.0, 0.0, 0.0, 0.0);
    {
        // local metres -> finest units (the lattice axes are not east and north)
        float2 f = float2(dot(fr.l2f.xy, loc.xy), dot(fr.l2f.zw, loc.xy));
        // community boundaries follow 17 m texels: warp the lookup by planet-fixed noise
        // (about one texel) so edges are organic, not tile-shaped
        float2 wq = loc.xy * (1.0 / 23.0);
        float2 warp = float2(vnoise(wq + float2(3.1, 7.7)), vnoise(wq + float2(11.3, 1.9))) * 14.0
                    + float2(vnoise(wq * 3.1 + float2(5.5, 2.2)), vnoise(wq * 3.1 + float2(9.9, 4.4))) * 5.0;
        f += float2(dot(fr.l2f.xy, warp), dot(fr.l2f.zw, warp));
        float2 tn = (f - float2(fr.eco.zw)) / float(1 << fr.eco.y);
        float2 tf = (f - float2(fr.eco_far.zw)) / float(1 << fr.eco_far.y);
        float nsz = float(fr.eco.x);
        float fsz = float(fr.eco_far.x);
        float4 sn = eco_near.SampleLevel(lin, tn / nsz, 0.0);
        float4 sf = eco_far.SampleLevel(lin, tf / fsz, 0.0);
        bool in_near = all(tn > 1.0) && all(tn < nsz - 1.0);
        bool in_far = all(tf > 1.0) && all(tf < fsz - 1.0);
        float nb = in_near ? saturate(min(min(tn.x, tn.y), min(nsz - tn.x, nsz - tn.y)) / 16.0) : 0.0;
        sh = in_far ? lerp(sf, sn, nb) : sn * nb;
    }
    float grass_share = sh.x + sh.y + sh.z + sh.w;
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
            // channels. Lattice axes are not east/north, but divergence is axis-free enough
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
    float4 surv4 = float4(0.0, 0.0, 0.0, 0.0); // per profile: share of ground outside bare openings
    float4 carp4 = float4(0.0, 0.0, 0.0, 0.0); // per profile: share of clumps that are slot 0
    float forbf = 0.0;                          // forb patch factor (mean about 1)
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
            // grass-0004 fields as expected fractions: the octaves the footprint filtered
            // out widen the threshold into a normal CDF (prefiltered thresholds, ADR 0010)
            float vg, vc, vf;
            float g = field_f(ft, foot_u, 0x6a3du, GAP_SH, vg);
            float cc = field_f(ft, foot_u, 0x1d7cu, CARPET_SH, vc);
            float ff = field_f(ft, foot_u, 0x4f1bu, FORB_SH, vf);
            for (uint q = 0u; q < NUM_PROFILES; q++)
            {
                Profile Pq = profiles[q];
                surv4[q] += 0.25 * phi_cdf((g - float(Pq.t24.w)) / sqrt(6.7 * 6.7 + vg));
                carp4[q] += 0.25 * phi_cdf((cc - Pq.carpet.w) / sqrt(4.6 * 4.6 + vc));
            }
            forbf += 0.25 * clamp(1.0 + (ff - 127.5) * 1.5 / FIELD_SD, 0.0, 3.0);
        }
        pd *= 0.25;
        pc *= 0.25;
        ps *= 0.25;
        patch = (13.0 + pd * 486.0 / 255.0) / 256.0 - 1.0; // density factor minus 1, mean 0
        // cured vs green patches: the blades' per-clump bias (placement), linear in the share
        cure_bias = (pc / 255.0 - 0.5) * 1.2;
        // swales: greener and denser (canopy only; see README)
        cure_bias -= 0.45 * wet;
        patch += 0.3 * wet;
        // shrub cover factor: strongly patchy (lognormal-like, mean about 1)
        shrub_f = exp(3.0 * (ps / 255.0 - 0.5) * 2.0) * 0.83 * (1.0 - wet);
    }
    // Mutual shadowing of the visible tops by density (v13): at grazing views the cover
    // saturates and density patches would vanish; denser stands shade more of what is seen
    // (mean about 1 over the patch field), so the far field keeps the clump pattern.
    float shade_sun = exp(-0.35 * patch);
    float3 ground = float3(0.0, 0.0, 0.0);
    float cover = 0.0;
    float3 canopy_lit = float3(0.0, 0.0, 0.0);
    float sun_gap = 0.0;      // sun reaching the interspace ground past all clumps (grass-0004)
    float3 heads_lit = float3(0.0, 0.0, 0.0);
    float head_cover = 0.0;
    float mu_sun = max(dot(gn, L), 0.05);
    float tan_s = sqrt(max(1.0 - mu_sun * mu_sun, 0.0)) / mu_sun;
    for (uint q = 0u; q < NUM_PROFILES; q++)
    {
        float wq = sh[q] / grass_share;
        Profile P = profiles[q];
        // Boolean model: residual clumps (1 - b) of density lambda, projected area of a
        // cylinder (radius r, height h) at view zenith theta: pi r^2 + 2 r h tan per unit
        // ground, times the fill factor; coverage of the ground pixel = 1 - exp(-lambda A).
        // grass-0004: no clumps in the bare openings (expected share surv4).
        float lam_all = P.ground.w * (1.0 + patch) * surv4[q];
        float lam = lam_all * (1.0 - b);
        float r = P.geom.x, hh = P.geom.y;
        float A = (PI * r * r + 2.0 * r * hh * tan_v) * P.canopy.w;
        float cq = 1.0 - exp(-lam * A);
        // shadows of the residual clumps on the interspace ground: Boolean gap toward the sun
        // (v1 included the explicit clumps' expected shadow: it drew dark blotches where few
        // explicit clumps stood)
        sun_gap += wq * exp(-lam * (PI * r * r + 2.0 * r * hh * tan_s) * P.canopy.w);
        // forbs: share of clumps (patchy), their plant colour, and flower heads on top
        float fs = saturate(P.forb_head.w * forbf);
        float s0 = 1.0 - phi_cdf((P.carpet.w - 127.5) / FIELD_SD);
        float3 rest = (P.canopy.rgb - s0 * P.carpet.rgb) / max(1.0 - s0, 0.05);
        float3 grass_refl = max(lerp(rest, P.carpet.rgb, carp4[q]) + P.cure.rgb * cure_bias, 0.0);
        float3 clump_refl = lerp(grass_refl, P.forb.rgb, fs);
        float hq = 1.0 - exp(-lam * fs * P.forb.w);
        head_cover += wq * hq;
        heads_lit += wq * hq * P.forb_head.rgb * (fr.sun_w.rgb * mu_sun * 0.8 + fr.sky_w.rgb * 0.9);
        float3 m = float3(0.0, 0.0, 0.0);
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
            m += wk * leaf_shade(nn, tg, v, clump_refl * CANOPY_CAL, P.geom.z, tuft_vis_sun(hv) * shade_sun, tuft_vis_sky(hv), round);
            wsum += wk;
        }
        canopy_lit += wq * cq * m / max(wsum, 1e-4);
        cover += wq * cq;
        ground += wq * P.ground.rgb;
    }
    // interspace ground: soil, crust and litter, planet-fixed variation prefiltered by footprint
    float foot = d / fr.anchor_rel.w; // metres per pixel
    float2 gp = loc.xy;
    // Octaves under 2 px fade to their mean (ADR 0010), so the far ground keeps the near
    // ground's mean: crust and litter enter as (fraction - mean) times the fade, plus the mean.
    float nv = 0.0;
    float crust = 0.0;
    float litter = 0.0;
    float2 grad = float2(0.0, 0.0);
    float amp = 0.5;
    float scale = 0.08; // 1 / 12.5 m
    for (uint o = 0u; o < 11u; o++)
    {
        float wl = 1.0 / scale;
        float keep = saturate((wl / foot - 2.0) / 2.0);
        float2 x = gp * scale + float2(float(o) * 17.3, float(o) * 9.1);
        float nz = vnoise(x);
        nv += amp * keep * nz;
        if (o >= 2u && o <= 5u) // biological crust patches, 0.3 to 3 m
            crust += 0.25 * (keep * (smoothstep(0.15, 0.55, nz) - 0.26) + 0.26);
        if (o >= 6u && o <= 9u) // straw litter, 3 to 30 cm
            litter += 0.25 * (keep * (smoothstep(-0.1, 0.4, nz) - 0.38) + 0.38);
        if (o >= 5u && keep > 0.0)
        {
            // micro-relief: a height field of amplitude 0.12 x wavelength per octave
            float e = 0.05;
            float gx = (vnoise(x + float2(e, 0.0)) - nz) / e;
            float gy = (vnoise(x + float2(0.0, e)) - nz) / e;
            grad += keep * 0.12 * float2(gx, gy);
        }
        scale *= 2.1;
        amp *= 0.8;
    }
    float3 straw = float3(0.30, 0.235, 0.09); // litter: cured grass, a little darker
    float3 gcol = lerp(ground, straw, saturate(litter) * 0.5) * (1.0 + 0.22 * nv) * (1.0 - 0.5 * saturate(crust));
    gn = normalize(gn - (fr.basis_e.xyz * grad.x + fr.basis_n.xyz * grad.y));
    // ground under residual clumps sits in their shade near the bases: Boolean sun gap
    float3 ground_lit = gcol * (fr.sun_w.rgb * max(dot(gn, L), 0.0) * sun_gap + fr.sky_w.rgb * (0.6 + 0.4 * dot(gn, up)));
    // Shrubs (v13, sagebrush and other steppe shrubs; the shrubs layer will draw them as
    // geometry): a second Boolean layer with its own cover per profile, beyond the blade
    // range only (residual weight 1 - b), competing with the grass for the view ray by
    // projected area, and casting shadows on the grass and ground it does not hide.
    float3 c;
    {
        float sc = 0.0;
        for (uint q2 = 0u; q2 < NUM_PROFILES; q2++)
            sc += sh[q2] / grass_share * SHRUB_COVER[q2];
        // ramped in from the blade range over 90 to 360 m: no explicit shrubs exist near the
        // camera yet, so a step at the blade edge would break rule 4 there
        float cs = min(sc * shrub_f, 0.6) * smoothstep(fr.lod.y, 4.0 * fr.lod.y, dh);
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
        c = (f0 * ground_lit + fg * grass_col) * sh_dark + fs * shrub_col;
        // flower heads stand on top of the herb layer (flowers-0002, residual plants only)
        c = lerp(c, heads_lit / max(head_cover, 1e-4), saturate(head_cover));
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
        c = (sh.x * float3(0.6, 0.6, 0.2) + sh.y * float3(0.1, 0.6, 0.2) + sh.z * float3(0.7, 0.7, 0.7) + sh.w * float3(0.6, 0.3, 0.1)) / grass_share;
    // Fade out by distance 6.5 to 8.5 km (inside the normal window): beyond, terrain's own
    // colour remains (v1-v6 lit everything with a level normal and flattened the Wasatch).
    float fade = (1.0 - smoothstep(6500.0, 8500.0, d)) * nw;
    return float4(c, grass_share * fade);
}

[shader("fragment")]
GrassTargets canopy_fs(FsIn i)
{
    GrassTargets o;
    o.ldr = canopy_main(i);
    o.surf = float4(0.0, 0.0, 0.0, o.ldr.a);
    return o;
}
