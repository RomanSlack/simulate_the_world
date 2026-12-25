// Scrub rooted in rock (rest class 1): curl-leaf mahogany, dwarf maple and juniper-sized bushes in
// the cracks, ledges and soil pockets of a face, over the lidar's own 0.5 to 3 m share of the cell.
// The conifer tree map (ADR 0090) draws the cover above that, geology the rock between.
//
// One bush per cell of a planet-fixed 4 m lattice, rounded, 0.3 to 2.6 m in radius, gathered by the
// patch noise and the hollows of the ground, so they touch in clumps and leave slabs clean.
// Valid from SCRUB_NEAR_M on. shrubs.near plants the same cells leaf by leaf within 160 m, on its own
// lattice; between the two the rock is bare.
// Included by shrubs.slang after its helpers (canopy_hue, leaf_relief, lattice_at, patch_noise).

static const int SCRUB_SHIFT = 10;         // log2 cell in 2^-8 m units
static const float SCRUB_CELL = 4.0;       // m
static const float SCRUB_FILL = 0.36;      // ground a fully stocked patch covers (mean of pi r^2 / cell, overlaps off)
static const float SCRUB_TOP = 2.8;        // tallest bush (m)
// Bushes grow in over this distance: nearer they read as moss pads (lost blind at 300 to 600 m, won
// from the air and at vv014). Until they are real plants there, the rock stays bare as before.
static const float2 SCRUB_NEAR_M = float2(450.0, 900.0);
static const float3 SCRUB_OLIVE = float3(1.0, 0.85, 0.78); // mahogany and juniper are greyer and more olive than oak
static const float3 SCRUB_BAND = float3(0.025, 0.050, 0.024); // shrubs' thicket tone

struct Bush
{
    float hit;
    float t;
    float3 nrm;
    float tone;
    float up_h; // height of the hit on the bush, 0 foot to 1 top
};

// First bush along x + d t (t in (t0, t1)); bushes stand on the plane with normal n that
// passes lift metres over p (the smooth ground, so every pixel of a bush sees the same bush).
Bush scrub_along(LatticePoint3 lp, float3 p, float3 x, float3 d, float t0, float t1, float3 n, Patch pa, float near_u, float lift)
{
    Bush b;
    b.hit = 0.0;
    b.t = t1;
    b.nrm = n;
    b.tone = 1.0;
    b.up_h = 1.0;
    // stations 3.2 cells apart along the lateral run, 27 cells each
    float run = length(d - n * dot(d, n)) * (t1 - t0);
    int K = int(clamp(ceil(run / (0.8 * SCRUB_CELL)), 1.0, 3.0));
    for (int st = 0; st < K; st++)
    {
        float3 c0 = x + d * (t0 + (t1 - t0) * (float(st) + 0.5) / float(K));
        c0 -= n * (dot(c0 - p, n) - lift);
        float3 u = lp.sub + (c0 - p) * 256.0;
        float3 uf = floor(u);
        int3 P = lp.p + int3(uf);
        int3 c = P >> SCRUB_SHIFT;
        float3 off = c0 - (float3(P - (c << SCRUB_SHIFT)) + (u - uf)) / 256.0;
        for (int k = 0; k < 27; k++)
        {
            int3 dd = int3(k % 3, (k / 3) % 3, k / 9) - 1;
            float3 mid = off + (float3(dd) + 0.5) * SCRUB_CELL;
            if (abs(dot(mid - p, n) - lift) < 1.37 * SCRUB_CELL)
            {
                uint3 hs = pcg3d(asuint(c + dd) ^ F.crown_seed.yzx ^ 0x5c72b1u);
                uint3 h2 = pcg3d(hs ^ F.crown_seed.zxy);
                float3 q = off + (float3(dd) + float3(h2 >> 8u) * (1.0 / 16777216.0)) * SCRUB_CELL;
                float hn = dot(q - p, n) - lift;
                float3 base = q - n * hn;
                float pp = patch_prob(pa, base - p);
                if (abs(hn) < 0.5 * SCRUB_CELL && float(hs.x >> 8u) * (1.0 / 16777216.0) < pp)
                {
                    float size = float(hs.y >> 8u) * (1.0 / 16777216.0);
                    float grow = saturate(1.0 + 8.0 * (float(h2.x & 255u) / 256.0 - 1.125 * near_u)); // one bush after the other
                    float r = max(grow, 1e-3) * lerp(0.5, 2.6, size * size) * lerp(0.6, 1.0, pp); // the outer bushes of a clump are the small ones
                    float hb = min(r * lerp(0.7, 1.0, float(hs.z & 255u) / 255.0), SCRUB_TOP / 1.8); // half height, a fifth of it in the ground
                    float s = r / hb;
                    float3 rel = x - (base + n * (0.8 * hb));
                    float3 rs = rel + n * (dot(rel, n) * (s - 1.0));
                    float3 ds = d + n * (dot(d, n) * (s - 1.0));
                    float aa = dot(ds, ds), bq = dot(rs, ds);
                    float disc = bq * bq - aa * (dot(rs, rs) - r * r);
                    float t = (-bq - sqrt(max(disc, 0.0))) / aa;
                    if (disc > 0.0 && t > t0 && t < b.t)
                    {
                        float3 ps = (rs + ds * t) / r;
                        float pn = dot(ps, n);
                        b.hit = 1.0;
                        b.t = t;
                        b.nrm = normalize(ps + n * (pn * (s - 1.0)));
                        b.tone = 0.72 + 0.5 * float(h2.z >> 8u) * (1.0 / 16777216.0);
                        b.up_h = saturate(0.5 * pn + 0.5);
                    }
                }
            }
        }
    }
    return b;
}

