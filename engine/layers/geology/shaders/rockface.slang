// stw-geology: the fractured rock face (ADR 0093). Requires procgen.slang, qz_seed and quartzite.slang.
//
// Bedrock is a hierarchy of blocks. Each level is a jittered cell volume (a Voronoi diagram in
// the block frame: x along strike, y down the dip, z across the beds), slightly warped, with
// cells of 32, 16, 4, 1, 0.25 and 0.06 m. One hashed block owns everything drawn on it: its mineral
// colour, its tilt and its height out of the face. The boundary of two blocks then follows from
// both: an open crack where the pair's hash says the joint opened, and a step of the height
// difference, which casts a shadow of the right length for the sun. So the crack, the shadow, the
// facet and the stain always line up, at every distance, and nothing is projected from above
// (no stretching on walls).
//
// Prefiltering (ADR 0010): a level fades to its mean as its cells drop under 4 to 2 footprints,
// and lines use the box coverage of the footprint.

#include "rock_grain.slang"

struct RfOut
{
    float3 refl;   // reflectance over the lithology's mean
    float3 n;      // shading normal
    float sun;     // share of the direct sun reaching the footprint (block steps' shadows)
};

struct RfCell
{
    uint3 h;       // the block's hash
    uint pair;     // hash of the block and its nearest neighbour across the edge
    float d;       // distance on the surface to that edge (m)
    float3 dir;    // unit direction on the surface towards it
    float dh;      // the neighbour's height over this block's, in [-1, 1]
    float round;   // 0 at the edge, 1 at the block's middle
};

float rf_u(uint h) { return float(h >> 8u) / 16777216.0; }

// The block at q displaced by warp (units of 2^-8 m), cells of 2^w units per axis.
// N: rows are the joint frame's axes (ECEF, orthonormal). n: the surface normal.
RfCell rf_cell(LatticePoint3 q, float3 warp, uint3 w, uint salt, float jitter, float3x3 N, float3 n)
{
    float3 s = q.sub + warp;
    uint3 c = asuint(q.p + int3(floor(s)));
    float3 size = float3(1u << w.x, 1u << w.y, 1u << w.z);
    // the eight cells whose centres surround the point
    c -= uint3(1u) << (w - 1u);
    uint3 cell = c >> w;
    float3 f = (float3(c & ((uint3(1u) << w) - 1u)) + frac(s)) / size;
    uint3 mask = uint3(0xffffffffu) >> w;
    float a = 100.0, b = 100.0;
    float3 fa = 0.0, fb = 0.0;
    uint3 ha = 0u, hb = 0u;
    uint3 key = uint3(0x2545f491u, 0x9e3779b9u, 0x6c8e9cf5u) + salt;
    [unroll] for (uint k = 0u; k < 8u; ++k)
    {
        uint3 o = uint3(k & 1u, (k >> 1u) & 1u, k >> 2u);
        uint3 h = pcg3d(((cell + o) & mask) ^ key);
        float3 r = f - float3(o) - jitter * (float3(h >> 8u) / 16777216.0 - 0.5);
        float d = dot(r, r);
        bool first = d < a, second = d < b;
        fb = first ? fa : (second ? r : fb);
        hb = first ? ha : (second ? h : hb);
        b = first ? a : (second ? d : b);
        fa = first ? r : fa;
        ha = first ? h : ha;
        a = first ? d : a;
    }
    // e = (b - a) / 2 is 0 on the bisector and grows into this block; its gradient is
    // (fa - fb) / size in the joint frame
    float e = 0.5 * (b - a);
    float3 g = mul((fa - fb) * (256.0 / size), N);
    g -= n * dot(g, n);
    float gl = max(length(g), 1e-4);
    RfCell r;
    // the coordinates carry the seed and level, so take fresh bits for the attributes
    r.h = pcg3d(ha ^ 0x5bd1e995u);
    uint3 hn = pcg3d(hb ^ 0x5bd1e995u);
    r.pair = (ha.x ^ hb.x) * 0x9e3779b1u;
    r.pair ^= r.pair >> 15u;
    r.d = e / gl;
    r.dir = -g / gl;
    r.dh = rf_u(hn.z) - rf_u(r.h.z);
    r.round = saturate(e * 3.0);
    return r;
}

