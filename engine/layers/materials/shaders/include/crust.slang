// stw-materials: what grows and runs on old surfaces (ADR 0146): crustose and foliose lichen,
// map lichen, orange Xanthoria, moss, black water streaks. For rock, blocks, bark and logs.
// Requires procgen.slang. CPU twin: src/crust.rs.
//
//   CrustSite s = crust_site(host, n, up, high, damp, age);   // what can live here
//   col = crust(col, tilt, s, q, n, fp, lush, crust_run(q_run, fp));
//
// and divide by crust_mean(s, mean of the bare surface), not by the bare mean, wherever coarser
// levels already carry the colour: satellites saw the crusts (rule 4), so they must not darken
// the surface a second time.
//
// Causes (CrustSite holds the area share of each guild that they lead to):
//   sun     McCune and Keon 2002 (J. Veg. Sci. 13:603, eq. 3) heat load from slope and aspect
//   damp    0 dry rock, 1 the splash zone of a creek or a seep (contributing area, height above it)
//   high    0 below the subalpine, 1 where snow lies into summer
//   host    rock type (geology's lithology codes), 16 bark, 17 dead wood
//   age     0 a fresh break, 1 an old face
// Shares are counted in photos of Mount Olympus quartzite (tools/crust_cover.py): grey-black
// crust 18 to 29% of old faces, 7% of a water-worn floor; grey-green lichen 5% of a steep slab,
// 27 to 30% of the crest blocks' tops. Moss is under 1% off the creeks.
//
// Growth: sheets of crust, foliose lichen and moss are level sets of one rough volume field (0.5 m
// to 8 mm octaves, planet-fixed), each guild with its own signs, so they are ragged, run into each
// other and never stretch on a wall. A level is the quantile of the guild's share, and what the
// footprint hides of the field widens it, so the cover of a wide pixel is the mean (ADR 0010).
// Round rosettes (map and orange lichen, young foliose thalli, moss cushions) are warped spheres
// in two jittered lattices (0.125 and 0.03 m cells), cut by the surface. A hash gives each its
// size, kind and the share at which it appears; growing the share grows it, so nothing pops.

static const uint CRUST_BARK = 16u;
static const uint CRUST_WOOD = 17u;

// Linear Rec.709. Measured (docs/research/measured-optics.md): Lecidea, Xanthoparmelia,
// Xanthoria. Map lichen: between Xanthoparmelia and Acarospora. Moss and the black
// cyanobacteria streaks have no open spectrum yet: UNVERIFIED, set beside mossy cedar (0.105,
// 0.088, 0.063) and varnish (0.072, 0.061, 0.051).
static const float3 CRUST_DARK = float3(0.090, 0.081, 0.067);
static const float3 CRUST_GREEN = float3(0.235, 0.222, 0.150);
static const float3 CRUST_MAP = float3(0.250, 0.245, 0.090);
static const float3 CRUST_ORANGE = float3(0.230, 0.128, 0.067); // measured 0.265 0.076 -0.006, half of it rock between small lobes
static const float3 CRUST_MOSS = float3(0.062, 0.066, 0.022);
static const float3 CRUST_RUN = float3(0.070, 0.061, 0.050);

struct CrustSite
{
    float dark, green, yellow, orange, moss; // expected cover of each guild
    float run;                               // share of the face under dark water streaks
};

float crust_w(float s, float fp) // 0 under 2 footprints, 1 from 4
{
    float t = saturate(0.5 * s / max(fp, 1e-5) - 1.0);
    return t * t * (3.0 - 2.0 * t);
}

// Heat load, 0 (steep, facing north-east) to about 1 (facing south-west), at the latitude of the
// point. up: ellipsoid normal (ECEF).
float crust_heat(float3 n, float3 up)
{
    float cs = dot(n, up);
    float sl = up.z, cl = sqrt(max(1.0 - sl * sl, 1e-6));
    float3 east = float3(-up.y, up.x, 0.0) / cl;
    float3 north = cross(up, east);
    // sin(slope) sin and cos of the aspect turned so that north-east is 0: |angle| from NE
    float to_ne = 0.70711 * (dot(n, north) + dot(n, east)) * (sl < 0.0 ? -1.0 : 1.0);
    float ss = sqrt(saturate(1.0 - cs * cs));
    return saturate(0.339 + 0.808 * cl * cs - 0.196 * abs(sl) * ss - 0.482 * to_ne);
}

