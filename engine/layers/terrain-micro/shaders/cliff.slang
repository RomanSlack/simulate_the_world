// Steep rock as fracture-bounded blocks (ADR 0127, src/cliff.rs). Each instance is a box of the
// joint network, cut by flat planes: the wall's weathered face, broken corners and edges, spalls.
// A grid vertex slides along the ray from an inner point to the nearest plane, so every grid lies
// on the same solid; the pixel finds the plane it is on, so edges stay sharp on any grid. Thin
// beds etched into the sides and rough faces come on top. The solid is square in its own axes; a
// grid of points across it says where that lies in the ground, along the lean and bend of its joints
// (geology blocks.rs), the same joints the rock material draws.
// Everything is a function of the block's planet-fixed lattice position and hash, so any grid of
// any distance samples the same surface. Drawn into terrain's targets before the depth copy, with
// alpha 2/3 in terrain.normal (geology.rock's stone: ADR 0093); terrain.color's alpha carries how
// much sky the point sees between the blocks (app.slang) and what its face has been through (rock.slang).

// A block without its grid.
struct Rock { int3 mid; uint seed; float3 half; float s; float3 n; float rise; float3 cut; float at; uint seam; };

struct CliffFrame
{
    float4x4 vp;        // joint frame, relative to the camera, to clip
    float4 axis[3];     // joint frame axes in ECEF
    int4 cam;           // camera in the joint frame, 2^-9 m units (floor)
    float4 cam_sub;     // its fraction (m), w: pixel angle (rad)
    float4 sun;         // direction (joint frame), w intensity
    float4 sky;         // rgb, w ambient
    float4 up;          // vertical (joint frame), w: where blocks are gone (m)
};
struct Stored
{
    int3 mid; uint seed;     // where its middle lies, 2^-9 m; hash, low 3 bits: which stone
    float3 half; float s;    // m; middle's height over the terrain
    float3 n; float rise;    // surface normal; height of the outer face
    float3 cut; float at;    // the weathered face: normal, distance from the middle
    uint grid;               // points across it per axis, 8 bits each; then its seams (bit 2 axis + upper): faces that are no joint
    uint node[99];           // where each lies from the middle, 2^-11 m, signed 16 bit: x y z, x fastest
};

[[vk::binding(0, 0)]] ConstantBuffer<CliffFrame> F;
[[vk::binding(1, 0)]] StructuredBuffer<Stored> rocks;
[[vk::binding(2, 0)]] StructuredBuffer<uint> pick;

static const uint LODS = 6u; // cliff_pass.rs LOD_N
static const uint LOD_N[LODS] = { 40u, 16u, 7u, 3u, 2u, 1u };

uint3 pcg3d(uint3 v)
{
    v = v * 1664525u + 1013904223u;
    v.x += v.y * v.z; v.y += v.z * v.x; v.z += v.x * v.y;
    v ^= v >> 16u;
    v.x += v.y * v.z; v.y += v.z * v.x; v.z += v.x * v.y;
    return v;
}
float u01(uint h) { return float(h >> 8u) / 16777216.0; }

Rock rock_at(uint id)
{
    Rock r;
    r.mid = rocks[id].mid; r.seed = rocks[id].seed; r.half = rocks[id].half; r.s = rocks[id].s;
    r.n = rocks[id].n; r.rise = rocks[id].rise; r.cut = rocks[id].cut; r.at = rocks[id].at;
    r.seam = rocks[id].grid >> 24u;
    return r;
}

// Node k of a block's grid, from its middle (m).
float3 node(uint id, uint k)
{
    float3 o;
    [unroll] for (uint a = 0u; a < 3u; ++a)
    {
        uint i = 3u * k + a;
        o[a] = float(int(rocks[id].node[i >> 1u] << (16u - 16u * (i & 1u))) >> 16) / 2048.0;
    }
    return o;
}

