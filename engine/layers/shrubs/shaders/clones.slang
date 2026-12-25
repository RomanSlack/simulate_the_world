// Oak and maple brush as clones (ADR 0167). CPU twin: src/clones.rs, function for function.
//
// The canopy top is a height over the ground, H(q), defined at every point q of space and read
// where the ground cuts it, so it needs no projection and no camera:
//   clones: seeds of a 24 m lattice with additive weights (an Apollonius diagram). The margin m
//           is the distance to the border with the next clone less a lane; a clone is a leafy wall at m = 0
//           that levels out inside (measured edge profile);
//   crowns: seeds of a 2 m lattice. Each reads the margin at a jittered place, so borders fray
//           into single shrubs, and is a cap on a wall, cut by the ground at its own size.
// Where crowns are under a pixel their light comes from a table of the traced split between
// sunlit and shaded crown, sunlit and shaded ground (the four components of Li and Strahler
// 1992, IEEE TGRS 30(2), 276-292), and the domes stay geometry.
//
// No `continue` or `break` in loops (they hung the L40S after naga).

static const int CLONE_CELL = 6144;        // 24 m in 2^-8 m units; src/clones.rs CLONE_CELL
static const float CLONE_RIM_M = 7.0;      // src/clones.rs CLONE_RIM_M: the slow rise inside the border
static const float CLONE_EDGE_M = 0.8;     // src/clones.rs CLONE_EDGE_M: the leafy wall at the border
static const float LUMP_R = 1.4;           // src/clones.rs LUMP_R
static const float LUMP_FILL = 0.42;       // src/clones.rs LUMP_FILL
static const float DOME_K = 0.8;           // src/clones.rs DOME_K
static const float FRAY_M = 3.6;           // src/clones.rs FRAY_M
static const int CLONE_N = 5;

struct Clones
{
    float4 s[CLONE_N]; // seed (m, from p0) and weight (m)
    float4 a[CLONE_N]; // shrink (m), top height (m), brightness, tone (0 maple .. 1 oak)
};

struct Top
{
    float h;     // canopy top over the ground (m)
    float hk;    // top of the crown or dome it belongs to (m)
    float m;     // clone margin (m)
    float3 grad; // slope of the top (per m)
    float lum;   // colour factors
    float tone;
};

int3 floor_div(int3 a, int c)
{
    int3 q = a / c;
    int3 r = a - q * c;
    return q - int3(r.x < 0 ? 1 : 0, r.y < 0 ? 1 : 0, r.z < 0 ? 1 : 0);
}

float unit24(uint x) { return float(x >> 8u) * (1.0 / 16777216.0); }

// Height of a clone from the lidar's cumulative class shares: their quantile function, straight
// inside each class, so it is continuous where the shares change across the slope.
float clone_height(float3 cum, float u)
{
    if (u < cum.x) return lerp(0.7, 2.0, u / max(cum.x, 1e-3));
    if (u < cum.y) return lerp(2.0, 3.0, (u - cum.x) / max(cum.y - cum.x, 1e-3));
    if (u < cum.z) return lerp(3.0, 6.0, (u - cum.y) / max(cum.z - cum.y, 1e-3));
    return lerp(6.0, 7.0, (u - cum.z) / max(1.0 - cum.z, 1e-3));
}