CrustSite crust_site(uint host, float3 n, float3 up, float high, float damp, float age)
{
    float cool = 1.0 - crust_heat(n, up);
    float top = saturate(dot(n, up));
    float wall = saturate(1.35 - 1.6 * top);
    float acid = host == 3u ? 0.0 : 1.0; // map lichen shuns lime, orange lichens like it
    CrustSite s;
    s.dark = 0.20 + 0.09 * cool;
    s.green = 0.04 + 0.12 * cool + 0.10 * top * top;
    s.yellow = acid * (0.001 + 0.055 * high * top);
    s.orange = (0.0001 + 0.004 * (1.0 - acid)) * (0.4 + 1.2 * top); // where birds sit and dust settles
    s.moss = 0.003 + 0.012 * cool * cool + damp * damp * (0.12 + 0.30 * cool);
    s.run = wall * (0.05 + 0.05 * cool + 0.12 * damp);
    if (host == 4u) { s.dark *= 0.6; s.green *= 0.6; }                    // argillite flakes off first
    if (host == 5u) { s.dark *= 0.9; s.green *= 0.6; }                    // granite: spalls, pale and clean
    if (host == CRUST_BARK) { s.dark = 0.05; s.green = 0.06 + 0.12 * cool; s.yellow = 0.0; s.orange = 0.004; s.run = 0.0; }
    if (host == CRUST_WOOD) { s.dark = 0.04; s.green = 0.03 + 0.05 * cool; s.yellow = 0.0; s.orange = 0.002; s.run = 0.0; }
    // splash and long snow keep foliose lichen off
    s.green *= (1.0 - 0.5 * damp) * (1.0 - 0.3 * high);
    s.dark *= age; s.green *= age; s.yellow *= age * age; s.orange *= age; s.moss *= age; s.run *= lerp(0.3, 1.0, age);
    return s;
}

// Rosettes: their cover per lattice, and their mixture (cumulative shares of green, yellow,
// orange; the rest moss cushions).
struct CrustMix
{
    float c;
    float3 cum;
    float3 mean;
};

CrustMix crust_mix(CrustSite s, float lush)
{
    float moss = 0.15 * s.moss;
    float sum = max(s.yellow + s.orange + moss, 1e-5);
    CrustMix m;
    m.cum.x = -1.0; // foliose lichen lies in the sheets: as rosettes it read as stickers
    m.cum.y = s.yellow / sum;
    m.cum.z = m.cum.y + s.orange / sum;
    m.mean = (CRUST_MAP * s.yellow + CRUST_ORANGE * s.orange + CRUST_MOSS * moss) / sum;
    m.c = min(0.55 * sum * lush, 0.62);
    return m;
}

static const float CRUST_OPAQUE = 0.92; // rock grains between the areoles
static const float CRUST_LACE = 0.72;    // more rock shows between foliose lobes
static const float CRUST_STD = 0.305;   // standard deviation of gnoise3

// Share of a pixel over the level that the share c reaches: g the resolved field, sr and su the
// standard deviations of its resolved and hidden parts (logistic for the normal distribution).
float crust_over(float g, float sr, float su, float c)
{
    c = clamp(c, 1e-4, 0.999);
    float at = sqrt(sr * sr + su * su) * log(c / (1.0 - c)) / 1.702;
    return 1.0 / (1.0 + exp(-1.702 * (g + at) / su));
}

// The same as a sheet with a thin margin: half its cover lies under a second, smaller level.
float crust_sheet(float g, float sr, float su, float c)
{
    c = saturate(c);
    float d = 0.3 * min(c, 1.0 - c);
    return 0.5 * (crust_over(g, sr, su, c - d) + crust_over(g, sr, su, c + d));
}

// The thallus over a point: x how far inside its edge (m, below 0 outside), y its radius (m),
// z its kind and w its tone (hashes in [0, 1)); dir: away from its middle.
float4 crust_cell(LatticePoint3 q, float3 warp, uint w, uint salt, float t, out float3 dir)
{
    float size = float(1u << w);
    float3 u = q.sub + warp * size;
    float3 fl = floor(u);
    uint3 c = asuint(q.p + int3(fl)) - (1u << (w - 1u));
    uint3 cell = c >> w;
    float3 f = (float3(c & ((1u << w) - 1u)) + (u - fl)) / size;
    uint mask = 0xffffffffu >> w;
    uint3 key = uint3(0x3c6ef372u, 0xa54ff53au, 0x510e527fu) + salt;
    float4 best = float4(-10.0, 1.0, 0.0, 0.0);
    dir = 0.0;
    [unroll] for (uint k = 0u; k < 8u; ++k)
    {
        uint3 o = uint3(k & 1u, (k >> 1u) & 1u, k >> 2u);
        uint3 h = pcg3d(((cell + o) & mask) ^ key);
        uint3 g = h >> 16u; // place; the low halves are left for the attributes
        float3 d = f - float3(o) - (0.8 / 65536.0) * (float3(g) + 0.5) + 0.4;
        float grown = saturate((t - float(h.x & 0xffffu) / 65536.0) * (1.0 / 0.35));
        float r = 0.6 * sqrt(grown);
        float l = length(d);
        bool win = r - l > best.x && grown > 0.0;
        best = win ? float4(r - l, r, float(h.y & 0xffffu) / 65536.0, float(h.z & 0xffffu) / 65536.0) : best;
        dir = win ? d / max(l, 1e-4) : dir;
    }
    best.xy *= size / 256.0;
    return best;
}