// Where a point of the square solid lies in the ground, from the middle (cliff.rs Rock::ground).
float3 ground(uint id, float3 loc)
{
    uint3 g = (uint3(rocks[id].grid) >> uint3(0u, 8u, 16u)) & 255u;
    float3 t = (0.5 + 0.5 * loc / rocks[id].half) * float3(g - 1u);
    uint3 c = uint3(clamp(floor(t), 0.0, float3(g - 2u)));
    t -= float3(c);
    uint k = c.x + g.x * (c.y + g.y * c.z), y = g.x, z = g.x * g.y;
    float3 x0 = lerp(node(id, k), node(id, k + 1u), t.x), x1 = lerp(node(id, k + y), node(id, k + y + 1u), t.x);
    float3 x2 = lerp(node(id, k + z), node(id, k + z + 1u), t.x), x3 = lerp(node(id, k + z + y), node(id, k + z + y + 1u), t.x);
    return lerp(lerp(x0, x1, t.y), lerp(x2, x3, t.y), t.z);
}

// A direction across the square solid's surface, as it stands in the ground.
float3 turned(uint id, float3 h, float3 n)
{
    float3 a = ground(id, float3(h.x, 0.0, 0.0)) - ground(id, float3(-h.x, 0.0, 0.0));
    float3 b = ground(id, float3(0.0, h.y, 0.0)) - ground(id, float3(0.0, -h.y, 0.0));
    float3 c = ground(id, float3(0.0, 0.0, h.z)) - ground(id, float3(0.0, 0.0, -h.z));
    a /= h.x; b /= h.y; c /= h.z;
    return normalize(n.x * cross(b, c) + n.y * cross(c, a) + n.z * cross(a, b));
}

// Scalar value noise in [-1, 1] on the same lattice (w), and its gradient per metre (xyz).
float4 vgrad(int3 c, float3 f, uint w, uint salt)
{
    float3 u = f * 256.0 + 0.5 * float3(c & 1);
    float3 fl = floor(u);
    int3 p = (c >> 1) + int3(fl);
    int3 cell = p >> int(w);
    float size = float(1u << w);
    float3 t = (float3(p & int((1u << w) - 1u)) + (u - fl)) / size;
    float3 d1 = 30.0 * t * t * (t - 1.0) * (t - 1.0) * (256.0 / size);
    t = t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    float4 o = 0.0;
    [unroll] for (uint k = 0u; k < 8u; ++k)
    {
        int3 d = int3(k & 1u, (k >> 1u) & 1u, k >> 2u);
        float h = float(pcg3d(uint3(cell + d) ^ uint3(salt, 0u, 0u)).x >> 8u) / 8388608.0;
        float3 g = lerp(1.0 - t, t, float3(d));
        float3 e = d1 * (float3(d) * 2.0 - 1.0);
        o += h * float4(e.x * g.y * g.z, g.x * e.y * g.z, g.x * g.y * e.z, g.x * g.y * g.z);
    }
    return o - float4(0.0, 0.0, 0.0, 1.0);
}

static const uint CUTS = 9u; // the weathered face, then broken edges, corners and spalls

// The solid: a box and the planes that cut it (normal, distance from the middle).
struct Solid
{
    float3 h;        // half its size
    float3 c;        // a point inside
    float4 cut[CUTS];
    uint seam;       // faces that nothing may show (Stored)
    float edge;      // rounding of the edges (m)
    bool none;       // nothing left
};

