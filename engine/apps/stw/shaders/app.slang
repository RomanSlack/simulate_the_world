// stw-app glue passes (apps/stw/src/glue.rs). Bindings are unique across entry points
// because each pipeline derives its layout from the bindings its entry point uses.

struct VsOut
{
    float4 pos : SV_Position;
};

// One triangle covering the target.
[shader("vertex")]
VsOut fs_vs(uint vid : SV_VulkanVertexID)
{
    float2 p = float2(float((vid << 1) & 2u), float(vid & 2u));
    VsOut o;
    o.pos = float4(p * 2.0 - 1.0, 0.0, 1.0);
    return o;
}

// ---- app.surface_resolve: material-resolve placeholder ----
[[vk::binding(28, 0)]] SamplerState substrate_sampler;
[[vk::binding(38, 0)]] Texture2DArray<float4> alpine_field; // stw_ecology::alpine (ADR 0107)
#include "alpine.slang"

struct ResolveParams
{
    float4 scale;           // rgb: radiance per unit of terrain's shade x pre_exposure; w: sun_vis on
    float4x4 inv_view_proj; // camera-relative clip -> position
    float4 sun;             // xyz: unit direction to the sun terrain shades with
    float4 sun_w;           // rgb: terrain's direct weight S (sun_intensity x tint)
    float4 sky_w;           // rgb: terrain's sky weight K
    float4 camera;          // xyz: camera ECEF (f32); w: 1 keeps the ribs bare (STW_RIB_SCRUB=0)
    float4 substrate;       // local camera ECEF, study strength
    float4 micro;           // x: 2 coarse talus, 1 applies terrain_micro's outputs (--micro); y: 1 applies materials' (--materials);
                            // z: 1 applies light.sky_vis to the sky term (lighting-gi-0010), w: 1 adds terrain bounce
    float4 snow;            // x: 1 mixes snow_ice.surface over terrain's shade (--snow)
    float4 trees;           // x: 1 shades trees_broadleaf.surface where drawn (--trees); y: 1 reads grass.surface (--grass); z: 1 mixes trees_conifer.stand (--forest); w: 1 mixes shrubs.surface (--shrubs)
    float4 rock;            // x: 1 unmixes terrain's albedo with geology.rock (--rock); y: 1 shows the rock cover (debug), z: cell-mean exposure, w: trial reflectance lift
    float4 rock_rgb[9];     // per lithology id: rock albedo end member (linear rgb), w 1 where measured
    float4 sun_h_info;      // atmosphere-0017: x step (m), y camera height above the atmosphere's ground (m), z 1 on, w |camera| (m)
    float4 sun_h[16];       // rgb: direct sun at heights 0, step, ... over the sun at the ground
    float4 block_local;
    float4x4 block_sun;
    float4x4 tree_sun;
    float4x4 tree_far;
    float4x4 tree_near;
    float4 sky_lobe[9];
    float4 sky_rest;
    float4 roots[16];
    float4 woodland_offset;
    uint4 woodland[256];
    float4 duff; // xyz: ECEF camera residual from the whole metre, w: enable
    float4 runoff;
    float4 runoff_e;
    float4 runoff_n;
    float4 rain;
    float4 shower; // wetness, active rain, local seconds, field soil
    AlpineFrame alpine;
};

#include "../../../layers/lighting-gi/shaders/one_light.slang"

// atmosphere-0017: the direct sun at the pixel's own height over the sun terrain shades with
// (the valley floor's): summits see less air at low sun, so a whiter, stronger beam.
float3 sun_height_k(float3 p)
{
    if (rp.sun_h_info.z < 0.5)
        return float3(1.0, 1.0, 1.0);
    float x = sun_height_entry(rp.sun_h_info, rp.camera.xyz, p);
    uint i = uint(x);
    return lerp(rp.sun_h[i].rgb, rp.sun_h[i + 1u].rgb, x - float(i));
}

[[vk::binding(0, 0)]] ConstantBuffer<ResolveParams> rp;
#define DUFF_FRAME rp
#include "../../../layers/ground-litter/shaders/stand_density.slang"
#undef DUFF_FRAME
[[vk::binding(1, 0)]] Texture2D<float4> surface_ldr; // Rgba8UnormSrgb: loads as linear
[[vk::binding(2, 0)]] Texture2D<float> vis_depth;    // reversed Z, 0 = nothing drawn
[[vk::binding(7, 0)]] Texture2D<float> sun_vis;      // light.sun_vis (lighting-gi-0004)
[[vk::binding(8, 0)]] Texture2D<float4> micro_surface;  // terrain_micro.surface: xyz normal (ECEF axes)
[[vk::binding(9, 0)]] Texture2D<float4> micro_material; // terrain_micro.material: albedo ratio, sun factor (< 0: none)
[[vk::binding(10, 0)]] Texture2D<float4> snow_surface;  // snow_ice.surface: cover x albedo x terrain weights, cover
[[vk::binding(11, 0)]] Texture2D<float4> mat_albedo;    // materials.albedo: albedo ratio (mean 1), roughness
[[vk::binding(12, 0)]] Texture2D<float4> mat_normal;    // materials.normal: shading normal (ECEF), w 1 = detail evaluated

// Hook for every ground shading path (materials-0002): the surface detail at this pixel.
// `n` (in: the base normal the pixel is shaded with) becomes the detail normal and the
// returned factor multiplies the albedo. Returns false where materials has no detail.
bool materials_detail(int2 px, inout float3 n, out float3 albedo_ratio)
{
    albedo_ratio = float3(1.0, 1.0, 1.0);
    if (rp.micro.y < 0.5)
        return false;
    float4 mn = mat_normal.Load(int3(px, 0));
    if (mn.w < 0.5)
        return false;
    n = mn.xyz;
    albedo_ratio = mat_albedo.Load(int3(px, 0)).rgb;
    return true;
}
[[vk::binding(13, 0)]] Texture2D<float4> trees_surface; // trees_broadleaf.surface: shade, 1 + direct share (0: none)
[[vk::binding(19, 0)]] Texture2D<float4> flowers_tint; // flowers.tint: far blooms, rgb shade, a cover
[[vk::binding(14, 0)]] Texture2D<float4> grass_surface; // grass.surface: r blade coverage, g r x direct share, b (1 - r) x the canopy's direct share, a canopy coverage
#include "rock_unmix.slang"
[[vk::binding(22, 0)]] Texture2D<float4> geology_rock;  // geology.rock: cover, cell fraction, lithology / 255, valid
[[vk::binding(23, 0)]] Texture2D<float4> rock_albedo;   // geology.rock_albedo: the rock's albedo ratio (quartzite, mean 1), w 1 = evaluated
[[vk::binding(24, 0)]] Texture2D<float4> rock_normal;   // geology.rock_normal: the rock's shading normal (ECEF)
[[vk::binding(40, 0)]] Texture2D<float4> season_ground;  // season.ground (ADR 0130): the ground now over its summer albedo (0: no season pass)
[[vk::binding(26, 0)]] Texture2D<float4> shrubs_surface; // shrubs.surface: shrub and gap radiance (terrain shade units, sun_vis applied), weight
[[vk::binding(15, 0)]] Texture2D<float4> stand_surface; // trees_conifer.stand: stand radiance (terrain shade units, sun_vis applied), weight
[[vk::binding(20, 0)]] Texture2D<float4> sky_vis;       // light.sky_vis: z cosine-weighted sky visibility, w occluders' sun cosine
[[vk::binding(25, 0)]] Texture2D<float4> snow_ground;    // snow_ice.ground (ADR 0038): r cover before canopy hiding
[[vk::binding(21, 0)]] Texture2D<float4> terrain_normal; // terrain.normal: 0.5 + 0.5 x the normal surface_ldr was shaded with (ECEF), w 1

// Use the terrain normal that shaded surface_ldr. The depth derivative can span
// a foreground branch and the ground, flipping a valid normal as the camera jitters.
float3 shading_normal(int2 px, float3 n_face)
{
    float4 t = terrain_normal.Load(int3(px, 0));
    if (t.w < 0.5)
        return n_face;
    return normalize(t.xyz * 2.0 - 1.0);
}

[[vk::binding(27, 0)]] Texture2D<float4> substrate_grid;
[[vk::binding(29, 0)]] Texture2D<float> tree_depth;
[[vk::binding(36, 0)]] Texture2D<float> tree_near; // the trees' fine sun map (ADR 0135)
[[vk::binding(35, 0)]] Texture2DArray<float4> tree_far;
#include "../../../layers/trees-broadleaf/shaders/far_shadow_read.slang"
#include "../../../layers/trees-broadleaf/shaders/plant_sun.slang"

[[vk::binding(33, 0)]] Texture2D<float4> stone_material;
[[vk::binding(32, 0)]] Texture2D<float> block_depth;

float direct_visibility(float3 p, float4x4 projection, Texture2D<float> map, bool contact, out float high_cover)
{
    high_cover = 0.0;
    if (projection[3][3] == 0.0) return 1.0;
    float3 q = mul(projection, float4(p, 1.0)).xyz;
    float edge = max(abs(q.x), abs(q.y));
    if (edge >= .998 || q.z <= 0.0 || q.z >= 1.0) return 1.0;
    float2 uv = (q.xy * float2(.5, -.5) + .5) * 2048.0 - .5;
    int2 base = int2(floor(uv));
    float2 t = frac(uv);
    float shadow = 0.0;
    [unroll] for (int y = 0; y <= 1; ++y)
    [unroll] for (int x = 0; x <= 1; ++x)
    {
        float z = map.Load(int3(base + int2(x,y), 0));
        float blocked = (x == 0 ? 1.0 - t.x : t.x) * (y == 0 ? 1.0 - t.y : t.y)
                * (contact ? smoothstep(.025, .13, (z - q.z) * 1024.0) : smoothstep(.00035, .0009, z - q.z));
        shadow += blocked;
        // Tree projection spans 1024 m along the sun ray. Separate the
        // overhead canopy from contact at the receiver.
        high_cover += blocked * smoothstep(1.5, 5.0, (z - q.z) * 1024.0);
    }
    float weight = 1.0 - smoothstep(.84, .998, edge);
    high_cover *= weight;
    return 1.0 - shadow * weight;
}

// Share of a pixel the stand's plants hide, so litter, rain and runoff stay on the ground. Positive
// alpha is that share; -4 is a mapped tree (ADR 0090); -1 - a is the crowns and their shade over
// class 1 rock (ADR 0025), and off that rock only a tree's shadow.
float stand_hides(float a, bool on_rock)
{
    return a > 0.0 ? saturate(a) : a < -3.5 ? 1.0 : on_rock ? saturate(-1.0 - a) : 0.0;
}

// Share of the grass canopy's pixel that is plants, as the blades it replaces covered it (their
// drawn cover at 10, 30 and 90 degrees of view elevation, tools/handover-audit.py --only=grass).
// Rain darkens the soil between them; without this the field went dark where the blades end.
float canopy_plants(float3 p, float3 n)
{
    float d = length(p);
    float mu = max(dot(n, -p / d), .05);
    return smoothstep(22.0, 54.0, d) * (1.0 - exp(-(.36 + .24 * sqrt(max(1.0 - mu * mu, 0.0)) / mu)));
}