struct RfPalette
{
    float3 pale, body, iron, varnish, crust;
    float3 mean;    // of the mixture below
    uint3 stretch;  // log2 cell size added per axis: the block shape
    float joints;   // crack strength
    float stain;    // iron amplitude
};

// Reflectance (linear rgb) of the weathered faces. Quartzite: USGS splib07 quartz with 1 to 2%
// goethite and hematite coatings for the pale and iron ends, desert varnish and dark
// Xanthoparmelia/Lecidea crust for the dark ends; the others from the same library's granite,
// argillite and limestone rock spectra, rounded.
RfPalette rf_palette(uint lith)
{
    RfPalette p;
    // measured (docs/research/measured-optics.md): grey to buff quartzite near its 90th
    // percentile, pink quartzite, between pink and iron red; varnish; dark Lecidea crust
    p.pale = float3(0.450, 0.370, 0.305);
    p.body = float3(0.375, 0.280, 0.225);
    p.iron = float3(0.350, 0.205, 0.150);
    p.varnish = float3(0.084, 0.066, 0.053);
    p.crust = float3(0.100, 0.090, 0.076);
    p.stretch = uint3(0u, 1u, 0u);
    p.joints = 1.0;
    p.stain = 1.0;
    if (lith == 5u) // granite: pale, massive, wide joints
    {
        p.pale = float3(0.50, 0.475, 0.43);
        p.body = float3(0.37, 0.345, 0.305);
        p.iron = float3(0.38, 0.30, 0.215);
        p.stretch = uint3(1u, 1u, 1u);
        p.joints = 0.7;
        p.stain = 0.5;
    }
    else if (lith == 4u) // argillite and shale: dark, maroon to olive, platy
    {
        p.pale = float3(0.215, 0.185, 0.150);
        p.body = float3(0.150, 0.118, 0.098);
        p.iron = float3(0.165, 0.090, 0.070);
        p.varnish = float3(0.070, 0.055, 0.048);
        p.crust = float3(0.085, 0.085, 0.075);
        p.stretch = uint3(1u, 1u, 0u);
    }
    else if (lith == 3u) // limestone: blue grey, bedded
    {
        p.pale = float3(0.42, 0.40, 0.36);
        p.body = float3(0.275, 0.262, 0.235);
        p.iron = float3(0.31, 0.24, 0.165);
        p.stretch = uint3(1u, 1u, 0u);
        p.stain = 0.6;
    }
    p.mean = 0.86 * (0.30 * p.pale + 0.47 * p.body + 0.23 * p.iron) + 0.07 * p.varnish + 0.07 * p.crust;
    return p;
}

// What one level needs of the pixel, and what the levels add up to.
struct RfView
{
    float3 n, st, vt, fall;      // surface normal; sun and eye along the surface; the fall line
    float close;                 // 1 where half-metre detail resolves: the slab's own joints show
    float busy;                  // 0.26 on a quiet slab, 1 in broken rock
    float sn, vn, fp;            // sun and eye against the normal; footprint (m)
    float3 warp8, warp2, warp05; // 8, 2 and 0.5 m displacement noises
    float n2, n05;
};
struct RfSum
{
    float3 tilt, nf;
    float tone, shade, iron, varnish, edge_wet, shatter;
};
struct RfLevel { float size, step, open, tilt, face, tone; }; // cell (m); height range (m); widest joint (m); facet tilt; turn to the joint plane; tone