Solid solid(Rock r, float dist, bool plain)
{
    Solid s;
    s.h = r.half;
    s.seam = r.seam;
    float small = min(r.half.x, min(r.half.y, r.half.z));
    s.edge = min(0.008 + 0.05 * u01(r.seed * 0x85ebca6bu), 0.15 * small);
    // the weathered face; with distance the blocks that keep their corners end there too
    float at = min(r.at, lerp(1e3, max(r.rise - r.s, 0.0), smoothstep(150.0, 400.0, dist)));
    float3 aw = abs(r.cut);
    float3 deep = -0.6 * r.half * r.cut / max(aw.x, max(aw.y, aw.z));
    float reach = -dot(deep, r.cut);
    s.c = at > 0.35 * reach ? 0.0 : deep;
    s.none = at < 0.03 - reach;
    s.cut[0] = float4(r.cut, at);
    [unroll] for (uint k = 1u; k < CUTS; ++k)
    {
        uint3 a = pcg3d(uint3(r.seed, k, 0x31u));
        uint3 b = pcg3d(uint3(r.seed, k, 0x32u));
        float3 w = float3(u01(a.x), u01(a.y), u01(a.z));
        float deepness = u01(b.x);
        uint3 axis = uint3(0u, 1u, 2u) == uint3((b.y >> 3u) % 3u) ? 1u : 0u;
        float cutoff;
        if (k < 5u) { w = (w + 0.15) * float3(1u - axis); cutoff = 0.04 + 0.75 * deepness * deepness; }  // an edge
        else if (k < 7u) { w = w + 0.25; cutoff = 0.10 + 1.0 * deepness * deepness; }                      // a corner
        else { w = 0.30 * w + float3(axis); cutoff = 0.03 + 0.22 * deepness; }                             // a spall
        w = normalize(w) * (float3(b & 1u) * 2.0 - 1.0);
        // nothing breaks off where the pieces of one block meet
        uint3 at = uint3(0u, 2u, 4u) + select(w > 0.0, uint3(1u), uint3(0u));
        uint3 on = select(abs(w) > 1e-3, (uint3(s.seam) >> at) & 1u, uint3(0u));
        float d = plain || (on.x | on.y | on.z) != 0u ? 1e3 : dot(abs(w), r.half) - small * cutoff;
        s.cut[k] = float4(w, max(d, dot(s.c, w) + 0.2 * small));
    }
    return s;
}

// The solid's normal at p, round over `k` metres at the edges; which: the cut it lies on, or CUTS;
// rim: how far the next face's plane is behind p (m).
float3 face_normal(Solid s, float3 p, float k, out uint which, out float rim)
{
    float3 e = abs(p) - s.h;
    uint3 up = uint3(0u, 2u, 4u) + select(p > 0.0, uint3(1u), uint3(0u));
    e = select(((uint3(s.seam) >> up) & 1u) != 0u, float3(-10.0), e);
    float m = max(e.x, max(e.y, e.z));
    which = CUTS;
    float next = max(min(e.x, e.y), min(max(e.x, e.y), e.z));
    float o[CUTS];
    [unroll] for (uint i = 0u; i < CUTS; ++i)
    {
        o[i] = dot(p, s.cut[i].xyz) - s.cut[i].w;
        if (o[i] > m) { next = m; m = o[i]; which = i; }
        else next = max(next, o[i]);
    }
    rim = m - next;
    float3 n = sign(p) * exp((e - m) / k);
    [unroll] for (uint i = 0u; i < CUTS; ++i)
        n += s.cut[i].xyz * exp((o[i] - m) / k);
    return normalize(n);
}

// Where the ray from `at` (inside) leaves the solid.
float hit(Solid s, float3 at, float3 ray)
{
    float3 t3 = (s.h - sign(ray) * at) / max(abs(ray), 1e-6);
    float t = min(t3.x, min(t3.y, t3.z));
    [unroll] for (uint i = 0u; i < CUTS; ++i)
    {
        float over = dot(ray, s.cut[i].xyz);
        if (over > 1e-6) t = min(t, (s.cut[i].w - dot(at, s.cut[i].xyz)) / over);
    }
    return max(t, 0.0);
}

