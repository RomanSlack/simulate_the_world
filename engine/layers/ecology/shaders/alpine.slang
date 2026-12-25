// stw-ecology: alpine ground above the closed forest (ADR 0107). Glacier-polished slabs with
// joints and striations, talus, turf with forbs, and lasting snow.
//
// Twin: `Field::mix` in src/alpine.rs decides the same edges for the plants' roots.
// Where each kind lies comes from the landform field (src/alpine.rs: 4 m cells, two layers);
// its edges and everything finer are planet-fixed lattice noise (ADR 0009) on 2^-8 m integer
// ECEF units, faded per octave before it goes under the footprint (ADR 0010). Reflectances are
// measured medians: pink quartzite, dark crust lichen, melting snow. (Taking the pink cast of the
// photos out of the quartzite, a* 6 on their snow, lost 3 of 3 blind pairs: the wall went cement grey.)
// (docs/research/measured-optics.md).
//
// Included by the app resolve. Needs `substrate_sampler` (trilinear) and AlpineFrame fields.

struct AlpineFrame
{
    int4 q;        // xyz: camera ECEF in 2^-8 m units (floor); w bits: 1 near grid, 2 distant ring, 4 shaded floor under real plants
    float4 sub;    // xyz: its fraction; w: snow threshold (falls with a bigger snow year)
    float4 rel;    // xyz: camera minus the grid anchor (m, ECEF axes); w: unused
    float4 east;   // xyz: anchor east; w: 1 / grid width east
    float4 north;  // xyz: anchor north; w: 1 / grid width north
    float4 plane[3];  // joint set A, joint set B, sheeting: direction / spacing (1/m), w camera phase mod 1024
    float4 flow[4];   // horizontal directions 45 deg apart: xyz, w camera phase (m) mod 4096
    float4 far[3];    // rel, east and north of the distant ring
    float4 up;        // xyz: up at the camera, w: its height over the lowest alpine ground (m)
};

struct AlpineGround
{
    float w;        // share of the alpine material in the pixel
    float bare;     // share of it that carries no plants (slab, talus, snow)
    float3 albedo;
    float3 n;
    float rough;
};

uint alp_hash(int3 c, uint seed)
{
    uint3 a = uint3(c);
    uint h = (a.x * 73856093u) ^ (a.y * 19349663u) ^ (a.z * 83492791u) ^ (seed * 0x9e3779b9u);
    h = (h ^ (h >> 16)) * 0x7feb352du;
    h = (h ^ (h >> 15)) * 0x846ca68bu;
    return h ^ (h >> 16);
}

// `alp_hash` of corner k of a cell. Its products are linear in the corner, so a cell forms them
// once: `a` = cell x ALP_K, `b` = a + ALP_K, 19 multiplications for 40 and the same bits.
static const uint3 ALP_K = uint3(73856093u, 19349663u, 83492791u);
uint alp_corner(uint3 a, uint3 b, uint seed, int k)
{
    uint h = ((k & 1) != 0 ? b.x : a.x) ^ ((k & 2) != 0 ? b.y : a.y) ^ ((k & 4) != 0 ? b.z : a.z) ^ (seed * 0x9e3779b9u);
    h = (h ^ (h >> 16)) * 0x7feb352du;
    h = (h ^ (h >> 15)) * 0x846ca68bu;
    return h ^ (h >> 16);
}

float alp_unit(uint h) { return float(h >> 8) / 16777216.0; }

float3 alp_dir(uint h) { return float3(float(h & 1023u), float((h >> 10) & 1023u), float((h >> 20) & 1023u)) / 511.5 - 1.0; }

// Value noise on cells of 2^w units: xyz gradient per cell, w value, about -1 to 1.
float4 alp_noise(int3 q, float3 sub, uint w, uint seed)
{
    int3 c = q >> int(w);
    float3 f = (float3(q & int((1u << w) - 1u)) + sub) / float(1u << w);
    float3 u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    float3 du = 30.0 * f * f * (f * (f - 2.0) + 1.0);
    uint3 a = uint3(c) * ALP_K, b = a + ALP_K;
    float v[8];
    [unroll] for (int k = 0; k < 8; ++k) v[k] = alp_unit(alp_corner(a, b, seed, k)) * 2.0 - 1.0;
    float x00 = lerp(v[0], v[1], u.x), x10 = lerp(v[2], v[3], u.x), x01 = lerp(v[4], v[5], u.x), x11 = lerp(v[6], v[7], u.x);
    float y0 = lerp(x00, x10, u.y), y1 = lerp(x01, x11, u.y);
    float gx = lerp(lerp(v[1] - v[0], v[3] - v[2], u.y), lerp(v[5] - v[4], v[7] - v[6], u.y), u.z);
    float gy = lerp(x10 - x00, x11 - x01, u.z);
    return float4(du * float3(gx, gy, y1 - y0), lerp(y0, y1, u.z));
}

