// Standing steppe (ADR 0103): the valley floor seen from 100 m to where plants go under a pixel.
//
// Albedo noise painted on level ground is foreshortened by 1 / sin(view elevation): from a
// standing eye that is 60x at 100 m, and correctly filtered noise still reads as motion blur.
// Real steppe does not smear because what the eye meets is upright. So the view ray is marched
// from the canopy top down to the terrain through jittered plant lattices (shrubs, bunchgrass)
// fixed to the cube-sphere's integer grid: one plant per cell, kept inside its cell, so the first
// cell hit is the nearest plant. Each stratum blends to its own projected mean before its
// plants fall under a pixel (ADR 0010), and patch fields set the density of both.
//
// Loops have constant trip counts and no `break` or `continue` (they hung the L40S).

static const float SHRUB_H = 1.0;   // tallest plant (m)
static const float TUFT_H = 0.62;

struct SteppeHit
{
    float hit;
    float t;
    float3 nrm;
    float rise; // height on the plant, 0 base to 1 top
    float tone; // per plant, [0, 1)
    LatticePoint3 leaf; // where its leaves' noise is read
};

// The point of a plant's own noise, `x` metres from its foot; r: the hash of its cell. Drawn-out
// noise has to count from the foot: from the camera it slid over the plant with every step.
LatticePoint3 on_plant(float3 x, uint3 r)
{
    float3 u = x * 256.0;
    float3 fl = floor(u);
    LatticePoint3 q;
    q.p = int3(r >> 8u) + int3(fl);
    q.sub = u - fl;
    return q;
}

struct SteppeOut
{
    float3 ratio;
    float3 n;
    float plant; // share of the pixel that is a plant (no ground relief there)
    float solid; // share that is a plant the ray hit, wherever the ground behind it is
};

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

// `field_at` faded out before its wavelength falls under the pixel's length on the ground (m).
float octave(float2 du, uint shift, uint seed, float along)
{
    float k = smooth01(0.7, 2.0, F.steppe_ei.w * float(1u << shift) / max(along, 1e-3));
    return k > 0.0 ? k * field_at(du, shift, seed) : 0.0;
}

// Stands with ragged but definite edges, [-1, 1]: four octaves (18 to 140 m), pushed towards
// their extremes. One smooth octave read as blurred blotches from the air.
float stands(float2 du, uint seed, float along)
{
    float x = octave(du, 16u, seed, along) + 0.65 * octave(du, 15u, seed + 1u, along)
        + 0.45 * octave(du, 14u, seed + 2u, along) + 0.32 * octave(du, 13u, seed + 3u, along);
    return x * 1.25 / (0.30 + abs(x));
}