// The clones around p0 + c. grow: the share of the ground they hold, as `clone_grow`.
Clones clones_near(int3 P, float3 sub, float3 c, float grow, float3 cum)
{
    float3 u = sub + c * 256.0;
    float3 uf = floor(u);
    int3 PT = P + int3(uf);
    int3 cc = floor_div(PT, CLONE_CELL);
    float3 off = c - (float3(PT - cc * CLONE_CELL) + (u - uf)) / 256.0;
    float dd[CLONE_N];
    int id[CLONE_N];
    for (int i = 0; i < CLONE_N; i++)
    {
        dd[i] = 1e9;
        id[i] = 0;
    }
    for (int k = 0; k < 27; k++)
    {
        int3 o = int3(k % 3, (k / 3) % 3, k / 9) - int3(1, 1, 1);
        uint3 h = pcg3d(asuint(cc + o) ^ F.crown_seed.yxz);
        float3 q = off + (float3(o) + float3(unit24(h.x), unit24(h.y), unit24(h.z))) * 24.0;
        float d = length(q - c) - 5.0 * float(h.x & 255u) / 255.0;
        int n = k;
        for (int i = 0; i < CLONE_N; i++)
        {
            if (d < dd[i])
            {
                float t = dd[i];
                dd[i] = d;
                d = t;
                int ti = id[i];
                id[i] = n;
                n = ti;
            }
        }
    }
    Clones cl;
    for (int i = 0; i < CLONE_N; i++)
    {
        int k = id[i];
        int3 o = int3(k % 3, (k / 3) % 3, k / 9) - int3(1, 1, 1);
        uint3 h = pcg3d(asuint(cc + o) ^ F.crown_seed.yxz);
        uint3 g = pcg3d(h ^ F.crown_seed.xyz);
        cl.s[i] = float4(off + (float3(o) + float3(unit24(h.x), unit24(h.y), unit24(h.z))) * 24.0, 5.0 * float(h.x & 255u) / 255.0);
        cl.a[i] = float4(0.1 + 0.8 * float(g.y & 255u) / 255.0 + 20.0 * max(unit24(g.x) - grow, 0.0), clone_height(cum, unit24(g.y)), 0.84 + 0.32 * float(g.x & 255u) / 255.0, unit24(g.z));
    }
    return cl;
}

// Margin at q (m), the clone it belongs to and the next one.
float3 clone_margin(in Clones cl, float3 q)
{
    float d1 = 1e9, d2 = 1e9;
    int i1 = 0, i2 = 0;
    for (int i = 0; i < CLONE_N; i++)
    {
        float d = length(q - cl.s[i].xyz) - cl.s[i].w;
        if (d < d1)
        {
            d2 = d1;
            i2 = i1;
            d1 = d;
            i1 = i;
        }
        else if (d < d2)
        {
            d2 = d;
            i2 = i;
        }
    }
    return float3(0.5 * (d2 - d1) - cl.a[i1].x, float(i1), float(i2));
}

float dome_height(float m, float top)
{
    float d = max(m, 0.0); // 7.4 km2 of 1 m canopy height (gambel-oak.md): 0.55 at 0.5 m, 0.74, 0.79, 0.82, 0.89 at 6 m
    return top * (1.0 - 0.45 * exp(-d / CLONE_EDGE_M) - 0.22 * exp(-d / CLONE_RIM_M));
}

