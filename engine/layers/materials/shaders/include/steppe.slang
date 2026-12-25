// Standing steppe (ADR 0103): the valley floor seen from 100 m to where plants go under a pixel.
//
// Albedo noise painted on level ground is foreshortened by 1 / sin(view elevation): from a
// standing eye that is 60x at 100 m, and correctly filtered noise still reads as motion blur.
// Real steppe does not smear because what the eye meets is upright. So the view ray is marched
// from the canopy top down to the terrain through two jittered plant lattices (shrubs, bunchgrass)
// fixed to the cube-sphere's integer grid: one plant per cell, kept inside its cell, so the first
// cell hit is the nearest plant. Each stratum blends to its own projected mean before its
// plants fall under a pixel (ADR 0010), and patch fields set the density of both.
//
// Loops have constant trip counts and no `break` or `continue` (they hung the L40S).

static const float SHRUB_H = 1.25;   // tallest plant (m)
static const float TUFT_H = 0.62;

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
};

float cell_noise(int2 c, uint seed)
{
    return rand01(pcg3d(uint3(asuint(c.x), asuint(c.y), seed)).x);
}

// Value noise in [-1, 1] of the absolute lattice point (cell, fraction).
float field_noise(int2 i, float2 f, uint seed)
{
    float2 u = f * f * (3.0 - 2.0 * f);
    float a = lerp(cell_noise(i, seed), cell_noise(i + int2(1, 0), seed), u.x);
    float b = lerp(cell_noise(i + int2(0, 1), seed), cell_noise(i + int2(1, 1), seed), u.x);
    return lerp(a, b, u.y) * 2.0 - 1.0;
}

// Field of wavelength 2^shift units at `du` units from the camera's lattice point.
float field_at(float2 du, uint shift, uint seed)
{
    int2 cam = int2(F.steppe_ij.xy);
    float span = float(1u << shift);
    float2 x = (float2(cam & int2((1 << shift) - 1)) + du) / span;
    float2 fl = floor(x);
    return field_noise((cam >> shift) + int2(fl), x - fl, seed);
}

float2 lattice_uv(float3 x)
{
    return float2(dot(F.steppe_ri.xyz, x) + F.steppe_ri.w, dot(F.steppe_rj.xyz, x) + F.steppe_rj.w);
}

// One plant per cell leaves the cell edges bare, and rows of edges read as planted lanes. Each
// stratum therefore grows in two lattices: the cube grid (I, J) and the same grid turned by the
// 3-4-5 triangle, (4 I + 3 J, 4 J - 3 I), which is exact in wrapping integers.
struct Lattice
{
    uint2 cam;       // camera's lattice point
    float2 frac;     // its fraction
    float3 ri, rj;   // units per metre
    float3 ei, ej;   // metres per unit
    float unit;      // edge of a unit (m)
};

Lattice lattice_of(bool turned)
{
    Lattice l;
    l.cam = F.steppe_ij.xy;
    l.frac = float2(F.steppe_ri.w, F.steppe_rj.w);
    l.ri = F.steppe_ri.xyz;
    l.rj = F.steppe_rj.xyz;
    l.ei = F.steppe_ei.xyz;
    l.ej = F.steppe_ej.xyz;
    l.unit = F.steppe_ei.w;
    if (turned)
    {
        l.cam = uint2(4u * l.cam.x + 3u * l.cam.y, 4u * l.cam.y - 3u * l.cam.x);
        l.frac = float2(4.0 * l.frac.x + 3.0 * l.frac.y, 4.0 * l.frac.y - 3.0 * l.frac.x);
        float3 r = l.ri, e = l.ei;
        l.ri = 4.0 * r + 3.0 * l.rj;
        l.rj = 4.0 * l.rj - 3.0 * r;
        l.ei = (4.0 * e + 3.0 * l.ej) / 25.0;
        l.ej = (4.0 * l.ej - 3.0 * e) / 25.0;
        l.unit *= 0.2;
    }
    return l;
}

// Ecology's cover at `du` finest units from the camera: shrubs, moisture, salt, brush. `along`:
// the pixel's length on the ground (m).
float4 cover_at(float2 du, float along)
{
    if (F.steppe_cover.z <= 0.0)
        return float4(0.45, 0.25, 0.05, 0.0);
    float2 uv = (F.steppe_cover.xy + du / 16384.0) * F.steppe_cover.zw;
    return land_cover.SampleLevel(land_sampler, uv, max(log2(along / 70.0), 0.0));
}