// One level of blocks. Unrolled by the caller: as a loop over constant tables this pass took
// 6.5 ms close to a face on the L40S.
void rf_level(uint l, RfLevel L, LatticePoint3 qj, float3x3 N, RfPalette pal, RfView x, inout RfSum st_)
{
    float S = L.size, fp = x.fp;
    float3 n = x.n;
    float w = qz_w(S, fp);
    // quiet slabs: between the great fissures most of the face is one clean surface
    float busy = l == 5u ? 1.0 : (l == 0u ? x.busy : lerp(l == 1u ? x.busy : 0.45 + 0.55 * x.busy, 1.0, x.close));
    L.step *= busy; L.open *= busy; L.tilt *= busy; L.face *= busy; L.tone *= busy;
    float mean_sh = min(0.30, 0.16 * L.step * length(x.st) / max(x.sn, 0.05) / S); // the steps' mean shadow
    if (w <= 0.0)
    {
        st_.tone *= 0.93;
        st_.shade *= 1.0 - mean_sh;
        return;
    }
    uint b = l == 5u ? 13u : 12u - 2u * l;
    uint3 cw = uint3(b) + (l < 3u ? pal.stretch : uint3(0u));
    if (l == 0u || l == 5u) cw.y = b + 4u; // long down the dip: these joints run down the slabs
    // breaks run straight and turn at corners: the warp only bends them slightly
    float3 warp = l == 0u || l == 5u ? x.warp8 * 480.0 + x.warp2 * 60.0
        : (l == 1u ? x.warp8 * 130.0 + x.warp2 * 40.0
        : (l == 2u ? x.warp2 * 45.0 + x.warp05 * 8.0 : x.warp05 * (l == 3u ? 8.0 : 2.0)));
    RfCell c = rf_cell(qj, warp, cw, l * 0x3c6ef372u, l == 1u ? 0.42 : 0.64, N, n);
    float3 u = float3(rf_u(c.h.x), rf_u(c.h.y), rf_u(c.pair));
    // facet: the block's own face
    float3 t = float3(u.x - 0.5, u.y - 0.5, frac(u.x * 13.7 + u.y * 5.3) - 0.5) * (2.0 * L.tilt);
    t -= n * dot(t, n);
    st_.tilt += w * t;
    // the face it broke along: one of the three joint planes, the better it lies in the
    // slope the likelier, so neighbouring blocks share lit and shaded directions
    float3 fit = abs(mul(N, n)) + 0.25;
    float3 lot = fit * (0.35 + float3(frac(u.x * 5.7 + u.y), frac(u.y * 6.1 + u.x), frac(u.x * 2.9 + u.y * 8.3)));
    // smooth weights, not a choice: the normal changes with terrain's level of detail, and a
    // block must not flip its lit side on approach
    lot *= lot;
    lot *= lot;
    float3 side = clamp(5.0 * mul(N, n), -1.0, 1.0) * lot / (lot.x + lot.y + lot.z);
    float3 plane = side.x * N[0] + side.y * N[1] + side.z * N[2];
    st_.nf = normalize(lerp(st_.nf, normalize(plane + 0.15 * n), w * L.face));
    st_.tone *= 1.0 + w * L.tone * (2.0 * frac(u.x * 7.31 + u.y) - 1.0);
    st_.iron += w * (l == 5u ? 0.10 : (l < 2u ? 0.17 + 0.13 * x.close : (l == 2u ? 0.28 : 0.16))) * (2.0 * frac(u.y * 9.17 + u.x) - 1.0);
    if (l == 1u || l == 2u) st_.varnish += w * 0.5 * smoothstep(0.86, 0.91, frac(u.x * 3.3 + u.y * 4.7));
    // the joint between this block and the next
    float open = pal.joints * smoothstep(0.45, 1.0, u.z) * smoothstep(0.45, 1.0, u.z) * st_.shatter;
    // the great joints open where they run down the fall line, and stay shut across it
    float down = l == 0u || l == 5u ? smoothstep(0.35, 0.8, 1.0 - abs(dot(c.dir, x.fall))) : 1.0;
    open *= 0.10 + 0.90 * down;
    // a few of them are gullies, most are hairlines
    if (l == 0u || l == 5u) { float g = frac(u.z * 17.3); open *= 0.25 + 2.0 * g * g * g; }
    // it pinches and swells along its length
    open *= l == 0u || l == 5u ? 0.55 + 0.45 * saturate(0.5 + 1.5 * x.n2 + 1.1 * x.n05)
        : saturate(0.62 + (l == 1u ? 1.5 * x.n2 + 1.1 * x.n05 : 2.2 * x.n05));
    float wc = L.open * open;
    float cov = saturate((0.5 * (wc + fp) - c.d) / fp) * min(1.0, wc / fp);
    float ao = min(open, 1.0) * exp(-c.d / (0.05 * S + 0.5 * fp)) * 0.30;
    st_.edge_wet = max(st_.edge_wet, w * min(open, 1.0) * exp(-c.d / (0.12 * S)));
    st_.tone *= lerp(0.93, (1.0 - 0.86 * cov) * (1.0 - ao) , w);
    // the step to the next block: its shadow on this one, and the rounded or riser edge
    float dh = c.dh * L.step * (0.15 + 0.85 * down);
    float run = dot(c.dir, x.st);
    float len = dh > 0.0 && run > 0.0 ? min(dh * run / max(x.sn, 0.05), 0.45 * S) : 0.0;
    float sh = saturate((len - c.d) / fp + 0.5) * saturate(len / fp);
    st_.shade *= 1.0 - lerp(mean_sh, sh, w);
    if (dh > 0.0)
    {
        // the riser up to the next block, as wide as this view shows it
        float wide = min(dh * (0.18 + max(-dot(c.dir, x.vt), 0.0) / x.vn), 0.35 * S);
        float riser = saturate((wide - c.d) / fp + 0.5) * saturate(wide / fp);
        st_.tilt -= w * riser * 1.6 * c.dir;
    }
    else
        st_.tilt += w * (1.0 - smoothstep(0.0, 0.035 * S + fp, c.d)) * 0.5 * saturate(-c.dh * 2.5) * c.dir;
    if (l == 1u || l == 2u) st_.shatter *= lerp(1.0, 0.25 + 1.1 * smoothstep(0.35, 0.8, frac(u.x * 11.3 + u.y * 2.7)), w);
}

