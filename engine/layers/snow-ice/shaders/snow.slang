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
    float4 wind2;           // xy: storm drift wind 2, downwind (east, north); z, w: drift fade distances (m)
    float4 drift;           // drift map: x cells per side, y cell (m), z number of grid offsets
    float4 domain; // unit storm centre and inverse chord radius
    float4 shaded; // depth (m), liquid saturation, age (days), recent drainage
    float4 sunny;
    float4 plants; // canopy fraction, loading east/north wind m/s, thaw
    float4 bed[2];
    float4 weather;
    float4 trackCount;
    float4 steps[64];
    float4 lay_rel;  // xyz: camera minus the lay field's anchor (m); w: 1 when built
    float4 lay_e;    // xyz: anchor east; w: 1 / cells per side
    float4 lay_n;    // xyz: anchor north; w: melt season (0 to 1)
    float4 lay_cell; // xyz: cell size of the three grids (m); w: dust load of old snow
    float4 lay_oct;  // xyz: finest noise octave baked into each grid; w: 1 when lay_map holds thickness (src/depth.rs)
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
[[vk::binding(11, 0)]] Texture2D<float4> terrain_normal;
[[vk::binding(14, 0)]] Texture2D<float> sun_vis; // light.sun_vis: no glints in shadow
[[vk::binding(10, 0)]] StructuredBuffer<int2> drift_offs;  // emergent cells that can reach a point (src/pass.rs drift_offsets)

// Snow surface height (m) at anchor-local x from the emergent tufts that can reach it: per
// tuft a mound round its base and, per storm wind, a tail downwind that rises to its peak at a
// third of its length and tapers (the fence-drift profile shape), widening downwind. Summed
// (drifts merge) and soft-capped.
float3 drift_profile(float2 x)
{
    float cell = F.egrid.y;
    float N = F.egrid.z;
    int2 c0 = int2(floor(x / cell + 0.5 * N));
    float sum = 0.0;
    float2 cover = 0.0;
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
                float mound = exp(-dot(d, d) / (2.0 * sm * sm));
                sum += F.e_basis_n.w * h_e * mound;
                // Filter the narrower, porous tuft footprint onto the drift grid.
                // Store obstruction and its height moment so sun direction stays live.
                float density = mound * mound * h_e / (h_e + sm);
                cover += density * float2(1.0, h_e);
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
    return float3(0.3 * (1.0 - exp(-sum / 0.3)), cover);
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
    drift_out.Store(id.xy, float4(drift_profile(x), 0.0));
}

#include "bed.slang"

// Where snow lies (src/lay.rs): r rank, g rank deviation lost in the texel, b steep share,
// a sun dose / 2; one layer per grid, 4 m, 12 m and 36 m cells.
[[vk::binding(20, 0)]] Texture2DArray<float4> lay_map;

struct Lay
{
    float w;     // 1 where the field is known
    float z;     // rank, unit variance over about 1 km
    float sd;    // rank deviation inside the footprint
    float steep; // share of the ground too steep to hold snow
    float dose;  // the day's direct sun, flat open ground = 1
    float baked; // finest noise octave the rank already holds
};

Lay lay_at(float3 p, float foot)
{
    Lay o = (Lay)0;
    if (F.lay_rel.w == 0.0)
        return o;
    float3 q = F.lay_rel.xyz + p;
    float2 x = float2(dot(q, F.lay_e.xyz), dot(q, F.lay_n.xyz)) * F.lay_e.w;
    [unroll] for (uint k = 0u; k < 3u; ++k)
    {
        float2 uv = x / F.lay_cell[k];
        float w = (1.0 - o.w) * (1.0 - smoothstep(0.45, 0.5, max(abs(uv.x), abs(uv.y))));
        if (w > 0.0)
        {
            float4 t = lay_map.SampleLevel(lin, float3(uv + 0.5, float(k)), log2(max(foot / F.lay_cell[k], 1.0)));
            o.z += w * (t.r - 0.5) * 7.0; // lay::Z_SPAN
            o.sd += w * t.g * 1.5;        // lay::S_SPAN
            o.steep += w * t.b;
            o.dose += w * t.a * 2.0;
            o.baked += w * F.lay_oct[k];
            o.w += w;
        }
    }
    return o;
}

