// stw-ground-litter: the forest floor as seen from any distance. Pure functions of (planet-fixed
// lattice address, litter field, pixel footprint); any ground pass may include this file.
//
// Lattice units are the finest cube-sphere cells, about 2.2 mm.
//
// The mean is kept at every distance: each layer of needles, leaves or twigs is laid at random
// over the ones below, so its share of the ground `m` is known. Next to the drawn value `v` runs
// its expectation `mu`; the result is v * target / mu, and a layer finer than the pixel is
// replaced by its expectation. Zoomed out, litter_floor() is litter_mean() (tests/floor_gpu.rs).

struct LitterIn
{
    uint2 u;          // lattice address of the point
    float2 sub;       // 0..1 inside it
    float foot;       // pixel footprint (units)
    float needles;    // share of the ground hidden by needles, by leaves, by twigs
    float leaves;
    float twigs;
    float3 needle_rgb; // mean reflectance (linear)
    float needle_len; // units
    float3 leaf_rgb;
    float leaf_len;   // units
    uint leaf_form;   // shed.rs Form
};

struct LitterOut
{
    float cover;  // share of this pixel hidden by litter
    float3 rho;   // reflectance of that litter
    float2 tilt;  // slope of its surface along the lattice axes
    float rough;
};

static const float3 LITTER_TWIG = float3(0.108, 0.080, 0.056); // twigs_dead and wood_weathered_grey, measured, a third duff brown

float lf_byte(uint h, uint k) { return float((h >> (8u * k)) & 255u) * (1.0 / 255.0); }

// procgen.slang's pcg4d, under a name of its own so that any shader can include this file.
uint4 lf_pcg4d(uint4 v)
{
    v = v * 1664525u + 1013904223u;
    v.x += v.y * v.w;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    v.w += v.y * v.z;
    v = v ^ (v >> 16u);
    v.x += v.y * v.w;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    v.w += v.y * v.z;
    return v;
}

// Share of a pixel of width `foot` inside the band |y| < w; keeps the band's area exactly.
float lf_band(float y, float w, float foot)
{
    float f = max(foot, 1e-3);
    return saturate((min(y + 0.5 * f, w) - max(y - 0.5 * f, -w)) / f);
}

// Cheap lattice hash for shading noise (never for decisions that placement shares).
float lf_hash(int2 c, uint salt)
{
    uint h = uint(c.x) * 0x9e3779b1u ^ uint(c.y) * 0x85ebca77u ^ salt * 0xc2b2ae3du;
    h ^= h >> 15u;
    h *= 0x2c1b3c6du;
    h ^= h >> 13u;
    h *= 0x297a2d39u;
    h ^= h >> 16u;
    return float(h >> 8u) * (1.0 / 16777216.0);
}

// Value noise (0..1, mean 0.5) with cells of 2^shift units; xyz: value and slope per cell.
float3 lf_noise(uint2 u, float2 sub, uint shift, uint salt)
{
    int2 c = int2(u >> shift);
    float2 t = (float2(u & ((1u << shift) - 1u)) + sub) / float(1u << shift);
    float2 s = t * t * (3.0 - 2.0 * t), ds = 6.0 * t * (1.0 - t);
    float a = lf_hash(c, salt), b = lf_hash(c + int2(1, 0), salt);
    float d = lf_hash(c + int2(0, 1), salt), e = lf_hash(c + int2(1, 1), salt);
    float k = a - b - d + e;
    return float3(a + (b - a) * s.x + (d - a) * s.y + k * s.x * s.y, ds.x * (b - a + k * s.y), ds.y * (d - a + k * s.x));
}

// How far a feature of `size` units is still drawn, 0 once the pixel is wider than it.
float lf_keep(float size, float foot) { return saturate((size / max(foot, 1e-3) - 1.0) * 0.7); }

// One cell of layer `k`. Each layer has a lattice of its own direction, so that no weave shows:
// an integer matrix (a, -b; b, a) turns the address exactly and scales it by sqrt(a^2 + b^2),
// and the cell is the power of two that brings it back to about 2^shift units.
struct LitterCell
{
    uint4 h;
    float2 q;    // point relative to the cell centre (units, in the turned frame)
    float size;  // cell width (units)
    float2 turn; // the turn: cosine, sine
};
static const int2 LF_TURN[6] = { int2(1, 0), int2(4, 1), int2(1, 2), int2(3, 2), int2(1, 4), int2(2, 1) };
static const uint LF_UP[6] = { 0u, 2u, 1u, 2u, 2u, 1u };

