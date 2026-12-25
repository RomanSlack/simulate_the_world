// stw-geology: the joint network of layered rock (scout-fracture). The CPU twin is
// src/joints.rs, which documents the model; test tests/joints_gpu.rs holds the two together.
// Requires procgen.slang (pcg3d, LatticePoint3).
//
// Rock is cut by three sets of planes, hierarchically: a block of one level is split by hashed
// planes along its own axes into the blocks of the next, so a younger joint always ends on an
// older one and blocks tile space. One walk from the 64 m block to the 10 cm block returns
// height, slope, crevice darkness and identity of the same planes. Levels too small for the
// footprint are skipped and leave their measured means (ADR 0010).

struct JnIn
{
    LatticePoint3 q;    // the point in the joint frame, 2^-8 m units
    float3x3 N;         // rows: unit normals of dip joints, strike joints and beds (caller's axes)
    float3 n;           // unit surface normal
    float3 fall;        // unit fall line on the surface, 0 where level
    float3 sun;         // unit direction to the sun
    float fp;           // footprint (m), its short axis
    float3 skew;        // along the surface, away from the eye: a footprint reaches sqrt(1 + dot(d, skew)^2) times further along d
    float big;          // height of the two great levels: 0 where the terrain pages hold them, else 1
    float4 bend;        // 32 m gradient noise: value, gradient per METRE (gnoise3 gives it per unit: x 256)
    float4 wiggle;      // 2 m gradient noise, likewise, faded by footprint
    float4 pinch;       // 8 m gradient noise, likewise: joints wander, and the great ones pinch and swell
    uint seed;
    uint levels;        // 3 stops at the 6 m blocks and leaves the rest to the caller, 6 walks all
};

// The footprint's reach along unit direction d on the surface (m): seen at a slant it is long down
// the view and still one pixel wide across it.
float jn_reach(JnIn i, float3 d) { float k = dot(d, i.skew); return i.fp * sqrt(1.0 + k * k); }

struct JnOut
{
    float height;       // over the macro surface (m)
    float3 grad;        // its gradient (m per m); normal = normalize(n - (grad - n dot(grad, n)))
    float gap;          // share of the footprint that is open joint
    float ao;           // occlusion beside joints
    float sun;          // share of the footprint the steps between blocks leave in the sun
    float tone;         // zero-mean block tones, about [-1, 1]: brightness, stain
    float stain;
    float act;          // how broken the rock is here
    float sigma2;       // slope variance of the facets too small to see
    uint id[6];         // block hash per level (64, 20, 6, 1.6, 0.4, 0.1 m), 0 where unresolved
    float near[6];      // distance to the nearest joint each level cut (m): what wall blocks (blocks.rs) end at
};

struct JnLevel
{
    float3 s;           // joint spacing per set (m)
    float3 w;           // widest opening per set (m)
    float jump;         // height step between neighbours (m)
    float tilt;         // random facet slope
    float snap;         // turn of the facet to the nearest joint plane
    float tone;
    float3 gap;         // measured mean open share per set
    float3 rate;        // measured joints per metre, weighted by activity
    uint keep;          // chance (of 256) that a set leaves a block whole
    float2 stray;       // how far its joints stray with the 8 m and 2 m noises, in spacings
};

struct JnState
{
    float3 f;           // position in the block (m)
    uint3 d;            // block size, 2^-12 m
    float3x3 g;         // gradients of f
    uint key;
    float act;
    float w;            // how well the block is resolved
    float e;
    uint calm;
    float clear;
    float ao;
    float turned;
    float near;
    JnOut o;
};

static const float JN_UNIT = 1.0 / 4096.0;
static const float JN_W_RATIO = 64.0;
static const float JN_W_EPS = 0.035897;
static const float JN_QUIET = 1.0;          // what a quiet slab (two blocks in five) keeps of its activity
static const float JN_ACT_MEAN = 0.6 + 0.4 * JN_QUIET;
static const float JN_ACT_MIN = 0.6 * JN_QUIET;
static const float3 JN_STEP = float3(1.0, 0.55, 0.8); // steps are highest across the joints that run down the slab
static const float JN_AO = 0.72;            // occlusion beside a joint per unit of its open share
static const float3 JN_GROOVE = float3(0.020, 0.009, 0.009); // weathered groove along a joint, open or shut, per metre of spacing
static const float JN_GROOVE_FAR = 1.4;    // occlusion of the grooves too small to see, per unit of groove, joints per metre and nominal spacing

