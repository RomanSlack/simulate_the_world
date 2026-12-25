// The ground between tussocks on the bunchgrass bench: silt loam with a cracked physical and
// biological crust, small gravel, straw litter, and the grey thatch and shade round each tuft.
// Included by the grass canopy pass, which owns the interspace ground. Everything sits on
// integer finest-unit lattices (one unit is about 2.3 mm), so it is fixed to the planet.
//
// What it follows: references grass/targets/at-the-feet (c47343459: broken crust, twigs and
// thatch; c25124556: matted grey leaves) and herb/h005 (pale angular chips in dark litter).
// Rangeland interspaces there show roughly a third litter, a few per cent stone, the rest
// crusted soil. Estimates by eye, not plot data.

// 1: what fades out with the footprint leaves its mean cover and shade behind (rule 4, checked by
// tools/bands/chain.sh). 0: the older look, 37% (steppe) and 56% (forest) brighter past 15 mm a pixel.
#ifndef FLOOR_MEAN
#define FLOOR_MEAN 1
#endif

struct SteppeFloor
{
    float3 rho;    // reflectance
    float2 slope;  // d(height) / d(east, north)
    float open;    // 0..1 light reaching the pixel past stones, straw and crack walls
};

// Lattice cell and position in it, exact at any distance from the anchor's integer origin.
uint2 sf_cell(float2 u, uint2 origin, uint shift, out float2 f)
{
    uint m = (1u << shift) - 1u;
    float2 x = (u + float2(origin & m)) / float(1u << shift);
    float2 i = floor(x);
    f = x - i;
    return (origin >> shift) + uint2(int2(i));
}

float sf_noise(float2 u, uint2 origin, uint shift, uint salt, out float2 grad)
{
    float2 f;
    uint2 c = sf_cell(u, origin, shift, f);
    float a = hashf(hash4(c.x, c.y, salt, 0x9e37u).x);
    float b = hashf(hash4(c.x + 1u, c.y, salt, 0x9e37u).x);
    float d = hashf(hash4(c.x, c.y + 1u, salt, 0x9e37u).x);
    float e = hashf(hash4(c.x + 1u, c.y + 1u, salt, 0x9e37u).x);
    float2 w = f * f * (3.0 - 2.0 * f), dw = 6.0 * f * (1.0 - f);
    grad = float2(lerp(b - a, e - d, w.y) * dw.x, (lerp(d, e, w.x) - lerp(a, b, w.x)) * dw.y);
    return lerp(lerp(a, b, w.x), lerp(d, e, w.x), w.y) * 2.0 - 1.0;
}

// Shrinkage cracks: distance to the nearest border between crust plates, in cells.
float sf_plates(float2 u, uint2 origin, uint shift, out float2 toward, out float id, out float pair)
{
    float2 f;
    uint2 c = sf_cell(u, origin, shift, f);
    float best = 9.0;
    float2 rb = float2(0.0);
    id = 0.0;
    [unroll] for (int k = 0; k < 9; ++k)
    {
        int2 o = int2(k % 3 - 1, k / 3 - 1);
        uint4 h = hash4(c.x + uint(o.x), c.y + uint(o.y), 71u, 0x51edu);
        float2 r = float2(o) + .12 + .76 * float2(hashf(h.x), hashf(h.y)) - f;
        float d = dot(r, r);
        if (d < best) { best = d; rb = r; id = hashf(h.z); }
    }
    float edge = 9.0;
    toward = float2(0.0); pair = 0.0;
    [unroll] for (int k = 0; k < 9; ++k)
    {
        int2 o = int2(k % 3 - 1, k / 3 - 1);
        uint4 h = hash4(c.x + uint(o.x), c.y + uint(o.y), 71u, 0x51edu);
        float2 r = float2(o) + .12 + .76 * float2(hashf(h.x), hashf(h.y)) - f;
        float2 q = r - rb;
        float l = dot(q, q);
        if (l > 1e-5)
        {
            float e = dot(.5 * (r + rb), q * rsqrt(l));
            if (e < edge) { edge = e; toward = q * rsqrt(l); pair = frac(id * 7.0 + hashf(h.z) * 7.0); }
        }
    }
    return edge;
}

