// Outlines of leaves near the eye, cut into the enlarged kite of leaves.slang. Drawings from
// botanical descriptions, by eye: aspen round with a short point and fine teeth, maple five blunt
// lobes, oak rounded side lobes, the rest pointed ovals with fine teeth. Leaf area stays the kite's.

static const float OUTLINE_GROW = 1.42; // the kite that holds an ellipse of its own axes

// Share of the cut outline at a distance (m): leaves under about 10 pixels keep the plain kite.
float outline_share(float distance_m) { return 1.0 - smoothstep(7.0, 10.0, distance_m); }

float lobe(float2 p, float2 from, float2 to)
{
    float2 d = to - from;
    float s = saturate(dot(p - from, d) / dot(d, d));
    float teeth = 0.022 * abs(frac(s * 2.6 + 0.35) * 2.0 - 1.0);
    return lerp(0.155, 0.045, s) + teeth - length(p - from - s * d);
}

// Signed margin inside the outline in blade lengths, for blade.x across (1 at the kite's rim),
// blade.y along (0 stalk, 1 tip). `half_w`, `at`: the kite's half width and widest point.
float leaf_margin(uint species, float2 blade, float half_w, float at)
{
    float2 p = float2(abs(blade.x) * half_w, blade.y);
    float m;
    if (species == SP_ASPEN)
    {
        float2 q = p - float2(0.0, at);
        float a = atan2(q.x, q.y); // 0 at the tip
        m = 0.395 + 0.10 * exp(-a * a / 0.045) + 0.008 * cos(a * 30.0) - length(q);
    }
    else if (species == SP_MAPLE)
    {
        m = max(0.20 - length(p - float2(0.0, 0.40)), lobe(p, float2(0.0, 0.36), float2(0.0, 1.0)));
        m = max(m, max(lobe(p, float2(0.0, 0.34), float2(0.45, 0.68)), lobe(p, float2(0.0, 0.32), float2(0.33, 0.26))));
    }
    else
    {
        float u = p.y > at ? (p.y - at) / (1.0 - at) : (at - p.y) / at;
        float edge = species == 4u ? 1.0 + 0.30 * cos(p.y * 25.0) : 1.0 + 0.07 * frac(p.y * 17.0);
        m = 0.74 * half_w * max(1.0 - u * u, 0.0) * edge - p.x - (u > 1.0 ? u - 1.0 : 0.0);
    }
    // The stalk, as far as the kite reaches.
    return max(m, p.y < at ? 0.014 - p.x : -1.0);
}

// Side veins: darker furrows leaving the midrib toward the rim, as a factor on both optics.
float leaf_veins(uint species, float2 blade, float half_w)
{
    float x = abs(blade.x) * half_w;
    float v = species == SP_MAPLE ? 0.5 : abs(frac((blade.y - 0.75 * x) * 7.0) - 0.5) * 2.0;
    return 1.0 + 0.10 * smoothstep(0.80, 0.97, v) - 0.05 * (1.0 - v);
}
