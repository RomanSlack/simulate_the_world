// stw-geology: the fractured rock face (ADR 0093). Requires procgen.slang, qz_seed and quartzite.slang.
//
// Bedrock is a hierarchy of blocks. Each level is a jittered cell volume (a Voronoi diagram in
// the joint frame: x across the faces, y along strike, z up), warped so no edge is straight, with
// cells of 16, 4, 1, 0.25 and 0.06 m. One hashed block owns everything drawn on it: its mineral
// colour, its tilt and its height out of the face. The boundary of two blocks then follows from
// both: an open crack where the pair's hash says the joint opened, and a step of the height
// difference, which casts a shadow of the right length for the sun. So the crack, the shadow, the
// facet and the stain always line up, at every distance, and nothing is projected from above
// (no stretching on walls).
//
// Prefiltering (ADR 0010): a level fades to its mean as its cells drop under 4 to 2 footprints,
// and lines use the box coverage of the footprint.

struct RfOut
{
    float3 refl;   // reflectance over the lithology's mean
    float3 n;      // shading normal
    float sun;     // share of the direct sun reaching the footprint (block steps' shadows)
};

struct RfCell
{
    uint3 h;       // the block's hash
    uint pair;     // hash of the block and its nearest neighbour across the edge
    float d;       // distance on the surface to that edge (m)
    float3 dir;    // unit direction on the surface towards it
    float dh;      // the neighbour's height over this block's, in [-1, 1]
    float round;   // 0 at the edge, 1 at the block's middle
};

float rf_u(uint h) { return float(h >> 8u) / 16777216.0; }

// The block at q displaced by warp (units of 2^-8 m), cells of 2^w units per axis.
// N: rows are the joint frame's axes (ECEF, orthonormal). n: the surface normal.
RfCell rf_cell(LatticePoint3 q, float3 warp, uint3 w, uint salt, float3x3 N, float3 n)
{
    float3 s = q.sub + warp;
    uint3 c = asuint(q.p + int3(floor(s)));
    uint3 cell = c >> w;
    float3 size = float3(1u << w.x, 1u << w.y, 1u << w.z);
    float3 f = (float3(c & ((uint3(1u) << w) - 1u)) + frac(s)) / size;
    uint3 mask = uint3(0xffffffffu) >> w;
    float a = 100.0, b = 100.0;
    float3 fa = 0.0, fb = 0.0;
    uint3 ha = 0u, hb = 0u;
    [loop] for (int k = 0; k < 27; ++k)
    {
        int3 o = int3(k % 3, k / 3 % 3, k / 9) - 1;
        uint3 h = pcg3d(((cell + asuint(o)) & mask) ^ (uint3(0x2545f491u, 0x9e3779b9u, 0x6c8e9cf5u) + salt));
        float3 r = f - float3(o) - (0.12 + 0.76 * float3(h >> 8u) / 16777216.0);
        float d = dot(r, r);
        if (d < a) { b = a; fb = fa; hb = ha; a = d; fa = r; ha = h; }
        else if (d < b) { b = d; fb = r; hb = h; }
    }
    // e = (b - a) / 2 is 0 on the bisector and grows into this block; its gradient is
    // (fa - fb) / size in the joint frame
    float e = 0.5 * (b - a);
    float3 g = mul((fa - fb) * (256.0 / size), N);
    g -= n * dot(g, n);
    float gl = max(length(g), 1e-4);
    RfCell r;
    // the coordinates carry the seed and level, so take fresh bits for the attributes
    r.h = pcg3d(ha ^ 0x5bd1e995u);
    uint3 hn = pcg3d(hb ^ 0x5bd1e995u);
    r.pair = (ha.x ^ hb.x) * 0x9e3779b1u;
    r.pair ^= r.pair >> 15u;
    r.d = e / gl;
    r.dir = -g / gl;
    r.dh = rf_u(hn.z) - rf_u(r.h.z);
    r.round = saturate(e * 3.0);
    return r;
}

