// The mapped trees traced as spires (ADR 0090; CPU side: src/map.rs). A pixel's view ray (and
// from what it hits, the sun ray) walks the planet-fixed tree cells over the ground, skipping
// blocks whose tallest top stays under the ray, and meets each tree as a tiered cone at the
// tree's own base height, so a tree is one object for every pixel that sees it.
// Included by stand.slang after its bindings. No `continue` or `break` in loops.

static const int MAP_N = 2560;    // src/map.rs MAP_N, BLOCK
static const int MAP_BLOCK = 4;
static const float MAX_REACH_M = 130.0; // farthest a tree is looked for along a ray (m)
// near.rs `outline`: exponents of z and 1 - z, and 1 / the curve's maximum, by species (4 snag)
static const float3 OUTLINE[5] = { float3(0.2405, 0.558, 1.6300), float3(0.137, 0.745, 1.4635), float3(0.137, 0.745, 1.4635), float3(0.137, 0.745, 1.4635), float3(0.0, 0.7, 1.0) };
static const float TIP_SLOPE = 0.4; // near.rs
// near.rs ConiferSpecies::base, by species and variant
static const float4 CROWN_BASE[5] = { float4(0.42, 0.20, 0.08, 0.03), float4(0.30, 0.10, 0.04, 0.02), float4(0.30, 0.15, 0.06, 0.02), float4(0.26, 0.10, 0.04, 0.02), float4(0.26, 0.17, 0.11, 0.05) };
static const float SNAG_TOP[4] = { 0.95, 0.74, 0.86, 0.6 }; // near.rs

struct MapPoint
{
    float2 cell; // window cell coordinates
    float h;     // ellipsoidal height (m)
    float3 enu;  // camera-relative east, north, up (m)
    float2 je;   // d cell / d east
    float2 jn;   // d cell / d north
};

// p: camera-relative ECEF.
MapPoint map_point(float3 p)
{
    MapPoint o;
    o.enu = float3(dot(p, F.map_e.xyz), dot(p, F.map_n.xyz), dot(p, F.map_u.xyz));
    float3 q = o.enu + F.map_o.xyz;
    o.h = q.z + dot(q.xy, q.xy) * (0.5 / 6371000.0) + F.map_e.w;
    float2 x = q.xy * (1.0 - q.z / 6371000.0);
    float2 ee = float2(F.map_i0.w, F.map_j0.w), en = float2(F.map_i1.x, F.map_j1.x), nn = float2(F.map_i1.y, F.map_j1.y);
    float2 c1 = float2(F.map_i0.y, F.map_j0.y), c2 = float2(F.map_i0.z, F.map_j0.z);
    o.cell = float2(F.map_i0.x, F.map_j0.x) + c1 * x.x + c2 * x.y + ee * (x.x * x.x) + en * (x.x * x.y) + nn * (x.y * x.y);
    o.je = c1 + 2.0 * ee * x.x + en * x.y;
    o.jn = c2 + en * x.x + 2.0 * nn * x.y;
    return o;
}

float block_top(int2 b)
{
    int nb = MAP_N / MAP_BLOCK;
    if (any(b < int2(0, 0)) || any(b >= int2(nb, nb)))
        return -1e9;
    return asfloat(tree_map[uint(MAP_N * MAP_N + b.y * nb + b.x)].x);
}

uint2 tree_word(int2 c)
{
    if (any(c < int2(0, 0)) || any(c >= int2(MAP_N, MAP_N)))
        return uint2(0u, 0u);
    return tree_map[uint(c.y * MAP_N + c.x)];
}

// Share of the trees' shadows at p (camera-relative ECEF) that trees_broadleaf's sun map holds:
// the weight app.slang's direct_visibility reads it with. The map is a square across the sun ray,
// so toward the sun and away from it, it reaches 256 m / sin(sun height). Twin: tests/shade_once.rs.
float sun_map_share(float3 p, float3 l)
{
    if (F.hand.w < 0.5 || abs(dot(p, l)) > 512.0)
        return 0.0;
    float3 r = normalize(cross(l, abs(l.z) < 0.95 ? float3(0.0, 0.0, 1.0) : float3(0.0, 1.0, 0.0)));
    return 1.0 - smoothstep(0.84, 0.998, max(abs(dot(p, r)), abs(dot(p, cross(l, r)))) / 256.0);
}

