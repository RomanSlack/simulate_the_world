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

#include "steppe_place.slang"

struct SteppeHit
{
    float hit;
    float t;
    float3 nrm;
    float rise; // height on the plant, 0 base to 1 top
    float tone; // per plant, [0, 1)
};

struct SteppeOut
{
    float3 ratio;
    float3 n;
    float plant; // share of the pixel that is a plant (no ground relief there)
    float solid; // share that is a plant the ray hit, wherever the ground behind it is
};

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
    float a = min(1.0 / (w0 * sqrt(per_m2)), 0.8);
    return a * lerp(field_at(du, s, seed), 0.5 * field_at(du, s + 1u, seed), o - floor(o));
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

// The same at the nearest node: one load instead of four, for finding where to look.
float ground_near(float2 du)
{
    float2 q = abs(du);
    uint l = max(q.x, q.y) < 250.0 * 1024.0 ? 0u : 1u;
    uint shift = 10u + 2u * l;
    int2 i = int2(F.steppe_ij.xy >> shift) + int2(floor((float2(F.steppe_ij.xy & ((1u << shift) - 1u)) + du) / float(1u << shift) + 0.5));
    return ground.Load(int4(i & 511, int(l), 0));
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

// Leaves and twigs: value and gradient noise of the two finest octaves the pixel resolves, and
// clumps eight times larger.
float4 leaf_noise(float3 x, float f)
{
    uint w = uint(clamp(ceil(log2(max(f * 256.0 * 2.5, 1.0))), 1.0, 8.0));
    LatticePoint3 q = lattice_at(x);
    float4 g = gnoise3(q, w, oseed(octs[2].sr, octs[2].orl));
    float4 h = 0.7 * gnoise3(q, w + 1u, oseed(octs[3].sr, octs[3].orl));
    float4 c = 0.7 * gnoise3(q, w + 3u, oseed(octs[4].sr, octs[4].orl));
    return float4(g.x + h.x + c.x, g.yzw * float(1u << w) + h.yzw * float(2u << w) + c.yzw * float(8u << w));
}

// One octave of it, for outlines: twigs of about 1.5 cm, or the finest the pixel resolves.
float twig(float3 x, float f)
{
    uint w = uint(clamp(ceil(log2(max(f * 256.0 * 2.5, 1.0))), 2.0, 8.0));
    return gnoise3(lattice_at(x), w, oseed(octs[3].sr, octs[3].orl)).x;
}

// A sheaf of upright leaves: the same noise squeezed sideways and drawn out along `up`.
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

// Nearest plant of one stratum and lattice on the ray a + d t, t in [0, tmax]. When the
// steps run out before the ray does, `t` is minus the distance reached (h.rise has no meaning).
SteppeHit march(Lattice l, float3 a, float3 d, float tmax, float3 up, bool turned, bool shrub, float fm, uint shift, uint steps)
{
    SteppeHit h;
    h.hit = 0.0;
    h.t = tmax;
    h.nrm = up;
    h.rise = 0.0;
    h.tone = 0.5;
    float cs = float(1u << shift);
    float2 base = float2(l.cam & ((1u << shift) - 1u)) + l.frac;
    float2 u0 = (float2(dot(l.ri, a), dot(l.rj, a)) + base) / cs;
    float2 du = float2(dot(l.ri, d), dot(l.rj, d)) / cs;
    du = select(abs(du) < 1e-6, float2(1e-6, 1e-6), du);
    float2 c = floor(u0);
    float2 sgn = sign(du);
    float2 td = abs(1.0 / du);
    float2 tm = (c + max(sgn, 0.0) - u0) / du;
    float t = 0.0;
    float dup = dot(d, up);
    float3 side = normalize(cross(d, up));
    float3 e0 = normalize(l.ei), e1 = normalize(l.ej);
    [loop]
    for (uint k = 0u; k < steps && h.hit < 0.5 && t < tmax; k++)
    {
        Plant pl = plant_of(l, int2(c), turned, shrub, shift);
        bool grows = pl.grows;
        float hm = pl.hm, rad = pl.rad, wide = pl.wide, tone = pl.tone;
        float3 foot = l.ei * pl.off.x + l.ej * pl.off.y;
        // near by, `grass` and `shrubs` draw the plants: these take over one by one, never half seen
        if (fm > 0.0)
        {
            float far = length(foot);
            float share = smooth01(F.steppe_up.w, F.steppe_sun.w, far) * (shrub ? smooth01(F.steppe_sage.x, F.steppe_sage.y, far) : 1.0);
            grows = grows && half01(pl.r.z >> 16u) < share;
        }
        if (grows && abs(dot(foot - a, side)) < rad)
        {
            // one head for shadows and for crowns of about 8 pixels and less
            uint lobes = shrub && fm > 0.0 && fm * length(foot) < 0.09 + 0.06 * tone ? 4u : 1u;
            foot += up * (ground_up(foot) - dot(foot, up));
            // a ray that passes over the plant needs no more work
            float3 by = a + d * dot(foot + up * (0.5 * hm) - a, d);
            if (dot(by - foot, up) - abs(dup) * hm > hm)
                lobes = 0u;
            // ragged outline of twigs, or of upright leaves: once for the plant
            float f = fm * length(by);
            float rag = lobes > 0u && f > 0.0 ? twig(shrub ? sprig(by, up) : upright(by, up), f) : 0.0;
            // A sagebrush is a few leafy heads on a spreading base, a tussock one sheaf;
            // both reach below the ground so they never float.
            float turn = tone * 6.2832;
            for (uint b = 0u; b < lobes; b++)
            {
                float v = frac(wide * 7.31 + float(b) * 0.618);
                float an = turn + 2.0944 * float(b);
                float out_r = shrub ? (b == 0u ? 0.0 : 0.46 * rad) : 0.0;
                float br = shrub ? rad * (b == 0u ? (lobes > 1u ? 0.62 : 0.86) : lerp(0.40, 0.54, v)) : rad;
                float top = shrub ? hm * (b == 0u ? 1.0 : lerp(0.60, 0.95, v)) : hm;
                float bv = shrub ? 0.62 * top : 0.70 * top; // widest a third of the way up, seated in the ground
                float3 rel = a - (foot + (e0 * cos(an) + e1 * sin(an)) * out_r + up * (top - bv));
                float s = br / bv;
                float3 rs = rel + up * (dot(rel, up) * (s - 1.0));
                float3 ds = d + up * (dup * (s - 1.0));
                float aa = dot(ds, ds);
                float tc = -dot(rs, ds) / aa;
                float3 m = (rs + ds * tc) / br; // closest approach, unit crown
                float m2 = dot(m, m);
                float th = tc - sqrt(max(1.0 - m2, 0.0) / aa) * br;
                if (m2 < 1.0 && tc > 0.0 && th < h.t)
                {
                    float edge = 0.70 + (shrub ? 0.81 : 0.59) * rag;
                    // the foot frays into the grass around it
                    float low = dot(a + d * th - foot, up) / hm;
                    bool frayed = shrub && f > 0.0 && low < 0.26 && low < 0.12 + 0.34 * twig(upright(a + d * th, up), f);
                    if (m2 < edge && !frayed)
                    {
                        float3 ps = (rs + ds * th) / br;
                        h.hit = 1.0;
                        h.t = th;
                        h.nrm = normalize(ps + up * (dot(ps, up) * (s - 1.0)));
                        h.rise = saturate(low);
                        h.tone = tone;
                    }
                }
            }
        }
        bool xs = tm.x < tm.y;
        t = xs ? tm.x : tm.y;
        c += xs ? float2(sgn.x, 0.0) : float2(0.0, sgn.y);
        tm += xs ? float2(td.x, 0.0) : float2(0.0, td.y);
    }
    if (h.hit < 0.5 && t < tmax)
        h.t = -max(t, 1e-3);
    return h;
}

SteppeHit nearest(SteppeHit a, SteppeHit b)
{
    if (b.hit > 0.5 && (a.hit < 0.5 || b.t < a.t))
        return b;
    if (a.hit < 0.5 && b.t < 0.0 && (a.t >= 0.0 || b.t > a.t))
        return b; // either lattice running out counts, the earlier one
    return a;
}

// How far the second lattice has to look: a plant behind the first one's hit never counts.
float reach(SteppeHit a, float tmax)
{
    return a.hit > 0.5 ? a.t : tmax;
}

// The nearest sagebrush on the ray, both lattices. A ray that runs out of steps goes on: skimming
// a flat it crosses 250 m, and the mean there is a flat olive strip where bushes stand far apart.
SteppeHit shrub_on(Lattice la, Lattice lb, float3 a, float3 v, float tmax, float3 up, float fm)
{
    SteppeHit h;
    h.hit = 0.0;
    h.t = 0.0;
    float from = 0.0;
    for (uint i = 0u; i < 8u && (i == 0u || (h.hit < 0.5 && h.t < 0.0)); i++)
    {
        from -= h.t;
        float3 b = a + v * from;
        float len = tmax - from;
        h = march(la, b, v, len, up, false, true, fm, 10u, 30u);
        h = nearest(h, march(lb, b, v, reach(h, len), up, true, true, fm, 12u, 36u));
    }
    h.t += h.t < 0.0 ? 0.0 : from;
    return h;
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

// Ground below the drawn plants (ADR 0168, ../steppe_plants.slang): open soil with their shadows
// while they are drawn, and what is left of them as shares of lit and shaded crown, lit soil and
// shadow for this sun and this view once they are not. The shares and lights are the drawn
// plants' own, so the mean does not change where one takes over from the other.
SteppeOut under_plants(float3 p, float3 n0, float3 n, float f, float known, float shr, float grs, float3 soil, float3 straw, float3 sage)
{
    float dist = length(p);
    float3 v = p / dist;
    float3 up = F.steppe_up.xyz;
    float3 l = F.steppe_sun.xyz;
    float ds = known * shrubs_drawn(f, dist), dt = known * tufts_drawn(f, dist);
    float near_s = smooth01(F.steppe_sage.x, F.steppe_sage.y, dist);
    shr *= near_s;
    float3 ws = F.steppe_sun_w.rgb, wk = F.steppe_sky_w.rgb;
    float3 den = ws * max(dot(n, l), 0.05) + wk;

    // soil: the share the sun reaches between the plants
    float sl = max(dot(l, up), 0.05);
    float cots = min(sqrt(max(1.0 - sl * sl, 0.0)) / sl, 12.0);
    // Soil seen through a gap is lit through the same gap when the sun stands behind the eye: the part of
    // the sun's path that runs beside the view's no longer counts.
    float g = max(-dot(v, n), 0.004);
    float cot = sqrt(max(1.0 - g * g, 0.0)) / g;
    float2 side = float2(dot(l - up * dot(l, up), up * dot(v, up) - v), length(l - up * dot(l, up)) * length(v - up * dot(v, up)));
    float along = side.x / max(side.y, 1e-4);
    float same = along > 0.0 ? exp(-cots * sqrt(max(1.0 - along * along, 0.0))) * min(cot / cots, 1.0) : 0.0;
    float2 deep = plant_depth(shr, grs, cots) * (1.0 - same);
    float open_s = exp(-deep.x), open_t = exp(-deep.y);
    float fine = known * (1.0 - smooth01(0.03, 0.09, f));
    if (fine > 0.0 && ds > 0.0)
    {
        // near, each plant's own shadow
        Lattice la = lattice_of(false), lb = lattice_of(true);
        float3 x = p + up * 0.02;
        float hit_s = max(march(la, x, l, 5.0, up, false, true, 0.0, 10u, 4u).hit, march(lb, x, l, 5.0, up, true, true, 0.0, 12u, 5u).hit) * near_s;
        float hit_t = march(la, x, l, 2.5, up, false, false, 0.0, 8u, 5u).hit;
        open_s = lerp(open_s, 1.0 - 0.85 * hit_s, fine);
        open_t = lerp(open_t, 1.0 - 0.6 * hit_t, fine);
    }
    float3 ground_c = soil * (ws * max(dot(n, l), 0.05) * open_s * open_t + wk * SOIL_SKY + ws * (0.5 * bounce_at(sl) * (1.0 - open_s * open_t))) / den; // last: off the lit plants around

    // crowns as Lambert spheres seen at the phase angle, in the drawn plants' light
    float ca = clamp(-dot(v, l), -1.0, 1.0);
    float phase = 0.6667 * (sqrt(1.0 - ca * ca) + (3.14159 - acos(ca)) * ca) / 3.14159;
    float2 lc = crown_light(g, sl, phase), lt = tuft_light(g, sl, phase);
    float3 amb = wk + ws * bounce_at(sl);
    float3 crown_c = sage * float3(0.92, 0.945, 0.89) * (ws * lc.x + amb * lc.y) / den; // times the plants' mean tone
    float3 tuft_c = straw * float3(0.90, 0.92, 0.89) * (ws * lt.x + amb * lt.y) / den;

    // who is seen: sagebrush stands higher, so a skimming view meets more of it
    float2 depth = plant_depth(shr, grs, cot);
    float tall = depth.x * (1.0 + 0.9 * smooth01(14.0, 38.0, cot));
    float cover = 1.0 - exp(-depth.x - depth.y), of_sage = tall / max(tall + depth.y, 1e-5);
    float gs = cover * of_sage, gt = cover * (1.0 - of_sage) / max(1.0 - gs, 1e-3);
    gs *= 1.0 - ds;
    gt *= 1.0 - dt;
    SteppeOut o;
    o.ratio = lerp(lerp(ground_c, tuft_c, gt), crown_c, gs);
    o.n = normalize(lerp(n0, n, max(gt, gs)));
    o.plant = 1.0 - (1.0 - gt) * (1.0 - gs);
    o.solid = 0.0;
    return o;
}

SteppeOut steppe(int2 px, float3 p, float3 n0, float f)
{
    float dist = length(p);
    float3 v = p / dist;
    float3 up = F.steppe_up.xyz;
    float3 l = F.steppe_sun.xyz;
    float2 du = lattice_uv(p);
    float known = ground_known(du);
    float3 n = known > 0.0 ? ground_normal(p, clamp(0.05 * dist, 4.0, 40.0)) : broad_normal(px, n0);
    float g = max(-dot(v, n), 0.004);
    float along = f / g; // the pixel's length on the ground
    float fm = f / dist; // footprint per metre: a plant's detail follows its own distance

    // What a pixel sees of the patches at range: octaves shorter than its length drop out.
    float4 lc = cover_at(du, along);
    float stand = stands(du, 0x51a7u, along);
    float pan = pan_share(lc, stand);
    float shr = shrub_share(lc, stand);
    shr = saturate(shr * (1.0 + headcount(du, 0x3401u, along, 0.41 * shr + 0.01)));
    float grs = saturate(tuft_share(lc, stand, 0.0) * (1.0 + 0.6 * headcount(du, 0x3402u, along, 1.5)));
    float damp = lc.y + 0.22 * octave(du, 16u, 0x3301u, along) + 0.28 * octave(du, 18u, 0x3302u, along);

    // Reflectance over the ground's mean (terrain's measured albedo): crusted soil or salt,
    // bunchgrass cured to straw or still green where the ground is wet, grey-green sagebrush.
    float green = smoothstep(0.35, 0.95, damp) * (F.steppe_ij.w == 2u ? DRAWN_GREEN : 1.0);
    float3 soil = lerp(float3(1.22, 1.20, 1.22), float3(1.62, 1.70, 1.95), pan);
    // older, greyer and greener patches of grass, 4 to 35 m
    float patch = octave(du, 14u, 0x3501u, along) + 0.8 * octave(du, 13u, 0x3502u, along) + 0.7 * octave(du, 12u, 0x3503u, along) + 0.6 * octave(du, 11u, 0x3504u, along);
    float3 straw = straw_ratio(green, patch);
    // stands differ in age and vigour over 280 m to 2.2 km: what is left to see from kilometres away
    float3 sage = sage_ratio(green, lc.z, 0.16 * octave(du, 17u, 0x3601u, along) + 0.16 * octave(du, 18u, 0x3602u, along)
        + 0.14 * octave(du, 19u, 0x3603u, along) + 0.10 * octave(du, 20u, 0x3604u, along));

    // projected shares seen along the ray (Boolean canopy, both lattices)
    float cot = sqrt(max(1.0 - g * g, 0.0)) / g;
    float fs = 1.0 - exp(-shr * (0.35 + 0.45 * cot) * 0.50);
    float ft = 1.0 - exp(-grs * (0.10 + 0.17 * cot) * 8.0);
    if (F.steppe_ij.w == 2u)
        return under_plants(p, n0, n, f, known, shr, grs, soil * lerp(0.88, 0.70, pan), straw, sage);
    float3 toward = normalize(-v - up * dot(-v, up) + up * 2.2);

    Lattice la = lattice_of(false), lb = lattice_of(true);

    // shrubs first: they hide the rest
    // steppe_sage: where the sagebrush drawn by `shrubs` ends; march() fades plant by plant
    float ws = known * (1.0 - smooth01(0.28, PLANT_F, f)) * step(F.steppe_sage.x, dist);
    fs *= smooth01(F.steppe_sage.x, F.steppe_sage.y, dist);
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

    // bunchgrass over soil (straw hue: seven measured cured grasses, measured-optics.md)
    SteppeOut o;
    o.ratio = lerp(soil * 0.8, straw * 0.98, ft);
    o.n = normalize(lerp(n0, toward, 0.6 * ft));
    o.plant = ft;
    o.solid = hs.hit * ws;
    float3 seen = p + up * 0.02; // the point the sun has to reach
    if (wt > 0.0 && !(hs.hit > 0.5 && ws >= 1.0)) // not where a shrub hides it
    {
        float st = min(TUFT_H / g, 0.96 * dist);
        float3 a = p - v * st;
        SteppeHit h;
        h.hit = 0.0;
        h.t = 0.0;
        float from = 0.0;
        for (uint i = 0u; i < 4u && (i == 0u || (h.hit < 0.5 && h.t < 0.0)); i++)
        {
            from -= h.t;
            h = march(la, a + v * from, v, st - from, up, false, false, fm, 8u, 16u);
            h = nearest(h, march(lb, a + v * from, v, reach(h, st - from), up, true, false, fm, 10u, 20u));
        }
        h.t += h.t < 0.0 ? 0.0 : from;
        float3 r = soil;
        float3 nn = n0;
        if (h.hit > 0.5)
        {
            seen = a + v * h.t;
            float4 q = leaf_noise(upright(seen, up), fm * length(seen)); // upright leaves
            // cured, weathered grey-brown and still green tussocks side by side
            float3 kind = lerp(float3(0.62, 0.70, 0.80), float3(1.08, 1.06, 1.0), smoothstep(0.10, 0.45, h.tone));
            kind = lerp(kind, float3(0.70, 0.98, 0.72), smoothstep(0.80, 0.95, h.tone) * (0.5 + 0.5 * green));
            r = straw * kind * lerp(0.50, 1.20, h.rise) * max(1.0 + 0.48 * q.x, 0.3);
            nn = normalize(h.nrm + 0.6 * up + 0.22 * q.yzw);
        }
        else if (h.t < 0.0)
        {
            // more tussocks than steps: the mean of what stands there
            r = o.ratio;
            nn = o.n;
        }
        else
            r = soil * (1.0 - 0.5 * march(la, seen, l, 2.5, up, false, false, 0.0, 8u, 5u).hit);
        o.ratio = lerp(o.ratio, r, wt);
        o.n = normalize(lerp(o.n, nn, wt));
        o.plant = lerp(o.plant, h.hit, wt);
        o.solid = max(o.solid, h.hit * wt);
    }

    float3 mean_r = lerp(o.ratio, sage * 1.02, fs);
    float3 mean_n = normalize(lerp(o.n, toward, 0.7 * fs));
    // Past the plants drawn one by one, the mean has to darken towards the sun as they do. Between
    // two measurements: the drawn plants (audit-terrain) gave 0.6 of it with the sun ahead and 1.2
    // behind, a traced canopy (scout-farfield) 0.5 ahead, 0.6 beside and 0.8 behind.
    float3 vh = v - up * dot(v, up), lh = l - up * dot(l, up);
    mean_r *= 1.0 - 0.25 * dot(vh, vh) - 0.25 * dot(vh, lh);
    if (ws > 0.0)
    {
        float3 r = o.ratio;
        float3 nn = o.n;
        float pl = o.plant;
        if (hs.hit > 0.5)
        {
            float3 x = p - v * (sm - hs.t);
            float4 q = leaf_noise(sprig(x, up), fm * length(x));
            float lit = smoothstep(-0.35, 0.75, dot(hs.nrm, l)); // the far side shades itself through its leaves
            float3 kind = lerp(float3(0.82, 0.87, 0.84), float3(1.10, 1.10, 1.02), hs.tone);
            r = sage * kind * lerp(0.48, 1.26, smoothstep(0.0, 0.85, hs.rise)) * lerp(0.64, 1.18, lit)
                * max(1.0 + (0.58 + (q.x < 0.0 ? 0.6 * (1.0 - hs.rise) * (1.0 - lit) : 0.0)) * q.x, 0.15); // hollows low on the shaded side
            // leaves seen against the sky are not turned away from the sun: else a blue rim
            float rim = 1.0 - smoothstep(0.1, 0.5, -dot(hs.nrm, v));
            // the underside is lit by the ground, not black: no leaf faces below the horizon
            nn = normalize(hs.nrm - up * min(dot(hs.nrm, up), 0.0) + (0.45 + 0.6 * rim) * up + 0.26 * q.yzw);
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
            float shade = march(la, seen, l, 5.0, up, false, true, 0.0, 10u, 4u).hit;
            if (shade < 0.5)
                shade = march(lb, seen, l, 5.0, up, true, true, 0.0, 12u, 5u).hit;
            r *= 1.0 - 0.66 * shade;
        }
        mean_r = lerp(mean_r, r, ws);
        mean_n = normalize(lerp(mean_n, nn, ws));
        o.plant = lerp(lerp(o.plant, 1.0, fs), pl, ws);
    }
    o.ratio = mean_r;
    o.n = mean_n;
    return o;
}
