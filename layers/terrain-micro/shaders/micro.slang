// terrain-micro: ground detail on the terrain drawn this frame (terrain-micro-0002,
// prefiltered sub-pixel grains terrain-micro-0003).
//
// The ground is H = T + max(0, max_{o in S} h_o) - m (CPU twin: src/ground.rs):
//   T    terrain: the surface in vis.depth, locally a plane through the pixel's terrain
//        point whose slope is a depth finite difference over about 0.5 m (continuous
//        from pixel to pixel, so rays never jump between neighbouring base planes)
//   h_o  octave o's grains at full height, integer-keyed on a lattice of cell d_o in the
//        region's tangent plane; the camera's lattice cell and offset come from the CPU
//        in f64, so every position here is camera-relative and small (no absolute
//        heights: S17's precision stripes)
//   S    the octaves drawn as geometry: groups of octaves (same size) whose grains are
//        at least GEOM_PX (4 px) at the LOD camera's footprint. Finer octaves are
//        statistics (src/tables.rs: mean albedo, Lambert factors). A group cross-fades
//        from its statistics to its geometry over a footprint factor of at most 2: the
//        pixel is mix(A, B, g), A drawn with S, B with S and the group. Neither A nor B
//        depends on the footprint, so the image is continuous in the LOD camera
//   m    mean of the max term with every octave drawn: one constant
// Because H is a max over octaves, the first hit of a ray with H is the earliest of
// its hits with each octave alone: each octave is marched only through its own thin
// shell, coarse to fine, and a finer octave is skipped once the ray has hit something
// above its shell. B's hit is the earlier of A's hit and the cross-fading group's.

static const float PI = 3.14159265;
static const uint KIND_ROCK = 0;
static const uint KIND_SAND = 1;
static const uint KIND_CRUMB = 5;
static const uint ROWS_PER_LEVEL = 6;    // tables.rs
static const float SUN_BINS = 8.0;

struct Oct {
    float4 a;   // d, cell, occupancy per slot, h_ratio
    float4 b;   // angular, pe, kind, slots
    float4 c;   // elong min, elong max, bury min, bury max
    float4 x;   // hmax (m), log2(d) of its group, log2 of its cross-fade factor, group index
};

struct MicroFrame {
    float4 c2e[3];   // rows: camera axes -> region ENU
    float4 e2w[3];   // rows: region ENU -> ECEF axes
    float4 proj;     // tan(fov_x / 2), tan(fov_y / 2), near (m), pixel angle (rad)
    float4 res;      // w, h, 1 / w, 1 / h
    float4 jit;      // jitter x, y (px), mode (0 off, 1 on), shadows (0 / 1)
    float4 lod;      // xyz: camera the octave weights are computed from, minus the camera (ENU, m)
    float4 sun;      // xyz: direction to the sun (ENU)
    uint4 iflags;    // n octaves, region seed, n lithologies, max march steps
    float4 misc;     // log2 GEOM_PX (size in px at which a group starts to become geometry), trace (1: grid traversal, 0: fixed-step march), incidence floor of the LOD footprint, soft shadow ramp half-width (px of footprint; 0: binary)
    float4 shd;      // shadow march: step (x grain size), min shadow-casting grain size (px), max steps per octave, mode (0: fixed steps per pixel, 1: exact at quarter resolution, casters >= shd.y px)
    int4 cam[16];    // per octave: camera lattice cell xy, offset in the cell xy (f32 bits)
};

[[vk::binding(0, 0)]] ConstantBuffer<MicroFrame> F;
[[vk::binding(1, 0)]] StructuredBuffer<Oct> octs;
[[vk::binding(2, 0)]] StructuredBuffer<float4> rc;    // 0..3 lith (rgb, cumulative p), 4 (sat, val, var, lichen), 5 (matrix rgb, 0)
[[vk::binding(3, 0)]] StructuredBuffer<float4> tbl;   // tables.rs gpu_rows: (m_all, groups), then 6 rows per level
[[vk::binding(4, 0)]] Texture2D<float> vis_depth;     // reversed Z, 0 = nothing drawn
[[vk::binding(5, 0)]] [[vk::image_format("rgba16f")]] WTexture2D<float4> gb_surface;
[[vk::binding(6, 0)]] [[vk::image_format("rgba16f")]] WTexture2D<float4> gb_material;
[[vk::binding(7, 0)]] StructuredBuffer<float4> probe_in;     // x, y (camera-relative ENU, m), foot (<= 0: every weight 1), 0
[[vk::binding(8, 0)]] RWStructuredBuffer<float4> probe_out;  // 2 per point: (h, top octave, id bits, 0), (albedo rgb, 0)
[[vk::binding(9, 0)]] Texture2D<float4> terrain_normal;      // terrain.normal: 0.5 + 0.5 x the normal terrain shaded with (ECEF), w 1
// Quarter-resolution sun shadows (terrain-micro-0005): micro_main writes its material to
// the private pre-material (binding 6) and its hit distance per pixel; shadow_main rebuilds
// the ray of every even pixel and traces its hit exactly through the casters of at least
// shd.y px; apply_main multiplies the sun factor by the depth-weighted upsampled result.
// (Writing the shadow request from micro_main crashed the NVIDIA 595 shader compiler.)
[[vk::binding(12, 0)]] [[vk::image_format("r32f")]] WTexture2D<float> hit_t_w;        // full: hit distance (< 0: none)
[[vk::binding(10, 0)]] [[vk::image_format("r32f")]] WTexture2D<float> hit_ta_w;       // full: A's hit distance (without the cross-fading group)
[[vk::binding(11, 0)]] Texture2D<float> hit_ta;
[[vk::binding(20, 0)]] [[vk::image_format("rgba32ui")]] WTexture2D<uint4> hit_id_w;     // full: A's grain id, B's grain id, top octaves (A | B << 8, 255: none), 0
[[vk::binding(21, 0)]] Texture2D<uint4> hit_id;
[[vk::binding(15, 0)]] [[vk::image_format("rgba32f")]] WTexture2D<float4> sh_vis_w;   // quarter: visibility, t, 0, 0
[[vk::binding(16, 0)]] Texture2D<float4> sh_vis;
[[vk::binding(17, 0)]] Texture2D<float> hit_t;
[[vk::binding(18, 0)]] Texture2D<float4> pre_material;
[[vk::binding(19, 0)]] [[vk::image_format("rgba16f")]] WTexture2D<float4> out_material;

// ---------------------------------------------------------------- hashing ----
uint lowbias32(uint x0) {
    uint x = x0;
    x ^= x >> 16; x *= 0x7feb352du; x ^= x >> 15; x *= 0x846ca68bu; x ^= x >> 16;
    return x;
}
uint hash4(uint a, int b, int c, uint d) {
    return lowbias32(a ^ lowbias32(asuint(b) ^ lowbias32(asuint(c) ^ lowbias32(d))));
}
float u01(uint h) { return float(h >> 8) * (1.0 / 16777216.0); }
float rnd(uint h, uint k) { return u01(lowbias32(h ^ (k * 0x9E3779B9u))); }
float b8(uint h, uint k) { return float((h >> (8u * k)) & 255u) * (1.0 / 255.0); }

float vnoise(float2 p, uint seed) {
    float2 i = floor(p);
    float2 f = p - i;
    int2 ii = int2(i);
    float2 u = f * f * (3.0 - 2.0 * f);
    float a = rnd(hash4(seed, ii.x, ii.y, 3u), 0u);
    float b = rnd(hash4(seed, ii.x + 1, ii.y, 3u), 0u);
    float c = rnd(hash4(seed, ii.x, ii.y + 1, 3u), 0u);
    float d = rnd(hash4(seed, ii.x + 1, ii.y + 1, 3u), 0u);
    return lerp(lerp(a, b, u.x), lerp(c, d, u.x), u.y);
}