// Patches: shrubs gather in stands of 20 to 140 m; salt keeps pans bare inside them.
float shrub_share(float4 lc, float stand, float drift)
{
    float pan = saturate(lc.z * 1.6 + 1.1 * drift - 0.75);
    return saturate((0.62 * lc.x + 0.03 + 0.55 * lc.w) * (1.0 + 1.5 * stand + 1.2 * drift)) * (1.0 - pan);
}

float shrub_density(float3 x)
{
    float2 du = lattice_uv(x);
    return shrub_share(cover_at(du, 0.0), field_at(du, 13u, 0x51a7u), field_at(du, 16u, 0x51a8u));
}

float tuft_share(float4 lc, float fine, float broad, float drift)
{
    float pan = saturate(lc.z * 1.6 + 1.1 * drift - 0.75);
    return saturate(0.60 + 0.35 * lc.y - 0.25 * lc.z + 0.40 * fine + 0.30 * broad) * (1.0 - 0.9 * pan);
}

float tuft_density(float3 x)
{
    float2 du = lattice_uv(x);
    return tuft_share(cover_at(du, 0.0), field_at(du, 11u, 0x7c31u), field_at(du, 14u, 0x7c32u), field_at(du, 16u, 0x51a8u));
}

// Height of the terrain at a plant's foot, from the depth buffer where the foot is on screen:
// every pixel of a plant then agrees on where it stands. Extrapolating each pixel's own ground
// plane tore the crowns into horizontal slices (5 cm of relief is 5 m along a 1 degree ray).
// Three rounds: the start depends on the pixel, the fixed point only on the foot.
float3 on_ground(float3 foot, float3 p, float3 n, float3 up, float dist)
{
    float nup = max(dot(n, up), 0.3);
    float3 q = foot + up * (dot(p - foot, n) / nup);
    for (uint k = 0u; k < 3u; k++)
    {
        float4 c = mul(F.steppe_vp, float4(q, 1.0));
        float2 ndc = c.xy / max(c.w, 1e-6);
        int2 px = int2(floor(float2(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5) * float2(F.dims.xy)));
        bool on = c.w > 0.0 && all(px >= 0) && all(px < int2(F.dims.xy));
        float d = on ? vis_depth.Load(int3(px, 0)) : 0.0;
        if (d > 0.0)
        {
            float3 g = rel_pos(uint2(px), d) - q;
            float3 flat = g - up * dot(g, up);
            if (dot(flat, flat) < 0.09 * dist * dist)
                q += up * (dot(g, n) / nup);
        }
    }
    return q;
}