// How stony the ground is at a stone's own cell: a stone is there or not as a whole.
float sf_stony(uint2 c, uint shift)
{
    uint2 at = (c << shift) + (1u << shift) / 2u;
    float2 g;
    float patch = sf_noise(float2(0.0), at, 7u, 12u, g), wide = sf_noise(float2(0.0), at, 9u, 11u, g);
    return saturate(.55 + .8 * patch - .4 * wide);
}

// One angular stone per cell at most, wholly inside the cell with its shadow.
void sf_stone(float2 u, uint2 origin, uint shift, uint salt, float share, float thatch, float fu, float2 sun,
              inout SteppeFloor s, inout float covered)
{
    float span = float(1u << shift);
    float keep = (1.0 - smoothstep(.10, .30, fu / span)) * (1.0 - .8 * thatch); // thatch buries stones
    if (keep <= 0.0) return;
    float2 f;
    uint2 c = sf_cell(u, origin, shift, f);
    uint4 h = hash4(c.x, c.y, salt, 0xc2b2u);
    if (hashf(h.x) > share || hashf(h.x) > share * sf_stony(c, shift)) return;
    uint4 g = hash4(h.x, h.y, salt, 0x27d4u);
    float r = .10 + .17 * hashf(h.y) * hashf(h.z);
    float2 x = f - .5 - (.42 - 1.3 * r) * (2.0 * float2(hashf(g.x), hashf(g.y)) - 1.0);
    float az = 6.2831853 * hashf(h.w);
    float2 a = float2(cos(az), sin(az));
    x = float2(dot(x, a), dot(x, float2(-a.y, a.x)) * (1.15 + .55 * hashf(g.z)));
    // Convex polygon from five cut faces: chips, not beads.
    float edge = -1.0, edge_s = -1.0;
    float2 face = float2(1.0, 0.0);
    float2 xs = x + float2(dot(sun, a), dot(sun, float2(-a.y, a.x))) * r * .5;
    [unroll] for (uint k = 0u; k < 5u; ++k)
    {
        float t = 1.2566 * (float(k) + .75 * hashf(hash4(h.w, k, salt, 5u).x));
        float2 n = float2(cos(t), sin(t));
        float lim = r * (.72 + .38 * hashf(hash4(h.w, k, salt, 9u).x));
        float e = dot(x, n) - lim;
        if (k == 0u || e > edge) { edge = e; face = n; }
        edge_s = k == 0u ? dot(xs, n) - lim : max(edge_s, dot(xs, n) - lim);
    }
    float aa = max(fu / span, 1e-4);
    float m = saturate(.5 - edge / aa) * keep * (1.0 - covered);
    float shade = saturate(.5 - edge_s / (aa + .25 * r)) * keep * (1.0 - covered);
    s.open *= 1.0 - .62 * shade * (1.0 - m);
    if (m <= 0.0) return;
    float tone = hashf(g.w);
    float3 rock = tone < .45 ? float3(.205, .180, .148) : tone < .72 ? float3(.140, .128, .112)
                : tone < .90 ? float3(.200, .130, .092) : float3(.300, .268, .220);
    rock *= .72 + .5 * hashf(h.z);
    float bevel = smoothstep(-.55 * r, 0.0, edge);
    float2 n2 = face.x * a + face.y * float2(-a.y, a.x);
    s.rho = lerp(s.rho, rock, m);
    s.slope = lerp(s.slope, -n2 * bevel * 1.1 + (float2(hashf(g.x), hashf(g.z)) - .5) * .5, m);
    s.open = lerp(s.open, 1.0, m);
    covered = max(covered, m);
}

