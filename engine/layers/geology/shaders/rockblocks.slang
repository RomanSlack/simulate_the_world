// stw-geology: rock made of planar faces (ADR 0165). Requires procgen.slang.
//
// The rock is a union of blocks cut by three joint sets. A level is a grid of oblique cells whose
// planes sit at hashed positions; joints of the cleft set run through, bedding joints end on them
// and cross joints end on both. A cell is solid when its centre lies below the surface plus a
// hashed offset, so the face is a staircase of joint planes. The view ray walks the cells to the
// first solid one: that gives the true face normal and hides what lies behind a ledge. A second
// walk towards the sun gives the shadow. The next level cuts the face that was hit into smaller
// blocks, in a frame turned a little by the parent's hash.
//
// CPU twin: src/blocks.rs, same constants. Levels finer than the footprint return the mean of
// their light instead (ADR 0010, rb_mean_light).

static const float3 RB_SHAPE = float3(1.0, 1.2, 0.62); // block edges over the level's size: strike, down dip (plus 1.4 S / 11 m: the great blocks are long), across beds
static const float RB_JITTER = 0.72;                   // spread of a joint's position, in cells
static const float RB_TOP = 11.0;                      // size of the largest blocks (m), each level a third of the last
static const float RB_AMP = 0.30;                      // spread of the blocks' offsets over the level's size
static const float RB_ROOF = 1.7;                      // no block reaches further out, over the amplitude (rb_offset is under 1.67)
static const float RB_TURN = 0.22;                     // turn of a block's own joints against its parent's
static const float RB_LEVEL_TONE = 0.982;              // mean darkening of one level's joints
static const float RB_TONE_MEAN = 0.947;               // of all levels
static const float RB_SELF_SHADE = 1.08;               // the measured albedo is of rough rock from above: its own shade is in it already
static const uint RB_LEVELS = 3u;                      // 11, 3.7 and 1.2 m; finer cells are rf_level (ADR 0093) on the faces found here
static const uint RB_EYE_STEPS = 10u;
static const uint RB_SUN_STEPS = 6u;

uint rb_hash(uint a, uint b, uint c, uint s)
{
    uint h = a * 0x8da6b343u ^ b * 0xd8163841u ^ c * 0xcb1ab31fu ^ s;
    h ^= h >> 15u;
    h *= 0x2c1b3c6du;
    h ^= h >> 12u;
    h *= 0x297a2d39u;
    h ^= h >> 15u;
    return h;
}
float rb_u(uint h) { return float(h >> 8u) / 16777216.0; }

struct RbSpan { int k; float lo, hi; };
// Joint k of a set, in cells.
float rb_joint(int k, uint axis, int a, int b, uint seed)
{
    return float(k) + RB_JITTER * (rb_u(rb_hash(uint(k), uint(a) + 0x2545f491u, uint(b) + 0x6c8e9cf5u, seed + axis * 0x9e3779b9u)) - 0.5);
}
RbSpan rb_span(float v, uint axis, int a, int b, uint seed)
{
    int k = int(floor(v + 0.5));
    float p = rb_joint(k, axis, a, b, seed);
    bool up = v >= p;
    float q = rb_joint(up ? k + 1 : k - 1, axis, a, b, seed);
    RbSpan s;
    s.k = up ? k : k - 1;
    s.lo = up ? p : q;
    s.hi = up ? q : p;
    return s;
}
struct RbCell { int3 k; float3 lo, hi; };
RbCell rb_locate(float3 v, uint seed)
{
    RbSpan x = rb_span(v.x, 0u, 0, 0, seed);
    RbSpan z = rb_span(v.z, 2u, x.k, 0, seed);
    RbSpan y = rb_span(v.y, 1u, x.k, z.k, seed);
    RbCell c;
    c.k = int3(x.k, y.k, z.k);
    c.lo = float3(x.lo, y.lo, z.lo);
    c.hi = float3(x.hi, y.hi, z.hi);
    return c;
}
// How far out of the surface a block may have its centre, over the level's amplitude: its own
// hash, a rib of three blocks, and the whole column; one column in seven is a cleft.
float rb_offset(int3 k, uint seed)
{
    float own = rb_u(rb_hash(uint(k.x), uint(k.y), uint(k.z), seed ^ 0x1b873593u));
    float rib = rb_u(rb_hash(uint(k.x), uint(int(floor(float(k.y) / 3.0))), 9u, seed + 5u));
    float col = rb_u(rb_hash(uint(k.x), 3u, 7u, seed + 11u));
    return 0.5 * (own - 0.5) + 0.8 * (rib - 0.5) + 1.5 * (col - 0.5) - 1.6 * saturate((col - 0.86) * 20.0) + 0.17;
}