// Weight of a feature of size `cell` metres under footprint fp.
float alp_keep(float cell, float fp) { return 1.0 - smoothstep(0.22, 0.65, fp / cell); }

// One octave at its weight; under the footprint it is neither seen nor evaluated.
float4 alp_octave(int3 q, float3 sub, uint w, uint seed, float keep)
{
    if (keep <= 0.0) return 0.0;
    return alp_noise(q, sub, w, seed) * keep;
}

// Noise on flow coordinates `m` (metres, across and along), which the CPU wraps at 4096 m. The
// scales are powers of two and the lattice wraps with them, or the pattern would jump as the
// camera crosses a wrap.
float alp_noise2(float2 m, float2 scale, uint seed)
{
    float2 x = m * scale;
    int2 c = int2(floor(x)), wrap = int2(4096.0 * scale) - 1;
    float2 f = x - float2(c);
    float2 u = f * f * (3.0 - 2.0 * f);
    int2 c0 = c & wrap, c1 = (c + 1) & wrap;
    float a = alp_unit(alp_hash(int3(c0, 7), seed)), b = alp_unit(alp_hash(int3(c1.x, c0.y, 7), seed));
    float d = alp_unit(alp_hash(int3(c0.x, c1.y, 7), seed)), e = alp_unit(alp_hash(int3(c1, 7), seed));
    return lerp(lerp(a, b, u.x), lerp(d, e, u.x), u.y) * 2.0 - 1.0;
}

float alp_groove(float2 m, float2 scale, uint seed, float keep)
{
    if (keep <= 0.0) return 0.0;
    return alp_noise2(m, scale, seed) * keep;
}

// One size class of talus: the nearest block of a jittered lattice of 2^w units.
// Returns the block's face normal, and in w the distance to its edge in cells (< 0: no block).
float4 alp_block(int3 q, float3 sub, uint w, uint seed, float3 ns, float fill, out float tone)
{
    int half = int(1u << (w - 1u));
    int3 s = q - half;
    int3 c = s >> int(w);
    float3 f = (float3(s & int((1u << w) - 1u)) + sub) / float(1u << w) + 0.5;
    float a = 9.0, b = 9.0;
    float3 da = 0.0, db = 0.0;
    uint ha = 0u;
    uint3 ca = uint3(c) * ALP_K, cb = ca + ALP_K;
    for (int k = 0; k < 8; ++k)
    {
        int3 o = int3(k & 1, (k >> 1) & 1, k >> 2);
        uint h = alp_corner(ca, cb, seed, k);
        float3 d = f - (float3(o) + 0.5 + 0.34 * alp_dir(h));
        // blocks are flat slabs lying on the slope: squash along the normal
        d += ns * (0.9 * dot(d, ns));
        float r = dot(d, d);
        if (r < a) { b = a; db = da; a = r; da = d; ha = h; }
        else if (r < b) { b = r; db = d; }
    }
    float edge = 0.5 * (b - a) / max(length(db - da), 0.05);
    uint h2 = alp_hash(int3(int(ha), 3, 5), seed + 1u);
    tone = alp_unit(h2);
    if (fill < 1.0 && alp_unit(alp_hash(int3(int(ha), 11, 2), seed)) > fill) edge = -1.0;
    // a tilted top face, bevelled toward the edge
    float3 face = ns + 0.55 * alp_dir(h2) + da * (0.9 * (1.0 - smoothstep(0.02, 0.16, edge)));
    return float4(normalize(face), edge);
}

int alp_wrap(int i, int m) { return ((i % m) + m) % m; }

// Outcrops end on joints: every joint block (two steep sets by the sheeting) stands a little
// more or less above the soil than its neighbour. About -0.2 to 0.2.
float alp_blocks(AlpineFrame A, float3 p, float bend, float fp)
{
    float sum = 0.0;
    [unroll] for (int e = 0; e < 2; ++e)
    {
        float z = e == 0 ? 0.25 : 1.0;
        int m = e == 0 ? 256 : 1024;
        int3 id;
        [unroll] for (int k = 0; k < 3; ++k)
            id[k] = alp_wrap(int(floor((A.plane[k].w + dot(A.plane[k].xyz, p)) * z + 0.2 * bend)), m);
        sum += (alp_unit(alp_hash(id, 91u + uint(e))) - 0.5) * (e == 0 ? 0.24 : 0.20) * alp_keep(e == 0 ? 12.0 : 3.0, fp);
    }
    return sum;
}