// One straw, leaf fragment or seed husk per cell, thin and slightly bowed. share varies along the
// ground, so it fades a straw in (partly buried) instead of cutting it; near fades all of them.
void sf_straw(float2 u, uint2 origin, uint shift, uint salt, float share, float near, float comb, float fu, float grey,
              float2 sun, inout SteppeFloor s)
{
    float span = float(1u << shift);
    float2 off = float2(hash4(salt, 3u, 1u, 7u).xy & 1023u);
    float2 f;
    uint2 c = sf_cell(u, origin + uint2(off), shift, f);
    uint4 h = hash4(c.x, c.y, salt, 0x85ebu);
#if FLOOR_MEAN
    // The fade is centred on the share, so that as many lie there as it says; before, a share under
    // 1/7 left only part-buried ones (3.5 share^2 of the ground's cells).
    float bare = saturate((share - hashf(h.x)) / (2.0 * clamp(share, .001, .07)) + .5) * near;
#else
    float bare = saturate((share - hashf(h.x)) * 7.0) * near;
#endif
    if (bare <= 0.0) return;
    uint4 g = hash4(h.y, h.z, salt, 0x165bu);
    float az = .6 + comb * (hashf(h.y) - .5); // long stalks lie flattened one way
    float2 a = float2(cos(az), sin(az)), b = float2(-a.y, a.x);
    float len = .20 + .27 * hashf(h.z);
    float2 x = f - .5 - (.47 - len) * (2.0 * float2(hashf(g.x), hashf(g.y)) - 1.0);
    float along = dot(x, a) / len;
    if (abs(along) > 1.0) return;
    float y = (dot(x, b) - (pow(hashf(g.z), 3.0) * .20 - .04) * (1.0 - along * along)) * span;       // units
    float w = lerp(.16, .80, pow(hashf(g.w), 4.0)) * saturate(6.0 * (1.0 - abs(along)));  // half width, units
    float m = bare * saturate((min(y + .5 * fu, w) - max(y - .5 * fu, -w)) / fu);
    float ys = y + dot(sun, b) * 1.1;
    float shade = saturate((min(ys + .5 * fu + .3, w) - max(ys - .5 * fu - .3, -w)) / (fu + .6));
    s.open *= 1.0 - .55 * bare * shade * (1.0 - m);
    float3 dry = lerp(float3(.33, .250, .138), float3(.215, .185, .142), saturate(grey + .8 * (hashf(h.w) - .5)));
#if FLOOR_MEAN
    dry *= (.62 + .62 * hashf(g.x)) * (1.0 - .18 * min(abs(y) / max(w, .05), 1.0)); // y can lie far outside a thin straw
#else
    dry *= (.62 + .62 * hashf(g.x)) * (1.0 - .18 * abs(y) / max(w, .05));
#endif
    s.rho = lerp(s.rho, dry, m);
    s.slope = lerp(s.slope, b * (-.8 * clamp(y / max(w, .05), -1.0, 1.0)), m);
    s.open = lerp(s.open, 1.0, m);
}