// Canopy top at p0 + q. wl: 1 crowns, 0 the clones' domes alone. eye: p0 from the camera; crowns
// that `shrubs.near` draws as leaves are left out (w 1; the sun's rays pass w 0 and meet them all).
Top canopy_top(in Clones cl, int3 P, float3 sub, float3 q, float wl, float4 eye)
{
    float3 m = clone_margin(cl, q);
    int i1 = int(m.y), i2 = int(m.z);
    float hd = dome_height(m.x, cl.a[i1].y);
    float inside = smoothstep(-0.2, 0.8, m.x);
    Top t;
    t.m = m.x;
    t.hk = hd;
    t.lum = cl.a[i1].z;
    t.tone = cl.a[i1].w;
    float3 gm = 0.5 * (normalize(q - cl.s[i2].xyz) - normalize(q - cl.s[i1].xyz)); // slope of m
    t.grad = gm * (m.x > 0.0 ? DOME_K * cl.a[i1].y * (0.45 / CLONE_EDGE_M * exp(-m.x / CLONE_EDGE_M) + 0.22 / CLONE_RIM_M * exp(-m.x / CLONE_RIM_M)) : 0.0);
    float hdome = DOME_K * hd * inside;
    t.h = hdome;
    if (wl > 0.0 && m.x > -4.6) // no crown reads its clone from farther away
    {
        bool leaves = eye.w > 0.5;
        float best = LUMP_FILL * hd * inside * (leaves ? smoothstep(NEAR_FADE_M.y, NEAR_FADE_M.x, length(eye.xyz + q)) : 1.0);
        float3 grad = float3(0.0, 0.0, 0.0);
        float hk1 = hd;
        float lum1 = t.lum * 0.95, tone1 = t.tone;
        float3 u = sub + q * 256.0;
        float3 uf = floor(u);
        int3 PT = P + int3(uf);
        int3 c = (PT - int3(256, 256, 256)) >> 9;
        float3 in_cell = (float3(PT - (c << 9)) + (u - uf)) / 256.0;
        for (int k = 0; k < 8; k++)
        {
            int3 o = int3(k & 1, (k >> 1) & 1, k >> 2);
            uint3 h = pcg3d(asuint(c + o) ^ F.crown_seed.zyx);
            float3 dv = in_cell - (float3(o) + 0.2 + 0.6 * float3(h >> 18u) / 16384.0) * 2.0;
            float r2 = dot(dv, dv);
            if (r2 < LUMP_R * LUMP_R)
            {
                float3 uo = float3((h >> 9u) & 511u) / 511.0;
                float3 uz = float3(h & 511u) / 511.0;
                float3 mk = clone_margin(cl, q - dv + (uo - 0.5) * FRAY_M);
                bool leafy = leaves && float(((h.x >> 9u) ^ h.z) & 511u) / 512.0 < 1.0 - smoothstep(NEAR_FADE_M.y, NEAR_FADE_M.x, length(eye.xyz + q - dv));
                if (mk.x > 0.0 && !leafy)
                {
                    int ik = int(mk.y);
                    float hk = dome_height(mk.x, cl.a[ik].y) * (0.72 + 0.45 * uz.x) * saturate(mk.x / 0.7);
                    float rk = LUMP_R * (0.74 + 0.26 * uz.y) * lerp(0.5, 1.0, saturate(hk / 1.8));
                    float x = 1.0 - r2 / (rk * rk);
                    if (x > 0.0)
                    {
                        float z = hk * (0.42 + 0.58 * sqrt(x));
                        if (z > best)
                        {
                            best = z;
                            hk1 = hk;
                            grad = -dv * (0.58 * hk / (rk * rk * max(sqrt(x), 0.12)));
                            lum1 = cl.a[ik].z * (0.88 + 0.24 * uz.z);
                            tone1 = cl.a[ik].w;
                        }
                    }
                }
            }
        }
        t.h = lerp(hdome, best, wl);
        t.hk = lerp(hd, hk1, wl);
        t.grad = lerp(t.grad, grad, wl);
        t.lum = lerp(t.lum, lum1, wl);
        t.tone = lerp(t.tone, tone1, wl);
    }
    return t;
}

// The ray p0 + x - dt h (h: height over the ground, falling) from `top` down: the height where it
// enters the canopy, or -1 when it reaches the ground.
float canopy_enter(in Clones cl, int3 P, float3 sub, float3 x, float3 dt, float top, float wl, float4 eye)
{
    float run = top * length(dt);
    int n = int(clamp(ceil(run / lerp(2.0, 0.42, wl)), lerp(4.0, 7.0, wl), lerp(10.0, 26.0, wl)));
    float hi = top, lo = -1.0; // above and inside the canopy
    for (int i = 1; i <= n; i++)
    {
        if (lo < 0.0)
        {
            float h = top * (1.0 - (float(i) - 0.25) / float(n));
            if (canopy_top(cl, P, sub, x - dt * h, wl, eye).h > h)
                lo = h;
            else
                hi = h;
        }
    }
    if (lo >= 0.0)
    {
        for (int i = 0; i < 4; i++)
        {
            float h = 0.5 * (lo + hi);
            if (canopy_top(cl, P, sub, x - dt * h, wl, eye).h > h)
                lo = h;
            else
                hi = h;
        }
    }
    return lo;
}

