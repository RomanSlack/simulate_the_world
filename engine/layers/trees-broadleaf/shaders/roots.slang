// Roots laid bare around a trunk: the twin of src/roots.rs, which has the sources and the tests.
// Hashing is the same bit for bit; lengths agree to a fraction of a millimetre (tools/roots_check).
// About 13 double pcg4d hashes per call when all three sectors have side roots.

struct RootKind
{
    uint2 n;        // fewest main roots, number of counts
    float area;     // sum of squared root diameters over the squared collar diameter
    float2 main;    // taper 1 / (1 + a x + b x^2)
    float2 side;
    float fork;     // m between forks
    float reach;    // m, grown tree
    float2 depth;   // top of a running root: least, range (m)
};

static const RootKind ROOT_SPRUCE = { uint2(6u, 5u), 0.95, float2(1.739, -0.043), float2(1.409, -0.095), 0.57, 8.7, float2(0.01, 0.20) };
static const RootKind ROOT_PINE = { uint2(5u, 4u), 0.60, float2(1.216, 1.990), float2(1.790, -0.356), 0.47, 6.0, float2(0.04, 0.25) };
static const RootKind ROOT_BROAD = { uint2(7u, 5u), 0.50, float2(1.112, -0.022), float2(1.801, -0.462), 0.73, 11.6, float2(0.03, 0.30) };

struct RootTrunk { uint4 seed; RootKind kind; float collar; };

struct RootBare
{
    float up;       // height over the soil, m, mean over the footprint
    float cover;    // share of the footprint that is root
    float radius;   // of the root that covers most, m
    float2 dir;     // unit direction it runs in
    float along;    // m from the collar
    uint id;
};

static const float RT_TAU = 6.28318530718;

uint4 rt_pcg4d(uint4 a)
{
    uint4 v = a * 1664525u + 1013904223u;
    v.x += v.y * v.w; v.y += v.z * v.x; v.z += v.x * v.y; v.w += v.y * v.z;
    v ^= v >> 16u;
    v.x += v.y * v.w; v.y += v.z * v.x; v.z += v.x * v.y; v.w += v.y * v.z;
    return v;
}
uint4 rt_hash(RootTrunk t, uint root, uint fork)
{
    return rt_pcg4d(rt_pcg4d(uint4(t.seed.x ^ root, t.seed.y ^ fork, t.seed.z, t.seed.w ^ 13312u)));
}
float2 rt_halves(uint w) { return float2(float(w & 0xffffu), float(w >> 16u)) * (1.0 / 65536.0); }
float rt_taper(float2 c, float x) { return 1.0 / (1.0 + c.x * x + c.y * x * x); }
float rt_smooth(float a, float b, float x) { float t = saturate((x - a) / (b - a)); return t * t * (3.0 - 2.0 * t); }
float rt_reach(RootTrunk t) { return min(38.0 * 2.0 * t.collar / 1.3, t.kind.reach); }

struct RtMain { float theta, d0, depth; float4 phase; float3 len; uint id; };

RtMain rt_main(RootTrunk t, uint k, uint n)
{
    uint4 h = rt_hash(t, k, 0u);
    float2 a = rt_halves(h.x), c = rt_halves(h.y), e = rt_halves(h.z), g = rt_halves(h.w);
    RtMain m;
    m.theta = RT_TAU * (float(k) + 0.5 + 0.6 * (a.x - 0.5)) / float(n);
    m.d0 = 2.0 * t.collar * sqrt(t.kind.area * (0.5 + a.y) / float(n));
    m.depth = t.kind.depth.x + t.kind.depth.y * c.x * c.x;
    m.phase = RT_TAU * float4(c.y, e.x, e.y, g.x);
    m.len = float3(7.0 + 3.0 * a.y, 2.0 + 1.5 * c.y, 0.7 + 0.4 * e.x);
    m.id = h.w;
    return m;
}
float rt_d(RtMain m, RootTrunk t, float s)
{
    float end = rt_reach(t);
    return m.d0 * rt_taper(t.kind.main, s) * (1.0 - rt_smooth(0.8 * end, end, s));
}
float2 rt_wander(RtMain m, float s) // metres sideways, slope
{
    float3 a = float3(0.03, 0.04, 0.04), q = RT_TAU * s / m.len + m.phase.xyz;
    float w = dot(a * m.len, sin(q)), dw = RT_TAU * dot(a, cos(q));
    float r = s / (s + 1.0);
    return float2(w * r, dw * r + w / ((s + 1.0) * (s + 1.0)));
}
float rt_top(RtMain m, RootTrunk t, float s)
{
    float near = exp(-s / (1.9 * t.collar));
    float wave = 0.35 * m.depth * sin(RT_TAU * s / (0.5 * m.len.y) + m.phase.w);
    return 0.5 * m.d0 * near + (wave - m.depth) * (1.0 - near);
}
float rt_ellipse(float y, float a, float b)
{
    float q = clamp(y / a, -1.0, 1.0);
    return 0.5 * a * b * (q * sqrt(max(1.0 - q * q, 0.0)) + asin(q));
}
void rt_lay(inout RootBare o, float y, float a, float b, float zc, float fp_, float2 dir, float along, uint id)
{
    if (zc + b <= 0.0 || a <= 1e-5) return;
    float w = zc >= 0.0 ? a : a * sqrt(max(1.0 - (zc / b) * (zc / b), 0.0));
    float fp = max(fp_, 0.02 * a);
    float lo = max(y - 0.5 * fp, -w), hi = min(y + 0.5 * fp, w);
    if (hi <= lo) return;
    float cover = (hi - lo) / fp;
    float up = max((zc * (hi - lo) + rt_ellipse(hi, a, b) - rt_ellipse(lo, a, b)) / fp, 0.0);
    if (cover > o.cover) { o.radius = a; o.dir = dir; o.along = along; o.id = id; }
    o.up = max(o.up, up) + min(0.25 * fp / w, 1.0) * min(o.up, up);
    o.cover = 1.0 - (1.0 - o.cover) * (1.0 - cover);
}
float2 rt_run(float2 ray, float slope) { return (ray + slope * float2(-ray.y, ray.x)) / sqrt(1.0 + slope * slope); }