float4 slope_material(float3 pos, float footprint)
{
    float2 uv = float2(2000, 1000) + float2(dot(pos, float3(.93007655, -.36528892, .00662825)),
                               -dot(pos, float3(.23332782, .60783973, .75802921)));
    if (rp.substrate.w < 0.0)
        uv = float2(2000, 1000) + float2(dot(pos, float3(.93030764,-.36451411,.00592450)),
                                       -dot(pos, float3(.23212493,.60479070,.76074420)));
    float edge = min(min(uv.x, uv.y), min(3000.0-uv.x, 2000.0-uv.y));
    if (edge <= 0.0) return 0.0;
    float4 weights = substrate_grid.SampleLevel(substrate_sampler, uv / float2(3000, 2000), log2(max(1.0, footprint)));
    return smoothstep(0.0, 80.0, edge) * weights;
}

// Continuous, piecewise-planar height and exact gradient in one tetrahedron.
float chip_corner(int3 cell)
{
    uint3 a = uint3(cell);
    uint h = (a.x * 73856093u) ^ (a.y * 19349663u) ^ (a.z * 83492791u);
    h = (h ^ (h >> 16)) * 0x7feb352du;
    h = (h ^ (h >> 15)) * 0x846ca68bu;
    return float(h >> 8) / 8388608.0 - 1.0;
}

float4 chip_plane(float3 x, int3 origin)
{
    int3 k = int3(floor(x)) + origin;
    float3 f = frac(x);
    float3 order = step(f.yzx, f);
    float3 first = order * (1.0 - order.zxy);
    float3 last = (1.0 - order) * order.zxy;
    float a = chip_corner(k);
    float b = chip_corner(k + int3(first));
    float c = chip_corner(k + 1 - int3(last));
    float d = chip_corner(k + 1);
    float3 g = first * (b-a) + (1.0-first-last) * (c-b) + last * (d-c);
    return float4(g, a + dot(g, f));
}

float4 chip_plane(float3 x)
{
    return chip_plane(x, int3(0));
}

// A second, fixed scale for persistent joints. The long axes run up the
// wall and into it, with narrow gaps across the strike of the NW slabs.
float bed_joints(float3 pos, float fp, float strength, inout float3 nm)
{
    float w = strength * (1.0 - smoothstep(.6, 2.8, fp));
    if (w < .001) return 1.0;
    float3 east = float3(.93007655, -.36528892, .00662825);
    float3 north = float3(.23332782, .60783973, .75802921);
    float3 up = cross(east, north);
    float3 strike = .921 * east + .389 * north;
    float3 along = .921 * north - .389 * east;
    float3x3 basis = float3x3(strike / 4.7, along / 14.0, up / 19.0);
    float4 fault = chip_plane(mul(basis, pos));
    float3 g = mul(fault.xyz, basis);
    g -= nm * dot(nm, g);
    float width = .092 + fp * length(g);
    float cut = 1.0 - smoothstep(.0, width, abs(fault.w));
    float depth = w * (.092 / width);
    nm = normalize(nm - g * (depth * clamp(fault.w / width, -1.0, 1.0) * cut * 5.0));
    return 1.0 + w * (.047 + .125 * fault.w) - .64 * depth * cut;
}

float wall_fracture(float3 p, int3 cell, float fp, float amount, inout float3 n)
{
    // One fracture volume spans adjacent faces, even across mesh seams.
    float4 joint = chip_plane(p * 2., cell * 2);
    float4 plate = chip_plane(p * 6., cell * 6);
    float keep = 1. - smoothstep(.025,.09,fp);
    float gap = joint.w + .16 * keep * plate.w;
    float width = .09 + 2. * fp;
    float cut = (1. - smoothstep(0., width, abs(gap))) * (.09 / width);
    float3 g = joint.xyz + .48 * keep * plate.xyz;
    n = normalize(n - (g - n * dot(n,g)) * amount * (.22 + .83 * cut * clamp(gap / width, -1., 1.)));
    return lerp(1., (1. + .34 * gap + .25 * keep * plate.w) * (1. - .75 * cut), amount);
}

// Keep a moving band of resolvable stone scales. Only weights vary with
// distance. Each octave has a fixed position and orientation in world space.
float3 broken_face(float3 pos, float fp, float w, float slab, inout float3 nm)
{
    if (w <= .001 || fp >= 6.0) return 1.0;
    float lod = log2(max(.004, 1.32 * fp));
    float3 slope = 0.0;
    float value = 0.0;
    float fissure = 0.0;
    float support = 0.0;
    float pits = 0.0;
    [unroll] for (int i = 1; i < 4; ++i)
    {
        float level = floor(lod) + i;
        float weight = smoothstep(0.0, 1.0, level-lod) * (1.0-smoothstep(2.0, 3.0, level-lod));
        weight *= 1.0 - smoothstep(2.0, 4.0, level);
        support += weight;
        float3x3 basis = float3x3(.36,.48,-.80, -.80,.60,0, .48,.64,.60);
        if ((int(level) & 1) != 0) basis = transpose(basis);
        float4 q = chip_plane(mul(basis, pos) * exp2(-level) + 37.71 * level);
        float seam = 1.0 - smoothstep(0.0, .18, abs(q.w));
        slope += mul(q.xyz, basis) * (weight * (.55 + clamp(q.w * 15.0, -1.0, 1.0) * seam));
        // Sparse weathering pits in the negative tail of the same volume.
        // Resolve at most one additional cavity per point, even at LOD overlap.
        pits = max(pits, weight * smoothstep(.31, .71, -q.w));
        value += weight * q.w;
        fissure += weight * (seam - .14);
    }
    float roughness = clamp(.76 + .10 * fissure, .5, .95);
    nm = normalize(nm - (slope - dot(nm,slope)*nm) * (w * .50 * roughness));
    float pit_gain = 1.0 + slab * (.085 * support - .97 * pits);
    return pit_gain * max(.35, 1.0 + w * (.031 * support + value * float3(.24,.24,.26) - .44 * fissure));
}

// lighting-gi-0010: factor on terrain's sky term from light.sky_vis. The terrain shade
// assumes a flat horizon, whose cosine-weighted visibility is V0 = (1 + n.up) / 2; the
// occluded part V0 - V sees terrain instead, of radiance albedo x (its sun + half the sky)
// / pi, with the surrounding albedo taken as this pixel's (`rho`) and the occluders'
// mean sun cosine from lighting.sun (sky_vis.w).
// Dielectric GGX with correlated Smith masking. The bridge radiance
// conversion already divides by pi. Replace the reflected fraction of
// diffuse direct light before adding the directional lobe.
float3 mineral_sun(float3 n, float3 eye, float rough, float3 diffuse)
{
    float nl = saturate(dot(n, rp.sun.xyz));
    float nv = saturate(dot(n, eye));
    if (nl * nv <= 0.0) return 0.0;
    float3 h = normalize(eye + rp.sun.xyz);
    float nh = saturate(dot(n, h));
    float a2 = pow(clamp(rough, .35, 1.0), 4.0);
    float q = 1.0 + (a2 - 1.0) * nh * nh;
    float vis = .5 / max(.0001, nl * sqrt(nv * nv * (1.0 - a2) + a2) + nv * sqrt(nl * nl * (1.0 - a2) + a2));
    float F = .04 + .96 * pow(1.0 - saturate(dot(eye, h)), 5.0);
    return nl * F * (a2 * vis / (q * q) - diffuse);
}

// How far scrub closes over the rock at camera-relative p (ADR 0120): the height line of
// geology.rock's rib_scrub without its ragged edge.
float scrub_line(float3 p)
{
    float3 x = rp.camera.xyz + p;
    float3 up = normalize(float3(x.xy, x.z * 1.00673950)); // geodetic
    float h = length(x.xy) * length(up.xy) + x.z * up.z - 6378137.0 * sqrt(1.0 - 0.00669437999 * up.z * up.z);
    return rp.camera.w > 0.5 ? 0.0 : 1.0 - smoothstep(2170.0, 2380.0, h);
}

// The terrain bridge denominator must keep its original lighting. Only
// replace incident sky in the final shading, after recovering reflectance.
float3 slope_sky(float3 n, float3 up)
{
    float hemi = 0.6 + 0.4 * dot(n, up);
    if (rp.sky_rest.w < .5) return rp.sky_w.rgb * hemi;
    float3 E = .282095 * rp.sky_lobe[0].rgb
        + .488603 * (n.y * rp.sky_lobe[1].rgb + n.z * rp.sky_lobe[2].rgb + n.x * rp.sky_lobe[3].rgb)
        + 1.092548 * (n.x*n.y * rp.sky_lobe[4].rgb + n.y*n.z * rp.sky_lobe[5].rgb + n.x*n.z * rp.sky_lobe[7].rgb)
        + .315392 * (3.0*n.z*n.z - 1.0) * rp.sky_lobe[6].rgb
        + .546274 * (n.x*n.x - n.y*n.y) * rp.sky_lobe[8].rgb;
    return max(E, 0.0) + rp.sky_rest.rgb * hemi;
}

#include "runoff.slang"

// The first recoil on wet soil is shorter and steeper than a travelling
// wave on pooled water. One potential impact per decimetre cell per half
// second. Its envelope dies before the nearest cell boundary.
float3 soil_strike(float2 q, int2 origin, float time, float footprint, float rain)
{
    float2 grid = q * 10.0;
    int2 id = origin * 10 + int2(floor(grid));
    float tick = time * 2.0 + .5 * chip_corner(int3(id,-1));
    float age = frac(tick);
    if (age >= .30) return 0.0;
    int epoch = int(floor(tick)) & 8191;
    float size = .5 + .5 * chip_corner(int3(id,epoch));
    float strength = saturate(2.0 * rain - size);
    float2 offset = float2(chip_corner(int3(id,epoch+8192)),chip_corner(int3(id,epoch+16384)));
    float2 d = (frac(grid) - .5 - .29 * offset) * .1;
    float r = length(d);
    float fade = strength * smoothstep(.0,.038,age) * (1.0-smoothstep(.06,.30,age))
               * (1.0-smoothstep(.014,.020,r)) * (1.0-smoothstep(.0015,.005,footprint));
    float width = .0016 + .55 * footprint;
    float x = (r - (.002 + .046 * age) * (.62 + .38 * size)) / width;
    float rim = exp(-x*x) * fade * (.0016 / width);
    return float3(d * (rim * x / max(r,.0004)),rim);
}

// A vertical cylinder blocks asin(radius / distance) / pi of the sky
// above flat ground. Restrict the estimate to the neighbourhood of the
// root, where the broad terrain visibility field cannot see the wood.
float root_sky(float3 p, out float litter)
{
    litter = 0.0;
    if (rp.roots[0].w <= 0.0 || dot(p,p) > 67.0*67.0) return 1.0;
    float access = 1.0;
    [loop] for (int i = 0; i < 16; ++i)
    {
        float4 root = rp.roots[i];

        float3 q = root.xyz - p;
        float d2 = dot(q,q);
        if (rp.duff.w > .5 && d2 < 121.0)
        {
            float spread = min(11.0, 2.0 + 26.0 * root.w);
            float weight = smoothstep(.0, .135, root.w) * (1.0 - smoothstep(.11, 1.0, d2 / (spread * spread)));
            litter += (1.0 - litter) * weight;
        }
        if (d2 < 25.0*root.w*root.w)
        {
            float d = sqrt(d2) / root.w;
            access *= 1.0 - asin(1.0 / max(d, 1.0)) * (1.0 - smoothstep(2.0,5.0,d)) / 3.141593;
        }
    }
    return access;
}