// 3D value noise in [-0.5, 0.5] with its gradient (per unit of p), quintic fade
// (terrain-micro-0005). Lattice values from integer hashes; zero mean.
float4 vnoise3g(float3 p, uint seed) {
    float3 i = floor(p);
    float3 f = p - i;
    int3 c = int3(i);
    float3 u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    float3 du = 30.0 * f * f * (f * (f - 2.0) + 1.0);
    float v[8];
    for (uint k = 0; k < 8u; k++) {
        int3 o = int3(int(k & 1u), int((k >> 1) & 1u), int(k >> 2));
        uint hk = lowbias32(seed ^ (uint(c.x + o.x) * 0x8DA6B343u) ^ (uint(c.y + o.y) * 0xD8163841u) ^ (uint(c.z + o.z) * 0xCB1AB31Fu));
        v[k] = u01(hk) - 0.5;
    }
    float x00 = lerp(v[0], v[1], u.x), x10 = lerp(v[2], v[3], u.x);
    float x01 = lerp(v[4], v[5], u.x), x11 = lerp(v[6], v[7], u.x);
    float y0 = lerp(x00, x10, u.y), y1 = lerp(x01, x11, u.y);
    float val = lerp(y0, y1, u.z);
    float dx = lerp(lerp(v[1] - v[0], v[3] - v[2], u.y), lerp(v[5] - v[4], v[7] - v[6], u.y), u.z) * du.x;
    float dy = lerp(x10 - x00, x11 - x01, u.z) * du.y;
    float dz = (y1 - y0) * du.z;
    return float4(val, dx, dy, dz);
}

// Rock surface texture (terrain-micro-0005), in the block's own frame so it stays on the
// block: p = rotated offset from its centre (m) and its height (m). Returns (albedo factor,
// relief gradient xy in ENU per metre). Every term is zero-mean noise faded in from 4 to 2
// footprints (ADR 0010: no shimmer, rule 4: the block's mean albedo and slope hold), so the
// statistics tables (built from the untextured CPU twin) stay valid.
//   speckle and chips: one 3D noise per octave, 32 mm down to 0.5 mm (mineral grains 0.5
//     to 5 mm, materials README): the value modulates albedo, the gradient is relief of
//     height 0.15 x the cell
//   bedding bands: 3 to 30 mm, one plane per block (siltstone and shale stronger)
float3 rock_tex(uint o, Grain g, float2 x, float hm, float foot, uint li) {
    float2 rel = x - g.ctr;
    float2 lr = float2(g.rot.x * rel.x + g.rot.y * rel.y, -g.rot.y * rel.x + g.rot.x * rel.y);
    float3 p = float3(lr, hm);
    uint sd = lowbias32(g.id ^ 0x5BD1E995u);
    float fac = 0.0;
    float2 grad = float2(0.0, 0.0);
    // one noise evaluation per octave serves both: its value is mineral speckle, its
    // gradient the chips (height 0.15 x the cell)
    float c = 0.032;
    for (uint k = 0; k < 7u; k++) {
        float w = saturate((c / foot - 2.0) * 0.5);
        if (w > 0.0) {
            float4 nz = vnoise3g(p / c, sd + k * 0x9E3779B9u);
            fac += w * 0.22 * nz.x;
            float2 gl = nz.yz * 0.15;
            grad += w * float2(g.rot.x * gl.x - g.rot.y * gl.y, g.rot.y * gl.x + g.rot.x * gl.y);
        }
        c *= 0.5;
    }
    // bedding: a plane per block, tilted up to about 35 deg from the block's base
    float3 bn = normalize(float3(b8(sd, 0u) - 0.5, b8(sd, 1u) - 0.5, 1.2));
    float lam = 0.003 * exp2(3.3 * b8(sd, 2u));
    float wb = saturate((lam / foot - 4.0) * 0.25);
    float bamp = li == 3u ? 0.10 : 0.2;
    if (wb > 0.0) {
        float warp = vnoise3g(p / (6.0 * lam), sd ^ 77u).x * 2.0;
        fac += wb * bamp * sin(6.2831853 * (dot(p, bn) / lam + warp));
    }
    return float3(max(1.0 + fac, 0.2), grad);
}

// cost counters (debug mode, FrameOpts::count): grain-function evaluations per pixel
static uint n_march;
static uint n_bisect;
static uint n_shadow;

// ------------------------------------------------------------------ grains ---
struct Grain {
    float h;      // height above T (m, before the weight)
    uint id;
    float2 lq;    // local normalized coordinates
    float hz;     // height scale (m)
    float2 ctr;   // centre, camera-relative (m)
    float2 rot;   // (cos, sin) of the rotation
    bool found;
};

static const float2 FACET_DIRS[5] = { float2(1.0, 0.0), float2(0.309, 0.951), float2(-0.809, 0.588), float2(-0.809, -0.588), float2(0.309, -0.951) };
// Edge rounding (terrain-micro-0005): the faces of a block meet through a quadratic
// smooth minimum of width EDGE_K (shape units) instead of a hard crease. smin is concave
// and nondecreasing in each argument, so the shape stays concave (Newton in `trace`)
// and never exceeds the hard minimum (the shell bound shmax holds).
static const float EDGE_K = 0.08;
// smooth minimum and the weight of a in it (d smin / d a)
float2 smin_w(float a, float b) {
    float d = a - b;
    float h = max(EDGE_K - abs(d), 0.0);
    return float2(min(a, b) - h * h / (4.0 * EDGE_K), clamp(0.5 - d / (2.0 * EDGE_K), 0.0, 1.0));
}

float grain_shape(Oct od, uint gh, uint h2, float2 q) {
    uint h3 = lowbias32(gh ^ 0x68E31DA4u);
    uint kind = uint(od.b.z);
    float e = lerp(od.c.x, od.c.y, b8(h2, 2u));
    float2 v = float2(q.x, q.y / e);
    float s = 1.0 - dot(v, v);
    if (s <= 0.0) return -2.0;
    float dome = pow(s, od.b.y);
    float ang = od.b.x;
    if (ang > 0.0) {
        uint h4 = lowbias32(gh ^ 0x2C1B3C6Du);
        float hp = 0.92 + 0.3 * ((b8(h3, 0u) - 0.5) * v.x + (b8(h3, 1u) - 0.5) * v.y);
        uint nf = kind == KIND_ROCK ? 5u : 2u;
        for (uint k = 0; k < nf; k++) {
            float g = 0.9 + 1.6 * b8(h4, k & 3u);
            float t = 0.85 + 0.3 * b8(h3, (k + 2u) & 3u);
            hp = smin_w(hp, t + g * 0.25 - g * dot(v, FACET_DIRS[k])).x;
        }
        dome = lerp(dome, smin_w(dome * 1.25, hp).x, ang);
    }
    if (kind == KIND_CRUMB) {
        dome *= 0.85 + 0.15 * (v.x * (b8(h3, 0u) - 0.5) + v.y * (b8(h3, 1u) - 0.5)) * 4.0;
    }
    return dome;
}