// Whether the near instances draw this tree, its foot d metres from the camera (ADR 0026
// decision 3; trees-broadleaf's `fade_u`).
bool near_draws(uint2 w, float d)
{
    float t = saturate((d - F.hand.x) / (F.hand.y - F.hand.x));
    return F.hand.z > 0.5 && (float((w.y >> 16u) & 255u) + 0.5) / 256.0 < t * t * (3.0 - 2.0 * t);
}

struct SpireHit
{
    float hit;
    float s;      // horizontal distance along the ray (m)
    float t;      // height on the tree over its height
    float3 n;     // east, north, up
    float inside; // 0 at a tier's shaded underside, 1 at its lit edge
    uint2 w;
};

// From point m (raised by lift) along the unit direction d (east, north, up). view 1: the hit
// nearest the ray's far end (the camera's side); 0: any hit (a shadow), leaving tree `self` and
// `in_map` (0 to 1) of the trees that near instances draw: their shadows are in the sun map.
SpireHit spire_trace(MapPoint m, float lift, float3 d, bool view, float foot, uint2 self, float in_map = 0.0)
{
    SpireHit r;
    r.hit = 0.0;
    r.s = -1e9;
    r.t = 0.0;
    r.n = float3(0.0, 0.0, 1.0);
    r.inside = 1.0;
    r.w = uint2(0u, 0u);
    float dh = max(length(d.xy), 0.04);
    float2 e = length(d.xy) > 1e-4 ? d.xy / length(d.xy) : float2(1.0, 0.0);
    float g = d.z / dh;
    float h0 = m.h + lift;
    float smax = min(MAX_REACH_M, g > 0.0 ? 240.0 / g : MAX_REACH_M);
    float2 dc = m.je * e.x + m.jn * e.y; // cells per metre
    float det = m.je.x * m.jn.y - m.jn.x * m.je.y;
    bool swap = abs(dc.y) > abs(dc.x);
    float2 L = swap ? m.cell.yx : m.cell;
    float2 D = swap ? dc.yx : dc;
    int k0 = int(floor(L.x - sign(D.x) * 1.0));
    int k1 = int(floor(L.x + D.x * smax + sign(D.x) * 1.0));
    int k = view ? k1 : k0;
    int kend = view ? k0 : k1;
    int st = kend >= k ? 1 : -1;
    int left = abs(kend - k) + 1;
    int okb = -1000000; // block column known to hold tops above the ray
    bool done = false;
    for (int it = 0; it < 72 && left > 0 && !done; it++)
    {
        int kb = k >> 2;
        int last = st > 0 ? min(kb * 4 + 3, kend) : max(kb * 4, kend);
        bool skip = false;
        if (kb != okb)
        {
            float sa = (float(k) + 0.5 - L.x) / D.x, sb = (float(last) + 0.5 - L.x) / D.x;
            float ma = L.y + D.y * sa, mb = L.y + D.y * sb;
            int r0 = int(floor(min(ma, mb) - 1.0)) >> 2, r1 = int(floor(max(ma, mb) + 1.0)) >> 2;
            float top = -1e9;
            for (int q = 0; q < 3; q++)
                if (r0 + q <= r1)
                    top = max(top, block_top(swap ? int2(r0 + q, kb) : int2(kb, r0 + q)));
            float low = h0 + min(g * sa, g * sb) - 4.0 * abs(g);
            skip = top < low;
            okb = kb;
        }
        if (skip)
        {
            left -= abs(last - k) + 1;
            k = last + st;
        }
        else
        {
            float sm = (float(k) + 0.5 - L.x) / D.x;
            int c0 = int(floor(L.y + D.y * sm - 1.0));
            for (int q = 0; q < 3; q++)
            {
                int2 c = swap ? int2(c0 + q, k) : int2(k, c0 + q);
                uint2 w = tree_word(c);
                if (w.x != 0u && !(w.x == self.x && w.y == self.y))
                {
                    float zb = float(w.x & 65535u) * 0.1 - 500.0;
                    float H = float((w.x >> 16u) & 255u) * 0.125, R = float(w.x >> 24u) * 0.02;
                    float2 o = float2(c) + (float2(float(w.y & 255u), float((w.y >> 8u) & 255u)) + 0.5) / 256.0 - m.cell;
                    float2 x = float2(m.jn.y * o.x - m.jn.x * o.y, -m.je.y * o.x + m.je.x * o.y) / det; // metres east, north
                    float a = dot(x, e), b = e.x * x.y - e.y * x.x;
                    // crown R at its widest, a point at the top
                    uint form = (w.y >> 24u) & 3u;
                    uint kind = min(w.y >> 29u, 4u);
                    float cb = CROWN_BASE[kind][form];
                    float Z = zb + H - h0 - a * g; // top over the ray at the axis
                    float down1 = saturate(Z / (H * (1.0 - cb)));
                    // the cone that has the crown's outline at this height
                    float zc = max(1.0 - down1, 0.02);
                    float3 ol = OUTLINE[kind];
                    float kk = min(R * pow(zc, ol.x) * pow(down1, ol.y) * ol.z / max(Z, 0.05), TIP_SLOPE);
                    float ra = kk * Z;             // crown radius where the ray passes the axis
                    if (Z > 0.0 && abs(b) < ra && Z < H * 1.6 + abs(g) * R)
                    {
                        bool drawn = true;
                        if (view || (float(w.y & 255u) + 0.5) / 256.0 < in_map)
                            drawn = !near_draws(w, length(m.enu + float3(x, zb - m.h)));
                        // Boughs: each narrow above and wide at its drooping tip, uneven in
                        // length, the two sides out of step, some missing.
                        float res = 1.0 - smoothstep(0.35, 1.1, foot);
                        float gap = clamp(0.075 * H, 0.45, 1.3);
                        float down = Z / gap + float((w.y >> (b > 0.0 ? 2u : 9u)) & 31u) / 32.0;
                        float tier = frac(down);
                        uint3 hs = pcg3d(uint3(w.y, uint(int(floor(down)) + 64), b > 0.0 ? 1u : 0u));
                        float len = float(hs.x >> 8u) / 16777216.0;
                        float ragged = (0.50 + 0.50 * tier) * (0.45 + 0.80 * sqrt(len));
                        float rs = ra * lerp(0.84, ragged, res);
                        bool dead = kind == 4u;
                        if (dead)
                            rs = min(ra, 0.012 * Z + 0.10 + (hs.y > 0xb0000000u ? 0.6 * ra : 0.0) * res);
                        if (drawn && abs(b) < rs)
                        {
                            // the side of the cone toward the ray's origin or end
                            float A = 1.0 - kk * kk * g * g;
                            float B = kk * kk * Z * g;
                            float C = b * b - ra * ra;
                            float disc = max(B * B - A * C, 0.0);
                            float u = A > 0.05 ? ((view ? 1.0 : -1.0) * sqrt(disc) - B) / A : 0.0;
                            float s = a + u;
                            float zh = h0 + s * g;
                            float t = (zh - zb) / H;
                            if (s > 0.0 && t < (dead ? SNAG_TOP[form] : 1.0) && t > (dead ? 0.0 : cb) && (r.hit < 0.5 || s > r.s))
                            {
                                float2 rad = e * u - x + e * a; // from the axis to the hit
                                float rl = max(length(rad), 1e-3);
                                r.hit = 1.0;
                                r.s = s;
                                r.t = t;
                                r.n = float3(rad / rl, kk);
                                // Boughs over the crown's face, eleven around, each at its own
                                // height, spacing and depth.
                                float az = atan2(rad.y, rad.x) * (5.5 / PI) + 5.5;
                                float bin = floor(az);
                                uint3 hb = pcg3d(uint3(w.y, uint(int(bin) + 8), 3u));
                                float fall = (1.0 - t) * H / (gap * (0.7 + 0.8 * float(hb.y >> 8u) / 16777216.0))
                                           + float(hb.x >> 8u) / 16777216.0 + 0.7 * abs(frac(az) - 0.5);
                                float deep = float(pcg3d(uint3(w.y, uint(int(floor(fall)) + 64), uint(int(bin) + 16))).x >> 8u) / 16777216.0;
                                float side = (frac(az) - 0.5) * 1.6;
                                r.inside = lerp(0.6, lerp(0.6, frac(fall), 0.25 + 0.75 * deep), res);
                                r.n.xy += res * side * float2(-r.n.y, r.n.x);
                                r.w = w;
                            }
                        }
                    }
                }
            }
            done = r.hit > 0.5;
            left -= 1;
            k += st;
        }
    }
    return r;
}

