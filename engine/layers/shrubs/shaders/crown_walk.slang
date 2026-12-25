// One crown of the lattice, and the sun that is left behind all of them (ADR 0185). Included by
// shrubs.slang after its bindings and Patch; tests/crown_walk.rs runs this text on the CPU.
// Needs F.crown, F.crown_seed, pcg3d, Patch, patch_prob, patch_noise, lattice_at, H_CLASS, SAGE_H_M.
// No `continue` or `break` in loops.

static const float SUN_DISC = 0.00465;  // radius of the sun's disc (radians)
static const float CROWN_TAU = 3.0;     // optical depth down a crown's axis: leaf area index 4 to 6 inside a crown, half of it facing the ray
static const float SIDE = 0.12;          // direct light on leaves of a crown face turned from the sun, over one turned to it
static const float SCATTER = 0.04;       // direct light a shaded leaf gets from sunlit neighbours, share of the sun's
static const int SUN_SLABS = 12;        // cells followed along the sun's ground track (24 m)

struct Crown
{
    float3 base; // camera-relative, on the plane through p0
    float h;     // height (m)
    float r;     // radius (m)
    float pp;    // patch probability at the base
    uint3 hs;    // the cell's hash: the crown's identity
    uint3 h2;
    uint3 cl;    // hash of its clone
};

// The crown of lattice cell cc whose origin lies at `corner` (camera-relative), on the plane
// through p0 with normal n; false where the cell grows none. pa holds around `at`. The only
// place that decides where a crown stands and how large it is (CPU twin: Crown::of, near.rs).
bool crown_of(int3 cc, float3 corner, float3 p0, float3 n, float r, float3 cum, float hbar, Patch pa, float3 at, bool sage, out Crown c)
{
    float cell = F.crown.x;
    c.hs = pcg3d(asuint(cc) ^ F.crown_seed.xyz);
    c.h2 = pcg3d(c.hs ^ F.crown_seed.zxy);
    c.cl = uint3(0u, 0u, 0u);
    c.h = 0.0;
    c.r = 0.0;
    float3 q = corner + float3(c.h2 >> 8u) * (1.0 / 16777216.0) * cell; // lattice point
    float hn = dot(q - p0, n);
    c.base = q - n * hn;
    c.pp = patch_prob(pa, c.base - at);
    bool grows = abs(hn) < 0.5 * cell && float(c.hs.x >> 8u) * (1.0 / 16777216.0) < c.pp;
    if (grows)
    {
        c.cl = pcg3d(asuint((cc + int3(c.h2 & 7u)) >> 3) ^ F.crown_seed.yzx);
        float vary = 0.75 + 0.5 * float(c.hs.y & 1023u) / 1023.0;
        float uh = float(((c.h2.y >> 3u) & 255u) < 170u ? c.cl.x >> 8u : c.hs.z >> 8u) * (1.0 / 16777216.0);
        c.h = uh < cum.x ? H_CLASS.x : uh < cum.y ? H_CLASS.y : uh < cum.z ? H_CLASS.z : H_CLASS.w;
        c.h *= vary * lerp(0.45, 1.0, smoothstep(0.3, 0.9, c.pp));
        // the thicket domes: tallest in the middle of a clone, low at its rim
        if (pa.zt > -9.0)
            c.h *= lerp(0.70, 1.20, smoothstep(0.0, 1.6, pa.zn + dot(pa.gzn, c.base - at) - pa.zt));
        c.r = min(r * sqrt(c.h / max(hbar, 0.5)), 1.4 * cell);
        if (sage)
        {
            c.h = SAGE_H_M * (0.55 + 0.9 * float(c.hs.z >> 8u) * (1.0 / 16777216.0));
            c.r = c.h * (0.55 + 0.25 * vary);
        }
    }
    return grows;
}