// Octave o at camera-relative x: the highest grain above thr (m) among the 4 quadrant
// cells x slots.
Grain octave_eval(uint o, float2 x, float thr) {
    Oct od = octs[o];
    Grain best;
    best.h = thr; best.id = 0u; best.lq = float2(0.0); best.hz = 0.0; best.ctr = float2(0.0); best.rot = float2(1.0, 0.0); best.found = false;
    int4 cc4 = F.cam[o];
    float2 frac = float2(asfloat(cc4.z), asfloat(cc4.w));
    float cell = od.a.y;
    float2 q = (frac + x) / cell;
    float2 fq = floor(q);
    float2 fr = q - fq;
    int ox = fr.x < 0.5 ? -1 : 0;
    int oy = fr.y < 0.5 ? -1 : 0;
    int2 ci = cc4.xy + int2(fq);
    uint slots = uint(od.b.w);
    uint seed_o = F.iflags.y ^ (o * 0x51ED27u);
    float shmax = uint(od.b.z) == KIND_CRUMB ? 1.6 : 1.3;
    for (int j = 0; j < 2; j++) {
        for (int i = 0; i < 2; i++) {
            int2 off = int2(ox + i, oy + j);
            int2 cc = ci + off;
            for (uint s = 0; s < slots; s++) {
                // no `continue` in Slang loops: it hangs after naga (journal 2026-12-10)
                uint gh = hash4(seed_o, cc.x, cc.y, s);
                if (u01(gh) < od.a.z) {
                    uint h1 = lowbias32(gh ^ 0x9E3779B9u);
                    uint h2 = lowbias32(gh ^ 0x85EBCA6Bu);
                    float d = od.a.x * exp2(-b8(h2, 0u));
                    float hz = od.a.w * d;
                    float bury = lerp(od.c.z, od.c.w, b8(h2, 1u));
                    float a = 0.5 * d;
                    float2 jit = float2(float(h1 & 65535u), float(h1 >> 16u)) * (1.0 / 65536.0);
                    float2 ctr = (fq + float2(off) + jit) * cell - frac;
                    float2 rel = x - ctr;
                    if (hz * (shmax - bury) > best.h && dot(rel, rel) < a * a) {
                        float2 rv = float2(b8(h2, 3u) - 0.5 + 1e-3, b8(gh, 1u) - 0.5);
                        float2 cs = rv / length(rv);
                        float2 lq = float2(cs.x * rel.x + cs.y * rel.y, -cs.y * rel.x + cs.x * rel.y) / a;
                        float sh = grain_shape(od, gh, h2, lq);
                        float h = hz * (sh - bury);
                        if (sh >= -1.0 && h > best.h) {
                            best.h = h; best.id = gh; best.lq = lq; best.hz = hz; best.ctr = ctr; best.rot = cs; best.found = true;
                        }
                    }
                }
            }
        }
    }
    return best;
}

// grain_shape with its gradient in local coordinates q: (shape, d/dq.x, d/dq.y), shape
// < -1 outside the outline (terrain-micro-0004). The shape is concave inside its outline
// (s^pe with pe < 1 of a concave s, minimum of planes, convex combinations), which the
// Newton root search in `trace` relies on.
float3 grain_shape_g(Oct od, uint gh, uint h2, float2 q) {
    uint h3 = lowbias32(gh ^ 0x68E31DA4u);
    uint kind = uint(od.b.z);
    float e = lerp(od.c.x, od.c.y, b8(h2, 2u));
    float2 v = float2(q.x, q.y / e);
    float s = 1.0 - dot(v, v);
    if (s <= 0.0) return float3(-2.0, 0.0, 0.0);
    float dome = pow(s, od.b.y);
    float2 gd = (-2.0 * od.b.y * dome / max(s, 1e-6)) * v;
    float ang = od.b.x;
    if (ang > 0.0) {
        uint h4 = lowbias32(gh ^ 0x2C1B3C6Du);
        float2 tilt = float2(b8(h3, 0u) - 0.5, b8(h3, 1u) - 0.5);
        float hp = 0.92 + 0.3 * (tilt.x * v.x + tilt.y * v.y);
        float2 gp = 0.3 * tilt;
        uint nf = kind == KIND_ROCK ? 5u : 2u;
        for (uint k = 0; k < nf; k++) {
            float g = 0.9 + 1.6 * b8(h4, k & 3u);
            float t = 0.85 + 0.3 * b8(h3, (k + 2u) & 3u);
            float pk = t + g * 0.25 - g * dot(v, FACET_DIRS[k]);
            float2 sw = smin_w(hp, pk);
            hp = sw.x;
            gp = sw.y * gp - (1.0 - sw.y) * g * FACET_DIRS[k];
        }
        float d125 = dome * 1.25;
        float2 sm = smin_w(d125, hp);
        float mm = sm.x;
        float2 gm = sm.y * 1.25 * gd + (1.0 - sm.y) * gp;
        dome = lerp(dome, mm, ang);
        gd = lerp(gd, gm, ang);
    }
    if (kind == KIND_CRUMB) {
        float2 tl = float2(b8(h3, 0u) - 0.5, b8(h3, 1u) - 0.5);
        float c = 0.85 + 0.15 * (v.x * tl.x + v.y * tl.y) * 4.0;
        gd = gd * c + dome * 0.6 * tl;
        dome *= c;
    }
    return float3(dome, gd.x, gd.y / e);
}

struct THit {
    float t;
    Grain g;
    bool found;
};

// First hit of the ray x(t) = org + dir t (camera-relative, m), height hs(t) = A + B t
// (grain units) with octave o's grains, t in [tlo, thi] (terrain-micro-0004). Walks the
// dual cells (squares around lattice corners: a point there sees exactly the 2 x 2 cells
// octave_eval looks at) in ray order; each cell's grains are tested once, when the cell
// first joins a visited dual cell, on their whole outline chord; inside the chord the
// first root of hs - h is found by Newton from the left, which never overshoots on a
// concave grain and stops at once when the ray passes over it. Stops when the next dual
// cell starts beyond the best hit. tol: height tolerance per metre of t. skip: a grain id
// to ignore (a sun-facing point on a grain cannot be shadowed by that grain: the solid is
// convex), 0 for none.
THit trace(uint o, float2 org, float2 dir, float A, float B, float tlo, float thi, float tol, uint skip) {
    Oct od = octs[o];
    THit best;
    best.t = thi; best.found = false;
    best.g.h = 0.0; best.g.id = 0u; best.g.lq = float2(0.0); best.g.hz = 0.0; best.g.ctr = float2(0.0); best.g.rot = float2(1.0, 0.0); best.g.found = false;
    int4 cc4 = F.cam[o];
    float2 frac = float2(asfloat(cc4.z), asfloat(cc4.w));
    float cell = od.a.y;
    float2 q0 = (frac + org + dir * tlo) / cell;
    float2 dq = dir / cell;
    int2 k = int2(floor(q0 + 0.5));
    int2 sg = int2(dq.x >= 0.0 ? 1 : -1, dq.y >= 0.0 ? 1 : -1);
    float2 inv = float2(1.0 / max(abs(dq.x), 1e-20), 1.0 / max(abs(dq.y), 1e-20));
    float2 tmax = tlo + (float2(k) + 0.5 * float2(sg) - q0) * float2(sg) * inv;
    uint slots = uint(od.b.w);
    uint seed_o = F.iflags.y ^ (o * 0x51ED27u);
    float shmax = uint(od.b.z) == KIND_CRUMB ? 1.6 : 1.3;
    int axis = -1;
    float tc = tlo;
    for (int it = 0; it < 48 && tc < best.t; it++) {
        int nnew = axis < 0 ? 4 : 2;
        for (int c = 0; c < nnew; c++) {
            int2 cc;
            if (axis < 0) cc = k - 1 + int2(c & 1, c >> 1);
            else if (axis == 0) cc = int2(sg.x > 0 ? k.x : k.x - 1, k.y - 1 + c);
            else cc = int2(k.x - 1 + c, sg.y > 0 ? k.y : k.y - 1);
            int2 ca = cc4.xy + cc;
            for (uint s = 0; s < slots; s++) {
                uint gh = hash4(seed_o, ca.x, ca.y, s);
                n_march++;
                if (u01(gh) < od.a.z && gh != skip) {
                    uint h1 = lowbias32(gh ^ 0x9E3779B9u);
                    uint h2 = lowbias32(gh ^ 0x85EBCA6Bu);
                    float d = od.a.x * exp2(-b8(h2, 0u));
                    float hz = od.a.w * d;
                    float bury = lerp(od.c.z, od.c.w, b8(h2, 1u));
                    float hmx = hz * (shmax - bury);
                    float a = 0.5 * d;
                    float2 jit = float2(float(h1 & 65535u), float(h1 >> 16u)) * (1.0 / 65536.0);
                    float2 ctr = (float2(cc) + jit) * cell - frac;
                    float2 rv = float2(b8(h2, 3u) - 0.5 + 1e-3, b8(gh, 1u) - 0.5);
                    float2 cs = rv / length(rv);
                    float e = lerp(od.c.x, od.c.y, b8(h2, 2u));
                    float2 r0 = org - ctr;
                    float2 u0 = float2(cs.x * r0.x + cs.y * r0.y, -cs.y * r0.x + cs.x * r0.y) / a;
                    float2 ud = float2(cs.x * dir.x + cs.y * dir.y, -cs.y * dir.x + cs.x * dir.y) / a;
                    float2 v0 = float2(u0.x, u0.y / e);
                    float2 vd = float2(ud.x, ud.y / e);
                    // outline chord: |v0 + vd t| < 1
                    float qa = dot(vd, vd);
                    float qb = dot(v0, vd);
                    float qc = dot(v0, v0) - 1.0;
                    float ts = tlo;
                    float te = best.t;
                    if (qa > 1e-12) {
                        float disc = qb * qb - qa * qc;
                        if (disc > 0.0) {
                            float sq = sqrt(disc);
                            ts = max(ts, (-qb - sq) / qa);
                            te = min(te, (-qb + sq) / qa);
                        } else {
                            te = ts - 1.0;
                        }
                    } else if (qc >= 0.0) {
                        te = ts - 1.0;
                    }
                    // the ray is above the grain's bound outside this range
                    float ttop = (hmx - A) / B;
                    if (B < 0.0) ts = max(ts, ttop); else te = min(te, ttop);
                    float t = ts;
                    float smax = 0.5 * (te - ts);
                    bool go = ts < te;
                    for (int nt = 0; nt < 8 && go; nt++) {
                        float3 sh = grain_shape_g(od, gh, h2, u0 + ud * t);
                        n_bisect++;
                        float f = A + B * t - hz * (max(sh.x, -1.0) - bury);
                        float fp = B - hz * dot(sh.yz, ud);
                        if (f <= tol * max(t, 1e-4)) {
                            go = false;
                            if (t < best.t) {
                                best.t = t; best.found = true;
                                best.g.h = A + B * t; best.g.id = gh; best.g.lq = u0 + ud * t; best.g.hz = hz; best.g.ctr = ctr; best.g.rot = cs; best.g.found = true;
                            }
                        } else if (fp >= 0.0) {
                            go = false;   // convex: the ray only rises above the grain from here
                        } else {
                            // Newton, at most half the chord per step: block walls are not
                            // concave, and a full step from a flat apron jumped the whole
                            // block at grazing view (the 979 stipple: rays hit the grains
                            // behind it, deep inside the block, which then shadowed them)
                            t += min(-f / fp, smax);
                            go = t < te;
                        }
                    }
                }
            }
        }
        bool sx = tmax.x < tmax.y;
        tc = sx ? tmax.x : tmax.y;
        if (sx) { k.x += sg.x; tmax.x += inv.x; axis = 0; } else { k.y += sg.y; tmax.y += inv.y; axis = 1; }
    }
    return best;
}