float jn_smooth(float a, float b, float x)
{
    float t = saturate((x - a) / (b - a));
    return t * t * (3.0 - 2.0 * t);
}

// A joint nearly parallel to the surface is a loose sheet, not a line: it fades from c, the cosine between them.
float jn_cut(float c) { return jn_smooth(0.10, 0.40, sqrt(max(1.0 - c * c, 0.0))); }

int jn_jitter(uint word) { return int(((word >> 24u) * 154u) >> 8u) - 76; }

float jn_opening(uint word, float pinch)
{
    float u = float((word >> 12u) & 0xfffu) / 4096.0;
    float x = 1.0 - u * (1.0 - JN_W_EPS);
    float p = jn_smooth(-0.35, 0.35, pinch + 0.5 * (u - 0.5));
    return (0.2 + 0.8 * p) / (JN_W_RATIO * x * sqrt(sqrt(x)));
}

float jn_jump(uint word) { return float(word & 0xfffu) / 2048.0 - 1.0; }

// A step drawn by shading alone has no parallax: where its block is hundreds of pixels wide it would
// read as black paint, and the cliffs' geometry takes over. A tenth of it stays.
float jn_far(float fp, float sp) { return 0.1 + 0.9 * jn_smooth(0.004, 0.025, fp / sp); }

struct JnNear
{
    float x;            // signed distance to the nearest joint (m)
    uint word;
    float sp;
    float gap;          // mean open share of the block
    float joints;       // joints in the block per spacing
    float rise;         // steps facing away from the sun, per metre
    float below;        // height offset under the joint, before the level's amplitude
    bool joint;
};

[ForceInline]
void jn_draw(inout JnState st, JnLevel lv, uint a, JnNear r, float w, float wet, JnIn i)
{
    float3 g = st.g[a];
    if (r.joint) st.near = min(st.near, abs(r.x) / max(length(g), 0.1));
    float3 gt = g - i.n * dot(g, i.n);
    float seen = jn_reach(i, gt / max(length(gt), 0.1));
    float fp = seen * clamp(length(gt), 0.1, 1.5);
    float wa = jn_smooth(1.25, 2.75, r.sp / fp);
    float k = st.act * wet;
    float d = abs(r.x);
    float cov = 0.0, occ = 0.0, sh = 0.0;
    // shadow of the step on its lower side: height times run over sun height, along the surface
    float gl = max(length(gt), 0.1);
    float sn = max(dot(i.sun, i.n), 0.2); // no longer shadows under a grazing sun: they read as black bands
    float run = dot(gt, i.sun) / gl;
    float cut = jn_cut(dot(i.N[a], i.n));
    float full = lv.jump * JN_STEP[a] * cut * st.act * abs(run) / sn;
    float shown = jn_far(i.fp, lv.s[a]);
    float cast = full * shown;
    float groove = JN_GROOVE[a] * st.act * cut;
    if (r.joint)
    {
        cov = saturate((min(d + 0.5 * fp, 0.5 * w) - max(d - 0.5 * fp, -0.5 * w)) / fp);
        float lam = 0.8 * w + groove * r.sp;
        float le = lam + 0.5 * fp;
        occ = (1.0 - cov) * 0.45 * (lam / le) * exp(-max(d - 0.5 * w, 0.0) / le);
        float up = jn_jump(r.word) * (run < 0.0 ? -1.0 : 1.0);
        float len = r.x * run < 0.0 ? min(max(up, 0.0) * cast, (0.1 + 0.35 * shown) * r.sp / gl) : 0.0;
        sh = saturate((len - d / gl) / seen + 0.5) * saturate(len / seen);
    }
    st.clear *= 1.0 - lerp(lv.gap[a] * k, lerp(r.gap, cov, wa), st.w);
    st.ao *= 1.0 - min(lerp(JN_AO * lv.gap[a] * k + JN_GROOVE_FAR * groove * lv.rate[a] * lv.s[a], lerp(JN_AO * r.gap + 0.9 * groove * r.joints, occ, wa), st.w), 1.0);
    // steps drawn lower than they are still take their share of the sun, evenly
    float far = min(0.25 * lv.rate[a] * full * gl, 0.45);
    float lost = far - min(0.25 * lv.rate[a] * cast * gl, 0.45);
    st.o.sun *= 1.0 - lerp(far, lerp(min(r.rise * full * gl, 0.45), lost + sh * (1.0 - lost), wa), st.w);
    st.w *= wa;
    if (r.joint && st.w > 0.0)
    {
        float s = r.x < 0.0 ? -1.0 : 1.0;
        // the step to the next block
        float rho = min(max(max(0.5 * w, 0.012 * r.sp), 0.75 * fp), 0.2 * r.sp);
        float q = saturate(0.5 * r.x / rho + 0.5);
        float amp = lv.jump * shown * JN_STEP[a] * cut * st.act * st.w;
        float jump = jn_jump(r.word);
        float h = amp * (r.below + jump * q * q * (3.0 - 2.0 * q));
        float dh = amp * jump * 6.0 * q * (1.0 - q) / (2.0 * rho);
        // the open joint
        float deep = min(3.0 * w, 0.5 * r.sp) * st.w * jn_smooth(1.0, 2.0, w / fp);
        float wall = max(0.25 * w, 1e-6); // w is 0 where a joint lies along the surface
        float c = saturate((0.5 * w - d) / wall);
        h -= deep * c * c * (3.0 - 2.0 * c);
        dh += deep * 6.0 * c * (1.0 - c) / wall * s;
        // the weathered lip
        float rl = min(0.04 * r.sp, 0.12);
        float b = saturate(1.0 - (d - 0.5 * w) / rl);
        float lip = 0.25 * rl * st.w * jn_smooth(1.0, 2.0, rl / fp);
        h -= lip * b * b;
        dh += b < 1.0 ? 2.0 * lip * b / rl * s : 0.0;
        st.o.height += st.e * h;
        st.o.grad += g * (st.e * dh);
        // younger blocks' heights end at the older joint
        float t = min(d / max(0.5 * w, 0.5 * fp), 1.0);
        st.e *= t * t * (3.0 - 2.0 * t);
    }
}