static const uint RF_OFF_CM = 256u;       // STW_QZ_OFF bit: the 3 to 1 cm octaves slide with distance again, no pits
static const float RF_CM_SLOPE = 0.08;    // relief over cell size of the held octaves, quartzite
static const float RF_PIT_MEAN = 0.988;   // mean tone of the pits' shade

// Pits where a pebble, an iron nodule or a loosened grain has weathered out: round, 6 to 24 mm wide,
// in groups. x: 0 outside to 1 at the floor, yzw: gradient of the height. ragged: noise that frays
// the rim; group: noise that gathers them.
float4 rf_pits(LatticePoint3 q, float ragged, float group)
{
    uint3 c = asuint(q.p + int3(floor(q.sub)));
    float3 f = (float3(c & 7u) + frac(q.sub)) / 8.0; // cells of 3.1 cm
    uint3 h = pcg3d((c >> 3u) ^ uint3(0x2545f491u, 0x9e3779b9u, 9984u));
    if (rf_u(h.x) >= saturate(0.30 + 0.9 * group))
        return 0.0;
    uint3 k = pcg3d(h ^ 0x5bd1e995u);
    float r = lerp(0.18, 0.38, rf_u(h.y) * rf_u(h.z));
    float3 d = f - 0.5 - (0.98 - 2.0 * r) * 0.5 * (2.0 * float3(rf_u(k.x), rf_u(k.y), rf_u(k.z)) - 1.0);
    float in_ = saturate(1.0 - dot(d, d) / (r * r) * (1.0 + 0.8 * ragged));
    return float4(in_ * in_, 1.2 * in_ / r * d); // 0.3 r deep
}