float3 sky_term_factor(int2 px, float nu, float3 rho)
{
    if (rp.micro.z < 0.5)
        return float3(1.0, 1.0, 1.0);
    return sky_on_ground(sky_vis.Load(int3(px, 0)), nu, rho, rp.sun_w.rgb, rp.sky_w.rgb, rp.micro.w > 0.5);
}

// The same for what has no ground normal: blades, leaves and the ground right beside a blade.
float3 plant_sky(int2 px)
{
    if (rp.micro.z < 0.5)
        return float3(1.0, 1.0, 1.0);
    return sky_on_level(sky_vis.Load(int3(px, 0)), rp.sun_w.rgb, rp.sky_w.rgb, rp.micro.w > 0.5);
}

#include "../../../layers/ground-litter/shaders/duff.slang"
#include "../../../layers/ground-litter/shaders/fallen_leaves.slang"

// The stand and the shrubs are shaded with the ground's sun and come mixed with their sky light.
// Crowns turn every way, so take their mean cosine to the sun, a half, for the sun's share.
float3 crowns_height_k(float3 p, float vis)
{
    float3 s = 0.5 * vis * rp.sun_w.rgb;
    return lerp(1.0, sun_height_k(p), s / max(s + rp.sky_w.rgb, 1e-6));
}

// Sun and sky left on a far shrub under taller plants, over the light shrubs.surface gave it. That
// already holds light.sun_vis and the crowns' own shade, so (a) the tree maps are asked at the top
// of the oak canopy: only what stands higher counts; and (b) only sun the shrub still has is
// taken. The pass does not publish that share: it is estimated from the shrub's luminance over
// the same terrain albedo in sky light alone, at most the whole sun. A crown in its own or a
// ridge's shade has none left and stays as it is, and the sky's part is never touched.
static const float SHRUB_TOP_M = 5.6; // 1.25 x the 4.5 m oak class (shrubs.slang H_CLASS, hmax)
float3 shade_on_shrub(int2 px, float3 p, float3 shrub, float own_sun, float up_sun, float4x4 to_sun)
{
    float3 up = normalize(p + rp.camera.xyz);
    float3 top = p + SHRUB_TOP_M * up;
    float unused;
    float over = plant_sun(top, to_sun, float4x4(0.0), false, unused) * far_plant_sun(top, to_sun, rp.tree_far, up_sun, false);
    float3 sun = rp.sun_w.rgb * (max(up_sun, 0.0) * own_sun);
    float3 den = terrain_shade(rp.sun_w.rgb, rp.sky_w.rgb, rp.sun.xyz, shading_normal(px, up), up, terrain_normal.Load(int3(px, 0)).w >= 0.5);
    float3 y = float3(0.2126, 0.7152, 0.0722) * surface_ldr.Load(int3(px, 0)).rgb / max(den, 1e-6);
    float lit = saturate((dot(shrub, float3(0.2126, 0.7152, 0.0722)) - dot(y, rp.sky_w.rgb)) / max(dot(y, sun), 1e-6));
    return (sun * (lit * over) + rp.sky_w.rgb) / max(sun * lit + rp.sky_w.rgb, 1e-6);
}

// grass.surface publishes the direct share of a shade as one luminance number. Shade is bluer than
// sunlight, so recover the share per channel from the two sources' own colours.
float3 sun_share(float g)
{
    const float3 luma = float3(0.2126, 0.7152, 0.0722);
    float r = g / max(1.0 - g, 1e-3) * dot(rp.sky_w.rgb, luma) / max(dot(rp.sun_w.rgb, luma), 1e-6);
    float3 a = rp.sun_w.rgb * r;
    return a / max(a + rp.sky_w.rgb, 1e-6);
}

// Sun on a blade, and on the ground among blades near the eye. light.sun_vis traces one hard
// ray from a surface a pixel or two wide, whose
// depth normal is noise, so blades turned black at random. Tufts are porous: take the lit
// fraction of the neighbourhood. Cloud and terrain shadows are smooth here and come through.
float blade_sun(int2 px, float own, float dist)
{
    float sum = 0.0, best = own;
    [unroll] for (int i = 0; i < 8; i++)
    {
        float a = 2.4 * i + .6;
        float s = saturate(sun_vis.Load(int3(px + int2(round(float2(cos(a), sin(a)) * (1.6 + .5 * i))), 0)).x);
        sum += s;
        best = max(best, s);
    }
    // Far tufts are several pixels of one flat strip that shadows itself: only a shadow that
    // covers the whole neighbourhood is real there.
    return lerp(lerp(sum / 8.0, own, .2), best, smoothstep(12.0, 40.0, dist));
}
// The nearest pixel without a blade: what is seen behind a thin one. A blade writes depth, so
// everything looked up by depth at its own pixel belongs to the blade's place.
bool beside_blade(int2 px, uint2 size, out int2 q)
{
    q = px;
    bool found = false;
    [loop] for (int j = 1; j < 12 && !found; ++j)
    {
        float a = float(j) * 2.399963;
        int2 c = clamp(px + int2(round(float2(cos(a), sin(a)) * (1.0 + .16 * float(j * j)))), int2(0), int2(size) - 1);
        if (grass_surface.Load(int3(c, 0)).r <= 0.0)
        {
            q = c;
            found = true;
        }
    }
    return found;
}

float view_distance(int2 px, uint2 size, float z)
{
    float2 ndc = float2((float(px.x) + 0.5) / float(size.x) * 2.0 - 1.0, 1.0 - (float(px.y) + 0.5) / float(size.y) * 2.0);
    float4 h = mul(rp.inv_view_proj, float4(ndc, z, 1.0));
    return length(h.xyz / h.w);
}

// A blade that covers part of its pixel with sky or far land behind it. Haze, clouds and sky come
// by depth later in the frame, so the background's share would stay dark (black dashes along
// thin blades). The resolve writes the blade's share alone, thin_blades_fs adds the rest.
bool blade_over_far(int2 px, uint2 size, float z, float cover, out int2 q)
{
    q = px;
    if (cover <= 0.0 || cover >= 1.0 || z <= 0.0 || !beside_blade(px, size, q))
        return false;
    float zq = vis_depth.Load(int3(q, 0));
    return zq <= 0.0 || (zq * 4.0 < z && view_distance(q, size, zq) > 300.0);
}

[[vk::binding(50, 0)]] Texture2D<float4> finished; // color.hdr with haze, sky and clouds
[shader("fragment")]
float4 thin_blades_fs(VsOut i) : SV_Target0
{
    int2 px = int2(i.pos.xy);
    uint2 size;
    vis_depth.GetDimensions(size.x, size.y);
    float cover = grass_surface.Load(int3(px, 0)).r;
    int2 q;
    if (!blade_over_far(px, size, vis_depth.Load(int3(px, 0)), cover, q))
        discard;
    return float4(finished.Load(int3(q, 0)).rgb * (1.0 - cover), 0.0);
}

static float resolved_sun = 1.0; // the pixel's sun visibility, for ambient_share