struct RfPalette
{
    float3 pale, body, iron, varnish, crust;
    float3 mean;    // of the mixture below
    uint3 stretch;  // log2 cell size added per axis: the block shape
    float joints;   // crack strength
    float stain;    // iron amplitude
};

// Reflectance (linear rgb) of the weathered faces. Quartzite: USGS splib07 quartz with 1 to 2%
// goethite and hematite coatings for the pale and iron ends, desert varnish and dark
// Xanthoparmelia/Lecidea crust for the dark ends; the others from the same library's granite,
// argillite and limestone rock spectra, rounded.
RfPalette rf_palette(uint lith)
{
    RfPalette p;
    p.pale = float3(0.45, 0.365, 0.270);
    p.body = float3(0.345, 0.262, 0.188);
    p.iron = float3(0.40, 0.232, 0.135);
    p.varnish = float3(0.105, 0.078, 0.062);
    p.crust = float3(0.115, 0.112, 0.100);
    p.stretch = uint3(0u, 0u, 1u);
    p.joints = 1.0;
    p.stain = 1.0;
    if (lith == 5u) // granite: pale, massive, wide joints
    {
        p.pale = float3(0.50, 0.475, 0.43);
        p.body = float3(0.37, 0.345, 0.305);
        p.iron = float3(0.38, 0.30, 0.215);
        p.stretch = uint3(1u, 1u, 1u);
        p.joints = 0.7;
        p.stain = 0.5;
    }
    else if (lith == 4u) // argillite and shale: dark, maroon to olive, platy
    {
        p.pale = float3(0.215, 0.185, 0.150);
        p.body = float3(0.150, 0.118, 0.098);
        p.iron = float3(0.165, 0.090, 0.070);
        p.varnish = float3(0.070, 0.055, 0.048);
        p.crust = float3(0.085, 0.085, 0.075);
        p.stretch = uint3(0u, 1u, 0u);
    }
    else if (lith == 3u) // limestone: blue grey, bedded
    {
        p.pale = float3(0.42, 0.40, 0.36);
        p.body = float3(0.275, 0.262, 0.235);
        p.iron = float3(0.31, 0.24, 0.165);
        p.stretch = uint3(0u, 1u, 0u);
        p.stain = 0.6;
    }
    p.mean = 0.86 * (0.30 * p.pale + 0.47 * p.body + 0.23 * p.iron) + 0.07 * p.varnish + 0.07 * p.crust;
    return p;
}