// Etched beds: depth (m, x) and its slope along the bed normal (y).
float2 etched(Rock r, float z)
{
    float thick = 0.12 + 0.30 * u01(r.seed * 0x9e3779b9u);
    float y = (z + r.half.z) / thick, b = floor(y);
    float e0 = u01(pcg3d(uint3(r.seed, uint(int(b)), 0x33u)).x);
    float e1 = u01(pcg3d(uint3(r.seed, uint(int(b) + 1), 0x33u)).x);
    e0 *= e0 * e0; e1 *= e1 * e1;
    float t = saturate((y - b - 0.8) * 5.0);
    float depth = min(0.12, 0.2 * min(r.half.x, r.half.y)) * u01(r.seed * 0x2545f491u);
    return depth * float2(lerp(e0, e1, t * t * (3.0 - 2.0 * t)), (e1 - e0) * 6.0 * t * (1.0 - t) * 5.0 / thick);
}

static const float2 ROUGH = float2(0.030, 0.004); // m, at 0.5 and 0.12 m

// Broken-off edges: how much is missing at p (0 to 1), in bites of 0.2 to 0.5 m.
float chips(int3 c, float3 p) { return smoothstep(0.05, 0.55, vgrad(c, p, 7u, 0x7cu).w + 0.5 * vgrad(c, p, 5u, 0x7du).w); }

struct Point { float3 p; float3 loc; float s; bool gone; };

Point surface(uint vid, uint iid)
{
    Point o;
    Rock r = rock_at(pick[iid]);
    uint lod = 0u, base = 0u;
    [unroll] for (uint k = 0u; k + 1u < LODS; ++k)
    {
        uint c = 6u * (LOD_N[k] + 1u) * (LOD_N[k] + 1u);
        if (lod == k && vid >= base + c) { base += c; lod = k + 1u; }
    }
    uint n = LOD_N[lod], v = vid - base, side = (n + 1u) * (n + 1u);
    uint face = v / side, x = (v % side) % (n + 1u), y = (v % side) / (n + 1u);
    uint a = face >> 1u, b = (a + 1u) % 3u, c = (a + 2u) % 3u;

    float3 mid = float3(r.mid - F.cam.xyz) / 512.0 - F.cam_sub.xyz;
    float dist = length(mid);
    bool plain = n <= 2u;
    Solid s = solid(r, dist, plain);
    float3 q;
    q[a] = ((face & 1u) == 0u ? 1.0 : -1.0) * s.h[a];
    q[b] = s.h[b] * (2.0 * float(x) / float(n) - 1.0);
    q[c] = s.h[c] * (2.0 * float(y) / float(n) - 1.0);
    float3 p = s.c + (q - s.c) * hit(s, s.c, q - s.c);
    o.loc = p;
    if (!plain)
    {
        float step = 2.0 * max(r.half.x, max(r.half.y, r.half.z)) / float(n);
        uint which;
        float rim;
        float3 w = face_normal(s, p, max(s.edge, 0.5 * step), which, rim);
        float thin = min(1.0, 3.0 * min(r.half.x, min(r.half.y, r.half.z)));
        float up = thin * ROUGH.x * vgrad(r.mid, p, 7u, 0x73u).w * (1.0 - smoothstep(0.18, 0.35, step));
        if (step < 0.08) up += thin * ROUGH.y * vgrad(r.mid, p, 5u, 0x74u).w;
        if (step < 0.2) up -= thin * 0.09 * chips(r.mid, p) * (1.0 - smoothstep(0.0, 0.14, rim));
        up -= etched(r, p.z).x * smoothstep(0.5, 0.8, length(w.xy)) * (1.0 - smoothstep(0.08, 0.16, step));
        p += w * up;
    }
    p = ground(pick[iid], p);
    // with distance the blocks sink back into the terrain, which carries the same rock from there
    float ext = dot(abs(r.n), r.half);
    float sink = smoothstep(0.55 * F.up.w, 0.95 * F.up.w, dist);
    o.s = r.s + dot(p, r.n) - r.rise;
    o.p = mid + p - r.n * (sink * (r.s + ext + 0.4));
    // never around the eye
    float3 near = abs(mid) - r.half;
    o.gone = s.none || sink >= 1.0 || max(near.x, max(near.y, near.z)) < 0.6;
    return o;
}