// A pixel that averages N plants still varies by 1 / sqrt(N): noise at the pixel's own length on
// the ground, for `per_m2` plants. Crossfades between octaves, zero mean.
float headcount(float2 du, uint seed, float along, float per_m2)
{
    float o = clamp(log2(max(along, 1e-3) * 1.6 / F.steppe_ei.w), 9.0, 17.0);
    uint s = uint(floor(o));
    float w0 = F.steppe_ei.w * float(1u << s);
    float a = 1.0 / (w0 * sqrt(per_m2)); // capped per octave, or the pattern jumps at each doubling
    return lerp(min(a, 0.8) * field_at(du, s, seed), min(0.5 * a, 0.8) * field_at(du, s + 1u, seed), o - floor(o));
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

// Ecology's cover at `du` finest units from the camera: shrubs, moisture, salt, and the share of
// the ground that is steppe (0 off the map). `along`: the pixel's length on the ground (m).
float4 cover_at(float2 du, float along)
{
    float2 uv = (F.steppe_cover.xy + du / 16384.0) * F.steppe_cover.zw;
    bool on = F.steppe_cover.z > 0.0 && all(uv > 0.0) && all(uv < 1.0);
    float4 c = on ? land_cover.SampleLevel(land_sampler, uv, max(log2(max(along, 1.0) / 70.0), 0.0)) : float4(0.0, 0.0, 0.0, 0.0);
    return float4(c.xyz / max(c.w, 1.0 / 255.0), c.w); // the map's shares are of the whole cell
}

// Salt keeps pans bare: about a third of a salt desert, bushes stand on the rest.
float pan_share(float4 lc, float stand)
{
    return smoothstep(0.70, 1.00, lc.z - 0.35 * stand);
}

float shrub_share(float4 lc, float stand)
{
    return saturate((0.62 * lc.x + 0.03) * (1.0 + 0.95 * stand)) * (1.0 - pan_share(lc, stand));
}

float tuft_share(float4 lc, float stand, float fine)
{
    return saturate(0.62 + 0.35 * lc.y - 0.25 * lc.z - 0.12 * stand + 0.40 * fine) * (1.0 - 0.9 * pan_share(lc, stand));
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

// The same at the nearest node: one load instead of four, for finding where to look.
float ground_near(float2 du)
{
    float2 q = abs(du);
    uint l = max(q.x, q.y) < 250.0 * 1024.0 ? 0u : 1u;
    uint shift = 10u + 2u * l;
    int2 i = int2(F.steppe_ij.xy >> shift) + int2(floor((float2(F.steppe_ij.xy & ((1u << shift) - 1u)) + du) / float(1u << shift) + 0.5));
    return ground.Load(int4(i & 511, int(l), 0));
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

// Slope of the smooth ground under x, over `r` metres.
float3 ground_normal(float3 x, float r)
{
    float3 up = F.steppe_up.xyz;
    float3 e = normalize(F.steppe_ei.xyz - up * dot(F.steppe_ei.xyz, up));
    float3 n = cross(up, e);
    float de = ground_up(x + e * r) - ground_up(x - e * r);
    float dn = ground_up(x + n * r) - ground_up(x - n * r);
    return normalize(up * (2.0 * r) - e * de - n * dn);
}

// The finest noise octave (log2 of 2^-8 m) that footprint f resolves, at least `lo`, and how far the
// next coarser one has come in. Whole octaves, switched at once, redrew every plant at one distance:
// a ring that moved with the camera.
uint octave_of(float f, float lo, out float next)
{
    float x = clamp(log2(max(f * 256.0 * 2.5, 1e-6)), lo - 1.0, 8.0);
    float w = max(ceil(x), lo);
    next = w < 8.0 ? smooth01(0.85, 1.0, x - w + 1.0) : 0.0; // short: two octaves cost twice
    return uint(w);
}

float4 leaves(LatticePoint3 q, uint w)
{
    float4 g = gnoise3(q, w, oseed(octs[2].sr, octs[2].orl));
    float4 h = 0.7 * gnoise3(q, w + 1u, oseed(octs[3].sr, octs[3].orl));
    float4 c = 0.7 * gnoise3(q, w + 3u, oseed(octs[4].sr, octs[4].orl));
    return float4(g.x + h.x + c.x, g.yzw * float(1u << w) + h.yzw * float(2u << w) + c.yzw * float(8u << w));
}

// Leaves and twigs: value and gradient noise of the two finest octaves the pixel resolves, and
// clumps eight times larger.
float4 leaf_noise(LatticePoint3 q, float f)
{
    float k;
    uint w = octave_of(f, 1.0, k);
    float4 a = leaves(q, w);
    if (k > 0.0)
        a = lerp(a, leaves(q, w + 1u), k) / sqrt(1.0 - 2.0 * k * (1.0 - k)); // the same contrast all the way
    return a;
}

// One octave of it, for outlines: twigs of about 1.5 cm, or the finest the pixel resolves.
float twig(LatticePoint3 q, float f)
{
    float k;
    uint w = octave_of(f, 2.0, k);
    float a = gnoise3(q, w, oseed(octs[3].sr, octs[3].orl)).x;
    if (k > 0.0)
        a = lerp(a, gnoise3(q, w + 1u, oseed(octs[3].sr, octs[3].orl)).x, k) / sqrt(1.0 - 2.0 * k * (1.0 - k));
    return a;
}

// A sheaf of upright leaves: the same noise squeezed sideways and drawn out along `up`. x: from the foot.
float3 upright(float3 x, float3 up)
{
    float z = dot(x, up);
    return (x - up * z) * 1.7 + up * (0.22 * z);
}

// Sagebrush twigs lean upwards: the noise drawn out along `up`, less than grass.
float3 sprig(float3 x, float3 up)
{
    return x * 1.1 - up * (0.35 * dot(x, up));
}

// A ray through one lattice, from `a` along `d` (camera-relative, m).
struct Walk
{
    float2 base;    // the camera inside its cell (units)
    int2 cam_cell;
    float2 c;       // the cell the ray is in, from the camera's
    float2 sgn, td; // DDA: direction and ray length per cell
    float2 tm;      // ray length to the next cell edges
    float cs;       // cell edge (units)
};

Walk walk(Lattice l, float3 a, float3 d, uint shift)
{
    Walk w;
    w.cs = float(1u << shift);
    w.base = float2(l.cam & ((1u << shift) - 1u)) + l.frac;
    w.cam_cell = int2(l.cam >> shift);
    float2 u0 = (float2(dot(l.ri, a), dot(l.rj, a)) + w.base) / w.cs;
    float2 du = float2(dot(l.ri, d), dot(l.rj, d)) / w.cs;
    du = select(abs(du) < 1e-6, float2(1e-6, 1e-6), du);
    w.c = floor(u0);
    w.sgn = sign(du);
    w.td = abs(1.0 / du);
    w.tm = (w.c + max(w.sgn, 0.0) - u0) / du;
    return w;
}

// A plant whose upright cylinder the ray enters: everything its shape needs.
struct Plant
{
    float3 foot;
    float hm, rad, wide, tone;
    float one; // how far its side heads have shrunk into the main one
    uint3 r;   // hash of its cell
};

// One leafy head: an ellipsoid of revolution, solved as a unit sphere.
struct Head
{
    float3 rs, ds; // ray in the head's frame, up squeezed by `s`
    float s, br;
    float tc, m2;  // closest approach: ray length, squared distance over the radius
    float th;      // where the ray enters
};

// Head `b` of a plant. A sagebrush is a few leafy heads on a spreading base, a tussock one sheaf;
// both reach below the ground so they never float.
Head head_of(Plant q, uint b, float3 a, float3 d, float3 up, float3 e0, float3 e1, bool shrub)
{
    Head h;
    float v = frac(q.wide * 7.31 + float(b) * 0.618);
    float an = q.tone * 6.2832 + 2.0944 * float(b);
    float out_r = shrub ? (b == 0u ? 0.0 : 0.46 * q.rad) : 0.0;
    h.br = shrub ? q.rad * (b == 0u ? lerp(0.62, 0.86, q.one) : lerp(0.40, 0.54, v) * (1.0 - q.one)) : q.rad;
    float top = shrub ? q.hm * (b == 0u ? 1.0 : lerp(0.60, 0.95, v)) : q.hm;
    float bv = shrub ? 0.62 * top : 0.70 * top; // widest a third of the way up, seated in the ground
    float3 rel = a - (q.foot + (e0 * cos(an) + e1 * sin(an)) * out_r + up * (top - bv));
    h.s = h.br / bv;
    h.rs = rel + up * (dot(rel, up) * (h.s - 1.0));
    h.ds = d + up * (dot(d, up) * (h.s - 1.0));
    float aa = dot(h.ds, h.ds);
    h.tc = -dot(h.rs, h.ds) / aa;
    float3 m = (h.rs + h.ds * h.tc) / h.br;
    h.m2 = dot(m, m);
    h.th = h.tc - sqrt(max(1.0 - h.m2, 0.0) / aa) * h.br;
    return h;
}

// Nearest plant of one stratum on the ray a + d t, t in [0, tmax]: the first lattice, then the
// second up to the first one's hit. A ray that runs out of steps goes on, `passes` times in all. Out of
// steps for good, `t` is minus the distance reached (h.rise has no meaning).
//
// Two loops on purpose: the inner one only steps and hashes, until a plant's upright cylinder is
// met (one crown in ten of those beside the ray), so the pixels of a GPU wave do the costly crown
// and twig noise together, not at every step some neighbour needs it.
SteppeHit nearest_plant(Lattice la, Lattice lb, float3 a0, float3 d, float tmax, float3 up, bool shrub, float fm, uint2 shift, uint2 steps, uint passes)
{
    SteppeHit h;
    h.hit = 0.0;
    h.t = tmax;
    h.nrm = up;
    h.rise = 0.0;
    h.tone = 0.5;
    h.leaf = on_plant(float3(0.0), uint3(0u));
    float dup = dot(d, up);
    float3 side = normalize(cross(d, up));
    float flat = sqrt(max(1.0 - dup * dup, 1e-6)); // level metres per metre of ray
    float3 a = a0;
    float from = 0.0;    // where this pass starts
    float len = tmax;    // and how far it has to look
    float out_at = 0.0;  // where the first lattice to run out of steps stopped (0: none)
    uint phase = 0u;     // bit 0: lattice, above it: pass
    uint last = passes * 2u;
    bool fresh = true;
    Lattice l = la;
    Walk w = walk(la, a, d, shift.x);
    float t = 0.0;
    uint k = 0u;
    [loop]
    for (uint guard = 0u; guard < 144u && phase < last; guard++)
    {
        bool turned = (phase & 1u) != 0u;
        uint sh = turned ? shift.y : shift.x;
        if (!fresh)
        {
            if (turned)
                l = lb;
            else
                l = la;
            w = walk(l, a, d, sh);
            t = 0.0;
            k = 0u;
            fresh = true;
        }
        float cell_m = w.cs * l.unit;
        uint most = turned ? steps.y : steps.x;
        bool found = false;
        Plant q;
        q.foot = up;
        q.hm = q.rad = q.wide = q.tone = q.one = 0.5;
        q.r = uint3(0u);
        [loop]
        for (; k < most && t < len && !found; k++)
        {
            int2 id = w.cam_cell + int2(w.c);
            uint3 r = pcg3d(uint3(asuint(id.x), asuint(id.y), (shrub ? 0x5b1du : 0x7u) + sh * 64u));
            uint4 node = node_at(int2(w.c), turned, sh, r);
            // does the cell hold a plant? Integers only
            if ((r.x >> 24u) < (shrub ? node.x : node.y))
            {
                float tall = half01(r.x >> 8u);
                q.wide = half01(r.y >> 16u);
                q.tone = half01(r.z);
                if (shrub)
                    tall = saturate(0.80 * tall + 0.55 * float(node.z) / 255.0 - 0.175);
                q.hm = shrub ? lerp(0.30, SHRUB_H, tall * tall) : lerp(0.24, TUFT_H, tall);
                q.rad = min(q.hm * (shrub ? lerp(0.40, 0.78, q.wide) : lerp(0.30, 0.52, q.wide)), 0.47 * cell_m);
                float room = 0.5 - q.rad / cell_m;
                float2 cu = w.c + 0.5 + (float2(half01(r.y), half01(r.z >> 16u)) * 2.0 - 1.0) * room;
                float2 off = cu * w.cs - w.base; // units from the camera
                q.foot = l.ei * off.x + l.ej * off.y;
                q.r = r;
                // near by, `shrubs` draws the sagebrush: this one takes over plant by plant
                bool drawn = !shrub || (float(r.x & 255u) + 0.5) / 256.0 < smooth01(F.steppe_sage.x, F.steppe_sage.y, length(q.foot));
                float3 to = q.foot - a;
                if (drawn && abs(dot(to, side)) < q.rad)
                {
                    q.foot += up * (ground_up(q.foot) - dot(q.foot, up));
                    // the ray at its lowest inside the plant's radius: still over its top?
                    float te = (dot(to, d) - dot(to, up) * dup) / (flat * flat) - sign(dup) * q.rad / flat;
                    found = dot(a - q.foot, up) + dup * te < q.hm + 1e-3;
                }
            }
            bool xs = w.tm.x < w.tm.y;
            t = xs ? w.tm.x : w.tm.y;
            w.c += xs ? float2(w.sgn.x, 0.0) : float2(0.0, w.sgn.y);
            w.tm += xs ? float2(w.td.x, 0.0) : float2(0.0, w.td.y);
        }
        bool here = false; // hit in this lattice
        if (found)
        {
            // One head for shadows and for crowns of about 8 pixels and less: the side heads shrink into it.
            q.one = shrub && fm > 0.0 ? smooth01(0.06, 0.09, fm * length(q.foot - up * dot(q.foot, up)) - 0.06 * q.tone) : 1.0;
            uint heads = q.one < 1.0 ? 4u : 1u;
            float3 e0 = normalize(l.ei), e1 = normalize(l.ej);
            float4 at = float4(1e9, 1e9, 1e9, 1e9); // where the ray enters each head
            for (uint b = 0u; b < heads; b++)
            {
                Head g = head_of(q, b, a, d, up, e0, e1, shrub);
                at[b] = g.m2 < 1.0 && g.tc > 0.0 ? g.th : 1e9;
            }
            // ragged outline of twigs, or of upright leaves: once for the plant
            float3 by = a + d * dot(q.foot + up * (0.5 * q.hm) - a, d) - q.foot;
            float f = fm * length(by + q.foot);
            bool near_hit = min(min(at.x, at.y), min(at.z, at.w)) < h.t;
            float edge = 0.70 + (near_hit && f > 0.0 ? (shrub ? 0.81 : 0.59) * twig(on_plant(shrub ? sprig(by, up) : upright(by, up), q.r), f) : 0.0);
            // nearest head first: the first one with twigs there is the hit
            [loop]
            for (uint n = 0u; n < heads && !here && min(min(at.x, at.y), min(at.z, at.w)) < h.t; n++)
            {
                float near = min(min(at.x, at.y), min(at.z, at.w));
                uint b = at.x == near ? 0u : at.y == near ? 1u : at.z == near ? 2u : 3u;
                at[b] = 1e9;
                Head g = head_of(q, b, a, d, up, e0, e1, shrub);
                if (g.m2 < edge)
                {
                    // the foot frays into the grass around it
                    float3 y = a + d * g.th - q.foot;
                    float low = dot(y, up) / q.hm;
                    bool frayed = shrub && f > 0.0 && low < 0.26 && low < 0.12 + 0.34 * twig(on_plant(upright(y, up), q.r), f);
                    if (!frayed)
                    {
                        float3 ps = (g.rs + g.ds * g.th) / g.br;
                        here = true;
                        h.hit = 1.0;
                        h.t = g.th;
                        h.nrm = normalize(ps + up * (dot(ps, up) * (g.s - 1.0)));
                        h.rise = saturate(low);
                        h.tone = q.tone;
                        h.leaf = on_plant(shrub ? sprig(y, up) : upright(y, up), q.r);
                    }
                }
            }
        }
        if (here || k >= most || t >= len)
        {
            // this lattice is done
            if (!here && t < len)
                out_at = out_at > 0.0 ? min(out_at, max(t, 1e-3)) : max(t, 1e-3);
            fresh = false;
            phase++;
            if (h.hit > 0.5)
            {
                len = h.t; // a plant behind this one never counts
                phase = fm > 0.0 ? phase : last; // and a shadow asks for any
            }
            if ((phase & 1u) == 0u)
            {
                bool on = h.hit < 0.5 && out_at > 0.0;
                if (on && phase < last)
                {
                    from += out_at;
                    a = a0 + d * from;
                    len = tmax - from;
                    h.t = len;
                    out_at = 0.0;
                }
                else
                    phase = last;
            }
        }
    }
    h.t = h.hit > 0.5 ? h.t + from : out_at > 0.0 ? -out_at : tmax;
    return h;
}

// The nearest sagebrush on the ray, both lattices. A ray that runs out of steps goes on: skimming
// a flat it crosses 250 m, and the mean there is a flat olive strip where bushes stand far apart.
SteppeHit shrub_on(Lattice la, Lattice lb, float3 a, float3 v, float tmax, float3 up, float fm)
{
    return nearest_plant(la, lb, a, v, tmax, up, true, fm, uint2(10u, 12u), uint2(30u, 36u), 8u);
}

// Ground normal over about 25 px: the plane plants stand on, without the mesh's fine relief.
float3 broad_normal(int2 px, float3 n)
{
    float3 s = n;
    for (int k = 0; k < 4; k++)
    {
        int2 o = int2(k < 2 ? (k == 0 ? -13 : 13) : 0, k < 2 ? 0 : (k == 2 ? -13 : 13));
        float4 t = terrain_normal.Load(int3(clamp(px + o, int2(0, 0), int2(F.dims.xy) - 1), 0));
        if (t.w > 0.5)
        {
            float3 m = normalize(t.xyz * 2.0 - 1.0);
            s += m * step(0.96, dot(m, n));
        }
    }
    return normalize(s);
}

// Where the view ray dips among the shrubs standing on a rise nearer than `far`, and where it
// leaves them again (x is 0 if it never does). Without it, crowns are cut off where the ground
// behind them drops away.
float2 rise_at(float3 v, float far)
{
    float from = 0.0, to = far;
    float t = 3.0, last = 3.0;
    float k = pow(max(far / 3.0, 1.0), 1.0 / 15.0);
    for (uint i = 0u; i < 16u && to == far; i++)
    {
        float3 x = v * t;
        float3 fl = x - F.steppe_up.xyz * dot(x, F.steppe_up.xyz);
        bool among = dot(x, F.steppe_up.xyz) - (ground_near(lattice_uv(x)) - F.steppe_ej.w - dot(fl, fl) / 12742000.0) < SHRUB_H + 0.1;
        if (from == 0.0 && among)
            from = last;
        if (from > 0.0 && !among && to == far)
            to = t;
        last = t;
        t *= k;
    }
    return float2(from, to);
}

static const float PLANT_F = 0.65; // footprint (m) from which no plant is drawn one by one

// `grown`: the pixel's ground is steppe; elsewhere only a plant standing in front counts (`solid`).
// `n4`: ground_normal(p, 4) and 1, or w 0 where the caller did not need it.
SteppeOut steppe(int2 px, float3 p, float3 n0, float f, bool grown, float4 n4)
{
    float dist = length(p);
    float3 v = p / dist;
    float3 up = F.steppe_up.xyz;
    float3 l = F.steppe_sun.xyz;
    float2 du = lattice_uv(p);
    float known = ground_known(du);
    float3 n;
    if (known > 0.0)
        n = n4.w > 0.0 && dist <= 80.0 ? n4.xyz : ground_normal(p, clamp(0.05 * dist, 4.0, 40.0));
    else
        n = broad_normal(px, n0);
    float g = max(-dot(v, n), 0.004);
    float along = f / g; // the pixel's length on the ground
    float fm = f / dist; // footprint per metre: a plant's detail follows its own distance

    Lattice la = lattice_of(false), lb = lattice_of(true);

    // shrubs first: they hide the rest
    // steppe_sage: where the sagebrush drawn by `shrubs` ends; the march fades plant by plant
    float sage_in = smooth01(F.steppe_sage.x, F.steppe_sage.y, dist);
    float ws = known * (1.0 - smooth01(0.28, PLANT_F, f)) * step(F.steppe_sage.x, dist);
    float wt = known * (1.0 - smooth01(0.10, 0.22, f));
    SteppeHit hs;
    hs.hit = 0.0;
    float sm = min(SHRUB_H / g, 0.96 * dist);
    if (ws > 0.0)
    {
        float3 a = p - v * sm;
        float2 rise = dist - sm > 4.0 ? rise_at(v, dist - sm) : float2(0.0);
        if (rise.x > 0.0)
        {
            float3 b = v * rise.x;
            float len = rise.y - rise.x;
            hs = shrub_on(la, lb, b, v, len, up, fm);
            if (hs.hit > 0.5)
                sm = dist - rise.x; // the hit counts from the rise
        }
        if (hs.hit < 0.5)
            hs = shrub_on(la, lb, a, v, sm, up, fm);
    }
    bool whole = hs.hit > 0.5 && ws >= 1.0; // the shrub is all the pixel shows

    SteppeHit ht;
    ht.hit = 0.0;
    float st = min(TUFT_H / g, 0.96 * dist);
    if (wt > 0.0 && !whole)
        ht = nearest_plant(la, lb, p - v * st, v, st, up, false, fm, uint2(8u, 10u), uint2(16u, 20u), 1u);

    SteppeOut o;
    o.ratio = float3(1.0, 1.0, 1.0);
    o.n = n0;
    o.plant = 0.0;
    o.solid = max(hs.hit * ws, ht.hit * wt);
    if (!grown && o.solid <= 0.0)
        return o;

    // What a pixel sees of the patches at range: octaves shorter than its length drop out.
    float4 lc = cover_at(du, along);
    float damp = lc.y + 0.22 * octave(du, 16u, 0x3301u, along) + 0.28 * octave(du, 18u, 0x3302u, along);

    // Reflectance over the ground's mean (terrain's measured albedo): crusted soil or salt,
    // bunchgrass cured to straw or still green where the ground is wet, grey-green sagebrush.
    float green = smoothstep(0.35, 0.95, damp);
    float3 sage = lerp(float3(0.72, 0.84, 0.99), float3(0.68, 0.81, 0.90), green);
    // salt ground grows pale grey shadscale (an estimate: measured-optics.md has no spectrum of it)
    sage = lerp(sage, float3(0.98, 0.95, 1.05), smoothstep(0.62, 0.74, lc.z));
    // stands differ in age and vigour over 280 m to 2.2 km: what is left to see from kilometres away
    sage *= 1.0 + 0.16 * octave(du, 17u, 0x3601u, along) + 0.16 * octave(du, 18u, 0x3602u, along)
        + 0.14 * octave(du, 19u, 0x3603u, along) + 0.10 * octave(du, 20u, 0x3604u, along);

    float3 shrub_r = float3(0.0, 0.0, 0.0), shrub_n = up;
    if (hs.hit > 0.5)
    {
        float3 x = p - v * (sm - hs.t);
        float4 q = leaf_noise(hs.leaf, fm * length(x));
        float lit = smoothstep(-0.35, 0.75, dot(hs.nrm, l)); // the far side shades itself through its leaves
        float3 kind = lerp(float3(0.82, 0.87, 0.84), float3(1.10, 1.10, 1.02), hs.tone);
        shrub_r = sage * kind * lerp(0.56, 1.28, smoothstep(0.05, 0.85, hs.rise)) * lerp(0.66, 1.18, lit) * max(1.0 + 0.62 * q.x, 0.25);
        // the underside is lit by the ground, not black: no leaf faces below the horizon
        shrub_n = normalize(hs.nrm - up * min(dot(hs.nrm, up), 0.0) + 0.45 * up + 0.26 * q.yzw);
    }
    if (whole)
    {
        o.ratio = shrub_r;
        o.n = shrub_n;
        o.plant = 1.0;
        return o;
    }

    float stand = stands(du, 0x51a7u, along);
    float pan = pan_share(lc, stand);
    float shr = shrub_share(lc, stand);
    shr = saturate(shr * (1.0 + headcount(du, 0x3401u, along, 0.41 * shr + 0.01)));
    float grs = saturate(tuft_share(lc, stand, 0.0) * (1.0 + 0.6 * headcount(du, 0x3402u, along, 1.5)));
    float3 soil = lerp(float3(1.22, 1.20, 1.22), float3(1.62, 1.70, 1.95), pan);
    // older, greyer and greener patches of grass, 4 to 35 m
    float patch = octave(du, 14u, 0x3501u, along) + 0.8 * octave(du, 13u, 0x3502u, along) + 0.7 * octave(du, 12u, 0x3503u, along) + 0.6 * octave(du, 11u, 0x3504u, along);
    float3 straw = lerp(float3(1.18, 1.10, 0.96), float3(0.92, 1.00, 0.76), green) * (1.0 + float3(0.20, 0.15, 0.11) * patch);

    // projected shares seen along the ray (Boolean canopy, both lattices)
    float cot = sqrt(max(1.0 - g * g, 0.0)) / g;
    float fs = (1.0 - exp(-shr * (0.35 + 0.45 * cot) * 0.50)) * sage_in;
    float ft = 1.0 - exp(-grs * (0.10 + 0.17 * cot) * 8.0);
    float3 toward = normalize(-v - up * dot(-v, up) + up * 2.2);

    // bunchgrass over soil (straw hue: seven measured cured grasses, measured-optics.md)
    // Past the plants drawn one by one, the mean has to darken towards the sun as they do. Between
    // two measurements: the drawn plants (audit-terrain) gave 0.6 of it with the sun ahead and 1.2
    // behind, a traced canopy (scout-farfield) 0.5 ahead, 0.6 beside and 0.8 behind.
    float3 vh = v - up * dot(v, up), lh = l - up * dot(l, up);
    float turned = 1.0 - 0.25 * dot(vh, vh) - 0.25 * dot(vh, lh);
    o.ratio = lerp(soil * 0.8, straw * 0.98, ft) * turned;
    o.n = normalize(lerp(n0, toward, 0.6 * ft));
    o.plant = ft;
    float3 seen = p + up * 0.02; // the point the sun has to reach
    if (wt > 0.0)
    {
        float3 r = soil;
        float3 nn = n0;
        if (ht.hit > 0.5)
        {
            seen = p - v * (st - ht.t);
            float4 q = leaf_noise(ht.leaf, fm * length(seen));
            // cured, weathered grey-brown and still green tussocks side by side
            float3 kind = lerp(float3(0.62, 0.70, 0.80), float3(1.08, 1.06, 1.0), smoothstep(0.10, 0.45, ht.tone));
            kind = lerp(kind, float3(0.70, 0.98, 0.72), smoothstep(0.80, 0.95, ht.tone) * (0.5 + 0.5 * green));
            r = straw * kind * lerp(0.50, 1.20, ht.rise) * max(1.0 + 0.48 * q.x, 0.3);
            nn = normalize(ht.nrm + 0.6 * up + 0.22 * q.yzw);
        }
        else if (ht.t < 0.0)
        {
            // more tussocks than steps: the mean of what stands there
            r = o.ratio;
            nn = o.n;
        }
        else
            r = soil * (1.0 - 0.5 * nearest_plant(la, lb, seen, l, 2.5, up, false, 0.0, uint2(8u, 10u), uint2(5u, 0u), 1u).hit);
        o.ratio = lerp(o.ratio, r, wt);
        o.n = normalize(lerp(o.n, nn, wt));
        o.plant = lerp(o.plant, ht.hit, wt);
    }

    float3 mean_r = lerp(o.ratio, sage * (1.02 * turned), fs);
    float3 mean_n = normalize(lerp(o.n, toward, 0.7 * fs));
    if (ws > 0.0)
    {
        float3 r = o.ratio;
        float3 nn = o.n;
        float pl = o.plant;
        if (hs.hit > 0.5)
        {
            r = shrub_r;
            nn = shrub_n;
            pl = 1.0;
        }
        else if (hs.t < 0.0)
        {
            // more bushes than steps: the mean of what stands there
            r = mean_r;
            nn = mean_n;
            pl = lerp(pl, 1.0, fs);
        }
        else
        {
            float shade = nearest_plant(la, lb, seen, l, 5.0, up, true, 0.0, uint2(10u, 12u), uint2(4u, 5u), 1u).hit;
            r *= 1.0 - 0.50 * shade;
        }
        mean_r = lerp(mean_r, r, ws);
        mean_n = normalize(lerp(mean_n, nn, ws));
        o.plant = lerp(lerp(o.plant, 1.0, fs), pl, ws);
    }
    o.ratio = mean_r;
    o.n = mean_n;
    return o;
}