// Soft sun visibility through octave o (terrain-micro-0005): `trace` with a ramp over
// the clearance of the ray above each grain instead of a binary hit (a prefilter, and the
// sun disc's penumbra). A copy of `trace` so the primary ray keeps its exact code.
float trace_soft(uint o, float2 org, float2 dir, float A, float B, float tlo, float thi, float tol, uint skip, float sk, float foot, float w) {
    // ramp half-width (grain units) at distance t along the ray: k pixel footprints (the
    // prefilter) or the sun's half-angle (0.267 deg) times the distance (the penumbra),
    // whichever is wider
    float hwmax = max(sk * foot, 0.00466 * thi) / w;
    float vis = 1.0;
    Oct od = octs[o];
    THit best;
    best.t = thi; best.found = false;
    best.g.h = 0.0; best.g.id = 0u; best.g.lq = float2(0.0); best.g.hz = 0.0; best.g.ctr = float2(0.0); best.g.rot = float2(1.0, 0.0); best.g.found = false;
    int4 cc4 = F.cam[o];
    float2 frac = float2(asfloat(cc4.z), asfloat(cc4.w));
    float cell = od.a.y;
    float2 q0 = (frac + org + dir * tlo) / cell;
    float2 dq = dir / cell;
    int2 k = int2(floor(q0 + 0.5));
    int2 sg = int2(dq.x >= 0.0 ? 1 : -1, dq.y >= 0.0 ? 1 : -1);
    float2 inv = float2(1.0 / max(abs(dq.x), 1e-20), 1.0 / max(abs(dq.y), 1e-20));
    float2 tmax = tlo + (float2(k) + 0.5 * float2(sg) - q0) * float2(sg) * inv;
    uint slots = uint(od.b.w);
    uint seed_o = F.iflags.y ^ (o * 0x51ED27u);
    float shmax = uint(od.b.z) == KIND_CRUMB ? 1.6 : 1.3;
    int axis = -1;
    float tc = tlo;
    for (int it = 0; it < 48 && tc < best.t && vis > 0.0; it++) {
        int nnew = axis < 0 ? 4 : 2;
        for (int c = 0; c < nnew; c++) {
            int2 cc;
            if (axis < 0) cc = k - 1 + int2(c & 1, c >> 1);
            else if (axis == 0) cc = int2(sg.x > 0 ? k.x : k.x - 1, k.y - 1 + c);
            else cc = int2(k.x - 1 + c, sg.y > 0 ? k.y : k.y - 1);
            int2 ca = cc4.xy + cc;
            for (uint s = 0; s < slots; s++) {
                uint gh = hash4(seed_o, ca.x, ca.y, s);
                n_march++;
                if (u01(gh) < od.a.z && gh != skip) {
                    uint h1 = lowbias32(gh ^ 0x9E3779B9u);
                    uint h2 = lowbias32(gh ^ 0x85EBCA6Bu);
                    float d = od.a.x * exp2(-b8(h2, 0u));
                    float hz = od.a.w * d;
                    float bury = lerp(od.c.z, od.c.w, b8(h2, 1u));
                    float hmx = hz * (shmax - bury);
                    float a = 0.5 * d;
                    float2 jit = float2(float(h1 & 65535u), float(h1 >> 16u)) * (1.0 / 65536.0);
                    float2 ctr = (float2(cc) + jit) * cell - frac;
                    float2 rv = float2(b8(h2, 3u) - 0.5 + 1e-3, b8(gh, 1u) - 0.5);
                    float2 cs = rv / length(rv);
                    float e = lerp(od.c.x, od.c.y, b8(h2, 2u));
                    float2 r0 = org - ctr;
                    float2 u0 = float2(cs.x * r0.x + cs.y * r0.y, -cs.y * r0.x + cs.x * r0.y) / a;
                    float2 ud = float2(cs.x * dir.x + cs.y * dir.y, -cs.y * dir.x + cs.x * dir.y) / a;
                    float2 v0 = float2(u0.x, u0.y / e);
                    float2 vd = float2(ud.x, ud.y / e);
                    // outline chord: |v0 + vd t| < 1
                    float qa = dot(vd, vd);
                    float qb = dot(v0, vd);
                    float qc = dot(v0, v0) - 1.0;
                    float ts = tlo;
                    float te = best.t;
                    if (qa > 1e-12) {
                        float disc = qb * qb - qa * qc;
                        if (disc > 0.0) {
                            float sq = sqrt(disc);
                            ts = max(ts, (-qb - sq) / qa);
                            te = min(te, (-qb + sq) / qa);
                        } else {
                            te = ts - 1.0;
                        }
                    } else if (qc >= 0.0) {
                        te = ts - 1.0;
                    }
                    // the ray is above the grain's bound outside this range
                    float ttop = (hmx + hwmax - A) / B;
                    if (B < 0.0) ts = max(ts, ttop); else te = min(te, ttop);
                    float t = ts;
                    float smax = 0.5 * (te - ts);
                    bool go = ts < te;
                    for (int nt = 0; nt < 8 && go; nt++) {
                        float3 sh = grain_shape_g(od, gh, h2, u0 + ud * t);
                        n_bisect++;
                        float f = A + B * t - hz * (max(sh.x, -1.0) - bury);
                        float fp = B - hz * dot(sh.yz, ud);
                        float hw = max(sk * foot, 0.00466 * t) / w;
                        if (f <= tol * max(t, 1e-4)) {
                            go = false;
                            // entering the grain: its depth one ramp width further in and
                            // at the middle of the chord (thin casters are not half lit), or where the
                            // ray starts if it starts inside
                            float t2 = t + min(2.0 * hw / max(-fp, 1e-6), 0.5 * max(te - t, 0.0));
                            float tm = 0.5 * (t + max(te, t));
                            float3 s2 = grain_shape_g(od, gh, h2, u0 + ud * t2);
                            float3 sm = grain_shape_g(od, gh, h2, u0 + ud * tm);
                            float f2 = min(f, min(A + B * t2 - hz * (max(s2.x, -1.0) - bury), A + B * tm - hz * (max(sm.x, -1.0) - bury)));
                            vis = min(vis, hw > 0.0 ? saturate(0.5 + 0.5 * min(f2, 0.0) / hw) : 0.0);
                            if (vis <= 0.0) best.t = t;
                        } else {
                            vis = min(vis, hw > 0.0 ? saturate(0.5 + 0.5 * f / hw) : 1.0);
                            if (fp >= 0.0) go = false;   // convex: the ray only rises above the grain from here
                        }
                        if (go) {
                            t += min(-f / fp, smax);   // as `trace`
                            go = t < te;
                        }
                    }
                }
            }
        }
        bool sx = tmax.x < tmax.y;
        tc = sx ? tmax.x : tmax.y;
        if (sx) { k.x += sg.x; tmax.x += inv.x; axis = 0; } else { k.y += sg.y; tmax.y += inv.y; axis = 1; }
    }
    return vis;
}

