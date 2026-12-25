// Steep rock as fracture-bounded blocks (ADR 0127, src/cliff.rs). Each instance is a box of the
// joint network. The vertex shader turns it into rock: weathered edges, corners broken off along
// flat scars, thin beds etched into the side faces, rough faces, and the bend of the planes.
// Everything is a function of the block's planet-fixed lattice position and hash, so any grid of
// any distance samples the same surface. Drawn into terrain's targets before the depth copy, with
// alpha 2/3 in terrain.normal (geology.rock's stone: ADR 0093); terrain.color's alpha carries how
// much sky the point sees between the blocks (5 bits) and which stone it is (3 bits; app.slang).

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
struct Rock
{
    int3 mid; uint seed;     // 2^-9 m; hash, low 3 bits: which stone
    float3 half; float s;    // m; middle's height over the terrain
    float3 n; float rise;    // surface normal; height of the outer face
    float3 cut; float at;    // the weathered face: normal, distance from the middle
};

[[vk::binding(0, 0)]] ConstantBuffer<CliffFrame> F;
[[vk::binding(1, 0)]] StructuredBuffer<Rock> rocks;
[[vk::binding(2, 0)]] StructuredBuffer<uint> pick;

static const uint LODS = 6u; // cliff_pass.rs LOD_N
static const uint LOD_N[LODS] = { 80u, 36u, 16u, 7u, 3u, 1u };

uint3 pcg3d(uint3 v)
{
    v = v * 1664525u + 1013904223u;
    v.x += v.y * v.z; v.y += v.z * v.x; v.z += v.x * v.y;
    v ^= v >> 16u;
    v.x += v.y * v.z; v.y += v.z * v.x; v.z += v.x * v.y;
    return v;
}
float u01(uint h) { return float(h >> 8u) / 16777216.0; }

// Vector value noise in [-1, 1], cells of 2^w units of 2^-8 m (cliff.rs vnoise3).
// c: 2^-9 m lattice point, f: metres from it.
float3 vnoise3(int3 c, float3 f, uint w, uint salt)
{
    float3 u = f * 256.0 + 0.5 * float3(c & 1);
    float3 fl = floor(u);
    int3 p = (c >> 1) + int3(fl);
    int3 cell = p >> int(w);
    float3 t = (float3(p & int((1u << w) - 1u)) + (u - fl)) / float(1u << w);
    t = t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    float3 o = 0.0;
    [unroll] for (uint k = 0u; k < 8u; ++k)
    {
        int3 d = int3(k & 1u, (k >> 1u) & 1u, k >> 2u);
        uint3 h = pcg3d(uint3(cell + d) ^ uint3(salt, 0u, 0u));
        float3 g = lerp(1.0 - t, t, float3(d));
        o += float3(h >> 8u) * (g.x * g.y * g.z / 8388608.0);
    }
    return o - 1.0;
}

struct Shape
{
    Rock r;
    float3 cut;     // normal of the weathered face
    float cut_at;   // its distance from the middle (m); large: none
    float3 deep;    // a point inside the block, behind that face
    float bevel;
    float soft;     // rounding of broken edges (m)
    float fine;     // weight of the 0.12 m relief
    bool plain;     // a box: too far for anything else
};

// The part of a convex block beyond the plane dot(p, w) = d is broken off: the point slides to
// the plane along the line to c, a point of the block behind it, so it never leaves the block.
// The new edge is round over about k (m), which is at least the grid's spacing.
float3 broken(float3 p, float3 w, float d, float3 c, float k)
{
    float here = dot(p, w), base = dot(c, w), over = here - d;
    if (over <= -2.0 * k || here - base < 1e-4) return p;
    over = 0.5 * (over + sqrt(over * over + k * k));
    return c + (p - c) * max((here - over - base) / (here - base), 0.0);
}

