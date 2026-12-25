// Where the plants of the standing steppe stand (ADR 0103): the integer lattices, the baked
// densities and the ground grid. Shared by the per-pixel steppe (steppe.slang) and the drawn
// plants (../steppe_plants.slang), so both put the same plant in the same place. The includer
// declares `F` with the steppe_* members, `ground` and `density`.

static const float SHRUB_H = 1.0;   // tallest plant (m)
static const float TUFT_H = 0.62;

float cell_noise(int2 c, uint seed)
{
    return rand01(pcg3d(uint3(asuint(c.x), asuint(c.y), seed)).x);
}

// Value noise in [-1, 1] of the absolute lattice point (cell, fraction).
float field_noise(int2 i, float2 f, uint seed)
{
    float2 u = f * f * (3.0 - 2.0 * f);
    float a = lerp(cell_noise(i, seed), cell_noise(i + int2(1, 0), seed), u.x);
    float b = lerp(cell_noise(i + int2(0, 1), seed), cell_noise(i + int2(1, 1), seed), u.x);
    return lerp(a, b, u.y) * 2.0 - 1.0;
}

// Field of wavelength 2^shift units at `du` units from the camera's lattice point.
float field_at(float2 du, uint shift, uint seed)
{
    int2 cam = int2(F.steppe_ij.xy);
    float span = float(1u << shift);
    float2 x = (float2(cam & int2((1 << shift) - 1)) + du) / span;
    float2 fl = floor(x);
    return field_noise((cam >> shift) + int2(fl), x - fl, seed);
}

float2 lattice_uv(float3 x)
{
    return float2(dot(F.steppe_ri.xyz, x) + F.steppe_ri.w, dot(F.steppe_rj.xyz, x) + F.steppe_rj.w);
}

// One plant per cell leaves the cell edges bare, and rows of edges read as planted lanes. Each
// stratum therefore grows in two lattices: the cube grid (I, J) and the same grid turned by the
// 3-4-5 triangle, (4 I + 3 J, 4 J - 3 I), which is exact in wrapping integers.
struct Lattice
{
    uint2 cam;       // camera's lattice point
    float2 frac;     // its fraction
    float3 ri, rj;   // units per metre
    float3 ei, ej;   // metres per unit
    float unit;      // edge of a unit (m)
};

Lattice lattice_of(bool turned)
{
    Lattice l;
    l.cam = F.steppe_ij.xy;
    l.frac = float2(F.steppe_ri.w, F.steppe_rj.w);
    l.ri = F.steppe_ri.xyz;
    l.rj = F.steppe_rj.xyz;
    l.ei = F.steppe_ei.xyz;
    l.ej = F.steppe_ej.xyz;
    l.unit = F.steppe_ei.w;
    if (turned)
    {
        l.cam = uint2(4u * l.cam.x + 3u * l.cam.y, 4u * l.cam.y - 3u * l.cam.x);
        l.frac = float2(4.0 * l.frac.x + 3.0 * l.frac.y, 4.0 * l.frac.y - 3.0 * l.frac.x);
        float3 r = l.ri, e = l.ei;
        l.ri = 4.0 * r + 3.0 * l.rj;
        l.rj = 4.0 * l.rj - 3.0 * r;
        l.ei = (4.0 * e + 3.0 * l.ej) / 25.0;
        l.ej = (4.0 * l.ej - 3.0 * e) / 25.0;
        l.unit *= 0.2;
    }
    return l;
}

// Smooth ground height (m above the ellipsoid) at `du` units from the camera, from the wrapped
// grids lib.rs keeps around it: 2.2 m nodes to 550 m, 8.8 m nodes to 2.2 km. Every pixel reads the
// same height for the same plant. Each pixel's own ground plane tore the crowns into slices: a
// 5 cm bump is 5 m along a 1 degree ray, and so is one row of depth.
float ground_height(float2 du)
{
    float2 q = abs(du);
    uint l = max(q.x, q.y) < 250.0 * 1024.0 ? 0u : 1u;
    uint shift = 10u + 2u * l;
    float2 x = (float2(F.steppe_ij.xy & ((1u << shift) - 1u)) + du) / float(1u << shift);
    float2 fl = floor(x);
    int2 i = int2(F.steppe_ij.xy >> shift) + int2(fl);
    float2 w = x - fl;
    float4 h = float4(ground.Load(int4(i & 511, int(l), 0)), ground.Load(int4((i + int2(1, 0)) & 511, int(l), 0)),
        ground.Load(int4((i + int2(0, 1)) & 511, int(l), 0)), ground.Load(int4((i + int2(1, 1)) & 511, int(l), 0)));
    return lerp(lerp(h.x, h.y, w.x), lerp(h.z, h.w, w.x), w.y);
}

// 1 where the grids reach, falling to 0 at their edge.
float ground_known(float2 du)
{
    float2 q = abs(du);
    return F.steppe_ej.w > -1e6 ? 1.0 - smooth01(200.0, 245.0, max(q.x, q.y) / 4096.0) : 0.0;
}

int2 floor_div(int2 a, int b)
{
    return a / b - int2((a % b) < 0);
}

// The bytes lib.rs baked (steppe.rs) at a node near the cell: 8.8 m apart, dithered by the hash so
// the nodes do not show as squares.
uint4 node_at(int2 rel, bool turned, uint shift, uint3 r)
{
    uint2 cam = F.steppe_ij.xy;
    int2 o = turned ? int2(uint2(4u * cam.x + 3u * cam.y, 4u * cam.y - 3u * cam.x) & ((1u << shift) - 1u)) : int2(cam & ((1u << shift) - 1u));
    int2 x = rel * int(1u << shift) - o; // the cell's corner from the camera, in the lattice's units
    if (turned)
        x = floor_div(int2(4 * x.x - 3 * x.y, 3 * x.x + 4 * x.y), 25);
    int2 at = int2(cam) + x + int2(r.yz & 4095u);
    return density.Load(int3((at >> 12) & 511, 0));
}