// A joint plane shows where it cuts the surface. Where the two are nearly parallel its trace is
// a contour line of the ground and draws agate swirls, so it fades out below about 12 degrees.
float alp_cut(float3 plane, float3 ns) { return smoothstep(0.16, 0.42, length(cross(plane, ns))); }

// Joint i of a set, in mean spacings: real spacings vary.
float alp_joint(int i, int wrap, int k) { return float(i) + 0.8 * (alp_unit(alp_hash(int3(alp_wrap(i, wrap), k, 0), 130u)) - 0.5); }

// Broken bedrock: the two steep joint sets and the sheeting at four sizes (x 8, x 2, x 1/2, x 1/6 of
// the base spacing). Every block between the joints rests at its own angle in its own tone, and a
// joint opens and closes along its length: tone or parting per joint set would rule the wall in plaid.
// Adds to the normal offset g; returns the albedo factor.
float alp_fracture(AlpineFrame A, float3 p, float3 ns, float fp, float bend, float fine_bend, float steep, inout float3 g)
{
    float tone = 0.0, dark = 0.0;
    float3 m, cut, x0;
    [unroll] for (int k = 0; k < 3; ++k)
    {
        m[k] = length(A.plane[k].xyz);
        cut[k] = alp_cut(A.plane[k].xyz / m[k], ns);
        x0[k] = A.plane[k].w + dot(A.plane[k].xyz, p);
    }
    [unroll] for (int e = 0; e < 4; ++e)
    {
        float z = e == 0 ? 0.125 : e == 1 ? 0.5 : e == 2 ? 2.0 : 6.0;
        int wrap = e == 0 ? 128 : e == 1 ? 512 : e == 2 ? 2048 : 6144;
        float3 size = 1.0 / (m * z);
        float keep = alp_keep(min(size.x, size.y), fp);
        if (keep > 0.0)
        {
            float3 x = x0 * z + (e < 2 ? 0.16 * bend : 0.14 * bend + 0.08 * fine_bend);
            // Each set is shifted from block to block of the older ones, so its joints end on theirs
            // (corners are T, not X, as in the field; lane cause-rockpattern measured both). A set
            // that runs along the ground does not divide it (alp_cut).
            int3 id = 0, near = 0;
            float3 d3 = 0.0;
            [unroll] for (int k = 0; k < 3; ++k)
            {
                if (k > 0) x[k] += alp_unit(alp_hash(int3(id[0], k == 1 ? 7 : id[1], e), 130u + uint(k)));
                int i = int(floor(x[k] + 0.5));
                int c = x[k] < alp_joint(i, wrap, k) ? i - 1 : i;
                float lo = x[k] - alp_joint(c, wrap, k), hi = alp_joint(c + 1, wrap, k) - x[k];
                id[k] = cut[k] > 0.4 ? alp_wrap(c, wrap) : 0;
                near[k] = alp_wrap(lo < hi ? c : c + 1, wrap);
                d3[k] = min(lo, hi);
            }
            uint h = alp_hash(id, 61u + uint(e));
            float amp = keep * (e == 0 ? 0.50 : e == 1 ? 0.50 : e == 2 ? 0.34 : 0.22) * lerp(0.40, 1.0, steep);
            g += alp_dir(h) * amp;
            tone += (alp_unit(h ^ 0x5bd1u) - 0.5) * lerp(0.16, 0.34, steep) * keep;
            [unroll] for (int k = 0; k < 3; ++k)
            {
                // the nearest joint of this set, and which stretch of it this is (cells of the other two)
                int3 j = id;
                j[k] = near[k];
                uint hj = alp_hash(j, 70u + uint(e * 3 + k));
                float open = (0.03 + 0.11 * alp_unit(hj)) * smoothstep(0.35, 0.65, alp_unit(hj * 31u)) * lerp(0.22, 1.0, steep); // polish keeps them tight
                float d = d3[k], aa = 0.7 * fp / size[k];
                dark = max(dark, (1.0 - smoothstep(0.35 * open, open + aa, d)) * open / (open + aa) * keep * cut[k] * lerp(0.70, 1.0, steep));
            }
        }
    }
    // Beds of about 48 and 12 m run through the whole wall, over the steep joints: a tone each and a
    // shadowed foot. Without them a face is blocks of one size, like scales.
    [unroll] for (int e = 0; e < 2; ++e)
    {
        int wrap = e == 0 ? 32 : 128;
        float z = e == 0 ? 0.03125 : 0.125, size = 1.0 / (m.z * z);
        float keep = steep * cut.z * alp_keep(0.25 * size, fp);
        if (keep > 0.0)
        {
            float x = x0.z * z + 0.05 * bend;
            int i = int(floor(x + 0.5));
            int c = x < alp_joint(i, wrap, 5 + e) ? i - 1 : i;
            float top = (alp_joint(c + 1, wrap, 5 + e) - x) * size, line = e == 0 ? 2.5 : 0.8;
            uint h = alp_hash(int3(alp_wrap(c, wrap), 17, e), 140u);
            tone += (alp_unit(h) - 0.5) * (e == 0 ? 0.44 : 0.34) * keep;
            // the bed above overhangs a little: shade under it, wider than the joints
            dark = max(dark, (1.0 - smoothstep(0.3 * line, line + 0.7 * fp, top)) * line / (line + 0.7 * fp) * keep * (0.35 + 0.65 * alp_unit(h * 31u)));
        }
    }
    return max(0.25, 1.0 + tone) * (1.0 - 0.72 * dark);
}