// Threshold at which a lattice covers the share c.
float crust_threshold(float c)
{
    return 0.8021 * pow(max(c, 0.0), 0.4) - 0.1135 * c + 1.2270 * c * c;
}

void crust_rosettes(inout float3 col, inout float3 tilt, LatticePoint3 q, float3 warp, uint w, CrustMix m, float3 n, float fp, float fine)
{
    float res = crust_w(0.6 * float(1u << w) / 256.0, fp);
    float3 far = lerp(col, m.mean, CRUST_OPAQUE * m.c);
    // under a cover of 0.4% the tint stands in: the two searches doubled the pass on boulders
    if (res <= 0.0 || m.c < 0.004)
    {
        col = far;
        return;
    }
    float3 dir;
    float4 th = crust_cell(q, warp, w, w * 0x9e3779b9u, crust_threshold(m.c), dir);
    float a = saturate(th.x / fp + 0.5);
    float inner = saturate(th.x / max(0.14 * th.y, 1e-4));
    float rim = crust_w(0.14 * th.y, fp);
    // foliose lobes lift and pale at the edge; map lichen sits on a black sole that shows as a rim
    float3 k = CRUST_GREEN * (0.80 + 0.40 * th.w) * lerp(1.0, 1.15 - 0.20 * inner, rim);
    k = lerp(k, CRUST_MAP * lerp(1.0, 0.25 + 0.92 * smoothstep(0.7, 1.0, inner), rim), smoothstep(m.cum.x - 0.01, m.cum.x + 0.01, th.z));
    k = lerp(k, CRUST_ORANGE * (0.85 + 0.30 * th.w), smoothstep(m.cum.y - 0.002, m.cum.y + 0.002, th.z));
    float moss = smoothstep(m.cum.z - 0.002, m.cum.z + 0.002, th.z);
    k = lerp(k, CRUST_MOSS * (0.70 + 0.60 * th.w), moss);
    k *= 1.0 + 0.55 * fine;
    col = lerp(far, lerp(col, k, CRUST_OPAQUE * a), res);
    float3 g = dir - n * dot(dir, n);
    tilt += res * a * saturate(1.0 - th.x / max(th.y, 1e-4)) * (0.10 + 0.70 * moss) * g;
}

// Water runs: the point with its down-slope axis divided by 8 (2^3), in 2^-8 m units; the share
// under them is taken by its level.
float crust_run(LatticePoint3 qs, float fp)
{
    float w0 = crust_w(0.5, fp), w1 = crust_w(2.0, fp);
    float r = 0.0;
    OctaveSeed3 a, b;
    a.s = uint3(0x1f83d9abu, 0x5be0cd19u, 0x428a2f98u); a.off = uint3(0x71374491u, 0xb5c0fbcfu, 0xe9b5dba5u);
    b.s = uint3(0x3956c25bu, 0x59f111f1u, 0x923f82a4u); b.off = uint3(0xab1c5ed5u, 0xd807aa98u, 0x12835b01u);
    if (w1 > 0.0) r += w1 * gnoise3(qs, 9u, a).x;
    if (w0 > 0.0) r += 0.6 * w0 * gnoise3(qs, 7u, b).x;
    return r;
}

// Variance of crust_run over that of gnoise3.
float crust_run_var(float fp)
{
    float w0 = crust_w(0.5, fp), w1 = crust_w(2.0, fp);
    return w1 * w1 + 0.36 * w0 * w0;
}

float4 crust_octave(LatticePoint3 q, uint w, float fp, uint salt)
{
    float res = crust_w(float(1u << w) / 256.0, fp);
    if (res <= 0.0)
        return 0.0;
    OctaveSeed3 o;
    o.s = uint3(0x6a09e667u, 0xbb67ae85u, 0x9b05688cu) ^ salt;
    o.off = uint3(0x243185beu, 0x550c7dc3u, 0x72be5d74u) + salt;
    return res * gnoise3(q, w, o);
}