float4 resolve_surface(VsOut i)
{
    int2 px = int2(i.pos.xy);
    uint2 size;
    vis_depth.GetDimensions(size.x, size.y);
    float depth = vis_depth.Load(int3(px, 0));
    // Positions for every pixel so the depth-derivative normal is defined in all quads.
    float2 ndc = float2((float(px.x) + 0.5) / float(size.x) * 2.0 - 1.0, 1.0 - (float(px.y) + 0.5) / float(size.y) * 2.0);
    float4 wp = mul(rp.inv_view_proj, float4(ndc, max(depth, 1e-30), 1.0));
    float3 p = wp.xyz / wp.w;
    float footprint = max(length(ddx(p)), length(ddy(p)));
    float3 n = cross(ddx(p), ddy(p));
    float3 n_dd = n; // the depth-derivative normal (n is normalised in place below)
    if (depth <= 0.0)
        return float4(0.0, 0.0, 0.0, 1.0);
    // Wood needs the original self-shadow bias. At a terrain receiver
    // the tree is a separate surface, so we can keep short blockers.
    float4 tr = rp.trees.x > 0.5 ? trees_surface.Load(int3(px, 0)) : float4(0.0);
    float high_cover, unused;
    float4 gb = rp.trees.y > 0.5 ? grass_surface.Load(int3(px, 0)) : float4(0.0, 0.0, 0.0, 0.0);
    // A pixel beside a blade shares its depth quad, so every normal and ray there is the blade's.
    bool by_blade = gb.r > 0.0;
    if (!by_blade && (gb.a > 0.0 || (rp.trees.y > 0.5 && rp.snow.x > 0.5))) // the snow buries the canopy, not the blades
        by_blade = max(max(grass_surface.Load(int3(px + int2(1, 0), 0)).r, grass_surface.Load(int3(px - int2(1, 0), 0)).r),
                       max(grass_surface.Load(int3(px + int2(0, 1), 0)).r, grass_surface.Load(int3(px - int2(0, 1), 0)).r)) > 0.0;
    float own_sun = saturate(sun_vis.Load(int3(px, 0)));
    float incident = (by_blade || (gb.a > .5 && dot(p,p) < 900.0) ? blade_sun(px, own_sun, length(p)) : own_sun) * direct_visibility(p, rp.block_sun, block_depth, false, unused);
    float4x4 to_sun = rp.tree_sun;
    float up_sun = dot(rp.sun.xyz, normalize(rp.camera.xyz));
    float sunlight = incident * plant_sun(p, to_sun, rp.tree_near, tr.a >= 1.0, high_cover)
                   * far_plant_sun(p, to_sun, rp.tree_far, up_sun, tr.a >= 1.0);
    resolved_sun = sunlight;
    int2 behind;
    if (rp.trees.y > 0.5 && blade_over_far(px, size, depth, gb.r, behind))
    {
        float litter_here;
        float open = root_sky(p, litter_here);
        float3 blade = max(surface_ldr.Load(int3(px, 0)).rgb - (1.0 - gb.r) * surface_ldr.Load(int3(behind, 0)).rgb, 0.0);
        return float4(blade * lerp(float3(open), float3(rp.scale.w > 0.5 ? sunlight : 1.0), sun_share(saturate(gb.g / gb.r))) * rp.scale.rgb, 1.0);
    }
    if (rp.trees.x > 0.5)
    {
        // trees-broadleaf-0001: the tree's own shade (terrain's units); light.sun_vis
        // scales its direct share.
        // A grass blade drawn over the tree owns the pixel (grass tests vis.depth, trees
        // included), so trunks stand in the grass.
        bool blade_over = rp.trees.y > 0.5 && grass_surface.Load(int3(px, 0)).r >= 0.5;
        if (tr.a >= 1.0 && !blade_over)
        {
            float3 v = (rp.scale.w > 0.5 ? sunlight : 1.0) * sun_height_k(p);
            // The tree's ambient part includes light off sunlit ground (ground_bounce in
            // leaves.slang, albedo about 0.17 x 0.7): mean normal level, that part goes with the cloud.
            float3 up = normalize(p + rp.camera.xyz);
            float3 bounce = 0.06 * rp.sun_w.rgb * max(dot(up, rp.sun.xyz), 0.0);
            float cloud = rp.scale.w > 0.5 ? sky_vis.Load(int3(px, 0)).y : 1.0;
            // The rest is sky, less what the terrain around the tree hides.
            float3 open = 0.725 * rp.sky_w.rgb;
            float3 ambient = (bounce * cloud + open * plant_sky(px)) / max(bounce + open, 1e-6);
            return float4(tr.rgb * lerp(ambient, float3(v), sun_share(saturate(tr.a - 1.0))) * rp.scale.rgb, 1.0);
        }
    }
    // Approximate forward transmission below a crown with the same
    // 4% umbra term as the leaf shader. Keep local occluders opaque.
    if (rp.substrate.w < 0.0)
        sunlight += incident * (.04 * high_cover);
    float litter;
    float root_access = root_sky(p, litter);
    if (rp.woodland_offset.w > .0)
        litter = stand_cover(p);
    // grass-0002: blades are shaded by grass itself and cover gb.r of the pixel (their
    // direct share is gb.g / gb.r); the canopy covers gb.a of the ground, and ground detail
    // applies only to the rest.
    // A covered pixel belongs to the blade. Do not run its pigment
    // through the rock unmix or relight it with a ground normal.
    if (gb.r >= 1.0 && rp.scale.w < 1.5)
    {
        float3 vis = (rp.scale.w > .5 ? sunlight : 1.0) * sun_height_k(p);
        float3 blade = surface_ldr.Load(int3(px, 0)).rgb;
        return float4(blade * lerp(root_access * plant_sky(px), float3(vis), sun_share(saturate(gb.g))) * rp.scale.rgb, 1.0);
    }
    // Stone has its own reflectance and oriented facets. Skip the remote
    // terrain unmix and broad grass canopy on top of explicit stone.
    // (sky_w.w: the blocks are terrain-micro's talus, shaded by the rock material below)
    if (rp.block_sun[3][3] != 0.0 && rp.sky_w.w < 0.5 && rp.scale.w < 1.5)
    {
        float4 stone = stone_material.Load(int3(px, 0));
        if (stone.w > 0.0 && (rp.snow.x < .5 || snow_surface.Load(int3(px,0)).a == 0.0))
        {
            float3 ns = normalize(terrain_normal.Load(int3(px, 0)).xyz * 2.0 - 1.0);
            float3 up = normalize(rp.camera.xyz + p);
            float3 direct = stone.rgb * saturate(dot(ns, rp.sun.xyz));
            if (rp.sun.w > .5)
                direct += mineral_sun(ns, normalize(-p), stone.w, stone.rgb);
            float3 sky = slope_sky(ns, up) * root_access * sky_term_factor(px, dot(ns,up), stone.rgb);
            float vis = rp.scale.w > .5 ? sunlight : 1.0;
            float3 lit = direct * rp.sun_w.rgb * sun_height_k(p) * vis + stone.rgb * sky;
            if (rp.runoff.w > 0.0)
                lit = surface_runoff(lit, p, ns, footprint, 1.0, vis, 1.0, 0.0);
            // A fractional blade must not switch the whole stone pixel
            // to terrain shading. Preserve the material in the gaps.
            if (gb.r > 0.0)
            {
                float share = saturate(gb.g / gb.r);
                float3 blades = surface_ldr.Load(int3(px, 0)).rgb * lerp(root_access * plant_sky(px), vis * sun_height_k(p), sun_share(share));
                lit = lerp(lit, blades, gb.r);
            }
            return float4(lit * rp.scale.rgb, 1.0);
        }
    }
    float grass_cov = gb.a;
    // Grass alpha includes the soil between clumps. At close range the
    // blades have their own coverage in gb.r, so retain detail in the gaps.
    if (rp.block_local.w > .5 && rp.snow.x < .5)
        grass_cov *= smoothstep(6.0, 16.0, length(p));
    float3 c = surface_ldr.Load(int3(px, 0)).rgb;
    // geology-0001 (ADR 0025): terrain's 38 m albedo is a mix of bare rock (cell fraction f, at
    // the lithology's end member) and the rest; geology.rock says which pixels of the cell are
    // rock (cover e, cell mean f). rock_unmix (stw-geology, shared with the stand) gives the
    // pixel's albedo. The pixel is split, not lerped: c becomes the rest's shade (a_rest) and
    // c_rock the rock's (A_r); the stand covers only the rest, composited at the end as
    // e T_rock + (1 - e) lerp(T_rest, S, w) (ADR 0025 decision 4).
    float talus = 0.0;
    float4 cover = rp.substrate.w > 0.0 ? slope_material(p + rp.substrate.xyz, footprint) : float4(0.0);
    // The mapped slabs already have large-scale bedding in the lidar.
    // Reduce duplicate streaks from the regional material and loose rubble.
    float slab = cover.y * rp.substrate.w * (1.0 - smoothstep(1.5, 4.0, footprint));
    float bed_gain = 1.0;
    float3 ground = c;
    float outcrop = 0.0;
    float loose = 0.0;
    float bank_face = 0.;
    float exposed_bed = 0.;
    float4 bedding = 0.;
    float rock_m = 0.0;
    bool on_rock1 = false; // rest class 1 under the stand: crowns over rock filling the pixel (ADR 0025 amendment)
    float3 c_rock = float3(0.0, 0.0, 0.0);
    float4 rock_nm = float4(0.0, 0.0, 0.0, 0.0); // the rock's material normal, w 1 where evaluated
    float rock_sun = 1.0;                      // direct sun past the rock's own block steps (geology.rock_normal.w)
    if (rp.rock.x > 0.5)
    {
        float4 rk = geology_rock.Load(int3(px, 0));
        float3 nn = normalize(n);
        if (dot(nn, p) > 0.0)
            nn = -nn;
        nn = shading_normal(px, nn); // the normal terrain shaded c with (ADR 0028)
        float3 up = normalize(p + rp.camera.xyz);
        float3 den = terrain_shade(rp.sun_w.rgb, rp.sky_w.rgb, rp.sun.xyz, nn, up, terrain_normal.Load(int3(px, 0)).w >= 0.5);
        float3 rho = max(c / max(den, 1e-6), 1e-4);
        if (rp.block_local.w > 0. && rp.substrate.w == 0.)
        {
            // Canopy alpha includes the ground between blades. Actual
            // blades have separate coverage and receive their own light.
            bank_face = (1. - smoothstep(.48, .84, dot(nn, up)))
                * (1. - saturate(gb.r)) * (1. - smoothstep(.28, .84, footprint));
            // Match the supporting wall to the outcrop slope range.
            if (rp.block_local.w > 1.5)
            {
                exposed_bed = (1. - smoothstep(.66, .93, dot(nn, up))) * (1. - saturate(gb.r))
                    * (1. - smoothstep(18., 32., length(p + rp.block_local.xyz)));
                bank_face = max(bank_face, exposed_bed);
            }
            if (bank_face > .001)
            {
                int3 cell = int3(floor(rp.camera.xyz));
                bedding = chip_plane((rp.duff.xyz + p + float3(cell & 3)) * .25, cell >> 2);
                bank_face = saturate(bank_face * (1. + .47 * bedding.w));
                grass_cov *= 1. - bank_face;
            }
        }
        if (rp.substrate.w > 0.0)
        {
            // Blend toward the local quartzite end member in reflectance space.
            // Keep high frequency variation in lighting, joints and weathering.
            float3 y = float3(.2126, .7152, .0722);
            bed_gain = clamp(.54 * dot(rp.rock_rgb[2].rgb, y) / dot(rho, y), .54, 2.0);
        }
        if (rp.substrate.w < 0.0)
        {
            // LiDAR weights are loose slope, rough outcrop, tree cover, confidence.
            float4 site = slope_material(p + rp.substrate.xyz, footprint);
            float ground_share = site.w * (1.0 - site.z) * smoothstep(35.0, 95.0, length(p));
            float cliff = 1.0 - smoothstep(.52, .88, dot(nn, up));
            float steep = max(cliff, max(rk.x, site.y));
            outcrop = max(steep, site.x) * ground_share;
            loose = site.x;
            float pale = smoothstep(.12, .32, dot(rho, float3(.2126,.7152,.0722)));
            bed_gain = lerp(1.0 - .38 * pale, .24, loose);
        }
        RockMix mix = rock_unmix(rk, rho, rp.rock_rgb);
        if (mix.valid)
        {
            // With cell-mean exposure and no crowns, both components share
            // the measured luminance. A binary stand class would show a 38 m seam.
            bool mean_cover = rp.rock.z > 0.5 && rp.trees.z < 0.5;
            rock_m = mix.e * (1.0 - saturate(gb.r));
            // Loose fragments on shallow, rock-rich ground. Across the mixed
            // cell use the measured ground mean under the grain albedo ratio.
            if (rp.micro.x > 1.5 && mix.lith == 2u && (mean_cover || mix.stand_on_rock))
            {
                // Rock chromaticity at measured luminance.
                float3 y = float3(0.2126, 0.7152, 0.0722);
                ground = den * mix.a_rock * (dot(rho, y) / max(dot(mix.a_rock, y), 1e-5));
                talus = smoothstep(0.25, 0.65, mix.f) * smoothstep(0.55, 0.82, dot(nn, up))
                    * (1.0 - smoothstep(55.0, 150.0, length(p)));
            }
            // the stand marks its class 1 output (alpha -1 - a) where it drew it at full weight
            on_rock1 = mix.stand_on_rock && rp.trees.z > 0.5 && stand_surface.Load(int3(px, 0)).a < -0.5;
            // The rest of a rock cell is ground, not the canopy end member, both where the stand hands
            // over to real trees and in the pockets of tree-on-rock cells: the slope's own cover (ADR
            // 0104, with its texture) runs on between the rocks. The texel's brightness and tan are
            // partly the rock's own: plants between the ledges come darker and greener with the
            // bilinear rock share, and only the foot of real cliffs is bare scree. The rest class is
            // per 38 m cell and showed as squares.
            {
                float y = dot(rho, float3(.2126, .7152, .0722));
                float near_rock = smoothstep(.05, .50, rk.y);
                float3 olive = float3(.80, 1.06, .37) * y;
                float3 rest = lerp(rho, olive, .60 * near_rock) * lerp(1.0, .58, near_rock * smoothstep(.04, .12, y));
                float3 scree = float3(1.17, .97, .61) * clamp(y, .05, .17);
                mix.a_rest = lerp(rest, scree, .75 * smoothstep(.45, .95, rk.y));
            }
            // Below the scrub line (ADR 0120) it is brush, not duff: the texel's paleness and tan are the
            // rock's, so greener with the rock share, and as dark as brush where a bush is a few pixels.
            float low = scrub_line(p);
            float weathered = 1.0;
            if (low > 0.0)
            {
                float3 yw = float3(.2126, .7152, .0722);
                float near_rock = smoothstep(.02, .20, rk.y);
                float3 brush = lerp(rho, float3(.80, 1.06, .37) * dot(rho, yw), .60 * near_rock);
                float cap = min(1.0, .072 / max(dot(brush, yw), 1e-4));
                brush *= lerp(1.0, cap, near_rock * lerp(.5, 1.0, smoothstep(.25, .55, footprint)));
                mix.a_rest = lerp(mix.a_rest, brush, low);
                // Class 0 rock is the unpinned p95 end member, 1.23x the photo (rock_unmix.slang).
                weathered = mix.stand_on_rock ? 1.0 : lerp(1.0, .81, low);
            }
            float f = mix.f;
            uint lith = mix.lith;
            // den * a_rock, not c * min(a_rock / rho, 8): over dark plants the cap cut blue first, lime rock.
            c_rock = mean_cover ? ground : den * mix.a_rock * weathered;
            // Diagnostic for residual slope darkening in the measured reflectance.
            // Only lift the exposed fraction, retaining within-face variation.
            if (rp.rock.w > 0.0 && mean_cover && lith == 2u && rp.micro.x > 1.5)
            {
                float3 y = float3(0.2126, 0.7152, 0.0722);
                float lift = dot(rp.rock_rgb[2].rgb, y) / max(dot(rho, y), 1e-4);
                float slope = dot(nn, up);
                float steep = smoothstep(0.18, 0.6, slope) * (1.0 - smoothstep(0.65, 0.9, slope));
                c_rock *= lerp(1.0, clamp(lift, 1.0, 2.0), rp.rock.w * steep);
            }
            // the quartzite material (geology.rock_albedo, ratio of mean 1): beds, joints,
            // lichen, varnish and grain; its normal shades the rock part below
            float4 ra = rock_albedo.Load(int3(px, 0));
            if (ra.w > 0.5)
            {
                c_rock *= lerp(ra.rgb, 1.0, .86 * slab);
                rock_nm = rock_normal.Load(int3(px, 0));
                rock_sun = rock_nm.w;
                rock_nm.w = 1.0;
            }
            if (!mean_cover)
                c *= lerp(clamp(mix.a_rest / rho, 0.0, 4.0), float3(1.0), saturate(gb.r));
            if (rp.rock.y > 1.5) // --rock-debug coverage: dithered cover (r) and fraction (g), counted offline
            {
                uint hsh = (uint(px.x) * 73856093u) ^ (uint(px.y) * 19349663u);
                hsh = hsh * 747796405u + 2891336453u;
                float u1 = float((hsh >> 8u) & 65535u) / 65536.0;
                float u2 = float(hsh >> 24u) / 256.0 + 0.5 / 256.0;
                return float4(float3(rock_m > u1 ? 1.0 : 0.0, f > u2 ? 1.0 : 0.0, 1.0) * 0.3 * rp.scale.rgb, 1.0);
            }
            if (rp.rock.y > 0.5)
                return float4(float3(rock_m, f, 0.2 * float(lith == 2u)) * 0.3 * rp.scale.rgb, 1.0);
        }
        if (bank_face > .001)
        {
            // A coarse canopy colour can spill over the whole wall.
            // Recover local mineral chroma at the shaded ground luminance.
            float3 y = float3(.2126, .7152, .0722);
            uint id = min(uint(round(rk.z * 255.)) & 15u, 8u);
            float4 parent = rp.rock_rgb[id];
            float3 tint = id > 0u && parent.w > .5 ? parent.rgb : float3(1.);
            float3 lit = tint * den;
            if (exposed_bed > .001)
            {
                float3 mineral = tint / max(dot(tint,y), .01);
                float albedo = clamp(dot(rho,y), .085, .22);
                float3 bed = mineral * albedo * den * (.61 + .21 * bedding.w);
                c = lerp(c, bed, exposed_bed);
                c_rock = lerp(c_rock, bed, exposed_bed);
            }
            c = lerp(c, lit * (dot(c, y) / max(dot(lit, y), 1e-6)), .69 * bank_face);
        }
    }
    // Autumn on terrain's summer albedo (ADR 0130); blades cure in their own layer.
    float4 season = season_ground.Load(int3(px, 0));
    if (season.g > 0.0)
        c *= lerp(season.rgb, float3(1.0, 1.0, 1.0), saturate(gb.r));
    float leaf_days;
    uint leaf_kind = autumn_unpack(season.a, leaf_days);
    if (leaf_kind != AUT_NONE && footprint < 0.08)
    {
        float fallen = 1.0 - autumn_mean(leaf_kind, leaf_days, 4.0, 0.5, 1.0).keep;
        // Drifted: thick under crowns, thin and patchy in the open.
        int3 origin = int3(floor(rp.camera.xyz));
        float3 q = rp.duff.xyz + p;
        float drift = 0.5 + 0.5 * chip_plane(q * 2.0, origin * 2).w;
        // A crown carries about three layers of leaves, so the ground is covered early in the fall.
        float share = (1.0 - exp(-3.0 * fallen)) * (0.16 + 0.42 * drift * drift + 0.42 * saturate(litter)) * (1.0 - smoothstep(0.03, 0.08, footprint));
        if (share > 0.004)
        {
            float3 up = normalize(p + rp.camera.xyz);
            float3 ns = shading_normal(px, up);
            float3 tilt;
            float4 fl = fallen_leaves(q, origin, up, footprint, leaf_kind, share, tilt);
            float3 nl = normalize(ns + tilt);
            float3 lit = fl.rgb * (rp.sun_w.rgb * max(dot(nl, rp.sun.xyz), 0.0) + rp.sky_w.rgb * (0.6 + 0.4 * dot(nl, up)));
            c = lerp(c, lit, fl.w * (1.0 - saturate(gb.r)));
        }
    }
    // snow-ice-0002: the snow part of the pixel is kept apart from the ground's. It carries its
    // own micro-relief (shaded in snow_ice.cover), so materials' soil albedo ratio and normal
    // and the rock material never apply to it; only light.sun_vis and sky_vis do (f_snow).
    float bare = 1.0;
    float3 snow_c = float3(0.0, 0.0, 0.0);
    float3 f_snow = float3(1.0, 1.0, 1.0);
    if (rp.snow.x > 0.5)
    {
        float4 sn = snow_surface.Load(int3(px, 0));
        // Behind a thin blade or an open seed head the snow is the ground's, not what lies under
        // the blade's own position (white cones over bare ground): the nearest pixel beside it.
        int2 q;
        if (gb.r > 0.0 && gb.r < .8 && beside_blade(px, size, q))
            sn = snow_surface.Load(int3(q, 0));
        // Class 1 (crowns over rock, ADR 0025 amendment): the stand's crowns hide the snow
        // themselves, so the rock takes the cover before canopy hiding (ADR 0038 point 3);
        // snow_ice.surface's cover is after it and would hide twice.
        if (on_rock1 && sn.a > 1e-4)
        {
            float s0 = saturate(snow_ground.Load(int3(px, 0)).r);
            sn = float4(sn.rgb * (s0 / sn.a), s0);
        }
        // Intercepted snow leaves a thin skirt near trunks. Open this up
        // during ablation, preserving measured cover beneath an event.
        if (rp.snow.w > 0.0 && root_access < 1.0)
        {
            float shelter = smoothstep(.025, .38, 1.0 - root_access);
            float depth = rp.snow.y * (1.0 - .72 * shelter);
            float eventShare = rp.snow.w / max(.003, rp.snow.y);
            sn *= 1.0 - shelter * eventShare * (1.0 - smoothstep(.003, .055, depth));
        }
        float sa = sn.a * (1.0 - gb.r);
        c *= 1.0 - sa;
        c_rock *= 1.0 - sa;
        bare = 1.0 - sa;
        ground *= 1.0 - sa;
        snow_c = sn.rgb * (1.0 - gb.r);
        // Short-range sky occlusion from visible stems. Reject samples
        // suspended above the receiver and unrelated foreground objects.
        if (rp.trees.y > .5 && sa > .01 && length(p) < 3.0)
        {
            float cover = 0.;
            float3 localUp = normalize(rp.camera.xyz+p);
            for (int j=0; j<8; ++j)
            {
                float a = float(j)*2.399963;
                int2 q = px + int2(round(float2(cos(a),sin(a)) * (1.5 + float(j))));
                q = clamp(q, int2(0), int2(size)-1);
                float blade = grass_surface.Load(int3(q,0)).r;
                if (blade > .0)
                {
                    float2 uv = (float2(q)+.5)/float2(size);
                    float z = vis_depth.Load(int3(q,0));
                    float4 hit = mul(rp.inv_view_proj,float4(uv*float2(2.,-2.)+float2(-1.,1.),z,1.));
                    float3 delta = hit.xyz/max(hit.w,1e-6)-p;
                    float r = length(delta);
                    cover += blade * saturate(dot(delta,localUp)/max(r,1e-5)) * (1.-smoothstep(.003,.025,r));
                }
            }
            snow_c *= 1. - .48 * saturate(cover * .35) * (1.-smoothstep(1.,3.,length(p)));
        }
    }
    // Alpine ground (ADR 0107) replaces terrain, rock and canopy shade where it lies.
    AlpineGround alp;
    alp.w = 0.0;
    alp.bare = 0.0;
    if (rp.alpine.q.w != 0 && rp.scale.w < 1.5)
    {
        float3 na = normalize(n_dd);
        if (dot(na, p) > 0.0) na = -na;
        na = shading_normal(px, na);
        float3 up = normalize(p + rp.camera.xyz);
        alp = alpine_ground(rp.alpine, p, na, up, footprint);
        rock_m *= 1.0 - alp.w;
        grass_cov *= 1.0 - alp.w;
        talus *= 1.0 - alp.w;
        if (alp.w > 0.5) on_rock1 = false;
    }
    float3 f = float3(1.0, 1.0, 1.0);
    // trees-conifer-0018: the bare terrain's shade at the ground normal over its shade at the
    // depth-derivative normal (the stand lights its gaps at the latter), so the stand's mean
    // follows the terrain it replaces.
    float3 stand_k = float3(1.0, 1.0, 1.0);
    if (rp.scale.w > 2.5) // --sky-vis-debug: light.sky_vis visibility as a grey 0.3 albedo
        return float4(0.3 * sky_vis.Load(int3(px, 0)).z * rp.scale.rgb, 1.0);
    if (rp.scale.w > 1.5) // --sun-vis-debug: the term as a grey 0.3 albedo
        return float4(0.3 * sunlight * rp.scale.rgb, 1.0);
    float4 mm = rp.micro.x > 0.5 ? micro_material.Load(int3(px, 0)) : float4(0.0, 0.0, 0.0, -1.0);
    float3 mat_n = float3(0.0, 0.0, 0.0);
    float3 mat_ratio;
    bool mat_on = materials_detail(px, mat_n, mat_ratio);
    // what stands over the ground keeps the painted detail, not the steppe's plants
    float mat_stand = mat_on ? saturate(mat_normal.Load(int3(px, 0)).w - 1.0) : 0.0;
    float3 mat_over = mat_on ? lerp(mat_ratio, float3(1.0, 1.0, 1.0), mat_stand) : float3(1.0, 1.0, 1.0);
    bool mineral = rp.sun.w > .5 && mat_on;
    float rough = mineral ? mat_albedo.Load(int3(px, 0)).w : 1.0;
    float3 spec = 0.0;
    float field_offset = 0.0;
    if (rp.shower.w > .5 && mm.w >= 0.0)
        field_offset = micro_surface.Load(int3(px,0)).w;
    if (mm.w >= 0.0 || mat_on || outcrop > .001 || bank_face > .001 || alp.w > 0.0)
    {
        // terrain-micro: terrain's albedo (its shade over its own sun and sky weights at
        // the depth-derivative normal) times the ground's albedo ratio, shaded with the
        // ground's normal; direct sun times the ground's sun factor and light.sun_vis.
        float nl = length(n);
        n = nl > 0.0 ? n / nl : float3(0.0, 0.0, 0.0);
        if (dot(n, p) > 0.0)
            n = -n;
        float3 ns = shading_normal(px, n);
        float3 up = normalize(p + rp.camera.xyz);
        float3 den = terrain_shade(rp.sun_w.rgb, rp.sky_w.rgb, rp.sun.xyz, ns, up, terrain_normal.Load(int3(px, 0)).w >= 0.5);
        // ground normal and albedo ratio: terrain-micro's grain where it drew one, then
        // materials' detail on top (it was evaluated on the same surface)
        float3 nm = mm.w >= 0.0 ? normalize(micro_surface.Load(int3(px, 0)).xyz) : ns;
        float3 ratio = mm.w >= 0.0 ? mm.rgb : float3(1.0, 1.0, 1.0);
        float sunf = mm.w >= 0.0 ? mm.w : 1.0;
        if (mm.w < 0.0)
            talus = 0.0;
        // The quartzite resolve shades a separate normal. Carry the resolved
        // fragment tilt and direct-light visibility across that split too.
        // The micro normal already includes the terrain slope, so transfer
        // only its tangent departure. At the footprint cutoff nm tends to ns.
        if (rp.micro.x > 1.5 && mm.w >= 0.0 && rock_nm.w > 0.5)
        {
            float3 nr = rock_nm.xyz;
            float3 tilt = nm - ns * dot(nm, ns);
            rock_nm.xyz = normalize(nr + 0.75 * (tilt - nr * dot(tilt, nr)));
            c_rock *= lerp(ratio, 1.0, slab);
        }
        // The trial fragment recipe runs everywhere. Keep the substrate's
        // own material relief outside exposed rock, including on the valley floor.
        bool gaps = rp.block_local.w == 1.0 && rp.snow.x < .5;
        if ((rp.micro.x > 1.5 || gaps) && rp.rock.x > 0.5 && mm.w >= 0.0)
        {
            float weight = smoothstep(0.04, 0.45, rock_m);
            if (gaps && rp.micro.x < 1.5)
            {
                // Prefer fines on level soil and gravel on sloping ground.
                // Only apply this to the exposed gaps between near blades.
                float level = smoothstep(.90, .997, saturate(dot(ns, up)));
                float gap = gb.a - grass_cov;
                weight = 1.0 - gap * level * .72 * (1.0 - weight) * (1.0 - rp.shower.w);
            }
            float3 detail = mat_on ? mat_n - nm : float3(0.0, 0.0, 0.0);
            float3 base = normalize(ns + detail - ns * dot(detail, ns));
            nm = normalize(lerp(base, mat_on ? mat_n : nm, weight));
            ratio = lerp(float3(1.0, 1.0, 1.0), ratio, weight);
            sunf = lerp(1.0, sunf, weight);
        }
        else if (mat_on)
            nm = mat_n;
        if (mat_on)
        {
            ratio *= mat_ratio;
        }
        float3 v = (rp.scale.w > 0.5 ? sunlight : 1.0) * sun_height_k(p);
        // The horizon pass integrates sky over the depth face. Divide
        // by that face's open sky fraction at vertical terrain seams
        // before applying the result to the snow's gentle shading normal.
        float skyCos = dot(ns, up);
        if (snow_c.g > 0. && skyCos > .85 && dot(n, up) < .65)
            skyCos = dot(n, up);
        // In snow the soil beside a blade must not take the sky traced at the blade.
        float3 skf = root_access * (by_blade && rp.snow.x > .5 ? float3(1.0) : sky_term_factor(px, skyCos, c / max(den, 1e-6)));
        // The valley has no local stone grid. Keep both grain bands anchored
        // to integer ECEF metres and fade each before it becomes subpixel.
        if (gaps && footprint < .009 && gb.r < 1.0)
        {
            int3 cell = int3(floor(rp.camera.xyz));
            // Sample fines on the displaced ray hit instead of sliding under gravel.
            float3 q = rp.duff.xyz + p + normalize(p) * field_offset;
            float w = (1.0 - smoothstep(.002,.009,footprint)) * (1.0 - saturate(gb.r));
            float fine = 1.0 - smoothstep(.0006,.0025,footprint);
            float4 clod = chip_plane(q * 46.,cell * 46);
            float4 sand = chip_plane(q * 251.,cell * 251);
            float height = clod.w + .42 * fine * sand.w;
            float proud = smoothstep(.0003,.003,-field_offset * saturate(dot(ns,normalize(-p))));
            w *= 1.0 - .8 * proud;
            float pores = smoothstep(.26,.78,-height);
            float flake = smoothstep(.27,.67,height);
            float3 slope = clod.xyz + fine * .84 * sand.xyz;
            nm = normalize(nm - (slope - nm * dot(slope,nm)) * (.28 * w));
            ratio *= 1.0 + w * (.026 - .54 * pores + flake * float3(.28,.32,.36) + .25 * fine * sand.w);
            rough = lerp(rough, .84 - .28 * flake - .12 * rp.shower.x, w);
        }
        if (rp.block_local.w > 1.5 && footprint < .04 && mat_on)
        {
            // Broken grains weather into the surrounding soil. Use the same
            // fixed field as the nearby clasts, with finer, shallower cuts.
            float w = (1.0 - smoothstep(.012, .04, footprint)) * (1.0 - saturate(grass_cov));
            float3 q = p + rp.block_local.xyz;
            float4 patch = chip_plane(q * 6.0);
            float grit = w * smoothstep(-.57, .36, patch.w);
            float3 chips = broken_face(q * 2.0, footprint * 2.0, .87 * grit, .85 * grit, nm);
            ratio *= chips * (1.0 + w * patch.w * float3(.17, .23, .27));
            rough = lerp(rough, clamp(.74 - .24 * (chips.g - 1.0), .47, .94), grit);
        }
        if (rp.substrate.w > 0.0)
        {
            // Transfer part of the older soft relief to the angular field.
            float replace_weight = (.55 + .36 * cover.y) * cover.w * (1.0 - smoothstep(1.5, 4.0, footprint));
            float3 east = float3(.93007655, -.36528892, .00662825);
            float3 north = float3(.23332782, .60783973, .75802921);
            float3 bed = normalize(-.30 * east + .71 * north + .64 * up);
            float3 base = normalize(lerp(ns, bed, .75 * slab * smoothstep(.66, .93, dot(ns, bed))));
            nm = normalize(lerp(nm, base, replace_weight));
            ratio = lerp(ratio, 1.0, slab);
            float3 before = nm;
            float mask = cover.w * (.64 + .36 * smoothstep(.10, .62, rock_m));
            float3 chips = broken_face(p + rp.substrate.xyz, footprint, mask * rp.substrate.w * (1.0 - .5 * slab), slab, nm);
            chips *= bed_joints(p + rp.substrate.xyz, footprint, mask * rp.substrate.w, nm);
            ratio *= chips;
            if (rock_nm.w > .5)
            {
                rock_nm.xyz = normalize(lerp(rock_nm.xyz, base, replace_weight) + nm - before);
                c_rock *= chips;
            }
        }
        if (bank_face > .001)
        {
            // Resolve metre-scale fractures in 3D on steep faces where
            // a horizontal colour sample can span many metres of wall.
            int3 cell = int3(floor(rp.camera.xyz));
            float3 q = rp.duff.xyz + p;
            float4 block = chip_plane(q, cell);
            float4 joint = chip_plane(q * 4., cell * 4);
            float fine = 1. - smoothstep(.035, .13, footprint);
            float gap = bedding.w + .08 * block.w;
            float width = .035 + .3 * footprint;
            float seam = (1. - smoothstep(0., width, abs(gap))) * (.035 / width);
            float3 g = (bedding.xyz + .32 * block.xyz) * (.15 + .49 * seam * clamp(gap / width, -1., 1.))
                + block.xyz * (.06 + .07 * bedding.w) + fine * .047 * joint.xyz;
            nm = normalize(nm - bank_face * (g - nm * dot(nm, g)));
            float value = .031 + .24 * bedding.w + .13 * block.w - .58 * seam + fine * .12 * joint.w;
            ratio *= 1. + bank_face * value;
            rough = lerp(rough, .72 + .17 * seam, bank_face);
            if (exposed_bed > .001)
            {
                float joint_gain = wall_fracture(q, cell, footprint, exposed_bed, nm);
                ratio *= joint_gain;
                c_rock *= joint_gain;
                if (rock_nm.w > .5) rock_nm.xyz = normalize(lerp(rock_nm.xyz, nm, exposed_bed));
            }
        }
        if (outcrop > .001)
        {
            float3 q = p + rp.substrate.xyz;
            float3 before = nm;
            float3 chips = broken_face(q, footprint, outcrop * (1.0 + .26 * loose), outcrop * .86, nm);
            float4 cut = chip_plane(q * .09);
            float seam = 1.0 - smoothstep(.0, .12 + .09 * footprint, abs(cut.w));
            float w = outcrop * (1.0 - loose) * (1.0 - smoothstep(2.0, 6.0, footprint));
            float3 slope = cut.xyz * (w * .28 * clamp(cut.w * 10.0, -1.0, 1.0));
            nm = normalize(nm - slope + dot(slope, nm) * nm);
            chips *= 1.0 + w * (.08 + .18 * cut.w - .55 * seam);
            chips *= lerp(float3(1.0), bed_gain * lerp(float3(1.04,.96,.90), float3(.92,.98,1.06), loose), outcrop);
            ratio *= chips;
            if (rock_nm.w > .5)
            {
                rock_nm.xyz = normalize(rock_nm.xyz + nm - before);
                c_rock *= chips;
            }
        }
        if (alp.w > 0.0)
        {
            float w = alp.w * (1.0 - saturate(gb.r)); // blades keep their share
            nm = normalize(lerp(nm, alp.n, w));
            float4 ft = flowers_tint.Load(int3(px, 0));
            c = lerp(c * ratio, lerp(alp.albedo * den * bare, ft.rgb, ft.a * (1.0 - alp.bare)), w);
            ratio = 1.0;
            sunf = lerp(sunf, 1.0, w);
            rough = lerp(rough, alp.rough, w);
        }
        float3 num = rp.sun_w.rgb * max(dot(nm, rp.sun.xyz), 0.0) * sunf * v + slope_sky(nm, up) * skf;
        f = ratio * num / max(den, 1e-6);
        if (mineral)
            spec = mineral_sun(nm, normalize(-p), rough, c * ratio / max(den, 1e-6)) * rp.sun_w.rgb * sunf * v
                 * bare * (1.0 - saturate(grass_cov)) * (1.0 - saturate(gb.r));
        c = lerp(c, ground, talus);
        rock_m *= 1.0 - talus;
        // as gsky below: the sky beside a blade was traced from the blade's depth quad
        f_snow = (rp.sun_w.rgb * max(dot(ns, rp.sun.xyz), 0.0) * v + slope_sky(ns, up) * (by_blade ? float3(root_access) : skf)) / max(den, 1e-6);
        float3 num_n = rp.sun_w.rgb * max(dot(n, rp.sun.xyz), 0.0) * v + slope_sky(n, up) * skf;
        stand_k = clamp(num / max(num_n, 1e-6), 0.5, 2.0);
        if (grass_cov > 0.0)
        {
            // The depth quad can span a needle and the meadow behind it.
            // Use the stored ground normal on both sides of the light ratio.
            float3 k = rp.sky_w.rgb * (0.6 + 0.4 * dot(ns, up));
            // grass.surface b is the direct share the canopy pass actually shaded with: its tuft
            // shade must not darken the sky's part a second time.
            float gs = saturate(gb.b / max(1.0 - gb.r, 1e-3));
            // sky_vis there was traced from a normal without meaning: the ground beside every
            // stem went black in dashes.
            float3 gsky = by_blade ? root_access * plant_sky(px) : skf;
            float3 g = lerp(slope_sky(ns, up) * gsky / max(k, 1e-6), v, sun_share(gs));
            // Beyond the blades the standing steppe (materials) carries the canopy's plants. The
            // canopy's sun and sky parts already hold its own shade, so each is scaled alone.
            if (mat_stand > 0.0)
            {
                float turn = max(dot(mat_n, rp.sun.xyz), 0.0) / max(dot(ns, rp.sun.xyz), 0.1);
                g = lerp(g, mat_ratio * lerp(slope_sky(mat_n, up) * skf / max(k, 1e-6), v * turn, sun_share(gs)), mat_stand);
            }
            f = lerp(f, g, grass_cov);
        }
    }
    else if (rp.scale.w > 0.5)
    {
        float nl = length(n);
        n = nl > 0.0 ? n / nl : float3(0.0, 0.0, 0.0);
        if (dot(n, p) > 0.0)
            n = -n; // face the camera
        n = shading_normal(px, n);
        float3 up = normalize(p + rp.camera.xyz);
        float ndl = max(dot(n, rp.sun.xyz), 0.0);
        float3 s = rp.sun_w.rgb * ndl;
        float3 k = rp.sky_w.rgb * (0.6 + 0.4 * dot(n, up));
        float3 v = sunlight * sun_height_k(p);
        float3 den = s + k;
        float3 skf = root_access * (by_blade && rp.snow.x > .5 ? float3(1.0) : sky_term_factor(px, dot(n, up), c / max(den, 1e-6)));
        f = select(den > 1e-6, (s * v + slope_sky(n, up) * skf) / max(den, 1e-6), float3(1.0, 1.0, 1.0));
        f_snow = by_blade ? (s * v + slope_sky(n, up) * root_access) / max(den, 1e-6) : f;
    }
    if (gb.r > 0.0)
    {
        float3 vb = (rp.scale.w > 0.5 ? sunlight : 1.0) * sun_height_k(p);
        float share = saturate(gb.g / gb.r);
        f = lerp(f, lerp(root_access * plant_sky(px), float3(vb), sun_share(share)), saturate(gb.r));
    }
    float3 snow_out = snow_c * f_snow; // added to the ground and rock parts alike (both were scaled by 1 - sa)
    float3 outc = c * f + snow_out + spec;
    float shrubCover = 0.;
    float stand_keep = 1.; // ADR 0095: shrubs.surface.a over 1 is the share the shrubs own; the stand keeps the rest
    if (rp.trees.w > 0.5)
    {
        // shrubs-0002: shrubs and the ground between them over the rest, before the stand
        // In snow the shrub pass supplies exposed crowns only.
        float4 sb = shrubs_surface.Load(int3(px, 0));
        float3 under = float3(1.0);
        if (sb.a > 0.0 && rp.scale.w > 0.5 && own_sun > 0.0 && !on_rock1)
        {
            under = shade_on_shrub(px, p, sb.rgb, own_sun, up_sun, to_sun);
            // The mapped conifers' traced shadow below scales the whole pixel, 180 to 255 m out on
            // top of the tree map: the shrub takes the darker of the two, not both.
            float traced = rp.trees.z > 0.5 ? stand_surface.Load(int3(px, 0)).a : 0.0;
            if (traced < -1.0 && traced > -3.5)
                under /= max(max(under, 1.0 - saturate(-1.0 - traced)), 1e-4);
        }
        sb.rgb *= crowns_height_k(p, sunlight);
        // The thicket estimate includes the soil between crowns. Transfer
        // it to the local ground only where the grass layer has coverage.
        // Match the explicit woody sprays disappearing over 15 to 36 m.
        stand_keep = 1. - saturate(sb.a - 1.);
        float local = smoothstep(.0, .25, gb.a) * (1. - smoothstep(15., 36., length(p)));
        shrubCover = on_rock1 ? 0. : saturate(sb.a) * (1. - local);
        if (shrubCover > 0.)
        {
            float3 shrub = sb.rgb * under * mat_over * stand_k + snow_out;
            outc = lerp(outc, lerp(shrub, sb.rgb, smoothstep(0.0, .03, rp.snow.y)), shrubCover * (1. - saturate(gb.r)));
        }
    }
    if (rp.trees.z > 0.5)
    {
        // trees-conifer-0015: the stand over terrain's shading; materials' albedo ratio
        // (mean 1) still carries the sub-stand detail.
        float4 st = stand_surface.Load(int3(px, 0));
        st.rgb *= crowns_height_k(p, sunlight);
        if (st.a > 0.0 && !on_rock1)
            // ADR 0025: the stand reads geology.rock itself, so st.a is its share of the non-rock
            // part; the rock part (below) is e of the pixel however dense the stand.
            outc = lerp(outc, st.rgb * mat_over * stand_k, st.a * stand_keep * (1. - saturate(gb.r)));
    }
    if (rock_m > 0.0 || on_rock1) // geology-0001: the rock part of the pixel
    {
        float3 rock_spec = spec;
        float3 f_rock = f;
        if (rock_nm.w > 0.5)
        {
            // shaded with the rock material's normal, over the same terrain weights
            float3 n0 = n_dd;
            float nl = length(n0);
            n0 = nl > 0.0 ? n0 / nl : float3(0.0, 0.0, 0.0);
            if (dot(n0, p) > 0.0)
                n0 = -n0;
            n0 = shading_normal(px, n0); // the denominator matches terrain's shade (ADR 0028)
            float3 up = normalize(p + rp.camera.xyz);
            float3 den = terrain_shade(rp.sun_w.rgb, rp.sky_w.rgb, rp.sun.xyz, n0, up, terrain_normal.Load(int3(px, 0)).w >= 0.5);
            float3 v = (rp.scale.w > 0.5 ? sunlight : 1.0) * sun_height_k(p);
            float3 skf = root_access * sky_term_factor(px, dot(n0, up), c_rock / max(den, 1e-6));
            float3 nr = rock_nm.xyz;
            if (rp.micro.x > 1.5 && mm.w >= 0.0)
                v *= mm.w;
            if (mineral)
                rock_spec = mineral_sun(nr, normalize(-p), rough, c_rock / max(den, 1e-6)) * rp.sun_w.rgb * v * rock_sun * bare;
            f_rock = (rp.sun_w.rgb * max(dot(nr, rp.sun.xyz), 0.0) * v * rock_sun + slope_sky(nr, up) * skf) / max(den, 1e-6);
        }
        if (on_rock1)
        {
            // ADR 0025 amendment (class 1): the stand's crowns and their shadows over the ground,
            // lerp(T, S, a). The ground T is rock where the outcrop's own edge says so and soil
            // and brush in its pockets: rock filling every class 1 cell ended in 38 m squares.
            float4 st = stand_surface.Load(int3(px, 0));
            st.rgb *= crowns_height_k(p, sunlight);
            outc = lerp(lerp(outc, c_rock * f_rock + snow_out + rock_spec, rock_m), st.rgb * mat_over * stand_k, saturate(-1.0 - st.a) * (1. - saturate(gb.r)));
        }
        else
            outc = rock_m * (c_rock * f_rock + snow_out + rock_spec) + (1.0 - rock_m) * outc;
    }
    if (rp.trees.z > 0.5)
    {
        // The mapped conifers (ADR 0090): a tree covers rock and ground alike (alpha -4); off
        // class 1 their shadows darken whatever stands there (alpha -1 - share).
        float4 st = stand_surface.Load(int3(px, 0));
        st.rgb *= crowns_height_k(p, sunlight);
        if (st.a < -3.5)
            outc = lerp(outc, st.rgb, 1.0 - saturate(gb.r));
        else if (st.a < -1.0 && !on_rock1)
            outc *= 1.0 - saturate(-1.0 - st.a) * (1.0 - saturate(gb.r));
    }
    if (rp.substrate.w > 0.0)
    {
        float3 gain = float3(1.0);
        gain *= lerp(float3(1.0), float3(.91, .88, .88), cover.x);
        gain *= lerp(1.0, bed_gain, .78 * cover.y);
        gain *= lerp(float3(1.0), float3(.30, .32, .33), cover.z);
        gain *= lerp(float3(1.0), float3(1.09, .95, .98), cover.w * (1.0 - saturate(cover.y + cover.z + rock_m)));
        outc += max(outc - snow_out, 0.0) * (gain - 1.0) * rp.substrate.w;
    }
    if (litter > .001 && bare > .0 && gb.r < 1.0 && rp.scale.w < 1.5)
    {
        float3 ns = normalize(terrain_normal.Load(int3(px,0)).xyz * 2.0 - 1.0);
        float exposed = 1.0 - saturate(gb.r);
        if (rp.trees.z > .5) exposed *= 1.0 - stand_keep * stand_hides(stand_surface.Load(int3(px,0)).a, on_rock1);
        exposed *= 1.0 - shrubCover;
        float3 floor_lit = forest_floor(px, p, ns, footprint, litter * exposed, root_access, sunlight, rock_m, outc, bare, snow_out);
        outc = floor_lit;
    }
    // Rain collects in shallow, level hollows. Split ECEF into integer
    // metres and a local residual so the centimetre field stays put.
    if (rp.shower.x > 0.0 && rp.scale.w < 1.5 && bare > 0.0 && rp.runoff.w <= 0.0)
    {
        float3 up = normalize(rp.camera.xyz + p);
        float3 ns = shading_normal(px, up);
        float wet = rp.shower.x * bare * root_access;
        float exposed = 1.0 - saturate(gb.r);
        if (rp.trees.z > .5) exposed *= 1.0 - stand_keep * stand_hides(stand_surface.Load(int3(px,0)).a, on_rock1);
        exposed *= (1.0 - shrubCover) * (1.0 - grass_cov * canopy_plants(p, ns));
        float3 q = rp.duff.xyz + p + normalize(p) * field_offset;
        int3 origin = int3(floor(rp.camera.xyz));
        float basin = 0.0;
        if (footprint < .6)
            basin = chip_plane(q,origin).w * (1.0 - smoothstep(.18,.6,footprint));
        float grit = 0.0;
        if (footprint < .04)
            grit = chip_plane(q * 13.,origin * 13).w * (1.0 - smoothstep(.008,.04,footprint));
        // Ground dries in patches. Hollows of several metres and whole
        // aspects of tens of metres hold water after the rest has paled.
        if (footprint < 48.0)
        {
            int3 near8 = origin >> 3;
            int3 near64 = origin >> 6;
            float hold = chip_plane((q + float3(origin & 7)) / 8.0, near8).w * (1.0 - smoothstep(1.5,6.0,footprint))
                       + chip_plane((q + float3(origin & 63)) / 64.0, near64).w * (1.0 - smoothstep(12.,48.,footprint));
            wet = saturate(wet + 1.5 * wet * (1.0 - wet) * hold);
        }
        float saturation = saturate(wet * (.91 - .32 * basin - .2 * grit));
        float3 substrate = max(outc - snow_out, 0.0);
        // Soil saturation follows the bed. A moving blade must not
        // inherit the moisture pattern of whichever patch is behind it.
        // Moist over dry reflectance of the valley and mountain soil series
        // (docs/research/measured-optics.md): 0.36 to 0.50 red, 0.28 to 0.42 blue.
        outc -= substrate * saturation * lerp(float3(.60,.64,.69), float3(.38), saturate(rock_m)) * exposed;
        // Keep grass clumps and proud grains above the reflective film.
        float4 micro = mm.w >= 0.0 ? micro_surface.Load(int3(px,0)) : float4(ns,0.);
        float relief = micro.w * saturate(dot(ns,normalize(-p)));
        float pool = smoothstep(.18,.50,-basin - .28 * grit + .6 * (wet-1.0) + clamp(44.0 * relief,-.38,.22));
        float film = (.24 + .76 * pool) * smoothstep(.97,.999,dot(ns,up)) * wet * exposed
                   * (1.0 - .86 * grass_cov) * (1.0 - smoothstep(.035,.16,footprint));
        if (film > .001)
        {
            float3 eye = normalize(-p);
            float3 nf = normalize(lerp(micro.xyz, up, .1 + pool * .88));
            float crown = 0.0;
            if (footprint < .016 && rp.shower.y > 0.)
            {
                // Project along the dominant up axis. Keep enough precision
                // for millimetre waves even at continental ECEF distances.
                float3 a = abs(up);
                float3 u = a.z > max(a.x,a.y) ? float3(1,0,0) : float3(0,0,1);
                float3 v = a.x > a.y ? float3(0,1,0) : float3(1,0,0);
                if (u.x > .5) v = float3(0,1,0);
                float3 local = q + float3(origin & 1023);
                float2 hit = 0.0;
                if (pool > .01)
                    hit = pool * rain_impacts(float2(dot(local,u),dot(local,v)),rp.shower.z,footprint,rp.shower.y);
                if (footprint < .005)
                {
                    int2 base = int2(u.x > .5 ? origin.x : origin.z, v.x > .5 ? origin.x : origin.y);
                    float3 splash = soil_strike(float2(dot(q,u),dot(q,v)),base,rp.shower.z,footprint,rp.shower.y);
                    hit += splash.xy;
                    crown = splash.z;
                }
                float3 slope = u * hit.x + v * hit.y;
                nf = normalize(nf + slope - up * dot(up,slope));
            }
            float nv = saturate(dot(nf,eye));
            float fresnel = .0204 + .9796 * pow(1.0-nv,5.0);
            float3 reflected = slope_sky(nf,up) * root_access
                             * (.32 + .68 * smoothstep(-.02,.38,dot(reflect(-eye,nf),up)));
            outc += film * (fresnel + .42 * crown * (1.0 - fresnel)) * (reflected - max(outc - snow_out,0.0));
        }
    }
    // Meltwater darkens recently uncovered soil. Preserve snow radiance.
    if (rp.snow.z > 0.0)
    {
        float exposed = (1.0 - saturate(gb.r)) * (1.0 - shrubCover);
        if (rp.trees.z > .5) exposed *= 1.0 - stand_keep * stand_hides(stand_surface.Load(int3(px,0)).a, on_rock1);
        exposed *= 1.0 - grass_cov * canopy_plants(p, shading_normal(px, normalize(rp.camera.xyz + p)));
        outc -= max(outc - snow_out, 0.0) * (.32 * rp.snow.z * bare * exposed);
    }
    if (rp.runoff.w > 0.0 && rp.scale.w < 1.5)
    {
        float3 ns = normalize(terrain_normal.Load(int3(px,0)).xyz * 2.0 - 1.0);
        if (rock_nm.w > .5) ns = normalize(lerp(ns,rock_nm.xyz,saturate(rock_m)));
        float exposed = bare * (1.0 - saturate(gb.r));
        if (rp.trees.z > .5) exposed *= 1.0 - stand_keep * stand_hides(stand_surface.Load(int3(px,0)).a, on_rock1);
        exposed *= 1.0 - shrubCover;
        // terrain_micro reports the ray offset in metres, negative for
        // protruding grains. Project onto the bed normal for film depth.
        float relief = mm.w >= 0.0 ? -micro_surface.Load(int3(px,0)).w * saturate(dot(ns, normalize(-p))) : 0.0;
        outc = surface_runoff(outc, p, ns, footprint, saturate(rock_m), sunlight, exposed, relief);
    }
    return float4(outc * rp.scale.rgb, 1.0);
}