float half01(uint x)
{
    return float(x & 65535u) / 65536.0;
}

// Height above the camera's tangent plane of the ground under x (camera-relative).
float ground_up(float3 x)
{
    float3 f = x - F.steppe_up.xyz * dot(x, F.steppe_up.xyz);
    return ground_height(lattice_uv(x)) - F.steppe_ej.w - dot(f, f) / 12742000.0;
}

// The plant of one cell, if it grows one. `c`: the cell counted from the camera's.
struct Plant
{
    bool grows;
    float hm, rad;    // height and crown radius (m)
    float wide, tone; // hashes of its form and colour, [0, 1)
    float2 off;       // its foot from the camera, in the lattice's units
    uint3 r;
};

Plant plant_of(Lattice l, int2 c, bool turned, bool shrub, uint shift)
{
    Plant p;
    float cs = float(1u << shift);
    float cell_m = cs * l.unit;
    int2 id = int2(l.cam >> shift) + c;
    uint3 r = pcg3d(uint3(asuint(id.x), asuint(id.y), (shrub ? 0x5b1du : 0x7u) + shift * 64u));
    uint4 node = node_at(c, turned, shift, r);
    // does the cell hold a plant? Integers only
    p.grows = (r.x >> 24u) < (shrub ? node.x : node.y);
    float tall = half01(r.x >> 8u);
    p.wide = half01(r.y >> 16u);
    p.tone = half01(r.z);
    if (shrub)
        tall = saturate(0.80 * tall + 0.55 * float(node.z) / 255.0 - 0.175);
    p.hm = shrub ? lerp(0.30, SHRUB_H, tall * tall) : lerp(0.24, TUFT_H, tall);
    p.rad = min(p.hm * (shrub ? lerp(0.40, 0.78, p.wide) : lerp(0.30, 0.52, p.wide)), 0.47 * cell_m);
    float room = 0.5 - p.rad / cell_m;
    float2 cu = float2(c) + 0.5 + (float2(half01(r.y), half01(r.z >> 16u)) * 2.0 - 1.0) * room;
    p.off = cu * cs - (float2(l.cam & ((1u << shift) - 1u)) + l.frac);
    p.r = r;
    return p;
}

// Reflectance over the ground's mean (terrain's measured albedo). `green`: cured to still green;
// `patch`: older, greyer and greener stands.
float3 straw_ratio(float green, float patch)
{
    return lerp(float3(1.18, 1.10, 0.96), float3(0.92, 1.00, 0.76), green) * (1.0 + float3(0.20, 0.15, 0.11) * patch);
}

// `salt`: the cover map's salt desert, which grows pale grey shadscale (an estimate: measured-optics.md
// has no spectrum of it). `vigour`: how a stand differs from the others.
float3 sage_ratio(float green, float salt, float vigour)
{
    float3 sage = lerp(float3(0.74, 0.84, 0.95), float3(0.70, 0.81, 0.87), green);
    return lerp(sage, float3(0.84, 0.86, 0.92), smooth01(0.62, 0.74, salt)) * (1.0 + vigour);
}

// ---------------------------------------------------------------- drawn plants (ADR 0168)
// Share of the plants drawn one by one at footprint `f` (m) and distance (m); the ground's mean
// holds the rest.
float shrubs_drawn(float f, float dist)
{
    return (1.0 - smooth01(0.45, 0.80, f)) * (1.0 - smooth01(1450.0, 1950.0, dist));
}

float tufts_drawn(float f, float dist)
{
    return (1.0 - smooth01(0.16, 0.30, f)) * (1.0 - smooth01(650.0, 1100.0, dist));
}

static const float SOIL_SKY = 0.75;
// Light off the sunlit ground reaching a plant, per unit of sun on level ground. The resolve takes this
// much out of a tree's ambient light under a cloud (app.slang, trees_surface), so it has to be in it.
static const float BOUNCE = 0.06 / 0.725;
// Per unit of full sun: that, and light off the upright neighbours, which stay lit when the sun is low (an estimate).
float bounce_at(float sl)
{
    return BOUNCE * sl + 0.045;
}
// Wet ground in the photos is less green than ADR 0103 has it (by eye).
static const float DRAWN_GREEN = 0.6;

// Vertical optical depth of the drawn plants along a ray that falls at cotangent `cot`: sagebrush
// and tussocks. This and the two functions below are fitted to bench/tools/steppe_mean.py, which
// builds the drawn plants and looks at a field of them from 1.5 to 85 degrees above the ground.
// They hold for TUFT_LEAVES of ../steppe_plants.slang: change them together.
float2 plant_depth(float shr, float grs, float cot)
{
    return float2(shr * (0.08 + 0.185 * cot), grs * (0.20 + 0.24 * cot));
}

// Light a seen crown and a seen tussock send back over their reflectance: x per unit of sun, y per
// unit of sky. `g`: sine of the view's height, `sl`: of the sun's, `phase`: Lambert sphere.
float2 crown_light(float g, float sl, float phase)
{
    return float2(0.58 * phase + (0.12 + 0.48 * exp(-5.0 * g)) * sl + 0.10 * g, 0.66 + 0.08 * exp(-12.0 * g));
}

float2 tuft_light(float g, float sl, float phase)
{
    return float2(0.17 * phase * (1.0 - g) + 0.60 * sl + 0.03, 0.665 + 0.12 * exp(-10.0 * g));
}