// Whether the ground at p is high enough for the zone, before any texture is read. The zone is zero
// below the lowest alpine ground; the filter reaches three texels (32 m, or twice the footprint in
// a mip) along each axis, and ground rises at most two metres per metre over that.
bool alp_reaches(AlpineFrame A, float3 p, float fp)
{
    float e = dot(p, A.up.xyz);
    float h = A.up.w + e + (dot(p, p) - e * e) * 7.84e-8; // the planet curves away: 1 / (2 R)
    return h > -9.0 * max(fp, 32.0);
}

AlpineGround alpine_ground(AlpineFrame A, float3 p, float3 ns, float3 up, float fp)
{
    AlpineGround o;
    o.w = 0.0; o.bare = 0.0; o.albedo = 0.1; o.n = ns; o.rough = 0.9;
    if (A.q.w == 0) return o;
    // the 4 m grid where it reaches, the 32 m ring beyond it
    float3 r = A.rel.xyz + p, rf = A.far[0].xyz + p;
    float2 uv = float2(dot(r, A.east.xyz) * A.east.w, dot(r, A.north.xyz) * A.north.w) + 0.5;
    float2 uf = float2(dot(rf, A.far[1].xyz) * A.far[1].w, dot(rf, A.far[2].xyz) * A.far[2].w) + 0.5;
    float inside = min(min(uv.x, uv.y), min(1.0 - uv.x, 1.0 - uv.y));
    float k_near = (A.q.w & 1) != 0 ? smoothstep(0.0, 0.06, inside) : 0.0;
    float inside_far = min(min(uf.x, uf.y), min(1.0 - uf.x, 1.0 - uf.y));
    float k_far = (A.q.w & 2) != 0 ? smoothstep(0.0, 0.06, inside_far) : 0.0;
    float4 zone = 0.0, land = 0.0;
    if (k_far > 0.0 && k_near < 1.0)
    {
        float lod = log2(max(fp / 32.0, 1.0));
        zone = alpine_far.SampleLevel(substrate_sampler, float3(uf, 1.0), lod);
        zone.x *= k_far;
        land = alpine_far.SampleLevel(substrate_sampler, float3(uf, 0.0), lod);
    }
    if (k_near > 0.0)
    {
        float lod = log2(max(fp / 4.0, 1.0));
        zone = lerp(zone, alpine_field.SampleLevel(substrate_sampler, float3(uv, 1.0), lod), k_near);
        land = lerp(land, alpine_field.SampleLevel(substrate_sampler, float3(uv, 0.0), lod), k_near);
    }
    float w = zone.x;
    if (w < 0.004) return o;

    float3 qf = A.sub.xyz + p * 256.0;
    float3 fl = floor(qf);
    int3 q = A.q.xyz + int3(fl);
    float3 sub = qf - fl;
    // breakup shared by every edge: 32 m to 12 cm
    float4 n13 = alp_octave(q, sub, 13u, 1u, alp_keep(32.0, fp));
    float4 n11 = alp_octave(q, sub, 11u, 2u, alp_keep(8.0, fp));
    float4 n9 = alp_octave(q, sub, 9u, 3u, alp_keep(2.0, fp));
    float4 n7 = alp_octave(q, sub, 7u, 4u, alp_keep(0.5, fp));
    float4 n5 = alp_octave(q, sub, 5u, 5u, alp_keep(0.125, fp));
    float4 n3 = alp_octave(q, sub, 3u, 6u, alp_keep(0.031, fp));
    float4 n1 = 0.0; // only the shaded floor reads it
    if ((A.q.w & 4) != 0) n1 = alp_octave(q, sub, 1u, 7u, alp_keep(0.0078, fp));
    float brk = 0.24 * n13.w + 0.34 * n11.w + 0.40 * n9.w + 0.22 * n7.w + 0.08 * n5.w;
    float nu = dot(ns, up);
    float green = zone.w; // plant cover of the 30 m July albedo
    // An edge is as wide as the breakup too small to draw: the variance of every faded octave and
    // of the joint blocks goes into its softness (0.46: standard deviation of a unit smoothstep).
    float4 gone = 1.0 - pow(float4(alp_keep(32.0, fp), alp_keep(8.0, fp), alp_keep(2.0, fp), alp_keep(0.5, fp)), 2.0);
    float brk_var = dot(gone, float4(0.0063, 0.0126, 0.0174, 0.0053));
    float2 blocks_gone = 1.0 - pow(float2(alp_keep(12.0, fp), alp_keep(3.0, fp)), 2.0);
    float soft = sqrt(0.035 * 0.035 + 4.7 * (0.0196 * brk_var + dot(blocks_gone, float2(0.0048, 0.0033))));
    float soft_b = sqrt(0.035 * 0.035 + 4.7 * 0.0576 * brk_var);
    float soft_s = 0.030 + 0.015 * smoothstep(0.5, 8.0, fp);

    float rock = land.x + 0.14 * brk + alp_blocks(A, p, n13.w, fp) - 0.30 - 0.44 * green + 0.22 * (1.0 - smoothstep(0.60, 0.78, nu));
    float slab = smoothstep(-soft, soft, rock);
    float steep = 1.0 - smoothstep(0.66, 0.82, nu);
    float talus = smoothstep(-soft_b, soft_b, land.y + 0.24 * brk - 0.28 - 0.40 * green);
    // blocks shed from an outcrop lie along its foot
    talus = max(talus, smoothstep(-0.13, -0.03, rock) * smoothstep(-0.15, 0.25, n9.w + 0.5 * n11.w)) * (1.0 - slab);
    float snow = smoothstep(-soft_s, soft_s, land.z + 0.045 * n13.w + 0.022 * n11.w + 0.008 * n9.w - A.sub.w)
               * smoothstep(0.36, 0.52, nu);
    float turf = saturate(1.0 - slab - talus);
    bool open = snow < 1.0; // nothing shows through whole snow

    // --- turf: sedges and forbs over dark soil, wetter and greener in the hollows
    float lush = saturate(0.10 + 0.60 * green + 0.45 * land.w + 0.35 * n11.w + 0.25 * n9.w);
    float3 leaf = lerp(float3(0.128, 0.112, 0.052), float3(0.076, 0.098, 0.039), lush);
    leaf *= 1.0 + 0.22 * n9.w + 0.26 * n7.w + 0.24 * n5.w + 0.20 * n3.w;
    float worn = smoothstep(0.30, 0.55, -brk + 0.25 * n5.w + 0.10 - 0.35 * lush);
    float3 soil = float3(0.125, 0.092, 0.064) * (1.0 + 0.35 * n5.w + 0.35 * n3.w);
    float3 rho_t = leaf;
    float3 n_t = -(0.10 * n9.xyz + 0.16 * n7.xyz + 0.12 * n5.xyz);
    // Low scrub (juniper, dwarf willow, currant) in clumps of a few metres.
    {
        float keep = alp_keep(2.0, fp);
        if (open && keep > 0.0 && slab + talus < 0.995)
        {
            float tone;
            float4 c = alp_block(q, sub, 10u, 81u, ns, 0.10 + 0.30 * smoothstep(-0.2, 0.4, n13.w + 0.4 * n11.w), tone);
            float in_ = smoothstep(0.02, 0.12, c.w + 0.16 * n9.w - 0.05 + 0.10 * n7.w + 0.08 * n5.w) * keep;
            rho_t = lerp(rho_t, lerp(float3(0.046, 0.058, 0.025), float3(0.074, 0.088, 0.038), tone) * (1.0 + 0.4 * n5.w + 0.4 * n3.w), 0.85 * in_);
            n_t += in_ * 0.7 * (c.xyz - ns) - in_ * 0.35 * n7.xyz;
            worn *= 1.0 - in_;
        }
    }
    // Where the grass and flower layers stand as plants (whole to 34 m, gone at 58 m) the ground
    // between them is the shaded floor, not a second painted sward (lane place-meadow).
    float stand = (A.q.w & 4) == 0 ? 0.0 : 1.0 - smoothstep(34.0, 58.0, length(p));
    rho_t = lerp(rho_t, lerp(leaf, soil, 0.5) * (1.0 + 0.45 * n3.w + 0.40 * n1.w), stand);
    n_t -= stand * (0.30 * n3.xyz + 0.25 * n1.xyz);
    // Plants as cushions of three sizes (1 m, 25 cm, 6 cm), each with its own colour and a
    // dark gap round it; the gap's share of the mean is given back to the crowns.
    if (open && slab + talus < 0.995)
    {
        [unroll] for (int k = 0; k < 3; ++k)
        {
            uint tw = 8u - 2u * uint(k);
            float keep = alp_keep(float(1u << tw) / 256.0, fp) * (1.0 - (k == 0 ? 0.6 : 1.0) * stand);
            if (keep > 0.0)
            {
                float tone;
                float4 c = alp_block(q, sub, tw, 71u + uint(k), ns, 1.0, tone);
                float gap = 1.0 - smoothstep(-0.10, 0.30, c.w + 0.16 * n5.w + 0.14 * n3.w);
                float amp = k == 0 ? 0.40 : 0.75;
                rho_t *= 1.0 + keep * amp * (0.80 * (tone - 0.5) + (k == 0 ? 0.31 : 0.28) - 0.85 * gap);
                rho_t *= lerp(1.0, float3(1.22, 1.0, 0.86), keep * (k == 0 ? 0.6 : 0.35) * (frac(tone * 13.0) - 0.5));
                n_t += (0.55 * keep) * (c.xyz - ns);
            }
        }
    }
    rho_t = lerp(max(rho_t, 0.006), soil, worn);
    // forbs in flower: patches of one kind, single heads near, their mean far
    float bloom = smoothstep(0.05, 0.45, n13.w + 0.5 * n11.w) * lush * (1.0 - worn);
    if ((A.q.w & 4) != 0) bloom *= smoothstep(3200.0, 4200.0, length(p)); // nearer, `flowers` draws them
    {
        // patches of 16 m with borders as ragged as the ground
        uint kind = alp_hash((q + int3(2600.0 * n11.xyz + 900.0 * n9.xyz)) >> 12, 21u) & 3u;
        float3 petal = kind == 0u ? float3(0.55, 0.36, 0.02) : kind == 1u ? float3(0.52, 0.50, 0.44) : kind == 2u ? float3(0.13, 0.11, 0.38) : float3(0.50, 0.09, 0.03);
        uint h = alp_hash(q >> 3, 22u);
        float head = alp_unit(h) < 0.05 ? alp_keep(0.031, fp) : 0.0;
        rho_t = lerp(rho_t, petal, bloom * lerp(0.03, head, alp_keep(0.031, fp)));
    }

    // --- polished slab
    float3 rho_s = 0.0, n_s = 0.0;
    float rough_s = 0.55;
    if (open && slab > 0.0)
    {
        float body = 1.0 + 0.10 * n13.w + 0.12 * n11.w + 0.10 * n9.w + 0.07 * n7.w + 0.08 * n5.w + 0.12 * n3.w;
        // iron skins the polish in patches of metres, rust red beside bare pink quartzite
        float iron = smoothstep(0.0, 0.45, n11.w - 0.4 * n13.w + 0.35 * n9.w);
        rho_s = lerp(float3(0.390, 0.312, 0.268), float3(0.335, 0.182, 0.112), 0.75 * iron) * body;
        // joints: three plane sets, bent a little by the 8 m and 2 m noise
        float crack = 0.0;
        int3 plate = 0;
        [unroll] for (int k = 0; k < 3; ++k)
        {
            float x = A.plane[k].w + dot(A.plane[k].xyz, p) + (k == 2 ? 0.10 : 0.22) * n11.w + 0.05 * n9.w + 0.02 * n7.w;
            float id = floor(x);
            uint h = alp_hash(int3(int(id) & 1023, k, k == 2 ? 0 : int(floor(0.5 * n13.w + 0.5))), 31u);
            float m = length(A.plane[k].xyz);
            float cut = alp_cut(A.plane[k].xyz / m, ns);
            float d = (0.5 - abs(x - id - 0.5)) / m;      // metres to the nearest joint
            float side = x - id > 0.5 ? 1.0 : -1.0;
            float width = (0.008 + 0.036 * alp_unit(h)) * smoothstep(-0.55, 0.35, n9.w + 0.5 * n7.w + 0.3);
            float c = (1.0 - smoothstep(0.0, width + 0.7 * fp, d)) * min(1.0, width / (0.7 * fp + 1e-4) + 0.0);
            crack = max(crack, c * cut);
            // rounded shoulders by the joint, and each plate rests at its own small tilt
            float round = (1.0 - smoothstep(0.0, 0.32, d)) * alp_keep(0.45, fp) * cut;
            n_s += A.plane[k].xyz / m * (side * 0.55 * round);
            plate[k] = cut > 0.4 ? int(id) & 1023 : 0;
        }
        uint hp = alp_hash(plate, 33u);
        n_s += alp_dir(hp) * (0.10 * alp_keep(1.7, fp));
        rho_s *= 1.0 + 0.22 * (alp_unit(hp) - 0.5) * alp_keep(1.7, fp);
        // Walls are not polished: broken, greyer, stained down the face.
        rho_s = lerp(rho_s, float3(0.090, 0.077, 0.069) * body * (1.0 + 0.25 * n11.w) + 0.35 * iron * float3(0.10, 0.03, 0.0), 0.8 * steep);
        rho_s *= alp_fracture(A, p, ns, fp, n11.w + 0.6 * n13.w, n9.w, steep, n_s);
        // where the ice plucked instead of polished: angular facets of half a metre and a decimetre
        float plucked = smoothstep(0.02, 0.32, n11.w + 0.7 * n9.w + 0.3 * n7.w - 0.2 * n13.w) * (1.0 - steep);
        [unroll] for (int e = 0; e < 2; ++e)
        {
            uint tw = e == 0 ? 7u : 5u;
            float keep = plucked * alp_keep(e == 0 ? 0.5 : 0.125, fp);
            if (keep > 0.0)
            {
                float tone;
                float4 c = alp_block(q, sub, tw, 95u + uint(e), ns, 1.0, tone);
                n_s += (0.75 * keep) * (c.xyz - ns);
                rho_s *= 1.0 + keep * (0.34 * (tone - 0.5) - 0.16 * (1.0 - smoothstep(0.0, 0.10, c.w)));
            }
        }
        // striations and grooves along the old ice flow (two nearest of four directions)
        float2 fd = zone.yz * 2.0 - 1.0;
        float3 f3 = A.east.xyz * fd.x + A.north.xyz * fd.y;
        float str = 0.0;
        [unroll] for (int j = 0; j < 4; ++j)
        {
            float al = abs(dot(f3, A.flow[j].xyz)) / max(length(f3), 1e-3);
            float share = smoothstep(0.80, 0.97, al);
            if (share > 0.0)
            {
                float4 ac = A.flow[(j + 2) & 3];
                float along = A.flow[j].w + dot(A.flow[j].xyz, p), across = ac.w + dot(ac.xyz, p);
                float g0 = alp_groove(float2(across, along), float2(4.0, 0.125), 41u, alp_keep(0.25, fp));
                float g1 = alp_groove(float2(across, along), float2(16.0, 0.5), 42u, alp_keep(0.0625, fp));
                float g2 = alp_groove(float2(across, along), float2(64.0, 1.0), 43u, alp_keep(0.0156, fp));
                str += share * (0.5 * g0 + 0.35 * g1 + 0.3 * g2);
                n_s += ac.xyz * (share * (0.10 * g0 + 0.10 * g1 + 0.09 * g2));
            }
        }
        rho_s *= 1.0 + 0.16 * str * (1.0 - plucked);
        // dark crust lichen where water lingers; the polished crowns stay clean
        float lichen = (1.0 - 0.6 * steep) * smoothstep(0.16, 0.42, 0.45 * n9.w + 0.40 * n7.w + 0.30 * n5.w + 0.25 * n3.w - 0.14);
        rho_s = lerp(rho_s, float3(0.128, 0.107, 0.072) * (1.0 + 0.4 * n3.w), lerp(0.34, 0.50, steep) * lichen);
        n_s -= 0.10 * n9.xyz + 0.07 * n7.xyz + 0.05 * n5.xyz + 0.05 * n3.xyz;
        // what the joints, lichen and partings take from the mean once they are too small to draw
        rho_s *= lerp(1.0, 0.74, smoothstep(0.3, 5.0, fp));
        // soil and sedge fill the joints on gentle ground, shadow fills them on steep faces
        rho_s = lerp(rho_s, lerp(rho_s * 0.18, leaf * 0.7, smoothstep(0.75, 0.92, nu) * smoothstep(0.0, 0.35, n9.w + 0.6 * n5.w)), 0.92 * crack);
        rough_s = lerp(0.5, 0.9, saturate(lichen + crack));
    }

    // --- talus: four size classes, big blocks over small, sorted into chutes down the slope
    float3 rho_b = 0.0, n_b = ns;
    if (open && talus > 0.0)
    {
        float shade = 1.0, got = 0.0, kept = 0.0;
        float3 col = float3(0.268, 0.212, 0.180);
        // streaks 4 m wide and 64 m long along the two nearest of four fixed directions
        float3 fall = ns - up * dot(ns, up);
        float fall_l = length(fall), chute = 0.0;
        [unroll] for (int f = 0; f < 4; ++f)
        {
            float share = smoothstep(0.71, 0.98, abs(dot(fall, A.flow[f].xyz)) / max(fall_l, 1e-3)) * smoothstep(0.25, 0.42, fall_l);
            if (share > 0.0)
            {
                float4 ac = A.flow[(f + 2) & 3];
                float2 at = float2(ac.w + dot(ac.xyz, p), A.flow[f].w + dot(A.flow[f].xyz, p));
                chute += share * alp_groove(at, float2(0.25, 0.015625), 47u, alp_keep(4.0, fp));
            }
        }
        [unroll] for (int k = 0; k < 4; ++k)
        {
            uint bw = 11u - 2u * uint(k);              // 8 m, 2 m, 0.5 m, 12 cm
            float cell = float(1u << bw) / 256.0;
            float keep = alp_keep(cell, fp);
            if (keep > 0.0 && got < 0.99)
            {
                float tone;
                float4 b = alp_block(q, sub, bw, 51u + uint(k), ns,
                    k == 0 ? 0.40 * saturate(0.35 + n13.w + 0.8 * chute) : k == 1 ? 0.25 + 0.35 * saturate(0.5 + n13.w + chute) : k == 2 ? 0.60 : 0.55, tone);
                if (b.w > 0.0)
                {
                    float take = keep * (1.0 - got);
                    float3 t = lerp(float3(0.190, 0.168, 0.152), float3(0.372, 0.284, 0.238), tone) * (0.80 + 0.45 * frac(tone * 7.0));
                    rho_b += take * t * lerp(0.30, 1.0, smoothstep(-0.02, 0.12, b.w)) * lerp(0.80, 1.0, smoothstep(0.0, 0.22, b.w));
                    n_b += take * 1.6 * (b.xyz - ns);
                    got += take;
                }
            }
        }
        rho_b += (1.0 - got) * col * (0.80 + 0.22 * n9.w + 0.22 * n11.w);
        rho_b *= 1.0 + 0.10 * n7.w + 0.12 * n3.w - 0.22 * chute; // coarse chutes are the darker ones
        n_b -= 0.10 * (n5.xyz + n3.xyz);
        n_b = normalize(n_b);
    }

    o.albedo = rho_t * turf + rho_s * slab + rho_b * talus;
    float3 g = n_t * turf + n_s * slab;
    o.n = normalize(lerp(ns, n_b, talus) + g - ns * dot(g, ns));
    o.rough = lerp(0.92, rough_s, slab);

    // --- lasting snow: old, granular, dirty at the edge, sun cups half a metre across
    if (snow > 0.0)
    {
        float cups = 0.5 * n7.w + 0.6 * n9.w;
        float dirt = saturate(0.30 + 0.5 * n11.w + 0.4 * n9.w + 0.3 * n5.w) * (1.0 - 0.6 * smoothstep(0.0, 0.10, land.z - A.sub.w));
        float3 s = lerp(float3(0.70, 0.705, 0.70), float3(0.40, 0.35, 0.30), 0.55 * dirt) * (1.0 + 0.10 * cups);
        float3 gs = 0.16 * n9.xyz + 0.14 * n7.xyz + 0.03 * n5.xyz;
        o.albedo = lerp(o.albedo, s, snow);
        o.n = normalize(lerp(o.n, normalize(ns - gs + ns * dot(gs, ns)), snow));
        o.rough = lerp(o.rough, 0.7, snow);
    }
    o.albedo = clamp(o.albedo, 0.008, 0.85);
    o.w = w;
    o.bare = saturate(slab + talus + snow);
    return o;
}