RfOut rock_face(QzIn i, LatticePoint3 qj, float3x3 N, uint lith)
{
    RfPalette pal = rf_palette(lith);
    float fp = i.fp;
    float3 n = i.n_geo;
    float sn = dot(i.sun, n);
    float3 st = i.sun - sn * n;
    // shared noises: 32 m stains, 8 m, 2 m, 0.5 m; the last two only where they resolve
    float4 n32 = gnoise3(i.q, 13u, qz_seed(QZ_SLOT_CRMASK));
    float4 n8 = gnoise3(i.q, 11u, qz_seed(QZ_SLOT_WARP));
    float w2 = qz_w(2.0, fp), w05 = qz_w(0.5, fp);
    float4 n2 = w2 > 0.0 ? w2 * gnoise3(i.q, 9u, qz_seed(QZ_SLOT_JMASK_A)) : float4(0.0);
    float4 n05 = w05 > 0.0 ? w05 * gnoise3(i.q, 7u, qz_seed(QZ_SLOT_STREAK)) : float4(0.0);
    float3 warp8 = float3(n8.x, n8.y * 700.0, n8.z * 700.0);
    float3 warp2 = float3(n2.x, n2.y * 180.0, n2.z * 180.0);
    float3 warp05 = float3(n05.x, n05.y * 45.0, n05.z * 45.0);

    float3 eye = -normalize(i.p);
    float3 vt = eye - dot(eye, n) * n;
    float vn = max(dot(eye, n), 0.2);
    float shatter = 1.0;  // how broken the parent block is: slabs stay whole beside rubble
    float3 nf = n;        // the facet, turned towards a joint plane level by level

    static const float SIZE[5] = { 16.0, 4.0, 1.0, 0.25, 0.0625 };
    static const float STEP[5] = { 2.2, 0.62, 0.15, 0.030, 0.006 };   // height range out of the face (m)
    static const float OPEN[5] = { 0.75, 0.24, 0.045, 0.008, 0.002 };  // widest joint opening (m)
    static const float TILT[5] = { 0.10, 0.16, 0.20, 0.22, 0.20 };
    static const float FACE[5] = { 0.38, 0.42, 0.34, 0.24, 0.12 };    // turn towards the joint plane
    static const float TONE[5] = { 0.12, 0.16, 0.16, 0.14, 0.12 };

    float3 tilt = 0.0;
    float tone = 1.0;
    float shade = 1.0;
    float iron = 0.65 * n32.x + 0.50 * n8.x;
    float varnish = 0.0;
    float edge_wet = 0.0; // closeness to an open joint: crusts grow there
    [loop] for (uint l = 0u; l < 5u; ++l)
    {
        float S = SIZE[l];
        float w = qz_w(S, fp);
        if (w > 0.0)
        {
            uint b = 12u - 2u * l;
            uint3 cw = uint3(b) + (l < 3u ? pal.stretch : uint3(0u));
            if (l == 0u) cw.z += 1u;
            // breaks run straight and turn at corners: the warp only bends them slightly
            float3 warp = l == 0u ? warp8 * 520.0 + warp2 * 70.0
                : (l == 1u ? warp8 * 260.0 + warp2 * 60.0
                : (l == 2u ? warp2 * 45.0 + warp05 * 8.0 : warp05 * (l == 3u ? 8.0 : 2.0)));
            RfCell c = rf_cell(qj, warp, cw, l * 0x3c6ef372u, N, n);
            float3 u = float3(rf_u(c.h.x), rf_u(c.h.y), rf_u(c.pair));
            // facet: the block's own face
            float3 t = float3(u.x - 0.5, u.y - 0.5, frac(u.x * 13.7 + u.y * 5.3) - 0.5) * (2.0 * TILT[l]);
            t -= n * dot(t, n);
            tilt += w * t;
            // the face it broke along: one of the three joint planes, the better it lies in the
            // slope the likelier, so neighbouring blocks share lit and shaded directions
            float3 fit = abs(mul(N, n)) + 0.25;
            float3 lot = fit * (0.35 + float3(frac(u.x * 5.7 + u.y), frac(u.y * 6.1 + u.x), frac(u.x * 2.9 + u.y * 8.3)));
            float3 plane = lot.x > lot.y && lot.x > lot.z ? N[0] : (lot.y > lot.z ? N[1] : normalize(N[2] + 0.35 * N[0]));
            plane = dot(plane, n) < 0.0 ? -plane : plane;
            nf = normalize(lerp(nf, plane, w * FACE[l]));
            tone *= 1.0 + w * TONE[l] * (2.0 * frac(u.x * 7.31 + u.y) - 1.0);
            iron += w * (l < 3u ? 0.30 : 0.16) * (2.0 * frac(u.y * 9.17 + u.x) - 1.0);
            if (l == 1u || l == 2u) varnish += w * 0.5 * smoothstep(0.72, 0.80, frac(u.x * 3.3 + u.y * 4.7));
            // the joint between this block and the next
            float open = pal.joints * smoothstep(0.45, 1.0, u.z) * smoothstep(0.45, 1.0, u.z) * shatter;
            // it pinches and swells along its length
            open *= saturate(0.62 + (l < 2u ? 1.5 * n2.x + 1.1 * n05.x : 2.2 * n05.x));
            float wc = OPEN[l] * open;
            float cov = saturate((0.5 * (wc + fp) - c.d) / fp) * min(1.0, wc / fp);
            float ao = open * exp(-c.d / (0.05 * S + 0.5 * fp)) * 0.30;
            edge_wet = max(edge_wet, w * open * exp(-c.d / (0.12 * S)));
            tone *= lerp(0.93, (1.0 - 0.86 * cov) * (1.0 - ao) , w);
            // the step to the next block: its shadow on this one, and the rounded or riser edge
            float dh = c.dh * STEP[l];
            float run = dot(c.dir, st);
            float len = dh > 0.0 && run > 0.0 ? min(dh * run / max(sn, 0.05), 0.45 * S) : 0.0;
            float sh = saturate((len - c.d) / fp + 0.5) * saturate(len / fp);
            float mean_sh = min(0.30, 0.16 * STEP[l] * length(st) / max(sn, 0.05) / S);
            shade *= 1.0 - lerp(mean_sh, sh, w);
            if (dh > 0.0)
            {
                // the riser up to the next block, as wide as this view shows it
                float wide = min(dh * (0.18 + max(-dot(c.dir, vt), 0.0) / vn), 0.35 * S);
                float riser = saturate((wide - c.d) / fp + 0.5) * saturate(wide / fp);
                tilt -= w * riser * 1.6 * c.dir;
            }
            else
                tilt += w * (1.0 - smoothstep(0.0, 0.035 * S + fp, c.d)) * 0.5 * saturate(-c.dh * 2.5) * c.dir;
            if (l == 1u || l == 2u) shatter *= lerp(1.0, 0.25 + 1.1 * smoothstep(0.35, 0.8, frac(u.x * 11.3 + u.y * 2.7)), w);
        }
        else tone *= 0.93;
    }
    // granular relief in the band just above the pixel: two octaves that slide with distance
    float lod = log2(max(fp, 0.0008) * 256.0 * 3.0);
    float fl = floor(lod);
    float grain = 0.0;
    [unroll] for (int k = 1; k <= 2; ++k)
    {
        float lw = fl + float(k);
        float x = lw - lod;
        float gw = saturate(x) * saturate(2.0 - x);
        if (lw >= 1.0 && lw <= 11.0)
        {
            float4 g = gnoise3(i.q, uint(lw), qz_seed(QZ_SLOT_RELIEF));
            float3 gt = g.yzw * exp2(lw) * 0.20 * gw;
            tilt -= gt - n * dot(gt, n);
            grain += gw * g.x;
        }
    }
    tone *= 1.0 + 0.32 * grain;

    // minerals: pale quartz to iron-stained; varnish sheets on some blocks; crust by the joints
    iron = pal.stain * iron + 0.18 * grain;
    float3 col = lerp(pal.pale, pal.body, smoothstep(-0.62, 0.02, iron));
    col = lerp(col, pal.iron, smoothstep(0.12, 0.62, iron));
    float patch = 0.62 * n2.x + 0.50 * n05.x + 0.30 * grain + 0.25 * n8.x;
    varnish = saturate(varnish * 1.6 * smoothstep(-0.22, 0.10, patch));
    col = lerp(col, pal.varnish, 0.86 * varnish);
    float soft = 0.05 + 0.10 * (1.0 - w05);
    float crust = smoothstep(0.23 - soft, 0.23 + soft, patch * 0.9 + 0.20 * edge_wet);
    col = lerp(col, pal.crust, 0.80 * crust);
    // pale green-grey foliose lichen on what is left
    float foliose = smoothstep(0.24, 0.34, -patch - 0.1 * n8.x) * w05;
    col = lerp(col, float3(0.270, 0.272, 0.215), 0.45 * foliose);

    RfOut o;
    o.refl = col * tone / (pal.mean * 0.76);
    o.n = normalize(nf + tilt);
    o.sun = shade;
    return o;
}