// ADR 0115: the ambient share of the pixel's luminance for lighting.local, + 2 where blades,
// leaves or wood cover it.
float ambient_share(int2 px, float3 p)
{
    float v = rp.scale.w > 0.5 ? resolved_sun : 1.0;
    float plant = 0.0, lit = 0.5, amount = 1.0;
    float4 tr = rp.trees.x > 0.5 ? trees_surface.Load(int3(px, 0)) : float4(0.0);
    float4 gb = rp.trees.y > 0.5 ? grass_surface.Load(int3(px, 0)) : float4(0.0);
    if (tr.a >= 1.0)
    {
        plant = 1.0;
        lit = tr.a - 1.0;
        amount = 0.35; // the crown's own optical depth already holds most of it
    }
    else
    {
        float3 yw = float3(.2126, .7152, .0722);
        float3 up = normalize(p + rp.camera.xyz);
        float3 n = shading_normal(px, up);
        float s = dot(rp.sun_w.rgb, yw) * max(dot(n, rp.sun.xyz), 0.0);
        float k = dot(rp.sky_w.rgb, yw) * (0.6 + 0.4 * dot(n, up));
        lit = s / max(s + k, 1e-6);
        lit = lerp(lit, saturate(gb.b / max(1.0 - gb.r, 1e-3)), gb.a);
        lit = lerp(lit, saturate(gb.g / max(gb.r, 1e-3)), gb.r);
        plant = gb.r > 0.5 ? 1.0 : 0.0;
        // Far tufts carry the stand's mean; only clump-scale shade is left to add.
        amount = lerp(1.0, 0.3, gb.r * smoothstep(12.0, 60.0, length(p)));
    }
    return 2.0 * plant + amount * (1.0 - lit) / max(1.0 - lit + lit * v, 1e-4);
}