struct CliffOut
{
    float4 pos : SV_Position;
    float3 loc : LOC;                   // on the solid (m from its middle)
    float3 view : VIEW;                 // from the eye (m)
    float open : OPEN;                  // height against the outer face (m)
    nointerpolation uint rock : ROCK;
};

[shader("vertex")]
CliffOut vs_cliff(uint vid : SV_VulkanVertexID, uint iid : SV_VulkanInstanceID)
{
    CliffOut o;
    Point p = surface(vid, iid);
    o.pos = p.gone ? float4(0.0, 0.0, -1.0, 1.0) : mul(F.vp, float4(p.p, 1.0));
    o.loc = p.loc;
    o.view = p.p;
    o.open = p.s;
    o.rock = pick[iid];
    return o;
}

[shader("vertex")]
float4 vs_cliff_sun(uint vid : SV_VulkanVertexID, uint iid : SV_VulkanInstanceID) : SV_Position
{
    Point p = surface(vid, iid);
    return p.gone ? float4(0.0, 0.0, -1.0, 1.0) : mul(F.vp, float4(p.p, 1.0));
}

struct CliffPixel { float4 color : SV_Target0; float4 normal : SV_Target1; };

[shader("fragment")]
CliffPixel fs_cliff(CliffOut i)
{
    Rock r = rock_at(i.rock);
    float dist = length(i.view), px = dist * F.cam_sub.w;
    // too small on screen for its broken edges (cliff_pass.rs LOD_PX)
    bool plain = 2.0 * max(r.half.x, max(r.half.y, r.half.z)) < 26.0 * px;
    Solid s = solid(r, length(float3(r.mid - F.cam.xyz) / 512.0 - F.cam_sub.xyz), plain);
    uint which;
    float rim;
    float chip = px < 0.06 ? chips(r.mid, i.loc) * (1.0 - smoothstep(0.03, 0.06, px)) : 0.0;
    float3 w = face_normal(s, i.loc, max(s.edge + 0.05 * chip * min(1.0, 3.0 * min(r.half.x, min(r.half.y, r.half.z))), 0.7 * px), which, rim);
    // the relief's slopes, fading out before they get smaller than a pixel
    float3 g = ROUGH.x * vgrad(r.mid, i.loc, 7u, 0x73u).xyz * (1.0 - smoothstep(0.05, 0.12, px));
    if (px < 0.03) g += ROUGH.y * vgrad(r.mid, i.loc, 5u, 0x74u).xyz * (1.0 - smoothstep(0.012, 0.03, px));
    g.z -= etched(r, i.loc.z).y * smoothstep(0.5, 0.8, length(w.xy)) * (1.0 - smoothstep(0.02, 0.05, px));
    float3 n = turned(i.rock, r.half, normalize(w - (g - w * dot(g, w))));
    // towards the eye: past the silhouette it would be lit from behind
    float3 v = i.view / dist;
    n = normalize(n - v * max(dot(n, v) + 0.02, 0.0));
    float3 light = F.sun.w * float3(1.0, 0.96, 0.90) * max(dot(n, F.sun.xyz), 0.0) + F.sky.w * F.sky.rgb * (0.6 + 0.4 * dot(n, F.up.xyz));
    // sky between the blocks: closes with depth under the outer face
    float open = 0.22 + 0.78 * exp(min(i.open + 0.15, 0.0) / 0.75);
    // what this face has been through (rockface.slang past, in sevenths): 0 a fresh break, 2 grey,
    // 3 iron stain, 4 dark varnish, up to 7 lichen crust. Blocks of one mass are alike.
    static const uint PAST[8] = { 5u, 3u, 2u, 2u, 2u, 2u, 2u, 2u };
    uint past = PAST[r.seed & 7u];
    if ((r.seed & 7u) > 2u)
    {
        // most masses change with the wall around them, over a few metres
        float stain = vgrad(r.mid, i.loc, 10u, 0x80u).w + 0.35 * vgrad(r.mid, i.loc, 7u, 0x81u).w;
        past = stain > 0.12 ? 3u : stain < -0.38 ? 5u : 2u;
    }
    if (dot(n, F.up.xyz) > 0.7) past = min(past + 2u, 7u) == 4u ? 5u : min(past + 2u, 7u);
    bool fresh = which > 0u && which < CUTS && u01(pcg3d(uint3(r.seed, which, 0x42u)).x) > 0.6;
    if (chip > 0.5 && rim < 0.07 * chip && (r.seed & 24u) == 0u) { fresh = true; which = 0u; } // a bite out of the edge
    if (fresh) past = u01(pcg3d(uint3(r.seed, which, 0x43u)).x) > 0.5 ? 0u : 1u;
    // a dark streak where water runs down a steep face
    float3 at = float3(r.mid) / 512.0 + i.loc;
    float3 e1 = normalize(cross(F.up.xyz, float3(0.0, 0.0, 1.0))), e2 = cross(F.up.xyz, e1);
    int3 run = int3(float3(dot(at, e1), dot(at, e2), dot(at, F.up.xyz) * 0.03) * 512.0);
    float streak = vgrad(run, 0.0, 7u, 0x75u).w + 0.8 * vgrad(run * 4, 0.0, 7u, 0x76u).w;
    // ragged at the hand's scale; the pixel cannot blend two kinds, so the edge is broken up
    float ragged = 0.0;
    if (px < 0.05) ragged = 0.45 * vgrad(r.mid, i.loc, 4u, 0x77u).w + 0.35 * vgrad(r.mid, i.loc, 2u, 0x78u).w;
    if (px < 0.006) ragged += 0.30 * vgrad(r.mid, i.loc, 1u, 0x7eu).w + 0.25 * vgrad(r.mid, i.loc, 0u, 0x7fu).w; // crumbs of lichen
    float flat = 0.9 * max(dot(n, F.up.xyz) - 0.25, 0.0);
    // iron washes out of the joints and runs down; crust and varnish keep to the damp rims
    float iron = vgrad(run * 2 + int3(7919, 0, 0), 0.0, 7u, 0x7au).w;
    if (iron + 0.7 * ragged > 0.34 + flat && !fresh) past = 3u;
    float damp = 0.55 * (1.0 - smoothstep(0.02, 0.16, rim)) * saturate(0.5 + 2.0 * vgrad(r.mid, i.loc, 8u, 0x7bu).w);
    if (streak + ragged + damp > 0.60 + flat && !fresh) past = 4u;
    CliffPixel o;
    float code = 128.0 + floor(saturate(open) * 15.0 + 0.5) * 8.0 + float(past);
    o.color = float4(saturate(float3(0.30, 0.26, 0.21) * light), code / 255.0);
    o.normal = float4((n.x * F.axis[0].xyz + n.y * F.axis[1].xyz + n.z * F.axis[2].xyz) * 0.5 + 0.5, 2.0 / 3.0);
    return o;
}