[ForceInline]
uint jn_root(inout JnState st, JnLevel lv, uint a, uint b, float amp, float amp2, uint salt, JnIn i, float wet)
{
    uint low = (1u << b) - 1u;
    uint shift = pcg3d(uint3(st.key, salt, 0x51u)).x & low;
    float u = i.q.sub[a] + (i.bend.x * amp + i.wiggle.x * amp2) * 256.0;
    st.g[a] = i.N[a] + i.bend.yzw * amp + i.wiggle.yzw * amp2;
    float fl = floor(u);
    uint c = (asuint(i.q.p[a] + int(fl)) + shift) ^ 0x80000000u;
    uint k = c >> b;
    float size = float(1u << b);
    float unit = float(1u << (b - 8u));
    float f = float(c & low) + (u - fl);
    uint w0 = pcg3d(uint3(k ^ st.key, salt, 0x52u)).x;
    uint w1 = pcg3d(uint3((k + 1u) ^ st.key, salt, 0x52u)).x;
    float b0 = float(jn_jitter(w0)) * unit;
    float b1 = size + float(jn_jitter(w1)) * unit;
    bool under = f < b0, over = f >= b1;
    uint kk = under ? k - 1u : (over ? k + 1u : k);
    float lo = b0, hi = b1;
    if (under || over)
    {
        uint w2 = pcg3d(uint3((under ? k - 1u : k + 2u) ^ st.key, salt, 0x52u)).x;
        float b2 = float(jn_jitter(w2)) * unit + (under ? -size : 2.0 * size);
        lo = under ? b2 : b1;
        hi = under ? b0 : b2;
        uint keep = under ? w0 : w1;
        w0 = under ? w2 : keep;
        w1 = under ? keep : w2;
    }
    bool below = f - lo < hi - f;
    st.f[a] = (f - lo) / 256.0;
    st.d[a] = uint(hi - lo) * 16u;
    JnNear r;
    r.x = (below ? f - lo : f - hi) / 256.0;
    r.word = below ? w0 : w1;
    r.sp = size / 256.0;
    r.gap = lv.gap[a] * st.act * wet;
    r.joints = 1.0;
    r.rise = 0.0;
    r.below = 0.0;
    r.joint = true;
    jn_draw(st, lv, a, r, lv.w[a] * jn_opening(r.word, i.pinch.x) * st.act * wet, wet, i);
    return kk;
}