float grain_h(uint o, Grain g, float2 x) {
    Oct od = octs[o];
    uint h2 = lowbias32(g.id ^ 0x85EBCA6Bu);
    float d = od.a.x * exp2(-b8(h2, 0u));
    float bury = lerp(od.c.z, od.c.w, b8(h2, 1u));
    float2 rel = x - g.ctr;
    float2 cs = g.rot;
    float a = 0.5 * d;
    float2 lq = float2(cs.x * rel.x + cs.y * rel.y, -cs.y * rel.x + cs.x * rel.y) / a;
    float sh = grain_shape(od, g.id, h2, lq);
    if (sh < -1.0) sh = 0.0;
    return g.hz * (sh - bury);
}

float3 grain_albedo(uint o, Grain g, float2 x) {
    uint kind = uint(octs[o].b.z);
    if (kind == KIND_ROCK) {
        float u = rnd(g.id, 70u);
        uint nl = F.iflags.z;
        uint li = 0u;
        for (uint k = 0; k < nl; k++) { if (u >= rc[k].w) li = k + 1u; }
        li = min(li, nl - 1u);
        float3 fresh = rc[li].rgb;
        float yl = dot(fresh, float3(0.2126, 0.7152, 0.0722));
        float4 rx = rc[4];
        float gain = rx.y * (1.0 - 0.5 * rx.z + rx.z * rnd(g.id, 71u));
        float3 c = (yl + (fresh - yl) * rx.x) * gain;
        float lc = rx.w;
        if (lc > 0.0) {
            float sc = g.hz * 1.2;
            float2 pl = x - g.ctr;
            float off = float(g.id & 255u);
            float n1 = vnoise(pl / sc + float2(off, off), g.id) * 0.65 + vnoise(pl / (sc * 0.3), g.id ^ 5u) * 0.35;
            float cover = smoothstep(1.0 - lc - 0.06, 1.0 - lc + 0.06, n1);
            float3 lcol = rnd(g.id, 72u) > 0.5 ? float3(0.30, 0.33, 0.10) : float3(0.035, 0.035, 0.03);
            c = lerp(c, lcol, cover);
        }
        return c;
    }
    if (kind == KIND_SAND) {
        float r = rnd(g.id, 84u);
        float3 m = r > 0.8 ? float3(0.10, 0.09, 0.08) : float3(0.42, 0.38, 0.32);
        return m * (0.8 + 0.4 * rnd(g.id, 85u));
    }
    return rc[5].rgb * (0.75 + 0.5 * rnd(g.id, 86u));
}

// Footprint (m) the level of detail is chosen from: the LOD camera's pixel footprint at
// the terrain point, stretched by the incidence on the base plane (terrain-micro-0005).
// Without the stretch a grain of GEOM_PX pixels across is well under a pixel tall at
// grazing views and is point-sampled (ADR 0010: prefilter). Floored at incidence misc.z.
float lod_foot(float3 p0, float3 nb, float pixang) {
    float3 v = p0 - F.lod.xyz;
    float d = length(v);
    float inc = max(abs(dot(nb, v)) / max(d, 1e-9), F.misc.z);
    float iso = max(d * pixang, 1e-9);
    // The stretch never takes a pixel past the footprint where the coarsest group is
    // fully geometry: beyond it lies level 0 and the "no detail" switch, whose shading
    // (terrain's own) differs from level 0's at noisy depth normals and popped.
    float x0 = exp2(octs[0].x.y - F.misc.x - octs[0].x.z);
    return max(iso, min(iso / inc, x0));
}

// cross-fade of octave o's group at footprint foot: 0 statistics, 1 geometry
float fade(uint o, float foot) {
    float4 x = octs[o].x;
    return saturate((x.y - F.misc.x - log2(foot)) / x.z);
}

// value i (0..7) of the 8 per-sun-bin values starting at row r
float tbl8(uint r, int i) {
    float4 v = tbl[r + uint(i >> 2)];
    int j = i & 3;
    return j == 0 ? v.x : (j == 1 ? v.y : (j == 2 ? v.z : v.w));
}
// linear in sun elevation (bins at (i + 0.5) / 8 x 90 deg), clamped at the end bins
float tbl_sun(uint r, float mu) {
    float x = clamp(asin(saturate(mu)) * (2.0 / PI) * SUN_BINS - 0.5, 0.0, SUN_BINS - 1.0);
    int i = min(int(floor(x)), int(SUN_BINS) - 2);
    return lerp(tbl8(r, i), tbl8(r, i + 1), x - float(i));
}

// ------------------------------------------------------------- the pass ------
float3 enu(float3 v) { return float3(dot(F.c2e[0].xyz, v), dot(F.c2e[1].xyz, v), dot(F.c2e[2].xyz, v)); }
float3 to_ecef(float3 v) { return float3(dot(F.e2w[0].xyz, v), dot(F.e2w[1].xyz, v), dot(F.e2w[2].xyz, v)); }
float3 from_ecef(float3 w) { return F.e2w[0].xyz * w.x + F.e2w[1].xyz * w.y + F.e2w[2].xyz * w.z; }

// camera-axes position of the terrain at pixel p (w = 0: nothing drawn)
float4 pos_at(int2 p) {
    float d = vis_depth.Load(int3(p, 0));
    if (d <= 0.0) return float4(0.0);
    float2 ndc = float2((float(p.x) + 0.5) * F.res.z * 2.0 - 1.0, 1.0 - (float(p.y) + 0.5) * F.res.w * 2.0);
    float zf = F.proj.z / d;
    return float4(ndc.x * F.proj.x * zf, ndc.y * F.proj.y * zf, -zf, 1.0);
}