// The surface colour under its crusts. tilt gains their relief (add it to the normal). lush:
// local growth over the mean, itself of mean 1 (cracks, ledges, stands). run: crust_run.
float3 crust(float3 col, inout float3 tilt, CrustSite s, LatticePoint3 q, float3 n, float fp, float lush, float run)
{
    float4 a = crust_octave(q, 7u, fp, 0x1b873593u);
    float4 b = crust_octave(q, 5u, fp, 0xcc9e2d51u);
    float4 c = crust_octave(q, 3u, fp, 0x85ebca6bu);
    float4 d = crust_octave(q, 1u, fp, 0xc2b2ae35u);
    float4 w = float4(crust_w(0.5, fp), crust_w(0.125, fp), crust_w(0.03125, fp), crust_w(0.0078125, fp));
    // amplitudes 1, 0.9, 0.75, 0.45, and 0.3 for what is finer still
    float4 v = float4(1.0, 0.81, 0.5625, 0.2025);
    float sr = CRUST_STD * sqrt(dot(v, w * w));
    float su = CRUST_STD * sqrt(dot(v, 1.0 - w * w) + 0.09);
    float4 g = float4(a.x, 0.9 * b.x, 0.75 * c.x, 0.45 * d.x);
    float tint = 0.9 * a.x - b.x; // varies independently of the dark crust's own field
    float fine = 0.7 * c.x + 0.5 * d.x;

    // dark water, soft at the edge, under the lichen
    float w1 = crust_w(2.0, fp), w0 = crust_w(0.5, fp);
    float rr = CRUST_STD * sqrt(w1 * w1 + 0.36 * w0 * w0 + 0.09 * w.x * w.x);
    float ru = CRUST_STD * sqrt(1.36 - w1 * w1 - 0.36 * w0 * w0 + 0.12);
    col = lerp(col, CRUST_RUN, 0.75 * crust_over(run + 0.3 * a.x, rr, ru, s.run));

    float green = crust_sheet(dot(g, float4(-1.0, 1.0, -1.0, 1.0)), sr, su, s.green * lush);
    col = lerp(col, CRUST_GREEN * (1.0 + 0.55 * fine), CRUST_LACE * green);
    // thin at the margin, thick in the old middle, and from rust-black to grey
    float dark = crust_sheet(dot(g, 1.0), sr, su, s.dark * lush);
    col = lerp(col, CRUST_DARK * (1.0 + 0.55 * fine + 0.7 * tint * float3(1.3, 1.0, 0.7)), CRUST_OPAQUE * dark);
    float moss = crust_over(dot(g, float4(1.0, -1.0, -1.0, 1.0)), sr, su, 0.85 * s.moss * lush);
    col = lerp(col, CRUST_MOSS * (1.0 + 0.9 * fine), CRUST_OPAQUE * moss);
    float3 relief = b.yzw * 32.0 * 0.30 + c.yzw * 8.0 * 0.35;
    tilt -= moss * (relief - n * dot(relief, n));

    // orange lichen keeps to a few spots half a metre wide, manured by birds: mean 1 again
    s.orange = min(s.orange * exp(6.0 * a.x - 1.67 * w.x * w.x), 0.3);
    float3 warp = c.yzw * 8.0 * 0.05;
    float orange = s.orange;
    s.orange = 1.8 * orange; // mostly coins of millimetres to centimetres
    crust_rosettes(col, tilt, q, warp * 0.6 + d.yzw * 2.0 * 0.12, 3u, crust_mix(s, lush), n, fp, fine);
    s.orange = 0.2 * orange;
    crust_rosettes(col, tilt, q, b.yzw * 32.0 * 0.10 + warp, 5u, crust_mix(s, lush), n, fp, fine);
    return col;
}

// The mean of crust() over a surface whose bare mean is `bare`.
float3 crust_mean(CrustSite s, float3 bare)
{
    bare = lerp(bare, CRUST_RUN, 0.75 * s.run);
    bare = lerp(bare, CRUST_GREEN, CRUST_LACE * s.green);
    bare = lerp(bare, CRUST_DARK, CRUST_OPAQUE * s.dark);
    bare = lerp(bare, CRUST_MOSS, CRUST_OPAQUE * 0.85 * s.moss);
    CrustMix m = crust_mix(s, 1.0);
    bare = lerp(bare, m.mean, CRUST_OPAQUE * m.c);
    return lerp(bare, m.mean, CRUST_OPAQUE * m.c);
}