void rt_root(RootTrunk t, uint k, uint n, float r, float2 ray, float theta, float bared, float fp, inout RootBare o)
{
    RtMain m = rt_main(t, k, n);
    float s = r - t.collar;
    float a = theta - m.theta;
    a -= RT_TAU * round(a / RT_TAU);
    float2 w = rt_wander(m, s);
    float slope = w.y - w.x / r;
    float y = r * a - w.x;
    float rad = 0.5 * rt_d(m, t, s);
    float b = rad * (1.0 + exp(-s / (1.9 * t.collar)));
    rt_lay(o, y / sqrt(1.0 + slope * slope), rad, b, rt_top(m, t, s) + bared - b, fp, rt_run(ray, slope), s, m.id);
    int cell = int(s / t.kind.fork);
    float end = 2.2 * t.kind.fork;
    [unroll] for (int i = 0; i < 3; i++)
    {
        int c = cell - 2 + i;
        uint4 h = rt_hash(t, k, uint(c));
        float2 u = rt_halves(h.x), p = rt_halves(h.y), e = rt_halves(h.z);
        float s0 = (float(c) + 0.25 + 0.5 * u.x) * t.kind.fork;
        float x = s - s0;
        if (c >= 1 && x > 0.0 && x < end)
        {
            float d0 = rt_d(m, t, s0 - 0.5 * t.kind.fork), d1 = rt_d(m, t, s0 + 0.5 * t.kind.fork);
            float start = min(sqrt(max(d0 * d0 - d1 * d1, 0.0)), d1);
            float rb = 0.5 * start * rt_taper(t.kind.side, x) * (1.0 - rt_smooth(0.6 * end, end, x));
            float side = (h.w & 1u) == 0u ? 1.0 : -1.0, turn = 0.5 + 0.5 * u.y;
            float far = 0.35 + 0.35 * p.x;
            float drop = exp(-x * turn / far);
            float off = side * far * (1.0 - drop);
            float sl = slope + side * turn * drop - off / r;
            float zs = rt_top(m, t, s0) - 0.5 * rt_d(m, t, s0) + 0.5 * start;
            float deep = t.kind.depth.x + t.kind.depth.y * p.y * e.x;
            float top = zs + (-deep - zs) * (1.0 - exp(-x / 0.3));
            rt_lay(o, (y - off) / sqrt(1.0 + sl * sl), rb, rb, top + bared - rb, fp, rt_run(ray, sl), s, h.w);
        }
    }
}

// p: metres (east, north) from the middle of the trunk along the ground; bared: soil lost here
// since the tree stood in it, m; fp: width of a pixel on the ground, m.
RootBare roots_at(RootTrunk t, float2 p, float bared, float fp_)
{
    RootBare o;
    o.up = 0.0; o.cover = 0.0; o.radius = 0.0; o.dir = float2(0.0); o.along = 0.0; o.id = 0u;
    float r = length(p);
    if (r <= t.collar || r >= t.collar + rt_reach(t)) return o;
    uint n = t.kind.n.x + rt_hash(t, 0xffffffffu, 0u).x % t.kind.n.y;
    float theta = atan2(p.y, p.x);
    float fp = min(fp_, RT_TAU * r / float(n));
    float turn = theta / RT_TAU;
    uint k = uint((turn - floor(turn)) * float(n)) % n;
    float2 ray = p / r;
    rt_root(t, (k + n - 1u) % n, n, r, ray, theta, bared, fp, o);
    rt_root(t, k, n, r, ray, theta, bared, fp, o);
    rt_root(t, (k + 1u) % n, n, r, ray, theta, bared, fp, o);
    return o;
}