struct RbHit { bool hit; float t; uint axis; RbCell c; };
// Walks v + t dv from t. slope: height over the surface per cell unit of each axis; h0: the height of v = 0.
RbHit rb_walk(float3 v, float3 dv, float t, float eps, float3 slope, float h0, float amp, uint seed, uint steps)
{
    RbHit r;
    r.hit = false;
    r.t = t;
    float3 al = abs(slope);
    r.axis = al.x > al.y ? (al.x > al.z ? 0u : 2u) : (al.y > al.z ? 1u : 2u);
    r.c = rb_locate(v + dv * (t + eps), seed);
    float3 inv = 1.0 / float3(abs(dv.x) < 1e-6 ? 1e-6 : dv.x, abs(dv.y) < 1e-6 ? 1e-6 : dv.y, abs(dv.z) < 1e-6 ? 1e-6 : dv.z);
    r.hit = h0 + dot(slope, 0.5 * (r.c.lo + r.c.hi)) < amp * rb_offset(r.c.k, seed);
    // a climbing ray above every possible block has left the rock (RB_ROOF: the largest offset)
    float rise = dot(slope, dv);
    float roof = RB_ROOF * amp + 0.5 * (1.0 + RB_JITTER) * dot(al, float3(1.0)) - h0 - dot(slope, v);
    for (uint i = 1u; i < steps && !r.hit && !(rise > 0.0 && rise * r.t > roof); ++i)
    {
        float3 te = max((select(dv > 0.0, r.c.hi, r.c.lo) - v) * inv, r.t);
        r.axis = te.x < te.y ? (te.x < te.z ? 0u : 2u) : (te.y < te.z ? 1u : 2u);
        r.t = te[r.axis];
        r.c = rb_locate(v + dv * (r.t + eps), seed);
        r.hit = h0 + dot(slope, 0.5 * (r.c.lo + r.c.hi)) < amp * rb_offset(r.c.k, seed);
    }
    return r;
}

// Direct light on a staircase of planes M (rows) with mean normal n, seen from e, over that on the
// smooth surface. n = sum a_i M_i, so |a_i| is the area of set i's faces per area of surface; the
// eye sees each by its projected area, and the lit faces share the light the surface receives.
float rb_mean_light(float3 a, float3x3 M, float3 e, float3 s, float sn)
{
    float3 sg = select(a >= 0.0, float3(1.0), float3(-1.0));
    float3 seen = abs(a) * max(sg * mul(M, e), 0.0);
    float3 lit = max(sg * mul(M, s), 0.0);
    float on = dot(seen, lit) / max(seen.x + seen.y + seen.z, 1e-3);
    return clamp(on / max(dot(abs(a), lit), 1e-3), 0.3, 1.7); // the smooth surface's n . s cancels
}

struct RbOut
{
    float3 n;      // face normal, joint frame
    float3 move;   // from the smooth surface to the face (m, joint frame)
    float sun;     // direct light over that of the face alone
    float tone;    // block tone and joints, mean RB_TONE_MEAN
    float iron, varnish, edge;
};