// Joint k (1 to 3) of a block di units long cut in m: its place, 2^-12 m.
uint jn_at(uint di, uint m, uint k, uint word) { return di * asuint(int(256u * k) + jn_jitter(word)) / (256u * m); }

[ForceInline]
uint jn_split(inout JnState st, JnLevel lv, uint a, uint b, uint3 h, uint rnd, float pinch, JnIn i, float wet)
{
    uint di = st.d[a];
    uint s = uint(lv.s[a] * 4096.0);
    uint m = clamp((di + (((rnd & 255u) * (s >> 4u)) >> 4u)) / s, 1u, 4u);
    if (((rnd >> 16u) & 255u) < lv.keep + 28u * min(st.calm, 3u)) m = 1u;
    float d = float(di) * JN_UNIT;
    JnNear r;
    r.x = 1000.0; r.word = 0u; r.sp = d; r.gap = 0.0; r.joints = 0.0; r.rise = 0.0; r.below = 0.0; r.joint = false;
    uint idx = 0u;
    float wn = 0.0;
    if (m > 1u)
    {
        float sp = d / float(m);
        // these joints lean and curve their own way
        float lean = (float((rnd >> 8u) & 255u) / 255.0 - 0.5) * 0.6 * sp;
        float db = float(st.d[b]) * JN_UNIT;
        float y = 2.0 * st.f[b] / db - 1.0;
        float t = st.f[a] / d;
        float bow = 4.0 * t * (1.0 - t);
        // and stray with the noise, so that no edge is a ruled line
        float4 stray = (lv.stray.x * i.pinch + lv.stray.y * i.wiggle) * sp;
        float f = st.f[a] + (lean * y + stray.x) * bow;
        st.g[a] = st.g[a] * (1.0 + (lean * y + stray.x) * 4.0 * (1.0 - 2.0 * t) / d) + st.g[b] * (lean * bow * 2.0 / db) + stray.yzw * bow;
        uint3 at = uint3(jn_at(di, m, 1u, h.x), jn_at(di, m, 2u, h.y), jn_at(di, m, 3u, h.z));
        float3 on = float3(1.0, m > 2u ? 1.0 : 0.0, m > 3u ? 1.0 : 0.0);
        float3 bk = float3(at) * JN_UNIT;
        idx = f >= bk.x ? 1u : 0u;
        if (m > 2u && f >= bk.y) idx = 2u;
        if (m > 3u && f >= bk.z) idx = 3u;
        float3 w3 = float3(jn_opening(h.x, pinch), jn_opening(h.y, pinch), jn_opening(h.z, pinch)) * (lv.w[a] * st.act * wet);
        float3 j3 = float3(jn_jump(h.x), jn_jump(h.y), jn_jump(h.z));
        r.gap = dot(w3, on) / d;
        r.joints = float(m - 1u) / float(m);
        float side = dot(st.g[a] - i.n * dot(st.g[a], i.n), i.sun) < 0.0 ? -1.0 : 1.0;
        r.rise = dot(max(j3 * side, 0.0), on) / d;
        float mean = dot(j3 * (1.0 - bk / d), on);
        uint lo = idx == 0u ? 0u : (idx == 1u ? at.x : (idx == 2u ? at.y : at.z));
        uint hi = idx + 1u >= m ? di : (idx == 0u ? at.x : (idx == 1u ? at.y : at.z));
        float dl = f - float(lo) * JN_UNIT, dh = f - float(hi) * JN_UNIT;
        bool low = idx > 0u && (idx + 1u == m || dl < -dh);
        uint kn = low ? idx : idx + 1u;
        r.x = low ? dl : dh;
        r.word = kn == 1u ? h.x : (kn == 2u ? h.y : h.z);
        wn = kn == 1u ? w3.x : (kn == 2u ? w3.y : w3.z);
        r.sp = sp;
        r.below = (kn > 1u ? j3.x : 0.0) + (kn > 2u ? j3.y : 0.0) - mean;
        r.joint = true;
        st.f[a] = dl;
        st.d[a] = hi - lo;
    }
    jn_draw(st, lv, a, r, wn, wet, i);
    return idx;
}

float jn_facet_variance(JnLevel lv) { return 0.67 * lv.tilt * lv.tilt + 0.1 * lv.snap * lv.snap; }

float3 jn_signed(uint w, uint3 s) { return float3((uint3(w) >> s) & 255u) / 127.5 - 1.0; }