// Base tangent from finite differences at +-r px; one-sided where a side is sky or a
// depth jump (silhouette).
float3 tangent(int2 p, float4 c, int2 step) {
    int2 lim = int2(int(F.res.x) - 1, int(F.res.y) - 1);
    float4 a = pos_at(clamp(p + step, int2(0), lim));
    float4 b = pos_at(clamp(p - step, int2(0), lim));
    float zc = -c.z;
    bool okA = a.w > 0.0 && abs(-a.z - zc) < 0.5 * zc;
    bool okB = b.w > 0.0 && abs(-b.z - zc) < 0.5 * zc;
    if (okA && okB) return a.xyz - b.xyz;
    if (okA) return a.xyz - c.xyz;
    if (okB) return c.xyz - b.xyz;
    return float3(0.0);
}

struct Hit {
    float t;        // along the (normalized) ray
    int top;        // octave of the top grain, -1 = matrix
    Grain g;
};

// Ray geometry shared by the march, the shading and the shadows.
struct Ray {
    float3 dir;     // normalized, ENU
    float t0;       // where the ray meets the base plane
    float a;        // d(height above the base plane) / dt, < 0
    float lxy;      // horizontal length of dir
    float m;        // geometry offset (m_all x steep)
    float steep;    // height scale on steep ground
    float pixang;
};

// Sun visibility at a hit through the grains of octaves o0..o1 (binary per octave).
float shadow(Ray r, Hit hit, float as_, uint o0, uint o1) {
    if (as_ <= 0.0) return 0.0;
    float3 xh = r.dir * hit.t;
    float hs0 = r.a * (hit.t - r.t0) + r.m;
    float sxy = length(F.sun.xy);
    float vis = 1.0;
    for (uint o = o0; o < o1 && vis > 0.0; o++) {
        float w = r.steep;
        Oct od = octs[o];
        float topo = w * od.x.x;
        float tex = (topo - hs0) / as_;
        // grains smaller than shd.y px cast no resolved shadow
        bool small = od.a.x < F.shd.y * hit.t * r.pixang;
        int steps = hs0 >= topo || small ? 0 : clamp(int(ceil(tex * sxy / (F.shd.x * od.a.x))), 1, int(F.shd.z));
        float dtau = tex / float(max(steps, 1));
        bool blocked = false;
        for (int i = 1; i <= steps && !blocked; i++) {
            float tau = dtau * float(i);
            float hs = hs0 + as_ * tau;
            Grain g = octave_eval(o, xh.xy + F.sun.xy * tau, hs / w);
            n_shadow++;
            if (g.found) blocked = true;
        }
        if (blocked) vis = 0.0;
    }
    return vis;
}

struct Shade {
    float3 n;       // ENU
    float disp;     // along the ray (m)
    float3 ratio;   // albedo ratio (normalized, tables.rs)
    float sun;      // direct-sun factor
};