// Share of the sun that one crown lets through to x along l: Beer's law over the path inside
// its spheroid, the edge as wide as the sun's disc seen from x and the pixel make it.
float crown_passes(float3 x, float3 l, float3 n, float3 base, float h, float r, float foot)
{
    float s = 2.0 * r / h; // the spheroid is a sphere of radius r where heights are s times as long
    float3 rel = x - (base + n * (0.5 * h));
    float3 rs = rel + n * (dot(rel, n) * (s - 1.0));
    float3 ds = l + n * (dot(l, n) * (s - 1.0));
    float aa = dot(ds, ds);
    float mid = -dot(rs, ds) / aa; // closest approach to the centre, metres along the ray
    float3 off = rs + ds * mid;
    float miss = length(off);
    float w = SUN_DISC * max(mid, 0.0) + 0.35 * foot + 1e-3;
    float cov = saturate(0.5 + (r - miss) / (2.0 * w));
    if (cov <= 0.0)
        return 1.0;
    float in_ = min(miss, max(r - 0.5 * w, 0.0));
    float hc = sqrt(max(r * r - in_ * in_, 0.0) / aa);
    float path = max(mid + hc, 0.0) - max(mid - hc, 0.0);
    return 1.0 - cov * (1.0 - exp(-CROWN_TAU / h * path));
}

// Share of the sun left at x behind every crown on its way, its own included.
// The crowns stand on the plane through p0 (lattice position P, sub) with normal n. The walk
// follows the sun's ground track in slabs of cells across its main axis, four cells wide and
// four deep, so each cell is met once and no crown up to 1.4 m beside the track is missed.
float sun_left(int3 P, float3 sub, float3 p0, float3 x, float3 l, float3 n, float r, float3 cum, float hbar, float hmax, Patch pa0, float foot, bool sage)
{
    float cell = F.crown.x;
    int sh = int(F.crown.y);
    float ln = max(dot(l, n), 0.03);
    float z0 = dot(x - p0, n);
    float3 G0 = x - n * z0;
    float3 g = l - n * dot(l, n);
    float s_end = max(hmax - z0, 0.0) / ln;
    float3 ag = abs(g);
    int m = ag.x > ag.y ? (ag.x > ag.z ? 0 : 2) : (ag.y > ag.z ? 1 : 2);
    int m1 = (m + 1) % 3, m2 = (m + 2) % 3;
    int mt = abs(n[m1]) > abs(n[m2]) ? m1 : m2;
    int mo = mt == m1 ? m2 : m1;
    float nt = abs(n[mt]) > 1e-3 ? n[mt] : 1e-3;
    float gm = max(ag[m], 1e-3);
    int dir = g[m] < 0.0 ? -1 : 1;
    float3 u = sub + (G0 - p0) * 256.0;
    float3 uf = floor(u);
    int3 PT = P + int3(uf);
    int3 c0 = PT >> sh;
    float3 f0 = (float3(PT - (c0 << sh)) + (u - uf)) / 256.0;
    int need = int(ceil(s_end * gm / cell)) + 3;
    int ns = min(need, SUN_SLABS);
    float3 lat = cross(n, g);
    float ll = length(lat);
    lat = ll > 1e-3 ? lat / ll : float3(0.0, 0.0, 0.0);
    float lat_max = 1.4 * cell + 0.5 * cell * (abs(lat.x) + abs(lat.y) + abs(lat.z));
    float hn_max = 0.5 * cell * (1.0 + abs(n.x) + abs(n.y) + abs(n.z));
    Patch pa = pa0;
    float3 at = p0;
    float left = 1.0;
    int stop = ns * 16;
    for (int i = 0; i < stop && left > 0.02; i++)
    {
        int k = i / 16 - 1;
        float along = (float(k) + 0.5) * cell - (dir > 0 ? f0[m] : cell - f0[m]);
        float3 go = g * clamp(along / gm, 0.0, s_end);
        // the pixel's own noise and gradient serve within 6 m; then every third slab reads it anew
        if (i % 48 == 32 && pa0.zt > -9.0 && dot(G0 + go - p0, G0 + go - p0) > 36.0)
        {
            float keep;
            at = G0 + go;
            float4 zz = patch_noise(lattice_at(at), foot, keep);
            pa.zn = zz.x;
            pa.gzn = zz.yzw;
        }
        int3 dc;
        dc[m] = k * dir;
        dc[mo] = int(floor((f0[mo] + go[mo]) / cell + 0.5)) + (i % 16) / 4 - 2;
        float3 mid = (float3(dc) + 0.5) * cell - f0;
        dc[mt] = int(floor((f0[mt] - (n[m] * mid[m] + n[mo] * mid[mo]) / nt) / cell + 0.5)) + i % 4 - 2;
        float3 cen = (float3(dc) + 0.5) * cell - f0;
        if (abs(dot(cen, n)) < hn_max && abs(dot(cen, lat)) < lat_max)
        {
            Crown c;
            if (crown_of(c0 + dc, G0 + float3(dc) * cell - f0, p0, n, r, cum, hbar, pa, at, sage, c))
                left *= need > SUN_SLABS ? lerp(1.0, crown_passes(x, l, n, c.base, c.h, c.r, foot), saturate(0.5 * float(ns - i / 16))) : crown_passes(x, l, n, c.base, c.h, c.r, foot);
        }
    }
    return left;
}