[shader("fragment")]
float4 resolve_fs(VsOut i) : SV_Target0
{
    float4 c = resolve_surface(i);
    int2 px = int2(i.pos.xy);
    uint2 size;
    vis_depth.GetDimensions(size.x, size.y);
    float2 ndc = float2((float(px.x) + 0.5) / float(size.x) * 2.0 - 1.0, 1.0 - (float(px.y) + 0.5) / float(size.y) * 2.0);
    float4 wp = mul(rp.inv_view_proj, float4(ndc, max(vis_depth.Load(int3(px, 0)), 1e-30), 1.0));
    c.a = ambient_share(px, wp.xyz / wp.w);
    return c;
}

// ---- app.present: color.display scaled to the target, plus the overlay text ----

struct PresentParams
{
    uint4 dims; // source w, h, target w, h
    uint4 text; // columns, rows, pixel scale (0 = no overlay), target encodes sRGB
};

[[vk::binding(3, 0)]] ConstantBuffer<PresentParams> pp;
[[vk::binding(4, 0)]] Texture2D<float4> display; // camera-optics: sRGB-encoded bytes
[[vk::binding(5, 0)]] StructuredBuffer<uint> text;
[[vk::binding(6, 0)]] StructuredBuffer<uint2> font;

static const float3 PALETTE[6] = {
    float3(1.0, 1.0, 1.0),    // white
    float3(0.45, 1.0, 0.45),  // green: within budget
    float3(1.0, 0.88, 0.30),  // yellow: near budget
    float3(1.0, 0.40, 0.35),  // red: over budget
    float3(0.62, 0.62, 0.62), // grey: placeholder
    float3(0.40, 0.88, 1.0),  // cyan: headings
};