[shader("compute")]
[numthreads(8, 8, 1)]
void micro_main(uint3 gid: SV_DispatchThreadID) {
    int2 px = int2(gid.xy);
    if (px.x >= int(F.res.x) || px.y >= int(F.res.y)) return;
    n_march = 0u;
    n_bisect = 0u;
    n_shadow = 0u;
    float4 c = pos_at(px);
    if (c.w <= 0.0) {
        hit_t_w.Store(uint2(px), -1.0);
        gb_surface.Store(uint2(px), float4(0.0));
        gb_material.Store(uint2(px), float4(1.0, 1.0, 1.0, 1.0));
        return;
    }
    float zc = -c.z;
    float pixang = F.proj.w;
    // base plane: slope over about 0.5 m of ground, at most 64 px
    int rr = int(clamp(round(0.5 / (zc * pixang)), 2.0, 64.0));
    float3 tx = tangent(px, c, int2(rr, 0));
    float3 ty = tangent(px, c, int2(0, -rr));
    float3 nb_cam = cross(tx, ty);
    float3 p0 = enu(c.xyz);
    float3 nb = float3(0.0, 0.0, 1.0);
    if (dot(nb_cam, nb_cam) > 0.0) {
        nb = normalize(enu(nb_cam));
        if (dot(nb, p0) > 0.0) nb = -nb;   // face the camera
    }
    // jittered view ray (normalized, ENU)
    float2 ndc = float2((float(px.x) + 0.5 + F.jit.x) * F.res.z * 2.0 - 1.0, 1.0 - (float(px.y) + 0.5 + F.jit.y) * F.res.w * 2.0);
    float3 dir = normalize(enu(float3(ndc.x * F.proj.x, ndc.y * F.proj.y, -1.0)));
    float nd = dot(nb, dir);
    float steep = smoothstep(0.25, 0.45, nb.z);
    bool on = F.jit.z > 0.5 && nd < -1e-6 && steep > 0.0;
    if (!on) {
        hit_t_w.Store(uint2(px), -1.0);
        gb_surface.Store(uint2(px), float4(to_ecef(nb), 0.0));
        gb_material.Store(uint2(px), float4(1.0, 1.0, 1.0, -1.0));
        return;
    }
    // level of detail from the LOD camera's footprint at the terrain point
    float foot = lod_foot(p0, nb, pixang);
    uint n = F.iflags.x;
    uint oS = n;          // octaves 0..oS are geometry in full
    float g = 0.0;        // cross-fade of the group starting at oS
    for (uint o = 0; o < n; o++) {
        if (oS == n) {
            float f = fade(o, foot);
            if (f < 1.0) { oS = o; g = f; }
        }
    }
    // Level 0 and nothing cross-fading: the ground is exactly the base (ratio 1, sun
    // factor 1), so say "no detail" and let material resolve keep terrain's own shading
    // (the app's depth-derivative normal is noisy from orbit; dividing by it sparkled).
    if (oS == 0u && g == 0.0) {
        hit_t_w.Store(uint2(px), -1.0);
        gb_surface.Store(uint2(px), float4(to_ecef(nb), 0.0));
        gb_material.Store(uint2(px), float4(1.0, 1.0, 1.0, -1.0));
        return;
    }
    uint oT = oS;         // end of the cross-fading group
    for (uint o = oS; o < n; o++) {
        if (octs[o].x.w == octs[oS].x.w) oT = o + 1u;
    }
    uint lvl = oS < n ? uint(octs[oS].x.w) : uint(tbl[0].y);

    Ray r;
    r.dir = dir;
    r.t0 = dot(nb, p0) / nd;
    r.a = nd / nb.z;
    r.lxy = length(dir.xy);
    r.steep = steep;
    r.m = tbl[0].x * steep;
    r.pixang = pixang;
    float mu = dot(nb, F.sun.xyz);
    float as_ = mu / nb.z;

    // One march over octaves 0..oEnd, coarse to fine, each through its own shell
    // [-m, steep hmax - m] and only up to the earliest hit so far. A's hit is the hit
    // before the cross-fading group (octaves oS..oT); B's includes it.
    int maxs = int(F.iflags.w);
    Hit hit;
    hit.t = r.t0 - r.m / r.a;   // the matrix plane, m below the terrain
    hit.top = -1;
    Hit ha = hit;
    uint nseg = g > 0.0 ? 2u : 1u;
    for (uint seg = 0; seg < nseg; seg++) {
    uint o0 = seg == 0u ? 0u : oS;
    uint o1 = seg == 0u ? oS : oT;
    for (uint o = o0; o < o1; o++) {
        float w = r.steep;
        Oct od = octs[o];
        float te = r.t0 + (w * od.x.x - r.m) / r.a;
        bool use_trace = F.misc.y > 0.5;
        if (use_trace && te < hit.t) {
            // grid traversal with per-grain Newton intersection (terrain-micro-0004);
            // height tolerance 0.05 px of footprint
            THit th = trace(o, float2(0.0), r.dir.xy, (r.m - r.a * r.t0) / w, r.a / w, max(te, 0.0), hit.t, 0.05 * r.pixang / w, 0u);
            if (th.found) { hit.t = th.t; hit.top = int(o); hit.g = th.g; }
        }
        // Lateral step: at most 0.25 d, and at most k sqrt(d foot(t)) so a ray that grazes a
        // block misses at most about one pixel of it (a step of 0.25 d drew sawtooth
        // silhouettes on blocks within a metre of the camera). Steps never exceed `maxs`:
        // when they would, they widen so the march still reaches the end of the shell.
        bool live = !use_trace && te < hit.t;
        float tend = hit.t;
        float tp = te;
        bool done = false;
        int i = 0;
        for (; live && !done && tp < tend && i < maxs; i++) {
            float ft = max(tp * r.pixang, 1e-6);
            float stepl = min(0.25 * od.a.x, F.lod.w * sqrt(od.a.x * ft));
            float dtt = max(stepl / max(r.lxy, 1e-4), (tend - tp) / float(maxs - i));
            float t = min(tp + dtt, tend);
            float hs = r.a * (t - r.t0) + r.m;
            Grain gr = octave_eval(o, (r.dir * t).xy, hs / w);
            n_march++;
            if (gr.found) {
                // bisect down to `bisect_px` pixels at this distance
                int kb = clamp(int(ceil(log2((t - tp) * r.lxy / (F.sun.w * ft)))), 1, 8);
                float lo = tp;
                float hi = t;
                Grain gb = gr;
                for (int k = 0; k < kb; k++) {
                    float mid = 0.5 * (lo + hi);
                    float hm = r.a * (mid - r.t0) + r.m;
                    Grain g2 = octave_eval(o, (r.dir * mid).xy, hm / w);
                    n_bisect++;
                    if (g2.found) { hi = mid; gb = g2; } else { lo = mid; }
                }
                hit.t = hi;
                hit.top = int(o);
                hit.g = gb;
                done = true;
            }
            tp = t;
        }
    }
    if (seg == 0u) ha = hit;
    }

    hit_t_w.Store(uint2(px), hit.t);
    hit_ta_w.Store(uint2(px), ha.t);
    hit_id_w.Store(uint2(px), uint4(ha.top >= 0 ? ha.g.id : 0u, hit.top >= 0 ? hit.g.id : 0u, uint(ha.top >= 0 ? ha.top : 255) | (uint(hit.top >= 0 ? hit.top : 255) << 8u), 0u));

    // Shade A (level lvl, geometry 0..oS) and, while a group cross-fades, B (level
    // lvl + 1, geometry 0..oT) in one loop; B reuses A's normal, albedo and shadow when
    // the group was not hit, and then only marches the group's own shadow.
    bool same = hit.top == ha.top && hit.t == ha.t;
    uint nk = g > 0.0 ? 2u : 1u;
    float3 n_acc = float3(0.0);
    float disp = 0.0;
    float3 ratio = float3(0.0);
    float sun = 0.0;
    float3 nrm = nb;
    float3 alb = float3(0.0);
    float vis = 1.0;
    for (uint k = 0; k < nk; k++) {
        Hit h = k == 0u ? ha : hit;
        uint lv = lvl + k;
        uint row = 1u + lv * ROWS_PER_LEVEL;
        float4 norm = tbl[row];
        bool fresh = k == 0u || !same;
        if (fresh) {
            nrm = nb;
            alb = tbl[row + 1u].xyz;
            if (h.top >= 0) {
                uint o = uint(h.top);
                float3 xh = r.dir * h.t;
                float e = max(h.t * r.pixang, 1e-3 * octs[o].a.x);
                float w = r.steep;
                float hxp = grain_h(o, h.g, xh.xy + float2(e, 0.0));
                float hxm = grain_h(o, h.g, xh.xy - float2(e, 0.0));
                float dhx = w * (hxp - hxm) / (2.0 * e);
                float dhy = w * (grain_h(o, h.g, xh.xy + float2(0.0, e)) - grain_h(o, h.g, xh.xy - float2(0.0, e))) / (2.0 * e);
                alb = grain_albedo(o, h.g, xh.xy);
                if (uint(octs[o].b.z) == KIND_ROCK) {
                    uint li = 0u;
                    float u = rnd(h.g.id, 70u);
                    for (uint q = 0; q < F.iflags.z; q++) { if (u >= rc[q].w) li = q + 1u; }
                    // footprint on the face: stretched by the incidence (as materials)
                    float3 n0 = normalize(float3(nb.x / nb.z - dhx, nb.y / nb.z - dhy, 1.0));
                    float ft = max(h.t * r.pixang, 1e-6) / max(abs(dot(n0, r.dir)), 0.2);
                    float3 tx = rock_tex(o, h.g, xh.xy, 0.5 * (hxp + hxm), ft, li);
                    alb *= tx.x;
                    dhx += w * tx.y;
                    dhy += w * tx.z;
                }
                nrm = normalize(float3(nb.x / nb.z - dhx, nb.y / nb.z - dhy, 1.0));
            }
            vis = 1.0;
        } else if (h.top < 0) {
            alb = tbl[row + 1u].xyz;   // the matrix's statistics change with the level
        }
        float lit = h.top >= 0 ? dot(nrm, F.sun.xyz) : mu;
        uint s0 = fresh ? 0u : oS;
        uint s1 = k == 0u ? oS : oT;
        if (F.jit.w > 0.5 && F.shd.w < 0.5 && lit > 0.0 && vis > 0.0) vis *= shadow(r, h, as_, s0, s1);
        float wk = nk == 1u ? 1.0 : (k == 0u ? 1.0 - g : g);
        n_acc += wk * nrm;
        disp += wk * (h.t - r.t0);
        ratio += wk * alb * norm.xyz;
        sun += wk * vis * tbl_sun(row + (h.top >= 0 ? 4u : 2u), mu);
    }
    // Shading normal (terrain-0025): the rays use the base plane nb, but the ground's tilt
    // from nb is applied to the normal terrain shaded with (the resolve divides terrain's
    // shade by its shade at that normal). nb itself follows terrain's level-32 mesh faces
    // where 0.5 m of ground is over 64 px (2.3 mm faces, about 100 px at 2 cm), which
    // drew them on blocks and matrix as flat facets.
    float3 n_sh = normalize(n_acc);
    float4 tn = terrain_normal.Load(int3(px, 0));
    if (tn.w > 0.5) {
        float3 ns = normalize(from_ecef(tn.xyz * 2.0 - 1.0));
        if (dot(ns, nb) < 0.0) ns = -ns;
        n_sh = normalize(ns + n_sh - nb);
    }
    Shade sa;
    sa.n = n_sh;
    sa.disp = disp;
    sa.ratio = ratio;
    sa.sun = sun;
    gb_surface.Store(uint2(px), float4(to_ecef(sa.n), sa.disp));
    if (F.jit.z > 1.5) {
        gb_material.Store(uint2(px), float4(float(n_march), float(n_bisect), float(n_shadow), float(oS) + 0.01 * g));
        return;
    }
    gb_material.Store(uint2(px), float4(sa.ratio, max(sa.sun, 0.0)));
}

// Exact sun visibility at distance t along dir through octaves o0..oE (casters weighted
// by their size in px), each by grid traversal along the sun through the octave's shell;
// the start is lifted by twice the hit's height tolerance and the hit grain (octave top,
// id) is skipped (grazing sun on its own face drew per-pixel acne). Grain units.
float sun_vis_exact(float3 dir, float t, float t0, float ra, float m, float w, float sb, float pixang, uint o0, uint oE, uint top, uint id, float lfoot) {
    if (t <= 0.0) return 1.0;
    float hs = (ra * (t - t0) + m + 0.1 * pixang * t) / w;
    float2 org = (dir * t).xy;
    float v = 1.0;
    for (uint o = o0; o < oE && v > 0.0; o++) {
        Oct od = octs[o];
        // casters fade in from shd.y / 4 to shd.y px (LOD footprint): smaller ones drew
        // pixel-sized binary noise at grazing sun
        float wc = smoothstep(0.25 * F.shd.y, F.shd.y, od.a.x / lfoot);
        if (wc > 0.0 && hs < od.x.x) {
            float tex = (od.x.x - hs) / sb;
            uint skip = o == top ? id : 0u;
            if (F.misc.w > 0.0) {
                // soft (prefiltered, penumbra): the shell is left later by the ramp width
                float foot = t * pixang;
                float vo = trace_soft(o, org, F.sun.xy, hs, sb, 0.0, tex + max(F.misc.w * foot, 0.00466 * tex) / (w * sb), 0.05 * pixang / w, skip, F.misc.w, foot, w);
                v *= lerp(1.0, vo, wc);
            } else {
                THit th = trace(o, org, F.sun.xy, hs, sb, 0.0, tex, 0.05 * pixang / w, skip);
                if (th.found) v *= 1.0 - wc;
            }
        }
    }
    return v;
}

