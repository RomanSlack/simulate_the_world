// Aspens of the tree map (proposed ADR 0189): a grove past its drawn stems is one canopy of
// real crowns over an open trunk zone. Stems, heights and radii come from
// trees-broadleaf's groves.rs; here a crown is a cluster of leaf masses that the ray meets, and a
// trunk covers its own width of the pixel. Included by spires.slang inside its declarations.
// No `continue` or `break` in loops.

static const float ASPEN_TRUNK = 0.00725;  // trunk radius over height (dbh 0.0145 h, FIA)
static const int ASPEN_MASSES = 11;
static const float ASPEN_SHADE = 0.74;     // sun one crown takes: leaf area 3, G 0.5, clumped (0.9)
static float g_leaf_keep = 1.0;            // leaves on the trees, by date

float unit24(uint h) { return float(h >> 8u) / 16777216.0; }

float aspen_base(uint2 w)
{
    return (w.y >> 29u) == 7u ? 0.36 : 0.50 + 0.055 * float((w.y >> 24u) & 3u);
}

// a, b: the stem along and beside the ray (m); e: the ray's ground direction; x: the stem (east, north).
void aspen_hit(inout SpireHit r, uint2 w, int2 c, float zb, float H, float R, float a, float b, float2 e, float g, float h0, MapPoint m, float2 x, bool view, float foot)
{
    // Neighbours take a crown's room unevenly: no two of one width.
    R *= 0.70 + 0.42 * unit24(pcg3d(uint3(w.y, 7u, 3u)).x);
    float hs = h0 + a * g; // the ray's height beside the stem
    if (abs(b) < 1.35 * R + foot && hs > zb - 1.4 * R * abs(g) - 1.0 && hs < zb + H + 1.4 * R * abs(g) + 1.0)
    {
        bool drawn = true;
        if (view)
        {
            // the near stems draw this one (trees-broadleaf pass.rs, groves::HAND_M)
            float td = saturate((length(m.enu + float3(x, zb - m.h)) - F.map_tau.w) / (F.map_rho.w - F.map_tau.w));
            drawn = (float((w.y >> 16u) & 255u) + 0.5) / 256.0 >= td * td * (3.0 - 2.0 * td);
        }
        bool dead = (w.y >> 29u) == 6u;
        float cb = aspen_base(w);
        float t0 = (hs - zb) / H;
        if (drawn && view && a > 0.0 && t0 > 0.0 && t0 < (dead ? 0.9 : cb + 0.15))
        {
            // The trunk's share of the pixel.
            float rt = ASPEN_TRUNK * H * (1.0 - 0.6 * t0);
            float hw = 0.5 * foot;
            float cov = saturate((min(b + hw, rt) - max(b - hw, -rt)) / foot);
            if (cov > 0.0)
            {
                if (r.stem <= 0.0)
                {
                    r.stem_s = a;
                    r.stem_b = clamp(b / rt, -1.0, 1.0);
                    r.stem_w = w;
                }
                r.stem = 1.0 - (1.0 - r.stem) * (1.0 - cov);
            }
        }
        if (drawn && !dead)
        {
            // Crown space: heights scaled so that the crown is a ball of radius R.
            float hh = 0.5 * H * (1.0 - cb);
            float kz = R / hh;
            float3 O = float3(0.0, -b, (hs - (zb + H - hh)) * kz); // at the axis: along, beside, up
            float3 D = float3(1.0, 0.0, g * kz);
            float A = dot(D, D), B0 = dot(D, O);
            float out2 = 1.45 * R * R;
            if (B0 * B0 - A * (dot(O, O) - out2) > 0.0)
            {
                // One ball where a mass is under a pixel, and for shadows.
                float res = view ? 1.0 - smoothstep(0.7, 1.8, foot) : 0.0;
                int masses = res > 0.0 ? ASPEN_MASSES : 1;
                float sgn = view ? 1.0 : -1.0;
                float best = -1e9;
                float3 bn = float3(0.0, 0.0, 1.0);
                float3 bp = float3(0.0, 0.0, 0.0);
                float turn = 6.2831853 * float(w.y & 255u) / 255.0;
                for (int q = 0; q < masses; q++)
                {
                    uint3 hq = pcg3d(uint3(w.y, uint(q), 11u));
                    float z = 0.88 - 1.70 * (float(q) + 0.8 * unit24(hq.x) - 0.4) / float(ASPEN_MASSES - 1);
                    float cr = sqrt(max(1.0 - z * z, 0.0)) * (0.35 + 0.55 * unit24(hq.y));
                    float az = turn + 2.399963 * float(q) + 0.8 * unit24(hq.z);
                    float2 w2 = cr * float2(cos(az), sin(az));
                    float3 C = R * float3(dot(w2, e), e.x * w2.y - e.y * w2.x, 0.84 * z);
                    // fused into one ball where a mass is under a pixel
                    C *= res;
                    float rq = R * lerp(0.92, 0.30 + 0.22 * unit24(hq.x << 7u), res);
                    float3 oc = O - C;
                    float B = dot(D, oc), disc = B * B - A * (dot(oc, oc) - rq * rq);
                    if (disc > 0.0)
                    {
                        float u = (-B + sgn * sqrt(disc)) / A;
                        if (sgn * u > sgn * best || best < -1e8)
                        {
                            best = u;
                            bp = O + D * u;
                            bn = (oc + D * u) / rq;
                        }
                    }
                }
                float s = a + best;
                if (best > -1e8 && s > 0.0)
                {
                    // Gaps between the twigs, fixed in the crown; they fill the pixel's mean when small.
                    float2 east = e * bp.x + float2(-e.y, e.x) * bp.y;
                    int3 vox = int3(floor(float3(east, bp.z / kz) / 0.32)) + 512;
                    float gap = unit24(pcg3d(uint3(w.y ^ uint(vox.z), uint(vox.x), uint(vox.y))).x);
                    float fine = 1.0 - smoothstep(0.25, 0.6, foot);
                    float hole = lerp(0.0, 0.22, fine) + 0.6 * (1.0 - g_leaf_keep);
                    bool open = gap < hole;
                    if (!open && (r.hit < 0.05 || (view ? s > r.s : false)))
                    {
                        r.hit = view ? 1.0 : ASPEN_SHADE;
                        r.s = s;
                        r.t = saturate((h0 + s * g - zb) / H);
                        float3 nb = normalize(lerp(bp / R, bn, 0.65));
                        r.n = float3(e * nb.x + float2(-e.y, e.x) * nb.y, nb.z);
                        r.inside = saturate(length(bp) / R);
                        r.w = w;
                        r.c = c;
                    }
                }
            }
        }
    }
}