[ForceInline]
void jn_block(inout JnState st, JnLevel lv, uint l, uint3 h, float3 c, JnIn i)
{
    st.o.id[l] = h.x;
    st.o.near[l] = st.near;
    st.near = 1000.0;
    st.key = h.x;
    float3 u = jn_signed(h.y, uint3(0u, 8u, 0u));
    st.o.tone += st.w * lv.tone * st.act * u.x;
    st.o.stain += st.w * lv.tone * st.act * u.y;
    // the facet: the joint plane nearest the surface, plus a small tilt of its own
    float3 q = c * c * c * c * (1.3 + jn_signed(h.y, uint3(16u, 20u, 24u)));
    q *= c / (max(c * c, 0.09) * (q.x + q.y + q.z));
    float3 turn = -mul(q, i.N) + i.n * dot(q, c);
    float snap = lv.snap * (1.0 - st.turned);
    st.turned += snap * st.w;
    turn *= snap / max(length(turn), 1.0);
    if (st.w > 0.0)
    {
        float3 k = mul(i.N, turn) + lv.tilt * st.act * jn_signed(h.z, uint3(0u, 8u, 16u));
        st.o.height += st.e * st.w * dot(k, st.f - 0.5 * float3(st.d) * JN_UNIT);
        st.o.grad += mul(k, st.g) * (st.e * st.w);
    }
    st.o.sigma2 += (1.0 - st.w) * jn_facet_variance(lv);
    bool quiet = (h.z >> 24u) < 102u;
    st.calm += quiet ? 1u : 0u;
    st.act = max(st.act * lerp(JN_ACT_MEAN, quiet ? JN_QUIET : 1.0, st.w), JN_ACT_MIN);
}

// One level under the first. Called per level with constant tables: a loop over them is slow.
[ForceInline]
void jn_level(inout JnState st, JnLevel lv, uint l, inout uint3 h, float3 c, JnIn i, float3 wet)
{
    if (st.w <= 0.0)
    {
        float3 k = st.act * wet;
        float3 cut = float3(jn_cut(c.x), jn_cut(c.y), jn_cut(c.z));
        float3 a = 1.0 - lv.gap * k, b = 1.0 - JN_AO * lv.gap * k - JN_GROOVE_FAR * JN_GROOVE * st.act * cut * lv.rate * lv.s;
        st.clear *= a.x * a.y * a.z;
        st.ao *= b.x * b.y * b.z;
        float3 cn = sqrt(max(1.0 - c * c, 0.01));
        float3 run = abs(mul(i.N, i.sun) - c * dot(i.n, i.sun)) / cn;
        float3 far = 1.0 - min(0.25 * lv.rate * lv.jump * JN_STEP * cut * st.act * run * cn / max(dot(i.sun, i.n), 0.2), 0.45);
        st.o.sun *= far.x * far.y * far.z;
        st.o.sigma2 += jn_facet_variance(lv);
        st.act = max(st.act * JN_ACT_MEAN, JN_ACT_MIN);
    }
    else
    {
        float pinch = l < 2u ? i.pinch.x : i.wiggle.x;
        uint salt = l << 8u;
        uint3 rnd = pcg3d(uint3(h.x, h.y, salt));
        uint x = jn_split(st, lv, 0u, 1u, pcg3d(uint3(h.x, salt, 1u)), rnd.x, pinch, i, wet.x);
        uint y = jn_split(st, lv, 1u, 0u, pcg3d(uint3(h.x, salt | x, 2u)), rnd.y ^ (x * 0x55u), pinch, i, wet.y);
        uint xy = x | (y << 2u);
        uint z = jn_split(st, lv, 2u, 1u, pcg3d(uint3(h.x, salt | xy, 3u)), rnd.z ^ (xy * 0x35u), pinch, i, wet.z);
        h = pcg3d(uint3(h.x, salt | xy | (z << 4u), 4u));
        jn_block(st, lv, l, h, c, i);
    }
}