// Exact sun visibility at quarter resolution (terrain-micro-0005): each even pixel's hit
// against octaves 0..end whose grains are at least shd.y px there, each by grid traversal
// with per-grain Newton (`trace`) along the sun through the octave's shell.
// Sun visibility of pixel px's hit (distance t): A's and B's blended (see shadow_main).
float shadow_at(int2 px, float t) {
    float v = 1.0;
    if (t > 0.0 && F.jit.w > 0.5 && F.shd.w > 0.5) {
        // the ray and base plane exactly as micro_main builds them
        float4 c = pos_at(px);
        float zc = -c.z;
        float pixang = F.proj.w;
        int rr = int(clamp(round(0.5 / (zc * pixang)), 2.0, 64.0));
        float3 tx = tangent(px, c, int2(rr, 0));
        float3 ty = tangent(px, c, int2(0, -rr));
        float3 nb_cam = cross(tx, ty);
        float3 p0 = enu(c.xyz);
        float3 nb = float3(0.0, 0.0, 1.0);
        if (dot(nb_cam, nb_cam) > 0.0) {
            nb = normalize(enu(nb_cam));
            if (dot(nb, p0) > 0.0) nb = -nb;
        }
        float2 ndc = float2((float(px.x) + 0.5 + F.jit.x) * F.res.z * 2.0 - 1.0, 1.0 - (float(px.y) + 0.5 + F.jit.y) * F.res.w * 2.0);
        float3 dir = normalize(enu(float3(ndc.x * F.proj.x, ndc.y * F.proj.y, -1.0)));
        float nd = dot(nb, dir);
        float w = smoothstep(0.25, 0.45, nb.z);
        float lfoot = lod_foot(p0, nb, pixang);
        uint n = F.iflags.x;
        uint oS = n;
        float g = 0.0;
        for (uint o = 0; o < n; o++) {
            if (oS == n) {
                float f = fade(o, lfoot);
                if (f < 1.0) { oS = o; g = f; }
            }
        }
        uint oT = oS;
        for (uint o = oS; o < n; o++) {
            if (octs[o].x.w == octs[oS].x.w) oT = o + 1u;
        }
        float t0 = dot(nb, p0) / nd;
        float ra = nd / nb.z;
        float m = tbl[0].x * w;
        float as_ = dot(nb, F.sun.xyz) / nb.z;
        if (as_ <= 0.0) {
            v = 0.0;
        } else if (w > 0.0) {
            // A (octaves 0..oS, from A's hit) and B (0..oT, from B's hit, with the cross-
            // fading group), blended by the group's weight like the shading, so a group
            // joining never pops a shadow
            float ta = hit_ta.Load(int3(px, 0));
            uint4 hid = hit_id.Load(int3(px, 0));
            uint topa = hid.z & 255u;
            uint topb = (hid.z >> 8u) & 255u;
            float va = sun_vis_exact(dir, ta, t0, ra, m, w, as_ / w, pixang, 0u, oS, topa, hid.x, lfoot);
            float vb = va;
            if (g > 0.0) {
                // same hit: only the group's own octaves are new
                if (ta == t) vb = va > 0.0 ? va * sun_vis_exact(dir, t, t0, ra, m, w, as_ / w, pixang, oS, oT, topb, hid.y, lfoot) : 0.0;
                else vb = sun_vis_exact(dir, t, t0, ra, m, w, as_ / w, pixang, 0u, oT, topb, hid.y, lfoot);
            }
            v = lerp(va, vb, g);
        }
    }
    return v;
}

[shader("compute")]
[numthreads(8, 8, 1)]
void shadow_main(uint3 gid: SV_DispatchThreadID) {
    int2 q = int2(gid.xy);
    uint qw, qh;
    sh_vis_w.GetDimensions(qw, qh);
    if (q.x >= int(qw) || q.y >= int(qh)) return;
    int2 px = 2 * q;
    float t = hit_t.Load(int3(px, 0));
    sh_vis_w.Store(uint2(q), float4(shadow_at(px, t), t, 0.0, 0.0));
}

// Upsample: bilinear between the four nearest requests, weighted by how close their hit
// distance is to this pixel's (4 %), times the sun factor of the pre-material.
[shader("compute")]
[numthreads(8, 8, 1)]
void apply_main(uint3 gid: SV_DispatchThreadID) {
    int2 px = int2(gid.xy);
    if (px.x >= int(F.res.x) || px.y >= int(F.res.y)) return;
    float4 m = pre_material.Load(int3(px, 0));
    float t = hit_t.Load(int3(px, 0));
    if (F.shd.w > 0.5 && F.jit.z < 1.5 && m.w > 0.0 && t > 0.0) {
        uint qw, qh;
        sh_vis.GetDimensions(qw, qh);
        int2 q0 = px / 2;
        float2 f = float2(px & 1) * 0.5;
        float ws = 0.0;
        float vs = 0.0;
        for (int k = 0; k < 4; k++) {
            int2 d = int2(k & 1, k >> 1);
            int2 q = min(q0 + d, int2(qw, qh) - 1);
            float4 sv = sh_vis.Load(int3(q, 0));
            float bw = (d.x == 1 ? f.x : 1.0 - f.x) * (d.y == 1 ? f.y : 1.0 - f.y);
            float dw = sv.y > 0.0 ? saturate(1.0 - abs(sv.y - t) / (0.04 * t)) : 0.0;
            ws += bw * dw;
            vs += bw * dw * sv.x;
        }
        // no request at a similar distance: the own 2 x 2 block's (tracing the pixel itself
        // here cost 0.07 ms p99 and did not change the look, terrain-micro-0005)
        float v = ws > 1e-4 ? vs / ws : sh_vis.Load(int3(q0, 0)).x;
        m.w *= v;
    }
    out_material.Store(uint2(px), m);
}

// CPU vs GPU parity (tests): the point sample of src/ground.rs at probe points, with
// every octave (foot <= 0) or the octaves drawn as geometry at that footprint, the
// cross-fading group included (Schedule::geom_weights).
[shader("compute")]
[numthreads(64, 1, 1)]
void probe_main(uint3 gid: SV_DispatchThreadID) {
    uint i = gid.x;
    uint count, stride;
    probe_in.GetDimensions(count, stride);
    if (i >= count) return;
    float4 p = probe_in[i];
    float mh = 0.0;
    int top = -1;
    Grain gt;
    gt.id = 0u;
    uint n = F.iflags.x;
    for (uint o = 0; o < n; o++) {
        bool on = p.z <= 0.0 || fade(o, p.z) > 0.0;
        if (on) {
            Grain g = octave_eval(o, p.xy, mh);
            if (g.found && g.h > mh) { mh = g.h; top = int(o); gt = g; }
        }
    }
    float3 alb = rc[5].rgb;
    if (top >= 0) alb = grain_albedo(uint(top), gt, p.xy);
    probe_out[2 * i] = float4(mh, float(top), asfloat(gt.id), 0.0);
    probe_out[2 * i + 1] = float4(alb, 0.0);
}