// The rock's surface for a point p on the box (m from its middle), on the face across `axis`.
float3 rock_at(Shape s, float3 p, uint axis)
{
    float3 h = s.r.half;
    if (!s.plain)
    {
        // thin beds stand out or are etched back on the faces that cut them, a few of them deep
        if (axis != 2u)
        {
            float y = (p.z + h.z) / (0.10 + 0.22 * u01(s.r.seed * 0x9e3779b9u));
            float b = floor(y);
            float e0 = u01(pcg3d(uint3(s.r.seed, uint(int(b)), 0x33u)).x);
            float e1 = u01(pcg3d(uint3(s.r.seed, uint(int(b) + 1), 0x33u)).x);
            e0 *= e0; e1 *= e1;
            float etch = lerp(e0 * e0, e1 * e1, smoothstep(0.75, 1.0, y - b));
            p[axis] -= sign(p[axis]) * etch * min(0.13, 0.25 * h[axis]);
        }
        // weathered edges
        float3 core = clamp(p, -(h - s.bevel), h - s.bevel);
        float3 d = p - core;
        float l = length(d);
        p = l > s.bevel ? core + d * (s.bevel / l) : p;
        // corners and edges broken off along flat scars
        float small = min(h.x, min(h.y, h.z));
        [unroll] for (uint k = 0u; k < 6u; ++k)
        {
            uint3 a = pcg3d(uint3(s.r.seed, k, 0x31u));
            uint3 b = pcg3d(uint3(s.r.seed, k, 0x32u));
            float3 w = float3(u01(a.x), u01(a.y), u01(a.z));
            w = normalize(w * w + 0.04) * (float3(b & 1u) * 2.0 - 1.0);
            float deep = u01(b.x);
            p = broken(p, w, dot(abs(w), h) - small * (0.06 + 0.95 * deep * deep), 0.0, s.soft);
        }
    }
    p = broken(p, s.cut, s.cut_at, s.deep, s.soft);
    if (!s.plain)
    {
        float small = min(h.x, min(h.y, h.z));
        float3 rough = 0.045 * vnoise3(s.r.mid, p, 7u, 0x73u);
        if (s.fine > 0.0)
            rough += s.fine * 0.014 * vnoise3(s.r.mid, p, 5u, 0x74u);
        p += rough * min(1.0, small * 3.0);
    }
    return p + 1.7 * vnoise3(s.r.mid, p, 13u, 0x71u) + 0.32 * vnoise3(s.r.mid, p, 11u, 0x72u);
}

struct Point { float3 p; float3 n; float s; float scar; bool gone; };

float along(uint k, uint n, float h, float bevel)
{
    if (n == 1u) return k == 0u ? -h : h;
    if (k == 0u) return -h;
    if (k == n) return h;
    return (h - bevel) * (2.0 * float(k - 1u) / float(n - 2u) - 1.0);
}

Point surface(uint vid, uint iid, bool want_n, out Rock r)
{
    Point o;
    r = rocks[pick[iid]];
    uint lod = 0u, base = 0u;
    [unroll] for (uint k = 0u; k + 1u < LODS; ++k)
    {
        uint c = 6u * (LOD_N[k] + 1u) * (LOD_N[k] + 1u);
        if (lod == k && vid >= base + c) { base += c; lod = k + 1u; }
    }
    uint n = LOD_N[lod], v = vid - base, side = (n + 1u) * (n + 1u);
    uint face = v / side, x = (v % side) % (n + 1u), y = (v % side) / (n + 1u);
    uint a = face >> 1u, b = (a + 1u) % 3u, c = (a + 2u) % 3u;
    float dir = (face & 1u) == 0u ? 1.0 : -1.0;

    float3 mid = float3(r.mid - F.cam.xyz) / 512.0 - F.cam_sub.xyz;
    float dist = length(mid);
    Shape s;
    s.r = r;
    float small = min(r.half.x, min(r.half.y, r.half.z));
    s.bevel = min(0.02 + 0.07 * u01(r.seed * 0x85ebca6bu), 0.3 * small);
    s.fine = 1.0 - smoothstep(12.0, 30.0, dist);
    s.plain = n == 1u;
    s.soft = max(0.5 * s.bevel, 1.2 * max(r.half.x, max(r.half.y, r.half.z)) / float(n));
    // the weathered face; with distance the blocks that keep their corners end there too
    float ext = dot(abs(r.n), r.half);
    float far = smoothstep(150.0, 400.0, dist);
    float3 aw = abs(r.cut);
    s.cut = r.cut;
    s.cut_at = min(r.at, lerp(1e3, max(r.rise - r.s, 0.0), far));
    s.deep = -0.8 * r.half * s.cut / max(aw.x, max(aw.y, aw.z));
    bool none = s.cut_at < dot(s.deep, s.cut) + 0.03;

    float3 q;
    q[a] = dir * r.half[a];
    q[b] = along(x, n, r.half[b], s.bevel);
    q[c] = along(y, n, r.half[c], s.bevel);
    float3 p = rock_at(s, q, a);
    float3 p0 = p - (1.7 * vnoise3(r.mid, 0.0, 13u, 0x71u) + 0.32 * vnoise3(r.mid, 0.0, 11u, 0x72u));
    o.n = float3(0.0, 0.0, 1.0);
    if (want_n)
    {
        float e = clamp(0.5 * max(r.half[b], r.half[c]) / float(n), 0.008, 0.25);
        float eb = q[b] > 0.0 ? -e : e, ec = q[c] > 0.0 ? -e : e;
        float3 q1 = q, q2 = q;
        q1[b] += eb;
        q2[c] += ec;
        float3 g = cross((rock_at(s, q1, a) - p) * sign(eb), (rock_at(s, q2, a) - p) * sign(ec)) * dir;
        o.n = normalize(g);
    }
    // with distance the blocks sink back into the terrain, which carries the same rock from there
    float sink = smoothstep(0.55 * F.up.w, 0.95 * F.up.w, dist);
    o.s = r.s + dot(p, r.n) - r.rise;
    o.p = mid + p - r.n * (sink * (r.s + ext + 0.4));
    // never around the eye
    float3 near = abs(mid + 1.7 * vnoise3(r.mid, 0.0, 13u, 0x71u)) - r.half;
    o.scar = smoothstep(0.04, 0.0, s.cut_at - dot(p0, s.cut));
    o.gone = none || sink >= 1.0 || max(near.x, max(near.y, near.z)) < 0.6;
    return o;
}