// Share of the sun that reaches the point p0 + x at height h: Beer's law over the length inside
// the canopy. dt: lateral run toward the sun per metre of height; slant: ray length per metre.
float canopy_sun(in Clones cl, int3 P, float3 sub, float3 x, float h, float3 dt, float slant, float top, float wl)
{
    float path = 0.0;
    float a = h + 0.06;
    float span = max(top - a, 0.0);
    for (int i = 0; i < 7; i++)
    {
        // steps grow with the distance: the neighbour crowns matter most
        float f0 = float(i) / 7.0, f1 = float(i + 1) / 7.0;
        float h0 = a + span * f0 * f0, h1 = a + span * f1 * f1;
        float hm = 0.5 * (h0 + h1);
        float over = canopy_top(cl, P, sub, x + dt * (hm - h), wl, float4(0.0, 0.0, 0.0, 0.0)).h - hm;
        path += saturate(over / 0.3) * (h1 - h0) * slant;
    }
    return exp(-0.8 * path);
}

// Sunlit crown, skylit crown, sunlit ground and all ground, per pixel of a stand seen along -v
// (`clones::table`). slab: 0 to 2 inside a clone of 1.2, 2.5 and 5 m, 3 to 5 whole stands.
float4 split_at(float slab, float mus, float muv, float az)
{
    float fs = clamp((mus - 0.08) / 0.92 * 5.0, 0.0, 4.999);
    float fv = clamp((muv - 0.08) / 0.92 * 5.0, 0.0, 4.999);
    float fa = clamp(az / PI * 4.0, 0.0, 3.999);
    float fk = slab >= 3.0 ? clamp(slab, 3.0, 4.999) : clamp(slab, 0.0, 1.999);
    float4 r = float4(0.0, 0.0, 0.0, 0.0);
    for (int i = 0; i < 16; i++)
    {
        int4 o = int4(i & 1, (i >> 1) & 1, (i >> 2) & 1, i >> 3);
        float4 f = float4(fa, fv, fs, fk);
        float4 g = floor(f);
        float4 w = lerp(1.0 - (f - g), f - g, float4(o));
        int4 c = int4(g) + o;
        r += clone_split[uint(((c.w * 6 + c.z) * 6 + c.y) * 5 + c.x)] * (w.x * w.y * w.z * w.w);
    }
    return r;
}

float4 split_dir(float slab, float3 n, float3 l, float3 v)
{
    float mus = dot(n, l), muv = max(dot(n, v), 0.08);
    float3 a = l - n * mus, b = v - n * dot(n, v);
    float c = dot(a, b) / max(length(a) * length(b), 1e-5);
    float4 r = split_at(slab, max(mus, 0.08), muv, acos(clamp(c, -1.0, 1.0)));
    float low = saturate(mus / 0.08); // the last degrees of sun over the surface
    return float4(r.x * low, r.y, r.z * low, r.w);
}

float height_slab(float h) { return min(h < 2.5 ? (h - 1.2) / 1.3 : 1.0 + (h - 2.5) / 2.5, 2.0); } // 3 and up are stands

// Growth that gives the clones a share of the ground (measured; `clones::GROW`).
float clone_grow(float share)
{
    static const float G[9] = { -0.62, -0.32, -0.14, 0.02, 0.17, 0.33, 0.50, 0.70, 1.0 }; // src/clones.rs GROW
    float f = clamp(share, 0.0, 1.0) * 8.0;
    int i = min(int(f), 7);
    return lerp(G[i], G[i + 1], f - float(i));
}