// u: position in finest units from the integer origin; fu: pixel footprint in units (across);
// thatch: 0..1 dead material held round a tuft; sun: horizontal shadow direction per height.
SteppeFloor steppe_floor(float2 u, uint2 origin, float fu, float3 soil, float thatch, float2 sun)
{
    SteppeFloor s;
    s.open = 1.0;
    s.slope = float2(0.0);
    float2 g0, g1, g2, g3, g4;
    float wide = sf_noise(u, origin, 9u, 11u, g0);      // 1.2 m
    float patch = sf_noise(u, origin, 7u, 12u, g1);     // 0.3 m
    float lump = sf_noise(u, origin, 5u, 13u, g2);      // 7 cm
    float crumb = sf_noise(u, origin, 2u, 14u, g3);     // 9 mm
    float grain = sf_noise(u, origin, 0u, 15u, g4);     // 2 mm
    float k5 = 1.0 - smoothstep(8.0, 20.0, fu), k2 = 1.0 - smoothstep(1.0, 2.6, fu), k0 = 1.0 - smoothstep(.25, .7, fu);
    float litter = saturate(.56 + .55 * wide + .42 * patch + .8 * thatch);
    float crust = smoothstep(.0, .55, -.9 * wide - .35 * patch + .12) * (1.0 - thatch);
    // Silt loam: paler where the surface sealed, darker and browner under decaying litter.
    s.rho = soil * lerp(float3(.52, .47, .42), float3(1.05, 1.02, .98), saturate(.62 + .5 * crust - .62 * litter));
    s.rho *= 1.0 + .13 * patch + k5 * .16 * lump + k2 * .22 * crumb + k0 * .24 * grain;
    // Dark lichen and moss crust in patches (pinnacled biological crust of the interspaces).
#if FLOOR_MEAN
    float soft = .38 * (1.0 - k5); // the lumps' spread, once they are too small to draw
#else
    float soft = 0.0;
#endif
    float bio = smoothstep(.12 - soft, .55 + soft, lump * k5 + .9 * patch - .5 * wide) * (1.0 - .7 * thatch);
    s.rho = lerp(s.rho, float3(.070, .064, .046) * (1.0 + .5 * k2 * crumb), .55 * bio);
    s.slope += k5 * .34 * g2 / 1.6 + k2 * (.30 + .30 * bio) * g3 + k0 * .30 * g4 + .10 * g1;
    if (fu < 9.0)
    {
        // Plates are ragged and most borders never opened: a few connected cracks, not a net.
        float2 warp = float2(lump, patch) * 9.0 + g2 * 5.0 + float2(crumb, grain) * .9 * k2;
        float2 to; float id, pair;
        float e = sf_plates(u + warp, origin, 5u, to, id, pair) * 32.0; // units
        float wcrack = 1.5 * smoothstep(.35, 1.0, pair) * crust;
        float keep = crust * (1.0 - smoothstep(4.0, 9.0, fu)) * step(.01, wcrack);
        float gap = saturate((min(e + .5 * fu, wcrack) - min(e - .5 * fu, wcrack)) / fu);
        s.rho *= 1.0 - .38 * keep * gap;
        s.open *= 1.0 - .45 * keep * gap;
        s.slope += keep * to * (.55 * exp(-e * .55) - .06); // plate rims curl up, then fall in
        s.rho *= 1.0 + keep * .16 * (id - .5);
    }
#if FLOOR_MEAN
    // Facets too small to draw still turn away from the light: 1 - half their slope variance.
    s.open *= 1.0 - .5 * (.020 * (1.0 - k0) + .035 * (1.0 - k2) + .035 * (1.0 - k5));
#endif
    float covered = 0.0;
    sf_stone(u, origin, 5u, 21u, .16, thatch, fu, sun, s, covered);
    sf_stone(u, origin, 4u, 22u, .30, thatch, fu, sun, s, covered);
    sf_stone(u, origin, 3u, 23u, .34, thatch, fu, sun, s, covered);
    sf_stone(u, origin, 2u, 24u, .22, thatch, fu, sun, s, covered);
    float heap = .55 + .65 * smoothstep(.0, .7, thatch); // most of it lies within a span of a tuft
    // Litter: resolved straws near the eye, their mean cover beyond.
    float near = 1.0 - smoothstep(1.6, 4.5, fu);
    // Beyond single straws the mats keep their edges: 7 cm and 9 mm lumps gather or lose litter.
    float3 mean_rho = lerp(float3(.26, .208, .125), float3(.205, .178, .135), thatch);
    float drift = smoothstep(-.75, .45, k5 * lump + .6 * patch + .8 * thatch); // straw gathers in hollows and lees
#if FLOOR_MEAN
    // Area of the straws drawn below: count x mean length x mean width / cell, times their share.
    float all = saturate(litter * heap), some = saturate(1.1 * litter * drift * heap);
    float short_ = (.155 * some + .022 * all) * (1.0 - near);
    float long_ = .0138 * all * smoothstep(3.5, 8.0, fu);
    float mean_cover = 1.0 - exp(-short_ - long_);
    s.open *= 1.0 - .55 * mean_cover; // each straw shades about its own width beside it
    s.open = lerp(s.open, 1.0, mean_cover);
    s.rho = lerp(s.rho, mean_rho, mean_cover);
#else
    float mat = litter + (1.0 - near) * (k5 * .75 * lump + k2 * .3 * crumb);
    float mean_cover = saturate(.62 * mat);
    s.rho = lerp(s.rho, mean_rho, mean_cover * (1.0 - near));
#endif
    if (near > 0.0)
    {
        float grey = .25 + .75 * thatch;
        [unroll] for (uint k = 0u; k < 4u; ++k)
            sf_straw(u, origin, 4u, 31u + k, 1.1 * litter * drift * heap, near, 3.1415927, fu, grey, sun, s);
        [unroll] for (uint k = 0u; k < 6u; ++k)
            sf_straw(u, origin, 5u, 41u + k, 1.1 * litter * drift * heap, near, 3.1415927, fu, grey, sun, s);
        [unroll] for (uint k = 0u; k < 4u; ++k)
            sf_straw(u, origin, 6u, 51u + k, litter * heap, near, 3.1415927, fu, grey, sun, s);
    }
    // Fallen stalks of earlier years, up to 30 cm, matted along the prevailing wind.
    float far_near = 1.0 - smoothstep(3.5, 8.0, fu);
    if (far_near > 0.0)
        [unroll] for (uint k = 0u; k < 5u; ++k)
            sf_straw(u, origin, 7u, 61u + k, litter * heap, far_near, 1.5, fu, .2 + .8 * thatch, sun, s);
    return s;
}
