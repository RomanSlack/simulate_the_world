// Ground between the grasses under aspens and along mountain streams (profile 4): leaf mould,
// last year's flattened leaves, and a low herb layer that has closed over much of it by June.
// Cover fractions are estimates by eye. Resolved leaf litter belongs to the ground-litter layer,
// standing forbs to flowers. Same planet-fixed lattice as steppe_floor.slang.

// One layer of flat oval leaves, about one per cell of the lattice. `fu`: footprint in units.
void ff_leaves(float2 u, uint2 origin, uint shift, uint salt, float chance, float fu, float3 lo, float3 hi, float tilt, inout SteppeFloor s)
{
    float size = float(1u << shift);
    float keep = 1.0 - smoothstep(.22, .6, fu / size);
    float seen = 0.0, top = -1.0;
    float3 rho = .5 * (lo + hi);
    float2 slope = float2(0.0);
    if (keep > 0.0)
    {
        float2 f;
        uint2 c = sf_cell(u, origin, shift, f);
        [unroll] for (int k = 0; k < 9; ++k)
        {
            int2 o = int2(k % 3 - 1, k / 3 - 1);
            uint4 h = hash4(c.x + uint(o.x), c.y + uint(o.y), salt, 0xf100u);
            uint4 g = hash4(h.x, h.y, h.z, h.w);
            float2 d = f - float2(o) - float2(hashf(h.x), hashf(h.y));
            float a = 6.2831853 * hashf(h.z), r = .36 + .34 * hashf(g.x);
            float2 ax = float2(cos(a), sin(a));
            float along = dot(d, ax), across = dot(d, float2(-ax.y, ax.x));
            float cover = saturate((r - length(float2(along, across * 1.45))) * size / max(fu, .5) + .5) * (hashf(h.w) < chance ? 1.0 : 0.0);
            float over = hashf(g.y);
            if (cover > .02 && over > top)
            {
                top = over;
                seen = max(seen, cover);
                // The midrib is a pale fold; the two halves lean apart.
                float rib = 1.0 - smoothstep(.0, .05 + fu / size, abs(across));
#if FLOOR_MEAN
                rib *= .05 / (.05 + fu / size); // widened to the footprint, so paler
#endif
                rho = lerp(lo, hi, hashf(g.z)) * (1.0 + .25 * rib);
                slope = tilt * (ax * (hashf(g.w) - .5) + float2(-ax.y, ax.x) * (across > 0.0 ? -.45 : .45));
            }
        }
    }
    float mean_cover = 1.0 - exp(-.62 * chance);
    float cover = lerp(mean_cover, seen, keep);
    s.rho = lerp(s.rho, lerp(.5 * (lo + hi), rho, keep), cover);
    s.slope = lerp(s.slope, slope, seen * keep);
#if FLOOR_MEAN
    s.open = lerp(s.open * .65, 1.0, cover); // the gaps between leaves stay as dark once they are too small to see
#else
    s.open = lerp(s.open * (1.0 - .35 * keep), 1.0, cover);
#endif
}

SteppeFloor forest_floor(float2 u, uint2 origin, float fu)
{
    SteppeFloor s;
    float2 g0, g1, g2;
    float wide = sf_noise(u, origin, 9u, 61u, g0), patch = sf_noise(u, origin, 7u, 62u, g1), crumb = sf_noise(u, origin, 3u, 63u, g2);
    float k3 = 1.0 - smoothstep(2.0, 5.0, fu);
    s.open = 1.0;
    s.rho = float3(.060, .045, .031) * (1.0 + .15 * patch + .35 * k3 * crumb);
    s.slope = .10 * g1 + k3 * .5 * g2;
    ff_leaves(u, origin, 4u, 71u, .75, fu, float3(.075, .054, .036), float3(.165, .120, .078), .35, s);
    float herbs = saturate(.62 + .75 * wide + .35 * patch);
    ff_leaves(u, origin, 5u, 72u, .85 * herbs, fu, float3(.050, .082, .026), float3(.098, .142, .048), .9, s);
    ff_leaves(u, origin, 4u, 73u, .80 * herbs, fu, float3(.058, .098, .030), float3(.105, .160, .054), .9, s);
#if FLOOR_MEAN
    // The leaves on top are both the palest and the best lit: the mean of the product is more than
    // the product of the means (measured, tools/bands/chain.sh).
    s.rho *= 1.0 + .12 * smoothstep(3.0, 10.0, fu);
#endif
    return s;
}