// Snow thickness on the terrain (src/depth.rs), same grids: r sqrt(thickness / 8 m), g cover,
// b cosine of the slope, a sun dose / 2. Mips are area means of thickness and cover. Each grid ends
// 490 m inside its border: slides from outside and the 500 m means are missing there.
struct SnowPack
{
    float w;     // 1 where the field is known
    float d;     // thickness (m)
    float cover; // share of the footprint where the snow is over the ground's roughness
    float cosine;
    float dose;
    float top;   // coarsest noise octave left to the shader (two cells)
};

SnowPack pack_at(float3 p, float foot)
{
    SnowPack o = (SnowPack)0;
    float3 q = F.lay_rel.xyz + p;
    float2 x = float2(dot(q, F.lay_e.xyz), dot(q, F.lay_n.xyz)) * F.lay_e.w;
    [unroll] for (uint k = 0u; k < 3u; ++k)
    {
        float2 uv = x / F.lay_cell[k];
        float w = (1.0 - o.w) * (1.0 - smoothstep(0.36, 0.42, max(abs(uv.x), abs(uv.y)))) * F.lay_rel.w;
        if (w > 0.0)
        {
            float4 t = lay_map.SampleLevel(lin, float3(uv + 0.5, float(k)), log2(max(foot / F.lay_cell[k], 1.0)));
            o.d += w * t.r * t.r * 8.0; // depth::D_MAX
            o.cover += w * t.g;
            o.cosine += w * t.b;
            o.dose += w * t.a * 2.0;
            o.top += w * (log2(F.lay_cell[k]) + 9.0);
            o.w += w;
        }
    }
    return o;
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

// Sparkle (after snow-ice-0007): ice facets that mirror the sun to the eye. A pixel sees
// k ~ Poisson(lambda) facets of its planet-fixed cell in the half-vector's bin, so the
// highlight is lobe x k / lambda: the mean stays the smooth lobe at every distance (ADR 0010).
// Facets per m^2 (UNVERIFIED: 0.5 to 1 mm grains, a few faces each), GGX alpha of their
// normals (assumed broad), and the sun's angular diameter as the bin (rad).
static const float FACETS = 3.0e6;
static const float FACET_ALPHA = .6;
static const float SUN_BIN = .0093;

// Poisson draw with mean lam from a uniform u: inverse CDF, normal above 12.
float poisson_inv(float lam, float u)
{
    if (lam > 12.0)
    {
        float t = sqrt(-2.0 * log(max(min(u, 1.0 - u), 1e-7)));
        float z = t - (2.515517 + t * (.802853 + t * .010328)) / (1.0 + t * (1.432788 + t * (.189269 + t * .001308)));
        return max(round(lam + sqrt(lam) * (u < .5 ? -z : z)), 0.0);
    }
    float p = exp(-lam), c = p, k = 0.0;
    for (uint i = 1u; i < 32u; i++)
    {
        float more = c < u ? 1.0 : 0.0;
        p *= lam / float(i);
        c += more * p;
        k += more;
    }
    return k;
}

float glint_ratio(int3 lp, uint lvl, int3 hb, float pdir)
{
    float edge = exp2(float(lvl)) / 256.0;
    float lam = max(FACETS * edge * edge * pdir, 1e-9);
    uint3 h = pcg3d(uint3(lp >> int(lvl)) ^ pcg3d(uint3(hb) + uint3(lvl * 0x9e3779b9u, 0x85ebca6bu, 0xc2b2ae35u)));
    return poisson_inv(lam, (float(h.x >> 8u) + .5) / 16777216.0) / lam;
}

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
    // A depth step at a tile skirt can look like a cliff even on a
    // meadow. Use the underlying slope for both exposure and shading.
    if (dot(n, up) < 0.65)
    {
        float4 t = terrain_normal.Load(int3(px, 0));
        float3 terrain = t.xyz * 2.0 - 1.0;
        if (t.w > 0.5 && dot(terrain, up) > 0.85)
            n = normalize(terrain);
    }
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
        age = lerp(age, r.w * 255.0 * 0.25, wb); // every texel holds an age (src/pass.rs region_mips)
        depth4 = r.z * r.z * wb; // B = sqrt(d / 4 m)
    }

    // Summer: only what the slides left in the clefts. Everything else is done here.
    if (F.lay_oct.w > 0.5 && F.lay_n.w > 0.0 && f_ground <= 0.0 && F.domain.w == 0.0 && pack_at(p, foot).cover < 0.002)
    {
        out_snow.Store(id.xy, float4(0.0, 0.0, 0.0, 0.0));
        out_ground.Store(id.xy, float4(0.0, 0.0, 0.0, 0.0));
        return;
    }
    float compression = 0.;
    float accumulation = 0.;
    float tread = 0.;
    float loose = .5;
    if (F.bed[0].w > 0. && dist < 6.)
    {
        float2 uv = float2(dot(F.bed[0],float4(p,1.)),dot(F.bed[1],float4(p,1.)));
        float4 local = bed_map.SampleLevel(lin,uv,0.)*(1.-smoothstep(4.,6.,dist));
        // Filter the measured bed slope independently of triangle size.
        // Contact shadows and the silhouette still use displaced depth.
        float2 du = float2(1./512.,0.);
        float ge = bed_map.SampleLevel(lin,uv+du,0.).x-bed_map.SampleLevel(lin,uv-du,0.).x;
        float gn = bed_map.SampleLevel(lin,uv+du.yx,0.).x-bed_map.SampleLevel(lin,uv-du.yx,0.).x;
        float3 slope = 256.*(ge*F.bed[0].xyz+gn*F.bed[1].xyz);
        float4 t = terrain_normal.Load(int3(px,0));
        float3 base = t.xyz*2.-1.;
        if (t.w > .5 && dot(base,up) > .75)
            n = normalize(lerp(n,normalize(base-slope),1.-smoothstep(4.,6.,dist)));
        loose = saturate(.5+local.z*19.+local.x*5.);
        compression = local.y;
        if (compression > .06)
        {
            uint slot = uint(bed_map.Load(int3(uv*512.,0)).w*.5);
            if (slot > 0u)
            {
                float4 t = F.steps[slot-1u];
                float2 d = (uv-float2(F.bed[0].w,F.bed[1].w))*12.8 - t.xy;
                float2 toe = float2(cos(t.z),sin(t.z));
                float2 side = float2(-toe.y,toe.x);
                float x = dot(d,toe), y = dot(d,side);
                // Interrupt the tread at the waist and at crumbled edges.
                float heel = smoothstep(-.06,-.025,x);
                float phi = 220.*(x+lerp(-.23,.36,heel)*abs(y));
                float detail = smoothstep(.18,.75,compression)*(1.-smoothstep(.002,.008,max(length(dx),length(dy))/float(k)));
                detail *= smoothstep(.004,.023,abs(x+.046))*(1.-smoothstep(.034,.054,abs(y)));
                detail *= saturate(1.4-1.38*loose);
                float2 dir = toe+lerp(-.23,.36,heel)*sign(y)*side;
                float3 axis = 12.8*(dir.x*F.bed[0].xyz+dir.y*F.bed[1].xyz);
                n = normalize(n+axis*(.19*sin(phi)*detail));
                tread = detail*cos(phi);
            }
        }
        accumulation = local.x;
        depth4 = max(0.,depth4+.25*accumulation);
    }
    float originalLoad = saturate(1.0 - age / F.relief.w) * float(f_ground > 0.0);
    float pockets = 0.0;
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
                if (lambda >= 0.5 && lambda <= 4.0) pockets += 0.48 * m * g.x;
                // gnoise3 includes the reciprocal octave size. Its gradient
                // is per lattice unit, and the lattice has 256 units per metre.
                grad += (F.relief.x * pow(lambda, F.relief.y) * m * 256.0) * g.yzw;
            }
        }
        grad -= dot(grad, up) * up;
        n_snow = normalize(n - grad);
    }
    float eventWet = 0.0;
    float stormDepth = 0.0;
    float caught = 0.0;
    if (F.domain.w > 0.0)
    {
        float extent = 1.0 - smoothstep(0.6, 1.0, length(up-F.domain.xyz)*F.domain.w);
        float3 east = float3(-sin(lon),cos(lon),0.0);
        float3 north = cross(up,east);
        // Equator-facing ground receives more of the prescribed daily
        // shortwave dose. No dependency on the current viewing direction.
        float exposure = saturate(0.52 - sign(lat)*dot(n,north));
        // Wetness and age belong to the snow: a side melted out (both 0) has no say in them
        // (src/storm.rs aspect).
        float4 pack = lerp(F.shaded,F.sunny,exposure);
        pack.yz = lerp(F.shaded.yz,F.sunny.yz,exposure*F.sunny.x/max(pack.x,1e-6));
        // Ground facing downwind is sheltered. Reuse the filtered height field
        // for local pockets, so cover edges stay attached during melt.
        float lee = clamp(dot(n,east*F.plants.y+north*F.plants.z)*0.095,-0.38,0.38);
        float h = pack.x * extent * clamp(1.0 + lee + pockets,0.25,1.75);
        float share = 1.0 - exp(-h / 0.028);
        eventWet = pack.y * share;
        caught = F.plants.x * extent;
        // Mean age of the snow in view: bare ground has none (src/storm.rs age_over).
        float old = f_ground * (1.0 - share);
        age = (share*pack.z + old*age) / max(share + old,1e-6);
        f_ground += (1.0 - f_ground) * share;
        depth4 += h * 0.25;
        stormDepth = h;
    }

    float skyAccess = 1.0, sunAccess = 1.0;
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
            n_snow = normalize(n_snow - g3*smoothstep(4.,6.,dist));
            // Short contact shadow only. Longer shadows belong to lighting.
            float contact = fade * (1.0 - smoothstep(10., 18., dist));
            if (contact > 0.0)
            {
                float cover = drift_map.SampleLevel(lin, uv, 0.0).g;
                skyAccess -= .32 * contact * saturate(cover);
                float2 sun = float2(dot(F.sun.xyz,F.e_basis_e.xyz),dot(F.sun.xyz,F.e_basis_n.xyz));
                float rise = max(0.,dot(F.sun.xyz,n));
                float obstruction = 0.;
                for (uint k = 0u; k < 4u; k++)
                {
                    float t = float(k) + .5;
                    float2 tuft = drift_map.SampleLevel(lin, uv + sun * (t/dn), 0.0).gb;
                    float height = tuft.y / max(tuft.x, .001);
                    obstruction += tuft.x * saturate(1.0 - t * dc * rise / max(height, .001));
                }
                sunAccess = exp(-.55 * contact * obstruction);
            }
        }
    }

    // Sub-data cover (planet-fixed noise, band-limited by the footprint).
    // Shedding (snow-ice-0002): steep ground keeps only part of the cell's cover, at any F
    // (before, a fully covered cell stayed white on cliffs): the expected cover is
    // f_ground (1 - SHED steep), and the noise threshold below distributes it.
    float steep = saturate((F.shape.z - dot(n, up)) / (F.shape.z - F.shape.w));
    // Below one cell the pixel's own normal finds ledges; beyond it the baked share holds
    // the cliffs a coarse normal has averaged away.
    bool thick = F.lay_oct.w > 0.5;
    Lay lay = (Lay)0;
    if (!thick)
        lay = lay_at(p, foot);
    SnowPack pk = (SnowPack)0;
    if (thick)
        pk = pack_at(p, foot);
    steep = lerp(steep, max(steep, lay.steep), lay.w * smoothstep(1.0, 6.0, foot));
    // Fresh snow clings to cracks and ledges; settled snow has left the faces.
    float settled = smoothstep(1.0, 8.0, age);
    float shed = lerp(F.shape.y, 0.97, settled);
    // Nothing lies on vertical faces and undersides (src/lib.rs OVERHANG_COS).
    float f_eff = f_ground * (1.0 - shed * steep) * smoothstep(0.0, 0.17, dot(n, up));
    float s = f_eff;
    float thin = 0.0; // 1 at the edge of a drift, 0 in its middle
    if (pk.w < 1.0 && F.cam_frac.w > 0.5 && f_eff > 0.0 && f_eff < 0.995 && lay.w > 0.99)
    {
        // Rank by terrain, then by the noise octaves it does not hold. Unit variance is shared
        // between both; what the footprint averages away widens the threshold instead, so the
        // mean stays F at every distance.
        uint no = uint(F.misc.w);
        float var_all = 0.0, var_fine = 0.0;
        for (uint o = 0u; o < no; o++)
        {
            float amp = asfloat(F.off[o].w);
            var_all += amp * amp;
            var_fine += float(F.oct[o].w) < lay.baked ? amp * amp : 0.0;
        }
        // On faces the snow that stays sits in cracks and on ledges, not in fields.
        float g_terrain = (1.0 - 0.9 * steep) * sqrt(var_all - var_fine);
        float norm = rsqrt(g_terrain * g_terrain + var_fine);
        g_terrain *= norm;
        float fc = clamp(f_eff, 0.001, 0.999);
        float zf = atanh(2.0 * fc - 1.0) / 0.851;
        float z = g_terrain * lay.z;
        float lost = g_terrain * g_terrain * lay.sd * lay.sd;
        // On faces the pattern runs level, four times longer than high: ledges. The height is
        // planet-fixed to centimetres (the anchor's tangent plane plus the sphere's drop).
        // Rock faces only (a stretched pattern smears on a snow slope), blended in.
        LatticePoint3 lf = lp;
        float ledge = smoothstep(0.6, 0.9, steep);
        float mix_rms = rsqrt(ledge * ledge + (1.0 - ledge) * (1.0 - ledge));
        if (ledge > 0.0)
        {
            float3 q = F.lay_rel.xyz + p;
            float2 qh = float2(dot(q, F.lay_e.xyz), dot(q, F.lay_n.xyz));
            float h = dot(q, cross(F.lay_e.xyz, F.lay_n.xyz)) + dot(qh, qh) / (2.0 * 6374000.0);
            lf.p = (lp.p >> 2) + int3(0, 0, int(round(h * 256.0)));
            lf.sub = 0.0;
        }
        bool open = abs(z + zf) < 3.5 * (sqrt(var_fine) * norm + g_terrain * lay.sd) + 0.25;
        for (uint o = 0u; o < no; o++)
        {
            uint w = F.oct[o].w;
            if (open && float(w) < lay.baked)
            {
                float amp = asfloat(F.off[o].w) * norm;
                float m = saturate((exp2(float(w) - 8.0) / foot - 2.0) * 0.5);
                if (m > 0.0)
                {
                    OctaveSeed3 os;
                    os.s = F.oct[o].xyz;
                    os.off = F.off[o].xyz;
                    float g = 0.0;
                    if (ledge > 0.0)
                        g += ledge * gnoise3(lf, w, os).x;
                    if (ledge < 1.0)
                        g += (1.0 - ledge) * gnoise3(lp, w, os).x;
                    z -= amp * m * F.alb_aged.w * mix_rms * g; // low noise holds snow, as below
                }
                lost += amp * amp * (1.0 - m * m);
            }
        }
        s = phi((z + zf) / sqrt(lost + 0.0009)); // lay::EDGE_SD squared, edges about 0.1 m wide
        thin = 1.0 - smoothstep(0.1, 1.1, z + zf);
    }
    else if (pk.w < 1.0 && F.cam_frac.w > 0.5 && f_eff > 0.0 && f_eff < 1.0)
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
    if (thick && f_ground > 0.0 || thick && F.lay_n.w > 0.0)
    {
        if (pk.w > 0.0)
        {
            // Roughness the snow has to bury (depth::roughness), and the storm's own fall on it.
            float rough = lerp(0.015, 0.30, saturate((0.77 - pk.cosine) / 0.13));
            float cover = clamp(pk.cover, 0.0, 0.9995);
            cover = clamp(1.0 - (1.0 - cover) * (1.0 - tanh(stormDepth * smoothstep(0.55, 0.77, pk.cosine) / rough)), 0.0005, 0.9995);
            // Ground roughness as a height: r = rough atanh(u), u uniform from the octaves below
            // two cells. Snow shows where its thickness is over r. On walls the ground lies in
            // level ledges, and flatter spots inside a cell hold first.
            float wall = smoothstep(0.80, 0.66, pk.cosine);
            LatticePoint3 lw = lp;
            if (wall > 0.0)
            {
                float3 q = F.lay_rel.xyz + p;
                float2 qh = float2(dot(q, F.lay_e.xyz), dot(q, F.lay_n.xyz));
                float h = dot(q, cross(F.lay_e.xyz, F.lay_n.xyz)) + dot(qh, qh) / (2.0 * 6374000.0);
                lw.p = (lp.p >> 2) + int3(0, 0, int(round(h * 256.0)));
                lw.sub = 0.0;
            }
            float mixRms = rsqrt(wall * wall + (1.0 - wall) * (1.0 - wall));
            uint no = uint(F.misc.w);
            float z = 0.0, all = 0.0, kept = 0.0;
            for (uint o = 0u; o < no; o++)
            {
                uint w = F.oct[o].w;
                // Flatter spectrum than depth itself on open ground: clods and stones break the edge up.
                // Nothing rougher than 2 m there; longer drifts are in the thickness.
                float amp = asfloat(F.off[o].w) * exp2((8.0 - float(w)) * 0.3 * (1.0 - wall)) * saturate(lerp(9.0, pk.top, wall) + 1.0 - float(w));
                float m = saturate((exp2(float(w) - 8.0) / foot - 2.0) * 0.5);
                all += amp * amp;
                if (amp * m > 0.0)
                {
                    OctaveSeed3 os;
                    os.s = F.oct[o].xyz;
                    os.off = F.off[o].xyz;
                    float g = 0.0;
                    if (wall > 0.0)
                        g += wall * gnoise3(lw, w, os).x;
                    if (wall < 1.0)
                        g += (1.0 - wall) * gnoise3(lp, w, os).x;
                    z += amp * m * mixRms * F.alb_aged.w * g;
                    kept += amp * amp * m * m;
                }
            }
            z *= rsqrt(max(all, 1e-9));
            kept /= max(all, 1e-9);
            z -= wall * 2.5 * (dot(n, up) - pk.cosine) * (1.0 - smoothstep(1.0, 4.0, foot));
            float zc = atanh(2.0 * cover - 1.0) / 0.851;
            float fine = phi((zc - z) / sqrt(1.0 - kept + 0.0016));
            // Thickness here, and how much of the ground shows through it: light dies out in a
            // centimetre or two of snow.
            float u01 = clamp(phi(z), 0.0, 0.999);
            float t = rough * (atanh(cover) - atanh(u01));
            float veil = 1.0 - exp(-max(t + 0.004, 0.0) / 0.010);
            float sharp = smoothstep(0.3, 0.9, kept);
            float si = fine * lerp(1.0, veil, sharp);
            thin = exp(-max(t, 0.0) / 0.05) * sharp;
            // Plants: the fitted share F also counts what stands out of the snow. Near the eye
            // the grass is drawn, so its part is left out there. At most 0.3: over the valley the fit also
            // counts roads and roofs, which this world does not have (estimate).
            float open = max(tanh(max(4.0 * depth4, 1e-4) / 0.015), 0.02);
            float plants = min(1.0 - f_ground / open, 0.3) * smoothstep(0.66, 0.80, pk.cosine);
            plants *= F.egrid.x > 0.5 ? smoothstep(30.0, 160.0, dist) : 1.0;
            if (plants > 0.0 && f_ground > 0.0)
            {
                LatticePoint3 lv = lp;
                lv.p += int3(F.relief_off.yzx);
                float v = 0.0, va = 0.0, vk = 0.0;
                for (uint o = 0u; o < no; o++)
                {
                    uint w = F.oct[o].w;
                    if (w >= 7u && w <= 10u)
                    {
                        float m = saturate((exp2(float(w) - 8.0) / foot - 2.0) * 0.5);
                        va += 1.0;
                        vk += m * m;
                        if (m > 0.0)
                        {
                            OctaveSeed3 os;
                            os.s = F.oct[o].xyz;
                            os.off = F.off[o].xyz;
                            v += m * F.alb_aged.w * gnoise3(lv, w, os).x;
                        }
                    }
                }
                float zv = atanh(2.0 * clamp(1.0 - plants, 0.001, 0.999) - 1.0) / 0.851;
                si *= phi((zv - v / sqrt(va)) / sqrt(1.0 - vk / va + 0.04));
            }
            s = lerp(s, si * smoothstep(0.0, 0.17, dot(n, up)), pk.w);
            lay.w = pk.w;
            lay.dose = pk.dose;
        }
    }
    float s_ground = s;
    s *= vis;

    float fa = age / (age + F.alb_fresh.w);
    float3 alb = lerp(F.alb_fresh.rgb, F.alb_aged.rgb, fa);
    alb *= (1.+.075*tread) * (1. - compression*float3(.12,.09,.05));
    alb *= 1.0 - eventWet * float3(.095,.078,.062);
    // Dust gathers on the surface as snow melts down: most on sunny ground and along the
    // thinning edge, in patches. exp(-u sqrt(kappa load)): Kokhanovsky et al. 2018.
    if (F.lay_cell.w > 0.0 && lay.w > 0.0)
    {
        float load = F.lay_cell.w * settled * lay.w * saturate(0.06 + 0.28 * saturate(lay.dose - 0.4) + 0.8 * thin + 0.4 * pockets);
        alb *= exp(-sqrt(load * float3(0.665, 1.0, 1.888))); // lay::DUST_KAPPA
    }
    // Packed grains below the drift band. Filter on the longer surface
    // differential so a shallow view cannot resolve across a footprint.
    float grain = 0.0;
    float patch = 0.0;
    if (s > 0.0 && F.cam_frac.w > 0.5 && F.relief.x > 0.0 && dist < 40.0)
    {
        float surface = max(dist * F.camera.w, max(length(dx), length(dy)) / float(k));
        float3 slope = float3(0.0);
        for (uint j = 0u; j < 3u; ++j)
        {
            uint w = j == 0u ? 4u : (j == 1u ? 2u : 1u);
            float cell = exp2(float(w));
            float keep = smoothstep(2.5, 5.0, cell / (256.0 * surface));
            if (keep > 0.0)
            {
                OctaveSeed3 os;
                os.s = F.oct[j].xyz;
                os.off = F.off[j].xyz;
                float4 g = gnoise3(lp, w, os);
                float strength = keep * (1.0 - 0.55 * eventWet) * (.46+1.13*loose);
                slope += g.yzw * (cell * strength * (.025 + .022 * float(j)));
                grain += strength * g.x;
                if (j == 0u) patch = g.x * keep;
            }
        }
        // Quarter the lattice spacing for small clumps in a close view.
        // Shift unsigned coordinates so the low bits wrap across faces
        // without a floating point world-position conversion.
        float fine = smoothstep(2.5, 5.0, (2.0 / 1024.0) / max(surface, 1e-5));
        if (fine > 0.)
        {
            LatticePoint3 small;
            small.p = asint((asuint(lp.p) << 2u) + uint3(floor(lp.sub * 4.)));
            small.sub = frac(lp.sub * 4.);
            OctaveSeed3 os;
            os.s = F.oct[3].xyz;
            os.off = F.off[3].xyz;
            float4 g = gnoise3(small, 1u, os);
            float strength = fine * (1. - eventWet) * (.72+.77*loose);
            slope += g.yzw * (.25 * strength);
            grain += 1.4 * strength * g.x;
        }
        n_snow = normalize(n_snow - slope + dot(slope,n_snow)*n_snow);
    }
    // A broad forward lobe at grazing incidence. Its azimuth term
    // averages to zero over a ring of directions around the local normal.
    float3 view = -p / max(dist, 1e-4);
    float nlSun = saturate(dot(n_snow, F.sun.xyz));
    float nv = saturate(dot(n_snow, view));
    float az = nlSun * nv - dot(view, F.sun.xyz);
    float spread = clamp(.42 + .22 * eventWet + .14 * patch, .28, .76);
    float direct = nlSun * (1.0 + spread * az * (1.0 - nv) * (1.0 - nlSun));
    float3 L = sunAccess * F.sun_w.rgb * direct + skyAccess * F.sky_w.rgb * (0.6 + 0.4 * dot(n_snow, up));
    // Longer paths through compacted snow preferentially lose red light.
    float pocket = saturate(-accumulation*21.+compression*.35);
    L *= 1.-pocket*float3(.31,.19,.07);
    float3 halfDir = normalize(view+F.sun.xyz);
    float glint = pow(saturate(dot(halfDir,n_snow)),180.+200.*eventWet);
    L += F.sun_w.rgb*sunAccess*nlSun*glint*(.12+.55*eventWet);
    L *= lerp(float3(.90,.93,.98),float3(1.07,1.05,1.02),loose);
    L *= 1.0 + .082 * clamp(grain, -1.5, 1.5);
    float3 lit = alb * L;
    if (nlSun > 0.0 && s > 0.0)
    {
        float nh = saturate(dot(n_snow, halfDir));
        float a2 = FACET_ALPHA * FACET_ALPHA;
        float dd = nh * nh * (a2 - 1.0) + 1.0;
        float D = a2 / (3.14159265 * dd * dd);
        float Fr = .0184 + .9816 * pow(1.0 - saturate(dot(view, halfDir)), 5.0);
        // Smith masking, separable; the 4 n.l n.v of the BRDF is folded in.
        float gl = nlSun + sqrt(a2 + (1.0 - a2) * nlSun * nlSun);
        float gv = nv + sqrt(a2 + (1.0 - a2) * nv * nv);
        float lobe = 3.14159265 * Fr * D * nlSun / (gl * gv);
        float level = log2(max(foot * 256.0, 1.0));
        uint l0 = uint(level);
        int3 hb = int3(floor(halfDir / SUN_BIN));
        float pdir = D * nh * SUN_BIN * SUN_BIN;
        float k = lerp(glint_ratio(lp.p, l0, hb, pdir), glint_ratio(lp.p, l0 + 1u, hb, pdir), level - float(l0));
        lit += F.sun_w.rgb * (lobe * k * (1.0 - .7 * compression) * sunAccess * saturate(sun_vis.Load(int3(px, 0))));
    }
    out_snow.Store(id.xy, float4(s * lit, s));
    // Interception: crowns hold new snow for about 2 days after a snowfall of at least 3 mm
    // SWE (the field's age resets there), unloading linearly (Hedstrom and Pomeroy 1998:
    // most intercepted snow unloads or sublimates within days). No temperature yet.
    float load = saturate(1.0 - age / F.relief.w);
    float canopy = load * float(s_ground > 0.0);
    if (F.domain.w > 0.0)
        canopy = caught + (1.0 - caught) * originalLoad;
    out_ground.Store(id.xy, float4(s_ground, alb.g, depth4, canopy));
}