// Mean opacity of one crown to the sun over its outline: what a hard shadow is worth.
float crown_opacity()
{
    return 0.7 * (1.0 - 2.0 / (CROWN_TAU * CROWN_TAU) * (1.0 - (1.0 + CROWN_TAU) * exp(-CROWN_TAU))); // 0.7: crowns of unequal height shade one another (fit_far.sh)
}

// Sky seen from height z (-1 foot, 1 top) on a crown of a thicket of cover c, past its
// neighbours: veg_view's term, so that a drawn crown and the far mean agree.
float crown_open(float z, float c, float s)
{
    float cd = 0.5 * s / sqrt(0.25 * s * s + 0.75);
    return exp(log(1.0 - min(c, 0.999)) * max(veg_blockers(z, cd, sqrt(1.0 - cd * cd)) - max(1.0 - z * z, 0.0), 0.0));
}

// Sky seen by the ground between crowns of cover c (veg_view's dg).
float ground_open(float c, float s)
{
    const float3 mu = float3(0.8873, 0.5, 0.1127), wm = float3(0.493, 0.444, 0.063);
    float la = -log(1.0 - min(c, 0.999)), d = 0.0;
    for (int i = 0; i < 3; i++)
        d += wm[i] * exp(-la * sqrt(mu[i] * mu[i] * s * s + 1.0 - mu[i] * mu[i]) / (mu[i] * s));
    return pow(max(d, 1e-20), 0.95 - 0.3 * saturate((s - 0.33) / 0.42));
}


// Direct light on the leaves at one point of a crown: lit the share of the sun left there,
// facing the cosine to it, open the sky it sees.
float crown_point(float lit, float facing, float open)
{
    return lit * lerp(SIDE, 1.0, saturate(facing)) + SCATTER * (1.0 - lit) * open;
}

// Mean of crown_point over the crowns a pixel sees. veg_view knows equal, opaque crowns; the
// drawn ones differ in height and let light through, and the factor carries that: a fit to
// drawn crowns (tools/fit_far.sh: covers 0.3 to 0.92, sun 18 to 70, view 12 to 80 degrees;
// 7 percent rms, sampling noise included). c: cover; v to the eye, l to the sun, n the slope.
float crown_direct(VegView w, float c, float3 v, float3 l, float3 n)
{
    float seen = max(1.0 - w.gv, 1e-4);
    float far = (w.kc_dir + SCATTER * max(1.0 - w.crown_lit / seen, 0.0) * w.kc_sky) / seen;
    c = clamp(c, 0.3, 0.92);
    float s = clamp(dot(l, n), 0.1, 1.0), e = clamp(dot(v, n), 0.1, 1.0), p = dot(l, v);
    float k = 1.193 + s * (-1.028 + 0.290 * s + 0.410 * p - 0.268 * c + 0.136 * e) + e * (0.197 + 0.336 * p - 0.384 * e) + p * (-1.077 + 0.082 * p + 1.135 * c) + c * (-1.407 + 0.423 * c);
    return far * exp(clamp(k, -1.2, 0.9));
}
// The same for the sky on crowns.
float crown_sky(VegView w, float c)
{
    return w.kc_sky / max(1.0 - w.gv, 1e-4) * exp(0.02 - 0.305 * clamp(c, 0.3, 0.92));
}