// ---- plants rooted in the cracks: grass tufts and flowering cushions at the upper edge of a block ----

static const uint BLADES = 64u; // cliff_pass.rs
static const float PLANT_GONE = 45.0; // m

struct PlantOut
{
    float4 pos : SV_Position;
    float3 n : NORMAL;
    float3 color : COLOR;
};

[shader("vertex")]
PlantOut vs_plant(uint vid : SV_VulkanVertexID, uint iid : SV_VulkanInstanceID)
{
    static const uint CORNER[15] = { 0u, 1u, 2u, 2u, 1u, 3u, 2u, 3u, 4u, 4u, 3u, 5u, 4u, 5u, 6u };
    Rock r = rock_at(pick[iid]);
    uint blade = vid / 15u, corner = CORNER[vid % 15u];
    uint3 kind = pcg3d(uint3(r.seed, 1u, 0x61u));
    uint3 a = pcg3d(uint3(r.seed, blade, 0x62u)), b = pcg3d(uint3(r.seed, blade, 0x63u));
    float3 mid = float3(r.mid - F.cam.xyz) / 512.0 - F.cam_sub.xyz;
    float dist = length(mid);
    Solid s = solid(r, dist, false);
    float3 up = F.up.xyz, along = normalize(cross(up, r.n));
    // out to the weathered face, then up it to the block's edge, where the crack holds soil
    float3 p = s.c + 0.98 * r.n * hit(s, s.c, r.n);
    float3 rise = normalize(up - r.n * dot(up, r.n) + along * 0.8 * (u01(kind.y) - 0.5));
    p += rise * hit(s, p, rise) + 0.02 * r.n;
    p = ground(pick[iid], p);
    bool cushion = u01(kind.x) < 0.45;
    float size = (1.2 + 1.6 * u01(kind.z)) * (1.0 - smoothstep(0.75 * PLANT_GONE, PLANT_GONE, dist));
    float spread = (cushion ? 0.16 : 0.07) * size, turn = 6.2831853 * u01(a.x);
    float3 side = cross(up, along), dir = cos(turn) * along + sin(turn) * side;
    float ring = sqrt(u01(a.y));
    float3 root = mid + p - 0.03 * up + dir * ring * spread * 0.5 + 0.3 * r.n * spread + along * (u01(a.z) - 0.5) * 3.0 * spread;
    bool flower = cushion && (kind.y & 1u) == 0u && blade % 7u == 0u;
    float tall = (cushion ? 0.05 + 0.05 * u01(b.x) + (flower ? 0.05 : 0.0) : 0.12 + 0.24 * u01(b.x)) * size;
    float lean = (cushion ? 0.9 : 0.35) * ring + 0.35 * u01(b.y);
    uint row = corner / 2u;
    float h = float(row) / 3.0, w = corner == 6u ? 0.0 : (corner & 1u) == 0u ? -1.0 : 1.0;
    float wide = cushion ? (row == 1u ? 0.009 : row == 2u ? 0.007 : 0.003) : 0.0022 * (1.0 - 0.6 * h);
    if (flower) wide = row == 2u ? 0.009 : 0.0015;
    wide = max(wide * size, 0.45 * dist * F.cam_sub.w * (1.0 - 0.7 * h));
    float3 at = root + tall * (h * up * (1.0 - 0.35 * lean * h) + dir * lean * h * h * 1.3);
    float3 across = normalize(cross(dir, at) + 1e-5);
    at += across * (w * wide);
    PlantOut o;
    o.pos = s.none || size <= 0.0 ? float4(0.0, 0.0, -1.0, 1.0) : mul(F.vp, float4(at, 1.0));
    o.n = normalize(up + 0.8 * dir * ring + 0.3 * r.n);
    float dry = cushion ? 0.12 * u01(b.z) : smoothstep(0.35, 0.8, u01(b.z) * 0.6 + 0.5 * u01(kind.y));
    float3 c = lerp(cushion ? float3(0.055, 0.095, 0.035) : float3(0.075, 0.115, 0.040), float3(0.31, 0.25, 0.14), dry);
    if (flower && row >= 2u) c = float3(0.46, 0.14, 0.30);
    o.color = c * lerp(0.4, 1.0, h);
    return o;
}

[shader("fragment")]
CliffPixel fs_plant(PlantOut i)
{
    float3 n = normalize(i.n);
    float3 light = F.sun.w * float3(1.0, 0.96, 0.90) * max(dot(n, F.sun.xyz), 0.0) + F.sky.w * F.sky.rgb * (0.6 + 0.4 * dot(n, F.up.xyz));
    CliffPixel o;
    o.color = float4(saturate(i.color * light), 1.0);
    // alpha 1/3: neither ground nor stone, so geology.rock leaves it alone
    o.normal = float4((n.x * F.axis[0].xyz + n.y * F.axis[1].xyz + n.z * F.axis[2].xyz) * 0.5 + 0.5, 1.0 / 3.0);
    return o;
}