// stone: a loose or rooted block drawn as geometry, which has its own faces: no block larger
// than itself is drawn on it. past: what the face has been through, 0 fresh break, then iron
// stain, varnish, and lichen crust at 1.
RfOut rock_face(QzIn i, LatticePoint3 qj, float3x3 N, uint lith, bool stone, float past)
{
    RfPalette pal = rf_palette(lith);
    float fp = i.fp;
    float3 n = i.n_geo;
    float sn = dot(i.sun, n);
    float3 st = i.sun - sn * n;
    // shared noises: 32 m stains, 8 m, 2 m, 0.5 m; the last two only where they resolve
    float4 n128 = gnoise3(i.q, 15u, qz_seed(QZ_SLOT_RELIEF));
    float4 n32 = gnoise3(i.q, 13u, qz_seed(QZ_SLOT_CRMASK));
    float4 n8 = gnoise3(i.q, 11u, qz_seed(QZ_SLOT_WARP));
    float w2 = qz_w(2.0, fp), w05 = qz_w(0.5, fp);
    float4 n2 = w2 > 0.0 ? w2 * gnoise3(i.q, 9u, qz_seed(QZ_SLOT_JMASK_A)) : float4(0.0);
    float4 n05 = w05 > 0.0 ? w05 * gnoise3(i.q, 7u, qz_seed(QZ_SLOT_STREAK)) : float4(0.0);
    float3 warp8 = float3(n8.x, n8.y * 700.0, n8.z * 700.0);
    float3 warp2 = float3(n2.x, n2.y * 180.0, n2.z * 180.0);
    float3 warp05 = float3(n05.x, n05.y * 45.0, n05.z * 45.0);

    float3 eye = -normalize(i.p);
    float3 vt = eye - dot(eye, n) * n;
    float vn = max(dot(eye, n), 0.2);

    RfView x;
    float3 fall = i.up - n * dot(i.up, n);
    x.fall = fall / max(length(fall), 0.05);
    x.n = n; x.st = st; x.vt = vt; x.sn = sn; x.vn = vn; x.fp = fp;
    x.busy = 0.26 + 0.74 * smoothstep(0.02, 0.38, n128.x + 0.35 * n32.x);
    x.close = w05;
    x.warp8 = warp8; x.warp2 = warp2; x.warp05 = warp05; x.n2 = n2.x; x.n05 = n05.x;
    RfSum s;
    s.tilt = 0.0; s.nf = n; s.tone = 1.0; s.shade = 1.0; s.varnish = 0.0; s.edge_wet = 0.0; s.shatter = stone ? 0.2 : 1.0; // a loose stone broke along its open joints
    s.iron = 0.40 * n128.x + 0.34 * n32.x + (0.14 + 0.36 * w05) * n8.x + 0.30 * w05 * n2.x;
    { RfLevel L = { 32.0, 6.0, 1.7, 0.05, 0.22, 0.05 }; if (!stone) rf_level(5u, L, qj, N, pal, x, s); }
    { RfLevel L = { 16.0, 2.2, 0.80, 0.10, 0.38, 0.12 }; if (!stone) rf_level(0u, L, qj, N, pal, x, s); }
    { RfLevel L = { 4.0, 0.80, 0.32, 0.16, 0.42, 0.10 }; if (!stone) rf_level(1u, L, qj, N, pal, x, s); }
    // a loose stone's steps are in its mesh
    { RfLevel L = { 1.0, 0.15, stone ? 0.0 : 0.045, stone ? 0.10 : 0.20, 0.38, stone ? 0.05 : 0.11 }; rf_level(2u, L, qj, N, pal, x, s); }
    { RfLevel L = { 0.25, 0.030, stone ? 0.002 : 0.008, stone ? 0.12 : 0.22, 0.24, 0.14 }; rf_level(3u, L, qj, N, pal, x, s); }
    { RfLevel L = { 0.0625, 0.006, 0.002, 0.20, 0.12, 0.12 }; rf_level(4u, L, qj, N, pal, x, s); }
    float3 tilt = s.tilt, nf = s.nf;
    float tone = s.tone, shade = s.shade, iron = s.iron, varnish = s.varnish, edge_wet = s.edge_wet;
    // granular relief in the band just above the pixel: two octaves that slide with distance
    float lod = log2(max(fp, 0.0008) * 256.0 * 3.0);
    float fl = floor(lod);
    float grain = 0.0;
    bool held = (i.off & RF_OFF_CM) == 0u;
    [unroll] for (int k = 1; k <= 2; ++k)
    {
        float lw = fl + float(k);
        float x = lw - lod;
        float gw = saturate(x) * saturate(2.0 - x);
        if (lw >= (held ? 4.0 : 1.0) && lw <= 11.0)
        {
            float4 g = gnoise3(i.q, uint(lw), qz_seed(QZ_SLOT_RELIEF));
            float3 gt = g.yzw * exp2(lw) * 0.20 * gw;
            tilt -= gt - n * dot(gt, n);
            grain += gw * g.x;
        }
    }
    // the octaves from 3 to 1 cm hold still: once resolved they keep their size, or a face goes smooth
    // under a kneeling eye (docs/research/bands/band-3-1cm.md)
    float pit = 1.0;
    if (held)
    {
        float held_grain = 0.0;
        // joint profiles of granite, slate and gneiss over rough aplite, which stands for quartzite
        float smoother = lith == 5u ? 0.60 : lith == 4u ? 0.15 : lith == 3u ? 0.40 : 1.0;
        [unroll] for (uint w = 3u; w >= 1u; --w)
        {
            float gw = qz_w(float(1u << w) / 256.0, fp);
            if (gw > 0.0)
            {
                float4 g = gnoise3(i.q, w, qz_seed(QZ_SLOT_RELIEF));
                float3 gt = g.yzw * float(1u << w) * RF_CM_SLOPE * smoother * gw;
                tilt -= gt - n * dot(gt, n);
                held_grain += gw * g.x;
            }
        }
        grain += 0.6 * held_grain;
        float pw = qz_w(0.0156, fp);
        if (pw > 0.0 && lith != 4u) // shale splits before it pits
        {
            float4 h = rf_pits(i.q, 0.5 * held_grain, n05.x + 0.5 * n2.x);
            tilt -= pw * smoother * (h.yzw - n * dot(h.yzw, n));
            pit = lerp(1.0, (1.0 - 0.35 * h.x) / RF_PIT_MEAN, pw);
        }
    }
    tone *= (1.0 + 0.32 * grain) * pit;

    // minerals: pale quartz to iron-stained; varnish sheets on some blocks; crust by the joints
    iron = pal.stain * iron + 0.18 * grain;
    float3 col = lerp(pal.pale, pal.body, smoothstep(-0.74, -0.08, iron));
    col = lerp(col, pal.iron, smoothstep(0.12, 0.62, iron));
    // crystals and grains under 1 cm, on the bare rock only: varnish and crust lie over them
    if (fp < 0.00195 && (i.off & QZ_OFF_GRAIN) == 0u)
    {
        RockGrain rg = rock_grain(i.q, fp, lith);
        col *= rg.tone;
        tilt -= rg.grad - n * dot(rg.grad, n);
    }
    float patch = 0.62 * n2.x + 0.50 * n05.x + 0.30 * grain + 0.25 * n8.x;
    // the patches average out with distance, the joints stay
    float near_patch = 0.35 + 0.65 * w2;
    varnish = near_patch * saturate(varnish * 1.6 * smoothstep(-0.22, 0.10, patch));
    col = lerp(col, pal.varnish, 0.70 * varnish);
    float w01 = qz_w(0.125, fp);
    float n01 = w01 > 0.0 ? w01 * gnoise3(i.q, 5u, qz_seed(QZ_SLOT_LICHEN)).x : 0.0;
    float specks = 0.22 * n2.x + 0.40 * n05.x + 0.62 * n01 + 0.20 * grain;
    float soft = 0.03 + 0.10 * (1.0 - w01);
    // some faces are clean and some grown over
    float grown = 0.44 - 330.0 * n8.y - 0.30 * n32.x - 0.34 * edge_wet;
    float crust = smoothstep(grown - soft, grown + soft, specks);
    col = lerp(col, pal.crust, 0.80 * lerp(0.07, crust, near_patch * (0.4 + 0.6 * w05)));
    // pale green-grey foliose lichen on what is left
    float foliose = smoothstep(0.30, 0.36, -specks - 0.1 * n8.x) * w05;
    col = lerp(col, float3(0.270, 0.272, 0.215), 0.22 * foliose);

    if (stone)
    {
        // a face of a loose block: fresh, stained, varnished or grown over, in ragged patches
        float q = past + 0.34 * specks + 0.10 * iron;
        float3 face = lerp(pal.pale, pal.body, smoothstep(0.02, 0.16, q));
        face = lerp(face, pal.iron, smoothstep(0.20, 0.34, q));
        face = lerp(face, pal.varnish, 0.85 * smoothstep(0.50, 0.58, q));
        face = lerp(face, lerp(pal.crust, float3(0.228, 0.221, 0.150), saturate(0.5 - 2.0 * n01)), 0.8 * smoothstep(0.74, 0.82, q));
        col = lerp(col, face, 0.8);
    }

    RfOut o;
    o.refl = col * tone / (pal.mean * 0.70);
    o.n = normalize(nf + tilt);
    o.sun = shade;
    return o;
}