LitterCell lf_cell(uint2 u, float2 sub, uint k, uint shift, uint salt)
{
    int2 m = LF_TURN[k % 6u];
    uint2 v = uint2(u.x * uint(m.x) - u.y * uint(m.y), u.x * uint(m.y) + u.y * uint(m.x));
    float2 s = float2(sub.x * float(m.x) - sub.y * float(m.y), sub.x * float(m.y) + sub.y * float(m.x));
    float2 f = floor(s);
    v += uint2(int2(f));
    uint sh = shift + LF_UP[k % 6u];
    float scale = length(float2(m));
    LitterCell c;
    c.h = lf_pcg4d(uint4(v.x >> sh, v.y >> sh, salt + k, sh));
    c.size = float(1u << sh) / scale;
    c.q = (float2(v & ((1u << sh) - 1u)) + (s - f)) / scale - 0.5 * c.size;
    c.turn = float2(m) / scale;
    return c;
}
float2 lf_back(LitterCell c, float2 t) { return float2(c.turn.x * t.x + c.turn.y * t.y, c.turn.x * t.y - c.turn.y * t.x); }

// Mean area of each leaf form for a unit half length (tools/leaf_area.py).
static const float LEAF_AREA[5] = { 0.0, 2.818, 1.399, 0.995, 0.767 };

// Distance inside the outline of a leaf (half length 1, stalk toward -x), positive inside.
float lf_leaf(uint form, float2 p)
{
    float x = p.x, y = abs(p.y);
    float body = max(1.0 - x * x, 0.0);
    if (form == 1u) // round, short point
        return 0.92 * sqrt(body) * (1.0 - 0.22 * smoothstep(0.35, 1.0, x)) - y;
    if (form == 2u) // deep rounded lobes, widest past the middle
        return (0.20 + 0.36 * (0.5 + 0.5 * cos(10.5 * (x - 0.12)))) * (1.0 + 0.35 * x) * (1.0 - smoothstep(0.82, 1.0, abs(x))) - y;
    if (form == 3u) // five pointed lobes
    {
        float2 q = float2(x + 0.25, p.y);
        float r = length(q), a = atan2(q.y, q.x);
        float lobe = abs(frac(a * 0.875 + 0.5) - 0.5) * 2.0; // 0 on a lobe, 1 between
        float side = 1.0 - 0.38 * smoothstep(0.6, 2.4, abs(a)) - 0.25 * smoothstep(2.3, 2.9, abs(a));
        return 0.72 * ((1.22 - 0.80 * sqrt(lobe)) * side - r);
    }
    return 0.24 * body * (2.0 - body) - y; // narrow
}

struct LitterAcc
{
    float c;    // cover, and reflectance times cover
    float3 v;
    float mc;   // their expectations
    float3 mv;
    float2 tilt;
};

// Lays one element layer on top: drawn share a, dark share round it `occ` (which contains a).
void lf_lay(inout LitterAcc s, float a, float occ, float m, float mo, float3 rho, float3 mean, float2 tilt, float keep)
{
    static const float SHADE = 0.65;
    float gap = lerp(max(mo - m, 0.0), max(occ - a, 0.0), keep); // from the drawn share, before it fades
    a = lerp(m, a, keep);
    s.v = s.v * (1.0 - a - SHADE * gap) + lerp(mean, rho, keep) * a;
    s.mv = s.mv * (1.0 - m - SHADE * max(mo - m, 0.0)) + mean * m;
    s.c = lerp(s.c, 1.0, a);
    s.mc = lerp(s.mc, 1.0, m);
    s.tilt = lerp(s.tilt, tilt, a * keep);
}

// What the floor averages to: cover, and the reflectance of the covered part.
float4 litter_mean(LitterIn i)
{
    float c = min(i.needles + i.leaves, 0.985);
    float t = min(i.twigs, 0.25);
    float3 rho = (i.needles * i.needle_rgb + i.leaves * i.leaf_rgb) / max(i.needles + i.leaves, 1e-4);
    float all = lerp(c, 1.0, t); // twigs also lie on bare ground
    return float4(lerp(rho, LITTER_TWIG, t / max(all, 1e-4)), all);
}