// Light one aspen of the map sends to the eye. c.c is its cell; doy the day of the year.
// Clone, season and colour are those of its near form (ecology's clones and season).
struct AspenLeaf
{
    float3 rho;
    float3 tau;
};

AspenLeaf aspen_leaf(uint face, SpireHit c, float doy)
{
    AspenLeaf o;
    uint2 at = uint2(int2(int(F.map_n.w), int(F.map_u.w)) + c.c) * 2048u + uint2(c.w.y & 255u, (c.w.y >> 8u) & 255u) * 8u;
    uint2 cl = clone_at(face, at.x, at.y);
    float each = float((c.w.y >> 26u) & 7u) / 7.0 - 0.5;
    Season s = leaf_season(cl.x, doy + 12.0 * each, 0u);
    // Mature leaf, both faces (species.rs), in a crown seen from outside.
    float3 rho = float3(0.050, 0.070, 0.029), tau = float3(0.030, 0.042, 0.003);
    float3 young = lerp(float3(1.0, 1.0, 1.0), float3(1.12, 1.20, 0.95), s.fresh);
    rho = lerp(rho * young, 0.45 * s.refl, s.turned);
    tau = lerp(tau * young, 0.45 * s.trans, s.turned);
    // Light and dark clones, light and dark stems.
    float light = float((cl.x >> 24u) & 255u) / 255.0;
    float3 tone = (0.68 + 0.56 * light) * (1.0 + 0.36 * each) * lerp(float3(0.92, 1.0, 1.12), float3(1.10, 1.0, 0.85), float((cl.x >> 16u) & 255u) / 255.0);
    // Bare crowns: grey twigs.
    o.rho = lerp(float3(0.20, 0.185, 0.15), rho * tone, smoothstep(0.0, 0.25, s.keep));
    o.tau = tau * tone * s.keep;
    return o;
}

// Shade on a grove's floor. The map keeps the tallest stem of a cell; the smaller ones between
// (groves.rs `cells`) and the brush below them close the floor to the sun.
float aspen_floor(MapPoint m)
{
    int2 c = int2(floor(m.cell));
    float n = 0.0;
    for (int q = 0; q < 9; q++)
    {
        int2 cc = c + int2(q % 3 - 1, q / 3 - 1);
        uint2 w = tree_word(cc);
        uint kind = w.y >> 29u;
        // fading with the distance, up to one cell: no cell edges
        float2 o = float2(cc) + (float2(float(w.y & 255u), float((w.y >> 8u) & 255u)) + 0.5) / 256.0 - m.cell;
        float k = saturate(1.0 - dot(o, o));
        n += kind == 5u || kind == 7u ? k * k : 0.0;
    }
    return 0.72 * smoothstep(0.0, 0.9, n) * smoothstep(0.0, 0.6, g_leaf_keep);
}