struct CliffOut
{
    float4 pos : SV_Position;
    float3 n : NORMAL;
    float2 open : OPEN;                 // height against the outer face (m); on the weathered face
    nointerpolation float2 tint : TINT; // tone, hash
    float3 view : VIEW;
};

[shader("vertex")]
CliffOut vs_cliff(uint vid : SV_VulkanVertexID, uint iid : SV_VulkanInstanceID)
{
    CliffOut o;
    Rock r;
    Point p = surface(vid, iid, true, r);
    o.pos = p.gone ? float4(0.0, 0.0, -1.0, 1.0) : mul(F.vp, float4(p.p, 1.0));
    o.n = p.n;
    o.view = p.p;
    o.open = float2(p.s, p.scar);
    uint3 h = pcg3d(uint3(r.seed, 1u, 0x41u));
    o.tint = float2(float(r.seed & 7u), u01(h.y));
    return o;
}

[shader("vertex")]
float4 vs_cliff_sun(uint vid : SV_VulkanVertexID, uint iid : SV_VulkanInstanceID) : SV_Position
{
    Rock r;
    Point p = surface(vid, iid, false, r);
    return p.gone ? float4(0.0, 0.0, -1.0, 1.0) : mul(F.vp, float4(p.p, 1.0));
}

struct CliffPixel { float4 color : SV_Target0; float4 normal : SV_Target1; };

[shader("fragment")]
CliffPixel fs_cliff(CliffOut i)
{
    float3 n = normalize(i.n);
    // towards the eye: an interpolated normal past the silhouette would be lit from behind
    float3 v = normalize(i.view);
    n = normalize(n - v * max(dot(n, v) + 0.02, 0.0));
    float3 light = F.sun.w * float3(1.0, 0.96, 0.90) * max(dot(n, F.sun.xyz), 0.0) + F.sky.w * F.sky.rgb * (0.6 + 0.4 * dot(n, F.up.xyz));
    // sky between the blocks: closes with depth under the outer face
    float open = 0.22 + 0.78 * exp(min(i.open.x + 0.15, 0.0) / 0.75);
    // the block's stone, or the paler rock of a younger scar (app.slang CLIFF_TONE)
    float t = i.tint.x;
    uint tone = i.open.y > 0.5 && i.tint.y > 0.62 ? 7u : uint(t + 0.5);
    CliffPixel o;
    float code = min(floor(open * 31.0 + 0.5) * 8.0 + float(tone), 254.0);
    o.color = float4(saturate(float3(0.30, 0.26, 0.21) * light), code / 255.0);
    o.normal = float4((n.x * F.axis[0].xyz + n.y * F.axis[1].xyz + n.z * F.axis[2].xyz) * 0.5 + 0.5, 2.0 / 3.0);
    return o;
}