LitterOut litter_floor(LitterIn i)
{
    LitterOut o;
    float4 mean = litter_mean(i);
    float C = min(i.needles + i.leaves, 0.985); // without twigs
    o.cover = mean.w;
    o.rho = mean.rgb;
    o.tilt = float2(0.0, 0.0);
    o.rough = 0.95;
    float near = lf_keep(260.0, i.foot);
    if (mean.w < 0.004 || near <= 0.0)
        return o;
    float share = i.needles / max(i.needles + i.leaves, 1e-4);
    // Element layers may hide this much between them; the matted, broken litter below has the rest.
    float budget = pow(1.0 - C, 0.7);

    float3 n0 = lf_noise(i.u, i.sub, 9u, 11u);
    float3 n1 = lf_noise(i.u, i.sub, 6u, 12u);
    float3 n2 = lf_noise(i.u, i.sub, 4u, 13u);
    float3 n3 = lf_noise(i.u, i.sub, 1u, 14u);
    float k0 = lf_keep(512.0, i.foot), k1 = lf_keep(64.0, i.foot), k2 = lf_keep(16.0, i.foot), k3 = lf_keep(2.5, i.foot);

    // leaves: layers of one leaf per cell, in cells just wider than the leaf
    uint ls = i.leaf_len > 25.0 ? 6u : 5u;
    float cell = float(1u << ls);
    float R = clamp(0.5 * i.leaf_len, 2.0, 0.36 * cell);
    uint form = clamp(i.leaf_form, 1u, 4u);
    float lall = LEAF_AREA[form] * R * R * 0.91; // mean of (0.8 + 0.3 h)^2
    float lm = min(lall / (cell * cell * 1.24), // 1.24: the roomiest of the turned lattices
         1.0 - pow(budget, (1.0 - share) / 5.0));
    // with the shaded rim round it, 2 units wide (tools/leaf_area.py)
    float rim = 1.0 + (form == 3u ? 5.35 : 4.0) * 2.08 / (R * LEAF_AREA[form]);
    float veins = (form == 3u ? 0.84 : 1.0) * (1.4 / (R * LEAF_AREA[form]) + 0.92 / R); // their mean share of a leaf
    // needles: layers of combs of parallel needles
    uint ns = i.needle_len > 12.0 ? 5u : 4u;
    float ncell = float(1u << ns);
    float hl = clamp(0.5 * i.needle_len, 1.5, 0.33 * ncell);
    float strands = ns == 5u ? 14.0 : 8.0;
    static const float NW = 0.32; // half width, 0.7 mm
    float nall = strands * 4.0 * NW * hl * 0.75;
    float nm = min(0.55 * nall / (ncell * ncell * 1.24), // about half the slots stay empty, so no comb shows
         1.0 - pow(budget, share / 6.0));

    float open = pow(1.0 - lm, 5.0) * pow(1.0 - nm, 6.0);
    float base = saturate(1.0 - (1.0 - C) / max(open, 1e-3));
    LitterAcc s;
    // the mat below: patches, crumbs, all darker than what lies on top
    float3 amp = float3(0.75 * k0, 0.65 * k1, 0.40 * k2);
    float x = dot(amp, float3(n0.x, n1.x, n2.x) - 0.5);
    // Its distribution, made even, so that a share `base` of the ground passes the mark
    // (tools/noise_cdf.py: within 2% of `base`; a bell curve is 8% off).
    float t = clamp(x / max(0.6 * length(amp), 0.01), -1.0, 1.0);
    float even = saturate(0.5 + t * (1.065 + t * t * (-1.107 + t * t * (0.775 - 0.234 * t * t))));
    float soft = min(0.08, min(base, 1.0 - base));
    float B = lerp(base, smoothstep(-soft, max(soft, 1e-4), even - 1.0 + base), k0);
    // Tone from the same noise, less the part that goes with `x`: otherwise the mat would be
    // brighter exactly where there is mat, and near floors brighter than far ones.
    float3 g = float3(0.30 * k0, -0.90 * k1, 0.90 * k2);
    float grain = 1.0 + dot(g, float3(n0.x, n1.x, n2.x) - 0.5) - x * dot(g, amp) / max(dot(amp, amp), 1e-4) + 0.80 * (n3.x - 0.5) * k3;
    s.c = B;
    s.mc = base;
    float3 mat = lerp(i.leaf_rgb, i.needle_rgb, share) * 0.62;
    s.v = mat * B * grain;
    s.mv = mat * base;
    s.tilt = -(n1.yz * k1 * 0.16 + n2.yz * k2 * 0.22 + n3.yz * k3 * 0.20);

    // Scraps in the mat: cone scales and bark flakes of 1 to 3 cm, wads of needles of 5 cm. They
    // carry the floor's grain on past the distance where single needles are too thin to see. They
    // only recolour the mat, so its cover stays, and their own mean is the mat's.
    [unroll] for (uint k = 0u; k < 5u; k++)
    {
        LitterCell c = lf_cell(i.u, i.sub, k, 4u + k / 2u, 0x736372u);
        uint4 h = c.h;
        float L = 0.34 * c.size, W = (0.10 + 0.12 * lf_byte(h.y, 0u)) * c.size;
        float keep = lf_keep(0.34 * c.size, i.foot);
        float a = lf_byte(h.x, 0u) * 6.2831853;
        float2 d = float2(cos(a), sin(a));
        float2 q = c.q - (float2(lf_byte(h.x, 1u), lf_byte(h.x, 2u)) - 0.5) * 0.28 * c.size;
        float2 e = float2(dot(q, d), dot(q, float2(-d.y, d.x)));
        float there = step(lf_byte(h.x, 3u), 0.6);
        float drawn = lf_band(e.y, W * (1.0 - 0.5 * e.x / L), i.foot) * lf_band(e.x, L, i.foot) * there;
        float dark = lf_band(e.y + 0.35 * W, 1.35 * W, i.foot) * lf_band(e.x, 1.1 * L, i.foot) * there;
        float m = 0.6 * 0.2148; // mean area in the cell, and the shadow's share of it, both sampled
        a = lerp(m, drawn, keep);
        float gap = lerp(0.54 * m, max(dark - drawn, 0.0), keep);
        float age = lf_byte(h.y, 1u);
        float3 rho = mat * (0.22 + 1.56 * age) * lerp(float3(1.12, 0.98, 0.84), float3(0.88, 1.02, 1.16), lf_byte(h.y, 2u));
        s.v = s.v * (1.0 - a - 0.5 * gap) + lerp(mat, rho, keep) * B * a;
        s.mv = s.mv * (1.0 - m - 0.5 * 0.54 * m) + mat * base * m;
        s.tilt = lerp(s.tilt, (float2(lf_byte(h.z, 0u), lf_byte(h.z, 1u)) - 0.5) * 0.7, a * keep);
    }

    // a strand is cut off at its slot; what it loses, and its shadow, from tools/needle_area.py
    float nk = lf_keep(2.6, i.foot), narrow = 1.0 - (ns == 5u ? 0.054 : 0.078) * min(i.foot * i.foot, 5.0);
    if (nm > 1e-4)
        [unroll] for (uint k = 0u; k < 6u; k++)
        {
            LitterCell c = lf_cell(i.u, i.sub, k, ns, 0x6e6564u);
            uint4 h = c.h;
            float2 q = c.q;
            float a = lf_byte(h.x, 0u) * 6.2831853;
            float2 d = float2(cos(a), sin(a));
            float2 e = float2(dot(q, d), dot(q, float2(-d.y, d.x)));
            e.y += (lf_byte(h.x, 1u) - 0.5) * 0.70 / ncell * e.x * e.x;
            float sp = 0.70 * c.size / strands;
            float at = e.y / sp + 0.5 * strands;
            uint id = uint(clamp(floor(at), 0.0, strands - 1.0));
            uint hh = (h.y ^ (id * 0x9e3779b1u)) * 0x2c1b3c6du;
            hh ^= hh >> 15u;
            // needles of a comb are never quite parallel
            float y = (at - float(id) - 0.5) * sp - (lf_byte(hh, 0u) - 0.5) * 0.25 * sp - e.x * (lf_byte(hh, 1u) - 0.5) * 3.84 / ncell;
            float inside = step(0.0, at) * step(at, strands);
            float len = hl * (0.5 + 0.5 * lf_byte(hh, 2u));
            float along = saturate((len - abs(e.x - (lf_byte(hh * 0x297a2d39u, 2u) - 0.5) * 2.0 * (hl - len))) / max(i.foot, 0.6) + 0.5);
            float p = step(lf_byte(hh * 0x297a2d39u, 3u) * 0.998, nm * c.size * c.size / (nall * narrow)) * inside;
            float drawn = lf_band(y, NW, i.foot) * along * p;
            float dark = lf_band(y + 0.12, 1.9 * NW, i.foot) * along * p;
            float tone = 0.45 + 1.1 * lf_byte(hh, 3u);
            float3 rho = i.needle_rgb * tone * lerp(float3(1.08, 0.98, 0.86), float3(0.92, 1.02, 1.14), lf_byte(h.z, 1u));
            float2 tilt = float2(-d.y, d.x) * (clamp(y / NW, -1.0, 1.0) * 0.7) + d * (lf_byte(h.z, 2u) - 0.5) * 0.5;
            lf_lay(s, drawn, max(dark, drawn), nm, nm * 1.75, rho, i.needle_rgb, lf_back(c, tilt), nk);
        }

    // R is half a leaf. Round and lobed leaves stay drawn to 2 pixels a leaf (lane band-10-3cm: aspen
    // contrast at a 22 mm pixel 0.56, as the true 0.56; with 0.85 here it was 0.06).
    float lk = lf_keep((form > 2u ? 0.6 : 2.1) * R, i.foot);
    if (lm > 1e-4)
        [unroll] for (uint k = 0u; k < 5u; k++)
        {
            LitterCell c = lf_cell(i.u, i.sub, k + 1u, ls, 0x6c6561u);
            uint4 h = c.h;
            float2 q = c.q;
            float r = R * (0.8 + 0.3 * lf_byte(h.x, 0u));
            q -= (float2(lf_byte(h.x, 1u), lf_byte(h.x, 2u)) - 0.5) * max(c.size - 2.1 * r, 0.0);
            float a = lf_byte(h.x, 3u) * 6.2831853;
            float2 d = float2(cos(a), sin(a));
            float2 e = float2(dot(q, d), dot(q, float2(-d.y, d.x))) / r;
            float p = step(lf_byte(h.y, 0u) * 0.998, lm * c.size * c.size / lall);
            float in_d = lf_leaf(form, e) * r;
            // all but the lobed star are bands across: filtered exactly, however thin
            float w = in_d + abs(e.y) * r;
            float drawn = (form == 3u ? saturate(in_d / max(i.foot, 0.5) + 0.5) : lf_band(e.y * r, max(w, 0.0), i.foot)) * p;
            float dark = saturate((in_d + 2.0) / max(i.foot, 3.0) + 0.5) * p * step(abs(e.x), 1.0);
            // midrib and side veins, blotches, a curled blade
            float vein = max(lf_band(e.y * r, 0.35, i.foot), 0.6 * lf_band((frac((e.x - abs(e.y) * 0.7) * 3.5) - 0.5) * r / 3.5, 0.22, i.foot));
            float curl = lf_byte(h.y, 1u) - 0.35;
            // some have rotted dark and brown, some fell yesterday; the divisor is the mean of the product
            float age = lf_byte(h.y, 2u);
            static const float3 FADE = float3(0.10, 0.28, 0.20);
            float blot = lf_noise(uint2(int2(e * 6.0 + 64.0)), frac(e * 6.0 + 64.0), 1u, h.y).x;
            float tone = (0.30 + 1.40 * age) * (1.0 + 0.35 * (vein - veins) * saturate(1.4 - 0.3 * i.foot)) * (1.0 + 0.5 * (blot - 0.5) * saturate(1.5 - 6.0 * i.foot / r));
            float3 rho = i.leaf_rgb * tone * lerp(1.0 - FADE, 1.0 + FADE, age) / (1.0 + 0.2333 * FADE);
            float2 tilt = float2(-d.y, d.x) * (e.y * curl * 1.1) + d * (e.x * curl * 0.6) + (float2(lf_byte(h.z, 0u), lf_byte(h.z, 1u)) - 0.5) * 0.45;
            lf_lay(s, drawn, max(dark, drawn), lm, lm * rim, rho, i.leaf_rgb, lf_back(c, tilt), lk);
        }

    // twigs: two layers under 25 mm thick, two under 6 mm
    [unroll] for (uint k = 0u; k < 4u; k++)
    {
        bool thick = k < 2u;
        uint ts = thick ? 7u : 6u;
        LitterCell c = lf_cell(i.u, i.sub, k + 2u, ts, 0x747767u);
        uint4 h = c.h;
        float2 q = c.q;
        float tc = c.size;
        float hw = thick ? 3.0 : 0.9;
        float area = 4.0 * hw * 0.36 / tc;
        float want = min(i.twigs, 0.25) * (thick ? 0.325 : 0.175);
        float m = min(4.0 * hw * 0.36 / (1.11 * float(1u << ts)), want);
        float a = lf_byte(h.x, 0u) * 6.2831853;
        float2 d = float2(cos(a), sin(a));
        float2 e = float2(dot(q, d), dot(q, float2(-d.y, d.x)));
        float t = e.x / (0.36 * tc);
        e.y += (lf_byte(h.x, 1u) - 0.5) * 0.09 * tc * (abs(t - 0.6 * lf_byte(h.y, 2u) + 0.3) - 0.5);
        float wide = hw * (0.55 + 0.9 * lf_byte(h.x, 3u)) * (1.0 - 0.35 * t);
        float p = step(lf_byte(h.y, 0u) * 0.998, m / area) * step(abs(t), 1.0);
        float drawn = lf_band(e.y, wide, i.foot) * p;
        float dark = lf_band(e.y + 0.5 * wide, 2.0 * wide, i.foot) * p;
        float bark = 0.62 + 0.76 * lf_byte(h.y, 1u) + 0.5 * (lf_noise(uint2(int2(e * float2(1.0, 4.0)) + 4096), frac(e * float2(1.0, 4.0)), 2u, 77u).x - 0.5) * k3;
        float round = clamp(e.y / wide, -1.0, 1.0);
        bark *= 1.0 + (0.3 - 0.9 * round * round) * saturate(2.0 - 2.0 * i.foot / wide); // darker to the sides, mean 1
        float2 tilt = float2(-d.y, d.x) * round * 0.9;
        lf_lay(s, drawn, max(dark, drawn), m, m * 2.0, LITTER_TWIG * bark, LITTER_TWIG, lf_back(c, tilt), lf_keep(4.0 * hw, i.foot));
    }

    // colour returns to the target mean
    float3 target = mean.rgb * mean.w;
    float3 v = s.v * target / max(s.mv, 1e-5);
    float c = saturate(s.c);
    o.cover = lerp(mean.w, c, near);
    o.rho = lerp(mean.rgb, v / max(c, 0.02), near);
    o.tilt = s.tilt * near;
    o.rough = 0.88 + 0.07 * n2.x;
    return o;
}