// Radiance (terrain shade units, sun_vis applied) and coverage of the bushes and their shade over
// the rock of a pixel. n: normal of the smooth ground, lift: its height over p; s: lidar share 0.5 to 3 m; hollow: the terrain shift in noise deviations.
float4 rock_scrub(int2 px, float3 p, float dist, float foot, float3 up, float3 n, float s, float hollow, float lift)
{
    float near_u = 1.0 - smoothstep(SCRUB_NEAR_M.x, SCRUB_NEAR_M.y, dist);
    if (s < 0.01 || near_u >= 1.0)
        return float4(0.0, 0.0, 0.0, 0.0);
    float3 l = F.sun.xyz;
    float ndl = max(dot(n, l), 0.0);
    float vis = F.sun.w > 0.5 ? saturate(sun_vis.Load(int3(px, 0))) : 1.0;
    float3 hue = SCRUB_OLIVE * canopy_hue(SCRUB_BAND);
    float3 sun = F.sun_w.rgb * vis;
    float3 sky = F.sky_w.rgb * sky_factor(px, dot(n, up), hue) * (0.6 + 0.4 * dot(n, up));

    LatticePoint3 lp = lattice_at(p);
    // The 2013 flight saw less than there is, as in the foothills (ZONE_CLOSE).
    float occ_mean = clamp((1.0 - pow(1.0 - min(s, 0.98), 1.0 + ZONE_CLOSE)) / SCRUB_FILL, 0.02, 0.97);
    Patch pa;
    float keep2;
    float4 zz = patch_noise(lp, foot, keep2);
    pa.zn = zz.x;
    pa.gzn = zz.yzw;
    // Hollows and ledges hold soil; a steep clean slab holds a bush only in its cracks.
    float slab = 1.0 - smoothstep(0.50, 0.74, dot(n, up));
    pa.zt = phi_inv(1.0 - occ_mean) - 1.3 * hollow + 2.0 * slab;
    float fw = 0.5 * length(pa.gzn) * foot;
    pa.spread = sqrt(max(1.0 - keep2, 0.0) + fw * fw + 0.04 * keep2);

    float3 v = p / dist;
    float cos_v = max(dot(-v, n), 0.08);
    float share = ndl * dot(sun, float3(1.0, 1.0, 1.0));
    share /= max(share + dot(sky, float3(1.0, 1.0, 1.0)), 1e-6); // the sun's part of the light on the rock
    float3 l_ref = normalize(n + 0.36 * normalize(cross(n, float3(0.31, 0.77, 0.55))));
    float2 m_ref = crown_shade_mean(n, n, l_ref, 0.5);

    // Past resolution: the mean bush.
    float cs = patch_prob(pa, float3(0.0, 0.0, 0.0)) * SCRUB_FILL * (1.0 - near_u);
    float cv = 1.0 - pow(1.0 - cs, 1.0 / max(cos_v, 0.25));
    float2 m_cur = crown_shade_mean(-v, n, l, 0.5);
    float3 mean = hue * (sun * (m_cur.x * COS_REF_SUN / m_ref.x) + sky * (m_cur.y / m_ref.y));
    float dk = (1.0 - cv) * share * min(cs * 0.8 / max(ndl, 0.25), 0.9);
    float4 stat = float4(mean * cv, cv + dk);

    float wc = smoothstep(0.7, 1.6, 1.5 / foot); // mean radius in pixels
    float4 res = stat;
    if (wc > 0.0)
    {
        float3 rag = leaf_relief(lp, foot).xyz;
        float3 foot_p = p + 0.16 * (rag - n * dot(rag, n));
        Bush b = scrub_along(lp, p, foot_p, v, -(SCRUB_TOP + max(lift, 0.0)) / cos_v, 0.02, n, pa, near_u, lift);
        float4 px_c = float4(0.0, 0.0, 0.0, 0.0);
        if (b.hit > 0.5)
        {
            float3 X = foot_p + v * b.t;
            Bush sh;
            sh.hit = 0.0;
            if (dot(b.nrm, l) > 0.0)
                sh = scrub_along(lp, p, X + b.nrm * 0.15, l, 0.0, SCRUB_TOP / max(ndl, 0.3), n, pa, near_u, lift);
            float4 lr = leaf_relief(lattice_at(X), foot);
            float3 nc = normalize(b.nrm - 0.85 * (lr.xyz - b.nrm * dot(lr.xyz, b.nrm)));
            float cav = clamp(1.0 + 1.1 * lr.w, 0.3, 1.6);
            float ao = lerp(0.35, 1.0, b.up_h); // dark foot, lit crown
            float lit = saturate((dot(nc, l) + 0.25) / 1.25) * cav * ao * (1.0 - 0.85 * sh.hit);
            px_c = float4(hue * b.tone * (sun * (lit * COS_REF_SUN / m_ref.x) + sky * ((0.55 + 0.45 * dot(nc, n)) * ao * min(cav, 1.15) / m_ref.y)), 1.0);
        }
        else if (ndl > 0.02)
        {
            Bush sh = scrub_along(lp, p, p + n * max(lift, 0.02), l, 0.0, SCRUB_TOP / max(ndl, 0.3), n, pa, near_u, lift);
            px_c.a = 0.9 * share * sh.hit;
        }
        res = lerp(stat, px_c, wc);
    }
    return float4(res.rgb / max(res.a, 1e-4), saturate(res.a));
}