JnOut jn_eval(JnIn i)
{
    static const JnLevel L0_ = { float3(64.0, 128.0, 32.0), float3(4.0, 2.0, 0.8), 1.2, 0.0, 0.0, 0.10, float3(0.003789, 0.000947, 0.001516), float3(0.015625, 0.0078125, 0.03125), 0u, float2(0.0, 0.0) };
    static const JnLevel L1_ = { float3(20.0, 40.0, 8.0), float3(2.4, 1.2, 0.5), 1.5, 0.05, 0.25, 0.14, float3(0.003654, 0.000892, 0.001873), float3(0.02519, 0.01222, 0.06062), 56u, float2(0.05, 0.0) };
    static const JnLevel L2 = { float3(6.0, 9.0, 2.5), float3(0.90, 0.576, 0.252), 3.0, 0.20, 0.35, 0.20, float3(0.003106, 0.001194, 0.002038), float3(0.05747, 0.03396, 0.13380), 80u, float2(0.07, 0.02) };
    static const JnLevel L3 = { float3(1.6, 2.4, 0.7), float3(0.108, 0.081, 0.045), 0.6, 0.20, 0.45, 0.20, float3(0.000995, 0.000433, 0.000927), float3(0.15119, 0.08751, 0.34153), 76u, float2(0.0, 0.05) };
    static const JnLevel L4 = { float3(0.42, 0.6, 0.2), float3(0.014, 0.010, 0.006), 0.012, 0.14, 0.40, 0.18, float3(0.000302, 0.000129, 0.000283), float3(0.35831, 0.21008, 0.78349), 84u, float2(0.0, 0.0) };
    static const JnLevel L5 = { float3(0.11, 0.15, 0.06), float3(0.0035, 0.0025, 0.0015), 0.003, 0.16, 0.30, 0.14, float3(0.000171, 0.000072, 0.000153), float3(0.80554, 0.47448, 1.69104), 90u, float2(0.0, 0.0) };
    JnLevel L0 = L0_; L0.jump *= i.big;
    JnLevel L1 = L1_; L1.jump *= i.big;
    JnState st;
    st.f = 0.0; st.d = 0u; st.g = i.N; st.key = i.seed; st.act = 1.0; st.w = 1.0; st.e = 1.0; st.calm = 0u;
    st.clear = 1.0; st.ao = 1.0; st.turned = 0.0; st.near = 1000.0;
    st.o.height = 0.0; st.o.grad = 0.0; st.o.gap = 0.0; st.o.ao = 0.0; st.o.tone = 0.0; st.o.stain = 0.0;
    st.o.sun = 1.0; st.o.act = 1.0; st.o.sigma2 = 0.0;
    st.o.id = { 0u, 0u, 0u, 0u, 0u, 0u };
    st.o.near = { 1000.0, 1000.0, 1000.0, 1000.0, 1000.0, 1000.0 };
    // water opens the joints whose trace runs down the fall line
    float3 c = mul(i.N, i.n);
    float3 along = abs(mul(i.N, i.fall) - c * dot(i.n, i.fall)) / max(sqrt(max(1.0 - c * c, 0.0)), 0.001);
    float3 wet = float3(jn_smooth(0.3, 0.8, 1.0 - along.x), jn_smooth(0.3, 0.8, 1.0 - along.y), jn_smooth(0.3, 0.8, 1.0 - along.z));
    float3 cut = float3(jn_cut(c.x), jn_cut(c.y), jn_cut(c.z));
    float3 big = cut * (0.25 + 0.75 * wet), mid = cut * (0.6 + 0.4 * wet);
    // oldest first: dip joints, strike joints between them, beds
    uint k = jn_root(st, L0, 0u, 14u, 2.2, 0.05, 0x2545f491u, i, big.x);
    st.key = pcg3d(uint3(k, st.key, 0x53u)).x;
    k = jn_root(st, L0, 1u, 15u, 2.6, 0.06, 0x9e3779b9u, i, big.y);
    st.key = pcg3d(uint3(k, st.key, 0x54u)).x;
    k = jn_root(st, L0, 2u, 13u, 0.9, 0.03, 0x6c8e9cf5u, i, big.z);
    uint3 h = pcg3d(uint3(k, st.key, 0x55u));
    jn_block(st, L0, 0u, h, c, i);
    jn_level(st, L1, 1u, h, c, i, big);
    jn_level(st, L2, 2u, h, c, i, mid);
    if (i.levels > 3u) jn_level(st, L3, 3u, h, c, i, mid);
    if (i.levels > 4u) jn_level(st, L4, 4u, h, c, i, mid);
    if (i.levels > 5u) jn_level(st, L5, 5u, h, c, i, mid);
    st.o.gap = 1.0 - st.clear;
    st.o.ao = 1.0 - st.ao;
    st.o.act = st.act;
    return st.o;
}