// q: joint-frame lattice point; bend: slow displacement (m); n surface normal, e to the eye, s to the sun, all joint frame
// steep: 0 on gentle ground, where rock breaks to slabs in the slope and not to boxes; turn: tilt of the faces from place to place
RbOut rock_blocks(LatticePoint3 q, float3 bend, float3 turn, float3 n, float3 e, float3 s, float fp, float busy, float steep, bool stone)
{
    int3 at = q.p + (1 << 20); // the anchor (the summit) lies in the middle of a tile
    int3 tile = at >> 21;
    float3 x = (float3(at - (tile << 21) - (1 << 20)) + q.sub) / 256.0 + bend;
    uint seed = rb_hash(uint(tile.x), uint(tile.y), uint(tile.z), 0x1f3d5b79u);
    // the cleft set leans, the cross joints stand near vertical, so ledges end in lit risers and not in black undersides
    float3x3 M = float3x3(normalize(float3(1.0, -0.20, -0.10)), normalize(float3(0.16, 1.0, 0.90)), float3(0.0, 0.0, 1.0));
    RbOut o;
    o.n = n; o.move = 0.0; o.sun = 1.0; o.tone = 1.0; o.iron = 0.0; o.varnish = 0.0; o.edge = 0.0;
    float3 nf = n;
    float S = RB_TOP;
    bool mean_done = false;
    for (uint l = 0u; l < RB_LEVELS; ++l)
    {
        float w = saturate((S / fp - 1.2) / 1.8);
        // some faces stay whole at this size: large clean faces lie beside broken ones
        bool whole = l > 0u && rb_u(rb_hash(seed, 21u, l, 23u)) < 0.60 - 0.35 * busy;
        bool draw = w > 0.0 && !whole && !(stone && l < 2u);
        float3 m0 = M[0], m1 = M[1], m2 = M[2];
        float3 c0 = cross(m1, m2), c1 = cross(m2, m0), c2 = cross(m0, m1);
        float id = 1.0 / dot(m0, c0);
        c0 *= id; c1 *= id; c2 *= id;                       // edges of the cells: M x (c0 a + c1 b + c2 c) = (a, b, c)
        float3 a = float3(dot(nf, c0), dot(nf, c1), dot(nf, c2));
        float sn = dot(nf, s);
        float far = 1.0;
        if (w < 1.0 && !mean_done && sn > 0.05 && !stone)
        {
            far = rb_mean_light(a, M, e, s, sn);
            mean_done = true;
        }
        if (draw)
        {
            float quiet = 0.3 + 0.7 * busy;
            float amp = RB_AMP * S * quiet * (l < 2u ? 1.0 : 0.7);
            float3 size = S * (RB_SHAPE + float3(0.0, 1.4 * S / RB_TOP, 0.0)), inv = 1.0 / size;
            float3 slope = a * size;
            float3 v = mul(M, x) * inv;
            float h0 = -dot(slope, v);
            float vn = dot(e, nf);
            float3 d = -normalize(vn < 0.3 ? e + nf * (0.3 - vn) : e);
            float top = RB_ROOF * amp + 0.5 * (1.0 + RB_JITTER) * dot(abs(slope), float3(1.0));
            float3 dv = mul(M, d) * inv;
            float eps = 1e-3 * S;
            RbHit r = rb_walk(v, dv, top / dot(d, nf), eps, slope, h0, amp, seed, RB_EYE_STEPS);
            if (r.hit)
            {
                float ww = w * (0.52 + 0.38 * busy) * (l < 3u ? 0.2 + 0.8 * steep : 1.0); // the large form stays in the light
                float sg = dv[r.axis] > 0.0 ? -1.0 : 1.0;
                float3 fn = M[r.axis] * sg;
                float3 xh = x + d * r.t;
                float3 vh = v + dv * r.t;
                float lit = 1.0;
                if (dot(fn, s) > 0.0)
                {
                    float3 off = float3(r.axis == 0u ? 1.0 : 0.0, r.axis == 1u ? 1.0 : 0.0, r.axis == 2u ? 1.0 : 0.0) * (sg * 2e-3);
                    if (rb_walk(vh + off, mul(M, s) * inv, 0.0, eps, slope, h0, amp, seed, RB_SUN_STEPS).hit) lit = 0.0;
                }
                uint h = rb_hash(uint(r.c.k.x), uint(r.c.k.y), uint(r.c.k.z), seed ^ 0x51ed270bu);
                uint h1 = rb_hash(h, 1u, 2u, 3u), h2 = rb_hash(h, 4u, 5u, 6u);
                // open joints along the block's edges
                float3 ed = min(vh - r.c.lo, r.c.hi - vh) * size;
                float de = r.axis == 0u ? min(ed.y, ed.z) : (r.axis == 1u ? min(ed.x, ed.z) : min(ed.x, ed.y));
                float wide = 0.05 * S * quiet * saturate(2.2 * rb_u(h1) - 1.0);
                float crack = saturate((wide + 0.5 * fp - de) / fp) * min(1.0, 2.0 * wide / fp);
                float tone = (1.0 + 0.16 * (2.0 * rb_u(h2) - 1.0)) * (1.0 - 0.8 * crack);
                o.tone *= lerp(RB_LEVEL_TONE, tone, ww);
                o.sun *= lerp(far, lit, ww);
                o.n = normalize(lerp(o.n, normalize(fn + turn), ww));
                o.move += ww * (xh - x);
                o.edge = max(o.edge, w * saturate(2.2 * rb_u(h1) - 1.0) * exp(-max(de, 0.0) / (0.12 * S)));
                o.iron += w * 0.22 * (2.0 * frac(rb_u(h1) * 7.3 + 0.31) - 1.0);
                if (l == 1u || l == 2u) o.varnish += w * 0.5 * smoothstep(0.88, 0.92, rb_u(h2));
                // descend: the smaller blocks are cut from this face, addressed from its block's corner
                float3 lo = r.c.lo * size;
                x = xh - (c0 * lo.x + c1 * lo.y + c2 * lo.z);
                nf = fn;
                seed = h;
            }
            else
            {
                o.sun *= far;
                o.tone *= RB_LEVEL_TONE;
            }
            uint3 r0 = pcg3d(uint3(seed, seed + 1u, seed + 2u)), r1 = pcg3d(uint3(seed + 3u, seed + 7u, seed + 5u)), r2 = pcg3d(uint3(seed + 13u, seed + 17u, seed + 15u));
            float k = 2.0 * RB_TURN;
            M[0] = normalize(float3(1.0, 0.0, 0.0) + k * (float3(r0 >> 8u) / 16777216.0 - 0.5));
            M[1] = normalize(float3(0.0, 1.0, 0.7) + k * (float3(r1 >> 8u) / 16777216.0 - 0.5));
            M[2] = normalize(float3(0.0, 0.0, 1.0) + k * (float3(r2 >> 8u) / 16777216.0 - 0.5));
        }
        else
        {
            o.sun *= far;
            o.tone *= RB_LEVEL_TONE;
        }
        S *= 1.0 / 3.0;
    }
    return o;
}