// Nearest plant of one stratum and lattice on the ray a + d t, t in [0, tmax]; p, n: terrain plane.
SteppeHit march(Lattice l, float3 a, float3 d, float tmax, float3 p, float3 n, float3 up, bool shrub, bool snap, uint shift, uint steps)
{
    SteppeHit h;
    h.hit = 0.0;
    h.t = tmax;
    h.nrm = up;
    h.rise = 0.0;
    h.tone = 0.5;
    float cs = float(1u << shift);
    float cell_m = cs * l.unit;
    float2 base = float2(l.cam & ((1u << shift) - 1u)) + l.frac;
    int2 cam_cell = int2(l.cam >> shift);
    float2 u0 = (float2(dot(l.ri, a), dot(l.rj, a)) + base) / cs;
    float2 du = float2(dot(l.ri, d), dot(l.rj, d)) / cs;
    du = select(abs(du) < 1e-6, float2(1e-6, 1e-6), du);
    float2 c = floor(u0);
    float2 sgn = sign(du);
    float2 td = abs(1.0 / du);
    float2 tm = (c + max(sgn, 0.0) - u0) / du;
    float t = 0.0;
    float dup = dot(d, up);
    [loop]
    for (uint k = 0u; k < steps; k++)
    {
        if (h.hit < 0.5 && t < tmax)
        {
            int2 id = cam_cell + int2(c);
            uint3 r = pcg3d(uint3(asuint(id.x), asuint(id.y), (shrub ? 0x5b1du : 0x7u) + shift * 64u));
            uint3 q = pcg3d(r);
            float tall = rand01(r.y);
            float hm = shrub ? lerp(0.30, SHRUB_H, tall * tall) : lerp(0.26, TUFT_H, tall);
            float rad = min(hm * (shrub ? lerp(0.50, 0.85, rand01(q.x)) : lerp(0.32, 0.5, rand01(q.x))), 0.47 * cell_m);
            float room = 0.5 - rad / cell_m;
            float2 cu = c + 0.5 + (float2(rand01(q.y), rand01(q.z)) * 2.0 - 1.0) * room;
            float2 off = cu * cs - base; // units from the camera
            float3 foot = l.ei * off.x + l.ej * off.y;
            float3 side = normalize(cross(d, up));
            if (abs(dot(foot - a, side)) < rad && rand01(r.x) < (shrub ? shrub_density(foot) : tuft_density(foot)))
            {
                foot = snap ? on_ground(foot, p, n, up, length(foot)) : foot + up * (dot(p - foot, n) / max(dot(n, up), 0.3));
                float bv = 0.55 * hm;
                float3 rel = a - (foot + up * (hm - bv));
                float s = rad / bv;
                float3 rs = rel + up * (dot(rel, up) * (s - 1.0));
                float3 ds = d + up * (dup * (s - 1.0));
                float aa = dot(ds, ds);
                float tc = -dot(rs, ds) / aa;
                float3 m = (rs + ds * tc) / rad; // closest approach, unit crown
                float m2 = dot(m, m);
                // ragged outline: twig lobes of the crown, upright tips of the tussock
                float3 w = m * (shrub ? 10.0 : 13.0) + float3(rand01(r.z), tall, rand01(q.y)) * 6.28;
                float my = dot(m, up);
                if (!shrub)
                    w -= up * dot(w, up);
                float lobes = sin(w.x + 1.7 * w.y) * sin(w.y - 1.3 * w.z) + 0.5 * sin(2.3 * w.z + 2.9 * w.x) * sin(3.1 * w.y);
                float edge = shrub ? 0.76 + (0.16 + 0.10 * my) * lobes : 0.70 + 0.30 * lobes + 0.12 * my;
                if (m2 < edge && tc > 0.0)
                {
                    float th = tc - sqrt(max(1.0 - m2, 0.0) / aa) * rad;
                    float3 ps = (rs + ds * th) / rad;
                    h.hit = 1.0;
                    h.t = th;
                    h.nrm = normalize(ps + up * (dot(ps, up) * (s - 1.0)));
                    h.rise = saturate(dot(a + d * th - foot, up) / hm);
                    h.tone = rand01(r.z);
                }
            }
            bool xs = tm.x < tm.y;
            t = xs ? tm.x : tm.y;
            c += xs ? float2(sgn.x, 0.0) : float2(0.0, sgn.y);
            tm += xs ? float2(td.x, 0.0) : float2(0.0, td.y);
        }
    }
    return h;
}

SteppeHit nearest(SteppeHit a, SteppeHit b)
{
    if (b.hit > 0.5 && (a.hit < 0.5 || b.t < a.t))
        return b;
    return a;
}