float to_linear(float c)
{
    return c <= 0.04045 ? c / 12.92 : pow((c + 0.055) / 1.055, 2.4);
}

float3 display_linear(uint2 p)
{
    float3 c = display.Load(int3(int2(p), 0)).rgb;
    return float3(to_linear(c.r), to_linear(c.g), to_linear(c.b));
}

float to_srgb(float c)
{
    return c <= 0.0031308 ? c * 12.92 : 1.055 * pow(c, 1.0 / 2.4) - 0.055;
}

[shader("fragment")]
float4 present_fs(VsOut i) : SV_Target0
{
    uint2 p = uint2(i.pos.xy);
    uint2 src = min(uint2(float2(p) * float2(pp.dims.xy) / float2(pp.dims.zw)), pp.dims.xy - 1u);
    float3 c;
    if (all(pp.dims.xy == 2u * pp.dims.zw))
    {
        // Resolve the entire 2x2 footprint in linear light before drawing the HUD.
        uint2 q = 2u * p;
        float3 mean = 0.25 * (display_linear(q) + display_linear(q + uint2(1, 0))
                            + display_linear(q + uint2(0, 1)) + display_linear(q + uint2(1, 1)));
        c = float3(to_srgb(mean.r), to_srgb(mean.g), to_srgb(mean.b));
    }
    else
        c = display.Load(int3(int2(src), 0)).rgb;
    uint scale = pp.text.z;
    if (scale > 0u)
    {
        uint2 q = p / scale;
        if (q.x >= 4u && q.y >= 4u)
        {
            uint2 r = q - 4u;
            uint col = r.x / 6u;
            uint row = r.y / 9u;
            if (col < pp.text.x && row < pp.text.y)
            {
                uint cell = text[row * pp.text.x + col];
                uint ch = cell & 0xffu;
                if (ch != 0u)
                {
                    c *= 0.35;
                    uint gx = r.x % 6u;
                    uint gy = r.y % 9u;
                    if (gx < 5u && gy >= 1u && gy < 8u)
                    {
                        uint bit = (gy - 1u) * 5u + gx;
                        uint2 g = font[min(ch, 127u)];
                        uint w = bit < 32u ? g.x : g.y;
                        if (((w >> (bit & 31u)) & 1u) != 0u)
                            c = PALETTE[min((cell >> 8u) & 0xffu, 5u)];
                    }
                }
            }
        }
    }
    if (pp.text.w != 0u)
        c = float3(to_linear(c.r), to_linear(c.g), to_linear(c.b));
    return float4(c, 1.0);
}

#include "blocks.slang"
#include "snowfall.slang"