// Trodden share (0..1) of a deer or cattle trail at a point: treads 0.35 m wide that follow the
// contour, a few metres of height apart, only where the ground is steep enough to need them.
// `h`: height (m, modulo any multiple of 7), `n_up`: ground normal . up, `foot_m`: footprint.
// Width: livestock trails about 0.3 m (University of Kentucky AEN-165); along the contour:
// Reichman and Aitchison 1981, J. Range Manage. 34. Spacing and share of trodden slopes assumed.
float litter_trail(uint2 u, float2 sub, float h, float n_up, float foot_m)
{
    float s = sqrt(max(1.0 - n_up * n_up, 0.0)) / max(n_up, 0.2);
    float steep = smoothstep(0.14, 0.26, s) * (1.0 - smoothstep(0.75, 1.0, s));
    if (steep <= 0.0)
        return 0.0;
    float wander = (lf_noise(u, sub, 13u, 31u).x - 0.5) * 5.0 + (lf_noise(u, sub, 11u, 32u).x - 0.5) * 1.2;
    float there = smoothstep(0.52, 0.62, lf_noise(u, sub, 14u, 33u).x);
    float x = (h + wander) / 7.0;
    float d = abs(frac(x) - 0.5) * 7.0 / max(s, 0.1); // metres along the slope from the tread
    float w = 0.17 + 0.06 * (lf_noise(u, sub, 8u, 34u).x - 0.5);
    float edge = max(0.06, 0.5 * foot_m);
    return steep * there * (1.0 - smoothstep(w - edge, w + edge, d)) * min(1.0, w / edge);
}