// Sky a point sees past the trees within about 7 m that stand higher than it, but for `self`.
float sky_open(MapPoint m, uint2 self)
{
    int2 c = int2(floor(m.cell));
    float det = m.je.x * m.jn.y - m.jn.x * m.je.y;
    float sum = 0.0;
    for (int q = 0; q < 9; q++)
    {
        int2 cc = c + int2(q % 3 - 1, q / 3 - 1);
        uint2 w = tree_word(cc);
        if (w.x != 0u && !(w.x == self.x && w.y == self.y))
        {
            float2 o = float2(cc) + (float2(float(w.y & 255u), float((w.y >> 8u) & 255u)) + 0.5) / 256.0 - m.cell;
            float2 x = float2(m.jn.y * o.x - m.jn.x * o.y, -m.je.y * o.x + m.je.x * o.y) / det;
            float R = float(w.x >> 24u) * 0.02;
            float rise = float(w.x & 65535u) * 0.1 - 500.0 + float((w.x >> 16u) & 255u) * 0.125 - m.h;
            sum += R / (R + 0.6 * length(x)) * smoothstep(7.0, 3.0, length(x)) * smoothstep(0.0, 6.0, rise);
        }
    }
    return exp(-0.8 * sum);
}

// The near-drawn tree whose crown a point stands in or nearest to (0: none), so that it does not
// shade itself: shoots.slang has the crown's own shade.
uint2 tree_at(MapPoint m)
{
    int2 c = int2(floor(m.cell));
    float det = m.je.x * m.jn.y - m.jn.x * m.je.y;
    float best = 1.6; // boughs reach past the outline, stems lean
    uint2 self = uint2(0u, 0u);
    for (int q = 0; q < 9; q++)
    {
        int2 cc = c + int2(q % 3 - 1, q / 3 - 1);
        uint2 w = tree_word(cc);
        if (w.x != 0u)
        {
            float2 o = float2(cc) + (float2(float(w.y & 255u), float((w.y >> 8u) & 255u)) + 0.5) / 256.0 - m.cell;
            float2 x = float2(m.jn.y * o.x - m.jn.x * o.y, -m.je.y * o.x + m.je.x * o.y) / det;
            float zb = float(w.x & 65535u) * 0.1 - 500.0;
            float H = float((w.x >> 16u) & 255u) * 0.125, R = float(w.x >> 24u) * 0.02;
            float cb = CROWN_BASE[min(w.y >> 29u, 4u)][(w.y >> 24u) & 3u];
            float down = (zb + H - m.h) / (H * (1.0 - cb)); // 0 at the top, 1 at the crown's base
            float3 ol = OUTLINE[min(w.y >> 29u, 4u)];
            float ra = R * pow(clamp(1.0 - down, 0.02, 1.0), ol.x) * pow(clamp(down, 0.02, 1.0), ol.y) * ol.z;
            float far = length(x) / max(ra, 0.35);
            if (far < best && down > -0.05 && m.h > zb - 1.5 && near_draws(w, length(m.enu + float3(x, zb - m.h))))
            {
                best = far;
                self = w;
            }
        }
    }
    return self;
}