// Leaf clumps inside a crown: value and gradient noise of the two finest octaves the pixel resolves.
float4 leaf_noise(float3 x, float f)
{
    uint w = uint(clamp(ceil(log2(max(f * 256.0 * 2.5, 1.0))), 3.0, 8.0));
    LatticePoint3 q = lattice_at(x);
    float4 g = gnoise3(q, w, oseed(octs[2].sr, octs[2].orl));
    float4 h = gnoise3(q, w + 2u, oseed(octs[3].sr, octs[3].orl));
    return float4(g.x + h.x, g.yzw * float(1u << w) + h.yzw * float(4u << w));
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

SteppeOut steppe(int2 px, float3 p, float3 n0, float f)
{
    float dist = length(p);
    float3 v = p / dist;
    float3 up = F.steppe_up.xyz;
    float3 l = F.steppe_sun.xyz;
    float3 n = broad_normal(px, n0);
    float g = max(-dot(v, n), 0.0015);
    float2 du = lattice_uv(p);
    float along = f / g; // the pixel's length on the ground

    // What a pixel sees of the patches at range: octaves shorter than its length drop out.
    float k13 = smooth01(0.7, 2.0, 17.6 / along);
    float k16 = smooth01(0.7, 2.0, 141.0 / along);
    float k18 = smooth01(0.7, 2.0, 563.0 / along);
    float4 lc = cover_at(du, along);
    float drift = k16 * field_at(du, 16u, 0x51a8u);
    float shr = shrub_share(lc, k13 * field_at(du, 13u, 0x51a7u), drift);
    float grs = tuft_share(lc, 0.0, smooth01(0.7, 2.0, 35.0 / along) * field_at(du, 14u, 0x7c32u), drift);
    float damp = lc.y + 0.22 * k16 * field_at(du, 16u, 0x3301u) + 0.28 * k18 * field_at(du, 18u, 0x3302u);
    float pan = saturate(lc.z * 1.6 + 1.1 * drift - 0.75);

    // Reflectance over the ground's mean (terrain's measured albedo): crusted soil or salt,
    // bunchgrass cured to straw or still green where the ground is wet, grey-green sagebrush.
    float green = smoothstep(0.35, 0.95, damp);
    float3 soil = lerp(float3(1.22, 1.20, 1.22), float3(1.62, 1.70, 1.95), pan);
    float3 straw = lerp(float3(1.30, 1.24, 1.02), float3(0.70, 0.94, 0.62), green);
    float3 sage = lerp(float3(0.70, 0.84, 0.92), float3(0.46, 0.68, 0.52), max(green, lc.w));

    // projected shares seen along the ray (Boolean canopy, both lattices)
    float cot = sqrt(max(1.0 - g * g, 0.0)) / g;
    float fs = 1.0 - exp(-shr * (0.35 + 0.45 * cot) * 0.50);
    float ft = 1.0 - exp(-grs * (0.10 + 0.17 * cot) * 8.0);
    float3 toward = normalize(-v - up * dot(-v, up) + up * 1.1);

    Lattice la = lattice_of(false), lb = lattice_of(true);

    // shrubs first: they hide the rest
    float ws = 1.0 - smooth01(0.28, 0.65, f);
    float wt = 1.0 - smooth01(0.10, 0.22, f);
    SteppeHit hs;
    hs.hit = 0.0;
    float sm = min(SHRUB_H / g, 0.7 * dist);
    if (ws > 0.0)
    {
        float3 a = p - v * sm;
        hs = nearest(march(la, a, v, sm, p, n, up, true, true, 10u, 20u), march(lb, a, v, sm, p, n, up, true, true, 12u, 22u));
    }

    // bunchgrass over soil
    SteppeOut o;
    o.ratio = lerp(soil * 0.8, straw * 0.86, ft);
    o.n = normalize(lerp(n0, toward, 0.6 * ft));
    o.plant = ft;
    float3 seen = p + up * 0.02; // the point the sun has to reach
    if (wt > 0.0)
    {
        float st = min(TUFT_H / g, 0.7 * dist);
        float3 a = p - v * st;
        SteppeHit h = nearest(march(la, a, v, st, p, n, up, false, true, 8u, 14u), march(lb, a, v, st, p, n, up, false, true, 10u, 16u));
        float3 r = soil;
        float3 nn = n0;
        if (h.hit > 0.5)
        {
            seen = a + v * h.t;
            float4 q = leaf_noise(seen, f);
            r = straw * lerp(0.55, 1.16, h.rise) * (0.80 + 0.4 * h.tone) * (1.0 + 0.55 * q.x);
            nn = normalize(h.nrm + 0.9 * up + 0.22 * q.yzw);
        }
        else if (st >= 6.0)
            r = soil * 0.62; // between the tussocks at a low view
        else
            r = soil * (1.0 - 0.5 * march(la, seen, l, 2.5, p, n, up, false, false, 8u, 5u).hit);
        o.ratio = lerp(o.ratio, r, wt);
        o.n = normalize(lerp(o.n, nn, wt));
        o.plant = lerp(o.plant, h.hit, wt);
    }

    float3 mean_r = lerp(o.ratio, sage * 0.85, fs);
    float3 mean_n = normalize(lerp(o.n, toward, 0.7 * fs));
    if (ws > 0.0)
    {
        float3 r = o.ratio;
        float3 nn = o.n;
        float pl = o.plant;
        if (hs.hit > 0.5)
        {
            float4 q = leaf_noise(p - v * (sm - hs.t), f);
            r = sage * lerp(0.52, 1.18, smoothstep(0.05, 0.9, hs.rise)) * (0.78 + 0.44 * hs.tone) * (1.0 + 0.75 * q.x);
            nn = normalize(hs.nrm + 0.80 * up + 0.30 * q.yzw);
            pl = 1.0;
        }
        else
        {
            float shade = max(march(la, seen, l, 5.0, p, n, up, true, false, 10u, 4u).hit, march(lb, seen, l, 5.0, p, n, up, true, false, 12u, 5u).hit);
            r *= 1.0 - 0.55 * shade;
        }
        mean_r = lerp(mean_r, r, ws);
        mean_n = normalize(lerp(mean_n, nn, ws));
        o.plant = lerp(lerp(o.plant, 1.0, fs), pl, ws);
    }
    o.ratio = mean_r;
    o.n = mean_n;
    return o;
}
