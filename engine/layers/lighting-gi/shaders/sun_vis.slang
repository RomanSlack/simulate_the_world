// lighting.sun: per-pixel visibility of the key body's disc (lighting-gi-0004; spec
// Decision 1). Writes `light.sun_vis` = min(contact, cascades, horizon) x cloud and
// `light.resolved_scale`. Two-sided: the surface normal is only used for receiver bias
// and is flipped to face the sun (Decision 3); there is no n.l anywhere.
//
// Terms:
// - contact: screen-space march toward the sun in vis.depth over
//   r_c = min(contact_max_m, contact_px x footprint); hard 0 or 1.
// - cascades: PCSS on the cached cascade (src/sun.rs): blocker search in a disc whose
//   radius is the penumbra of the farthest occluder considered, then percentage-closer
//   filtering over a disc of the penumbra half-width tan(radius) x d_occ, taps weighted
//   by the limb-darkened disc profile (so a straight occluder edge gives the analytic
//   disc fraction), each tap a bilinear comparison against the receiver plane.
// - horizon: `light.horizon_pages` texels through per-page descriptors (stand-in for
//   terrain's page table, terrain-0009), azimuth-interpolated horizon, then the exact
//   limb-darkened disc fraction above it (table of horizon::disc_visible_fraction).
// - near terrain (lighting-gi-0010): the horizon pages count occluders beyond r_h (4
//   texels of the page level) only; from one data cell to r_h this term marches the
//   terrain data pages (lighting-gi-0002's pool and hash table) toward the sun, at the
//   finest resident level whose cell is not below the pixel footprint. Its horizon angle
//   and the page's combine by maximum before the disc fraction (one horizon, so the
//   penumbra stays analytic and nothing darkens twice).
// - cloud: transmittance map input (stand-in for clouds::cloud_sun_transmittance).

#include "common.slang"
#include "procgen.slang"
#include "lighting_samples.slang"

struct CascadeEval
{
    float4 lx;     // xyz: light x / texel, w: window offset (u = dot(p, xyz) + w)
    float4 ly;
    float4 lz;     // depth = dot(p, xyz) + w
    float4 info;   // x: texel m, y: metres per depth unit (2 Zr), z: valid, w: array layer
    float4 phase;  // xy: physical = window + phase (then wrap), z: N, w: fade fraction
};

// Horizon descriptors read per pixel (sun.rs SunDesc::max_horizon_descs at most).
static const uint MAX_HORIZON_DESCS = 128u;

struct HorizonDesc
{
    float4 origin;  // xyz: corner of texel (0, 0) relative to the camera, w: 1 / texel
    float4 axis_u;  // xyz: unit, w: texel m
    float4 axis_v;  // xyz: unit, w: texels per side
    float4 up;      // xyz: geodetic up at the origin, w: 1 / Earth radius
    float4 north;   // xyz: geodetic north at the origin, w: fade against the next coarser page (lighting-gi-0010)
    uint4 slot;     // x: page slot in light.horizon_pages, y: level | face << 8 | near-from-coarser << 16, z, w: page pi, pj
};

struct SunUniform
{
    float4x4 inv_view_proj; // camera-relative clip -> position
    float4x4 view_proj;
    float4 sun;      // xyz: unit, towards the key body; w: angular radius, rad
    float4 view;     // x: rad per pixel, y: contact max m, z: contact max px, w: tan(radius)
    uint4 size;      // xy: render size, z: mode (0 Live, 1 HistoryFree), w: frame
    uint4 counts;    // x: pcf taps, y: blocker taps, z: contact steps, w: horizon descriptors
    uint4 flags;     // x: cascades, y: normals from vis.buffer, z: cloud map, w: debug term
    float4 bias;     // x: normal offset texels, y: depth bias texels, z: max kernel texels, w: blocker search distance m
    float4 contact;  // x: min thickness m, y: thickness per metre of march, z: start offset px, w: depth eps px
    float4 contact2; // x: thickness in pixel footprints, y: rays over the disc (HistoryFree)
    CascadeEval casc[2];
    float4 cloud_u;  // cloud map coordinates: u = dot(p, xyz) + w
    float4 cloud_v;
    float4 taps[64]; // [0, 48): PCF disc, [48, 64): blocker disc; xy unit disc, z weight
    float4 disc[16]; // 64 entries of the limb-darkened disc fraction at y = -1 + 2 i / 63
    uint4 layer_state;
    uint4 march;     // near terrain: x: hash mask of the data pool, y: steps, z: max levels below the page level, w: on
    float4 march2;   // x: data cell >= x * footprint, y: range in page texels (r_h), z: first step in data cells, w: and in footprints
    uint4 sky;       // x: write light.sky_vis from the horizons, y: near-terrain steps per sky azimuth (0: far only)
    float4 bounce_uv[2];  // landscape bounce (ADR 0171): finest-level cells from the clipmap centre = dot(p, xyz) + w
    float4 bounce_off[7]; // xy: probe index of the centre per level
    float4 bounce_sun;    // rgb: beam over open-sky irradiance, w: weight, 0 off
    float4 bounce_up;     // xyz: up at the camera
};

[[vk::binding(0, 0)]] ConstantBuffer<SunUniform> su;
[[vk::binding(1, 0)]] Texture2D<float> vis_depth;
[[vk::binding(2, 0)]] StructuredBuffer<uint2> vis;
[[vk::binding(3, 0)]] StructuredBuffer<ClusterHeader> clusters;
[[vk::binding(4, 0)]] StructuredBuffer<float4> vertices;
[[vk::binding(5, 0)]] StructuredBuffer<uint> triangles;
[[vk::binding(6, 0)]] Texture2DArray<float> cascades;
[[vk::binding(7, 0)]] StructuredBuffer<uint> horizon_pages;
[[vk::binding(8, 0)]] StructuredBuffer<HorizonDesc> horizon_descs;
[[vk::binding(9, 0)]] Texture2D<float> cloud_map;
[[vk::binding(10, 0)]] SamplerState cloud_sampler;
[[vk::binding(11, 0)]] StructuredBuffer<uint> blue_noise;
// Near-terrain march: lighting-gi-0002's data page pool (stand-in for terrain.height_pages).
[[vk::binding(12, 0)]] StructuredBuffer<uint> hp_pages;  // 68 x 68 u16 samples per slot
[[vk::binding(13, 0)]] StructuredBuffer<float4> hp_dir;  // (offset, scale, interior max m, birth frame) per slot
[[vk::binding(14, 0)]] StructuredBuffer<uint4> hp_table; // (key0, key1, slot, 0)

[[vk::binding(18, 0)]] Texture2DArray<float4> bounce_probes; // 7 levels x (sun r, g, b, sky r, g, b): E(n) = x + dot(yzw, n)

static const uint PASS_SUN = 2u;
static const float PI = 3.14159265;

struct VsOut
{
    float4 pos : SV_Position;
};

[shader("vertex")]
VsOut vs_full(uint vid : SV_VulkanVertexID)
{
    VsOut o;
    float2 uv = float2(float((vid << 1) & 2), float(vid & 2));
    o.pos = float4(uv * 2.0 - 1.0, 0.0, 1.0);
    return o;
}

struct FsOut
{
    float sun_vis : SV_Target0;
    float resolved_scale : SV_Target1;
    float4 sky_vis : SV_Target2; // light.sky_vis (lighting-gi-0010: far-field sky from the horizons)
    float4 bounce : SV_Target3;  // light.bounce (ADR 0171)
};

float disc_fraction(float y)
{
    float x = clamp((y + 1.0) * 0.5, 0.0, 1.0) * 63.0;
    uint i = min(uint(x), 62u);
    float f = x - float(i);
    float a = su.disc[i >> 2u][i & 3u];
    float b = su.disc[(i + 1u) >> 2u][(i + 1u) & 3u];
    return lerp(a, b, f);
}

// ---- contact shadows ---------------------------------------------------------------

float2 rotate(float2 o, float2 cs)
{
    return float2(o.x * cs.x - o.y * cs.y, o.x * cs.y + o.y * cs.x);
}

// One ray toward direction l: 0 when a depth-buffer surface is crossed, else 1.
float contact_ray(float3 start, float3 l, float rc, uint steps, float jitter)
{
    float dt = rc / float(steps);
    float hit = 0.0;
    bool alive = true;
    for (uint i = 0u; i < steps; i++)
    {
        if (alive && hit == 0.0)
        {
            float t = dt * (float(i) + jitter);
            float3 q = start + l * t;
            float4 c = mul(su.view_proj, float4(q, 1.0));
            float2 ndc = c.xy / c.w;
            float2 pxf = float2((ndc.x * 0.5 + 0.5) * float(su.size.x), (0.5 - ndc.y * 0.5) * float(su.size.y));
            if (c.w <= 0.0 || any(pxf < 0.0) || pxf.x >= float(su.size.x) || pxf.y >= float(su.size.y))
            {
                alive = false;
            }
            else
            {
                float ds = vis_depth.Load(int3(int2(pxf), 0));
                if (ds > 0.0)
                {
                    // Reversed-Z infinite projection: z_clip = near, so view depth = near / depth.
                    float ws = c.z / ds;
                    float fp = c.w * su.view.x;
                    float eps = su.contact.w * fp;
                    float thick = su.contact.x + su.contact.y * t + su.contact2.x * fp;
                    float behind = c.w - ws;
                    if (behind > eps && behind < thick)
                        hit = 1.0;
                }
            }
        }
    }
    return 1.0 - hit;
}

// Contact visibility: HistoryFree traces `contact2.y` limb-weighted rays over the disc
// (symmetric pairs spread over the PCF table, rotated); Live one ray, its tap chosen by
// `jitter2`.
float contact_vis(float3 p, float3 n, float footprint, float jitter, float jitter2, float2 rot)
{
    float3 l = su.sun.xyz;
    float rc = min(su.view.y, su.view.z * footprint);
    uint steps = su.counts.z;
    if (rc <= 0.0 || steps == 0u)
        return 1.0;
    float3 start = p + n * (su.contact.z * footprint);
    float3 a = normalize(abs(l.y) < 0.9 ? cross(l, float3(0.0, 1.0, 0.0)) : cross(l, float3(1.0, 0.0, 0.0)));
    float3 b = cross(l, a);
    float tr = su.view.w;
    if (su.size.z == 0u)
    {
        uint k = min(uint(jitter2 * float(su.counts.x)), su.counts.x - 1u);
        float2 o = rotate(su.taps[k].xy, rot);
        return contact_ray(start, normalize(l + (a * o.x + b * o.y) * tr), rc, steps, jitter);
    }
    // Whole symmetric pairs of the PCF table, spread over it (taps come as (t, -t)).
    uint pairs = max(min(uint(su.contact2.y), su.counts.x) / 2u, 1u);
    uint stride = max((su.counts.x / 2u) / pairs, 1u);
    float acc = 0.0;
    float wsum = 0.0;
    for (uint i = 0u; i < 2u * pairs; i++)
    {
        float4 tap = su.taps[2u * ((i >> 1u) * stride) + (i & 1u)];
        float2 o = rotate(tap.xy, rot);
        acc += tap.z * contact_ray(start, normalize(l + (a * o.x + b * o.y) * tr), rc, steps, jitter);
        wsum += tap.z;
    }
    return acc / max(wsum, 1e-6);
}

// ---- cascades -----------------------------------------------------------------------

float cascade_depth(CascadeEval c, int2 t)
{
    int m = int(c.phase.z) - 1;
    int2 q = int2((t.x + int(c.phase.x)) & m, (t.y + int(c.phase.y)) & m);
    return cascades.Load(int4(q, int(c.info.w), 0));
}


// True when a cascade sample at depth zs occludes a receiver at depth zr, counting only
// occluders whose distance along the light lies in [dlo, dhi) metres.
bool occludes(float zs, float zr, float m_per_depth, float dlo, float dhi)
{
    float d = (zr - zs) * m_per_depth;
    return d > 0.0 && d >= dlo && d < dhi;
}

// Visibility from cascade k counting occluders at distance [dlo, dhi) m only, or -1 when
// the point is outside the cascade. `edge` is the fade weight towards the window edge (0
// inside, 1 at the edge of the usable area). The split avoids both double counting and
// PCSS kernel clamping: cascade 0 handles occluders within D0 (the distance whose
// penumbra fills the largest kernel), cascade 1 the ones beyond.
float cascade_vis(uint k, float3 p, float3 n, float2 rot, float dlo, float dhi, out float edge)
{
    CascadeEval c = su.casc[k];
    edge = 1.0;
    if (c.info.z < 0.5)
        return -1.0;
    float texel = c.info.x;
    float N = c.phase.z;
    // Normal offset on depth only: offsetting the lookup position too would move every
    // shadow edge towards its caster by offset / tan(elevation) (gnomon at 10 deg: 0.31 m,
    // 9 px short), so u, v come from the surface point itself.
    float3 pn = p + n * (su.bias.x * texel);
    float u = dot(p, c.lx.xyz) + c.lx.w;
    float v = dot(p, c.ly.xyz) + c.ly.w;
    float z = dot(pn, c.lz.xyz) + c.lz.w;
    float margin = su.bias.z + 2.0;
    float du = min(u - margin, N - margin - u);
    float dv = min(v - margin, N - margin - v);
    float dmin = min(du, dv);
    if (dmin < 0.0 || z < 0.0 || z > 1.0)
        return -1.0;
    float half_usable = 0.5 * N - margin;
    edge = saturate(1.0 - dmin / (c.phase.w * half_usable));
    // Receiver plane: depth change per texel step along the light's x and y axes.
    float3 l = su.sun.xyz;
    float nl = max(dot(n, l), 0.05);
    float3 ex = c.lx.xyz * texel;
    float3 ey = c.ly.xyz * texel;
    float2 grad = float2(dot(n, ex), dot(n, ey)) * texel / (nl * c.info.y);
    float zb = z - su.bias.y * texel / c.info.y;
    // Blocker search over the penumbra of the farthest occluder considered.
    float rs = clamp(su.view.w * su.bias.w / texel, 1.0, su.bias.z);
    uint nb = su.counts.y;
    float sum = 0.0;
    uint cnt = 0u;
    for (uint i = 0u; i < nb; i++)
    {
        float2 o = rotate(su.taps[48u + i].xy, rot) * rs;
        float zs = cascade_depth(c, int2(floor(float2(u, v) + o)));
        float zr = zb + dot(grad, o);
        if (occludes(zs, zr, c.info.y, dlo, dhi))
        {
            sum += zr - zs;
            cnt++;
        }
    }
    if (cnt == 0u)
        return 1.0;
    float docc = sum / float(cnt) * c.info.y;
    float r = clamp(docc * su.view.w / texel, 0.5, rs);
    if (cnt == nb && r < 0.5 * rs)
        return 0.0;
    float acc = 0.0;
    float wsum = 0.0;
    uint np = su.counts.x;
    for (uint i = 0u; i < np; i++)
    {
        float4 tap = su.taps[i];
        float2 o = rotate(tap.xy, rot) * r;
        float2 f = float2(u, v) + o - 0.5;
        float2 b = floor(f);
        float2 w = f - b;
        int2 t = int2(b);
        float4 lit;
        [ForceUnroll]
        for (int j = 0; j < 4; j++)
        {
            int2 tj = t + int2(j & 1, j >> 1);
            float2 off = float2(tj) + 0.5 - float2(u, v);
            lit[j] = occludes(cascade_depth(c, tj), zb + dot(grad, off), c.info.y, dlo, dhi) ? 0.0 : 1.0;
        }
        float s = lerp(lerp(lit.x, lit.y, w.x), lerp(lit.z, lit.w, w.x), w.y);
        acc += tap.z * s;
        wsum += tap.z;
    }
    return acc / max(wsum, 1e-6);
}

// ---- horizon pages ------------------------------------------------------------------

float sector_angle(uint base, uint k)
{
    uint word = horizon_pages[base + (k >> 1u)];
    uint q = (word >> (16u * (k & 1u))) & 0xffffu;
    return float(q) / 65535.0 * PI - 0.5 * PI;
}

float texel_horizon(uint slot, uint side, int2 t, float x, uint k)
{
    int s = int(side) - 1;
    int2 q = clamp(t, int2(0, 0), int2(s, s));
    uint base = ((slot * side + uint(q.y)) * side + uint(q.x)) * 8u;
    uint k1 = (k + 1u) & 15u;
    return lerp(sector_angle(base, k), sector_angle(base, k1), x);
}


// ---- near terrain: march the data pages toward the sun -----------------------------------

static const uint HP_EMPTY = 0xffffffffu;

uint hp_hash(uint a, uint b)
{
    uint h = a * 0x9E3779B1u ^ b * 0x85EBCA77u;
    h ^= h >> 15u;
    h *= 0x2C1B3C6Du;
    h ^= h >> 12u;
    return h;
}

uint hp_find(uint level, uint face, uint pi, uint pj)
{
    uint k0 = pi | (face << 24u) | (level << 27u);
    uint mask = su.march.x;
    uint i = hp_hash(k0, pj) & mask;
    uint found = HP_EMPTY;
    bool done = false;
    for (uint n = 0u; n < 64u && !done; n++)
    {
        uint4 e = hp_table[i];
        if (e.x == k0 && e.y == pj)
        {
            found = e.z;
            done = true;
        }
        else if (e.x == HP_EMPTY)
            done = true;
        i = (i + 1u) & mask;
    }
    return found;
}

float hp_q(uint slot, int x, int y)
{
    uint idx = uint(clamp(y, 0, 67)) * 68u + uint(clamp(x, 0, 67));
    uint w = hp_pages[slot * 2312u + (idx >> 1u)];
    return float(((idx & 1u) != 0u) ? (w >> 16u) : (w & 0xffffu));
}

// Bilinear height (m) of the level-`level` data surface at cell-edge coordinate ci + cf,
// in the page `slot` whose first cell is `pg0`.
float hp_height(uint slot, int2 pg0, int2 ci, float2 cf)
{
    float2 lc = float2(ci - pg0) + cf + 1.5; // samples: border 2, centres at +0.5
    float2 f0 = floor(lc);
    int2 x0 = int2(f0);
    float2 w = lc - f0;
    float h = lerp(lerp(hp_q(slot, x0.x, x0.y), hp_q(slot, x0.x + 1, x0.y), w.x),
                   lerp(hp_q(slot, x0.x, x0.y + 1), hp_q(slot, x0.x + 1, x0.y + 1), w.x), w.y);
    float4 d = hp_dir[slot];
    return d.x + d.y * h;
}

// The near march's setup at a pixel: the data level and cell, the surface height there.
struct NearSetup
{
    bool ok;
    uint lev;
    uint face;
    int2 ci0;    // data cell (level lev) containing the pixel
    float2 f0;   // fraction in it
    uint slot;   // its page's pool slot
    int2 pg;     // its page
    float s2;    // 2^(lev - page level)
    float cell_m;
    float cell_h; // horizon page texel, m
    float h0;    // data surface height at the pixel
    float s_start;
    float s_max;
};

// The height pool also streams pages for unrelated horizon jobs. Their
// arrival can change a march even when the horizon descriptors are stable.
float page_weight(float born)
{
    if (born == 0.0 || su.size.z != 0u) return 1.0;
    return smoothstep(0.0, 24.0, float(su.size.w + 1u) - born);
}

NearSetup near_setup(HorizonDesc d, float2 tc, float footprint, bool settled)
{
    NearSetup ns;
    ns.ok = false;
    ns.lev = 0u;
    ns.face = (d.slot.y >> 8u) & 0xffu;
    ns.ci0 = int2(0, 0);
    ns.f0 = float2(0.0, 0.0);
    ns.slot = HP_EMPTY;
    ns.pg = int2(0, 0);
    ns.s2 = 1.0;
    ns.cell_h = d.axis_u.w;
    ns.cell_m = ns.cell_h;
    ns.h0 = 0.0;
    ns.s_start = 0.0;
    ns.s_max = 0.0;
    uint lev_h = d.slot.y & 0xffu;
    if (lev_h < 6u)
        return ns; // no data page behind this horizon page
    // finest level whose cell is at least march2.x footprints, capped and resident at p
    int n = clamp(int(floor(log2(ns.cell_h / max(su.march2.x * footprint, 1e-3)))), 0, int(su.march.z));
    int2 hpg = int2(int(d.slot.z), int(d.slot.w));
    for (int k = n; k >= 0 && !ns.ok; k--)
    {
        float s2 = float(1 << k);
        float2 loc = tc * s2;
        float2 fl = floor(loc);
        int2 ci0 = hpg * (64 << k) + int2(fl);
        int2 pg = ci0 >> 6;
        uint slot = hp_find(lev_h + uint(k), ns.face, uint(pg.x), uint(pg.y));
        if (slot != HP_EMPTY && settled)
        {
            if (page_weight(hp_dir[slot].w) < 1.0) slot = HP_EMPTY;
        }
        if (slot != HP_EMPTY)
        {
            ns.ok = true;
            ns.lev = lev_h + uint(k);
            ns.ci0 = ci0;
            ns.f0 = loc - fl;
            ns.pg = pg;
            ns.slot = slot;
            ns.s2 = s2;
        }
    }
    if (!ns.ok)
        return ns;
    ns.cell_m = ns.cell_h / ns.s2;
    ns.h0 = hp_height(ns.slot, ns.pg * 64, ns.ci0, ns.f0);
    ns.s_start = max(su.march2.z * ns.cell_m, su.march2.w * footprint);
    ns.s_max = su.march2.y * ns.cell_h;
    ns.ok = ns.s_max > ns.s_start;
    return ns;
}

// Highest elevation angle (rad) of the terrain seen from the data surface at the pixel
// along horizontal unit direction `dh`, from the first step to the page's r_h; `floor_el`
// where nothing rises above it. Geometric steps (jittered by `jitter`); a step whose ray,
// at the current best angle (at least `skip_el`), is above its data page's maximum jumps
// to that page's exit (a two-level max pyramid: exact skip, never a missed occluder).
float near_march(NearSetup ns, HorizonDesc d, float3 dh, uint steps, float jitter, float floor_el, float skip_el, bool sunRay)
{
    float2 dcell = float2(dot(dh, d.axis_u.xyz), dot(dh, d.axis_v.xyz)) * d.origin.w * ns.s2; // cells per metre
    steps = max(steps, 2u);
    float ratio = pow(ns.s_max / ns.s_start, 1.0 / float(steps - 1u));
    float s = ns.s_start * pow(ratio, jitter);
    float best = floor_el;
    int2 cpg = ns.pg;
    uint cslot = ns.slot;
    for (uint k = 0u; k < 4u * steps && s <= ns.s_max; k++)
    {
        float2 local = ns.f0 + dcell * s;
        float2 fl = floor(local);
        int2 ci = ns.ci0 + int2(fl);
        int2 spg = ci >> 6;
        if (any(spg != cpg))
        {
            cpg = spg;
            cslot = hp_find(ns.lev, ns.face, uint(spg.x), uint(spg.y));
        }
        float next = s * ratio;
        if (cslot != HP_EMPTY)
        {
            float4 dd = hp_dir[cslot];
            if (ns.h0 + s * tan(max(best, skip_el)) > dd.z)
            {
                // above everything in this page: jump to where the ray leaves it
                float2 pos = float2(ci - spg * 64) + (local - fl);
                float2 tx = select(dcell > 0.0, (64.0 - pos) / max(dcell, 1e-9), select(dcell < 0.0, -pos / min(dcell, -1e-9), float2(1e30, 1e30)));
                next = max(next, s + min(tx.x, tx.y) + 1e-3 * ns.cell_m);
            }
            else
            {
                float hh = hp_height(cslot, spg * 64, ci, local - fl);
                float angle = atan2(hh - ns.h0, s);
                // Fade arriving blockers in disc space. Sky marches pass
                // zero skip elevation and retain the geometric angle.
                if (sunRay && cslot != ns.slot && page_weight(dd.w) < 1.0)
                    angle = min(angle, skip_el + su.sun.w * (1.0 + 2.0 * page_weight(dd.w)));
                best = max(best, angle);
            }
        }
        s = next;
    }
    return best;
}

// A new receiver switches both the ground height and the sample grid.
// Keep its previous grid until the incoming shadow gains full weight.
float local_sun(NearSetup ns, HorizonDesc d, float2 tc, float footprint, float3 dir, float jitter, float el)
{
    float skip = el - 2.0 * su.sun.w;
    float h = near_march(ns, d, dir, su.march.y, jitter, -0.5 * PI, skip, true);
    float vis = disc_fraction((el - h) / su.sun.w);
    float weight = page_weight(hp_dir[ns.slot].w);
    if (weight < 1.0)
    {
        NearSetup old = near_setup(d, tc, footprint, true);
        float prev = 1.0;
        if (old.ok)
        {
            float ho = near_march(old, d, dir, su.march.y, jitter, -0.5 * PI, skip, true);
            prev = disc_fraction((el - ho) / su.sun.w);
        }
        vis = lerp(prev, vis, weight);
    }
    return vis;
}

// Cosine-weighted sky visibility of normal n (unit) under horizon elevations h[16]
// (sector k at azimuth k x 22.5 deg from north, clockwise): per sector, the visible arc
// from max(h_k, the tangent plane's elevation) to the zenith, integrated in closed form
// (GTAO slice integral, Jimenez et al. 2016). Unoccluded with n = up gives 1; a flat
// horizon gives (1 + n.up) / 2. `occ_sun`: the occluded part's mean sun cosine on the
// occluding slopes (modelled as 45 deg walls facing the pixel), for the bounce term.
// (cos, sin) of sector k's azimuth k x 22.5 deg. A function of constants, not a static
// const array: a runtime-indexed array became a zero-initialised function-scope copy at
// every use (render-core-0013).
float2 sector_cs(uint k)
{
    if (k == 0u) return float2(1.00000000, 0.00000000);
    if (k == 1u) return float2(0.92387953, 0.38268343);
    if (k == 2u) return float2(0.70710678, 0.70710678);
    if (k == 3u) return float2(0.38268343, 0.92387953);
    if (k == 4u) return float2(0.00000000, 1.00000000);
    if (k == 5u) return float2(-0.38268343, 0.92387953);
    if (k == 6u) return float2(-0.70710678, 0.70710678);
    if (k == 7u) return float2(-0.92387953, 0.38268343);
    if (k == 8u) return float2(-1.00000000, 0.00000000);
    if (k == 9u) return float2(-0.92387953, -0.38268343);
    if (k == 10u) return float2(-0.70710678, -0.70710678);
    if (k == 11u) return float2(-0.38268343, -0.92387953);
    if (k == 12u) return float2(-0.00000000, -1.00000000);
    if (k == 13u) return float2(0.38268343, -0.92387953);
    if (k == 14u) return float2(0.70710678, -0.70710678);
    return float2(0.92387953, -0.38268343);
}

// One sector of the cosine-weighted sky visibility of normal n (unit) under horizon
// elevation h at azimuth (north, east) direction cs: the visible arc from max(h, the
// tangent plane's elevation) to the zenith, integrated in closed form (GTAO slice
// integral, Jimenez et al. 2016). Returns (visible part, occluded part against a flat
// horizon, occluded part x the sun cosine on the occluding slope, modelled as a 45 deg
// wall facing the pixel). Summed over 16 sectors and divided by 8: unoccluded with
// n = up gives 1, a flat horizon (1 + n.up) / 2.
float3 sky_sector(float h, float2 cs, float3 n, float3 up, float3 north, float3 east, float3 l)
{
    float nu = dot(n, up);
    float3 dk = north * cs.x + east * cs.y;
    float nd = dot(n, dk);
    float ht = clamp(atan2(-nd, max(nu, 1e-4)), -0.5 * PI, 0.5 * PI); // tangent plane
    float a = max(h, ht);
    float a0 = max(0.0, ht);
    float sa = sin(a), ca = cos(a), sa0 = sin(a0), ca0 = cos(a0);
    float ik = nd * (0.25 * PI - 0.5 * a - 0.5 * sa * ca) + nu * 0.5 * ca * ca;
    float i0 = nd * (0.25 * PI - 0.5 * a0 - 0.5 * sa0 * ca0) + nu * 0.5 * ca0 * ca0;
    float dv = max(i0 - ik, 0.0);
    return float3(max(ik, 0.0), dv, dv * max(dot(up - dk, l) * 0.70710678, 0.0));
}

// The horizon pages containing p (descriptors finest first): the first, and while it is
// fading (north.w < 1) or takes its near march from the coarser page (slot.y bit 16) the
// next one too (lighting-gi-0010). Returns how many (0 to 2).
uint find_pages(float3 p, out HorizonDesc d0, out float2 tc0, out HorizonDesc d1, out float2 tc1)
{
    // Written without `continue`: the continue-and-return form of this loop hung the
    // GPU on the L40S pod (Slang -> SPIR-V -> naga, lighting-gi-0004 log).
    uint nd = min(su.counts.w, MAX_HORIZON_DESCS);
    uint found = 0u;
    uint want = 1u;
    d0 = horizon_descs[0];
    d1 = d0;
    tc0 = float2(0.0, 0.0);
    tc1 = tc0;
    for (uint i = 0u; i < nd && found < want; i++)
    {
        HorizonDesc d = horizon_descs[i];
        float3 r = p - d.origin.xyz;
        float side = d.axis_v.w;
        float2 tc = float2(dot(r, d.axis_u.xyz), dot(r, d.axis_v.xyz)) * d.origin.w;
        if (all(tc >= 0.0) && all(tc < side))
        {
            if (found == 0u)
            {
                d0 = d;
                tc0 = tc;
                want = (d.north.w < 1.0 || ((d.slot.y >> 16u) & 1u) != 0u) ? 2u : 1u;
            }
            else
            {
                d1 = d;
                tc1 = tc;
            }
            found += 1u;
        }
    }
    return found;
}

// Far horizon elevation of sector k (0..15, blended toward k + 1 by fx) at texel
// coordinate tc, bilinear over texels.
float far_sector(HorizonDesc d, float2 tc, uint k, float fx)
{
    float2 f = tc - 0.5;
    float2 b = floor(f);
    float2 w = f - b;
    int2 t = int2(b);
    uint s = uint(d.axis_v.w);
    float h00 = texel_horizon(d.slot.x, s, t, fx, k);
    float h10 = texel_horizon(d.slot.x, s, t + int2(1, 0), fx, k);
    float h01 = texel_horizon(d.slot.x, s, t + int2(0, 1), fx, k);
    float h11 = texel_horizon(d.slot.x, s, t + int2(1, 1), fx, k);
    return lerp(lerp(h00, h10, w.x), lerp(h01, h11, w.x), w.y);
}

// 16 horizon elevations as four float4 (sectors 4 i .. 4 i + 3 in h.q[i] order a, b, c, e).
// No arrays: function-scope arrays are zero-initialised per invocation (render-core-0013).
struct Horizon16
{
    float4 a, b, c, e;
};

float hz_get(Horizon16 h, uint k)
{
    float4 q = k < 4u ? h.a : (k < 8u ? h.b : (k < 12u ? h.c : h.e));
    uint j = k & 3u;
    return j == 0u ? q.x : (j == 1u ? q.y : (j == 2u ? q.z : q.w));
}

// The two sector elevations packed in one horizon word.
float2 hz_word(uint word)
{
    return float2(float(word & 0xffffu) / 65535.0 * PI - 0.5 * PI, float(word >> 16u) / 65535.0 * PI - 0.5 * PI);
}

// All 16 far horizon elevations at texel coordinate tc, bilinear over texels (each texel's
// 8 words read once).
Horizon16 far_all(HorizonDesc d, float2 tc)
{
    float2 f = tc - 0.5;
    float2 b = floor(f);
    float2 w = f - b;
    int2 t = int2(b);
    int s = int(d.axis_v.w);
    float4 wt = float4((1.0 - w.x) * (1.0 - w.y), w.x * (1.0 - w.y), (1.0 - w.x) * w.y, w.x * w.y);
    Horizon16 h;
    h.a = float4(0.0, 0.0, 0.0, 0.0);
    h.b = h.a;
    h.c = h.a;
    h.e = h.a;
    [ForceUnroll] for (uint c = 0u; c < 4u; c++)
    {
        int2 q = clamp(t + int2(int(c & 1u), int(c >> 1u)), int2(0, 0), int2(s - 1, s - 1));
        uint base = ((d.slot.x * uint(s) + uint(q.y)) * uint(s) + uint(q.x)) * 8u;
        float wc = wt[c];
        h.a += wc * float4(hz_word(horizon_pages[base + 0u]), hz_word(horizon_pages[base + 1u]));
        h.b += wc * float4(hz_word(horizon_pages[base + 2u]), hz_word(horizon_pages[base + 3u]));
        h.c += wc * float4(hz_word(horizon_pages[base + 4u]), hz_word(horizon_pages[base + 5u]));
        h.e += wc * float4(hz_word(horizon_pages[base + 6u]), hz_word(horizon_pages[base + 7u]));
    }
    return h;
}

struct HorizonOut
{
    float vis;      // disc visibility, -1 where no page covers p
    float vnear;    // the near term alone (debug)
    float texel_m;
    float3 sky;     // sky sums over the sectors evaluated: (visible, occluded, occluded x sun cosine)
    bool ok;        // a horizon page covers p
};

// With `do_sun`: sun disc visibility above the horizon pages (and, with su.march.w, the
// near terrain below r_h). Sky (lighting-gi-0010) from the same horizons, `sky_lane`:
// 0..3 the four sectors lane + 4 i of a 2 x 2 quad split (far page and near march in each,
// the caller sums the quad), 4 all 16 sectors (far pages; near march in the 8 even ones,
// odd ones the mean of their neighbours), 5 none.
// `dn`: the page whose near-march setup to use; `dc`, `wf`: far horizons are
// lerp(far(dc), far(d), wf) (lighting-gi-0010 fades; wf = 1 reads d alone).
HorizonOut horizon_eval(HorizonDesc d, float2 tc, HorizonDesc dn, float2 tcn, HorizonDesc dc, float2 tcc, float wf, float3 p, float3 n_up, float footprint, float jitter, bool do_sun, uint sky_lane)
{
    HorizonOut o;
    o.vis = -1.0;
    o.vnear = 1.0;
    o.texel_m = 0.0;
    o.sky = float3(0.0, 0.0, 0.0);
    o.ok = true;
    float3 l = su.sun.xyz;
    float3 r = p - d.origin.xyz;
    o.texel_m = lerp(dc.axis_u.w, d.axis_u.w, wf);
    float3 up = normalize(d.up.xyz + r * d.up.w);
    float3 north = normalize(d.north.xyz - up * dot(d.north.xyz, up));
    float3 east = cross(north, up);
    NearSetup ns;
    ns.ok = false;
    if (su.march.w != 0u)
        ns = near_setup(dn, tcn, footprint, false);
    bool near_on = su.march.w != 0u && ns.ok;
    if (do_sun)
    {
        float el = asin(clamp(dot(l, up), -1.0, 1.0));
        float az = atan2(dot(l, east), dot(l, north));
        float sx = (az < 0.0 ? az + 2.0 * PI : az) / (2.0 * PI) * 16.0;
        uint k = min(uint(sx), 15u);
        float h = far_sector(d, tc, k, sx - float(k));
        // fading: the coarser page's far horizon, blended as visibility (linear in wf, so a
        // shadow edge fades instead of sweeping across the ground at grazing sun)
        float hc = wf < 1.0 ? far_sector(dc, tcc, k, sx - float(k)) : h;
        float3 lh = l - up * dot(l, up);
        float lhl = length(lh);
        if (near_on && lhl > 1e-4)
            o.vnear = local_sun(ns, dn, tcn, footprint, lh/lhl, jitter, el);
        o.vis = min(o.vnear, disc_fraction((el - h) / su.sun.w));
        if (wf < 1.0)
        {
            // Preserve the outgoing shadow while the finer grid fades in.
            float oldNear = o.vnear;
            if (su.march.w != 0u && dn.slot.x != dc.slot.x && lhl > 1e-4)
            {
                NearSetup coarse = near_setup(dc, tcc, footprint, false);
                oldNear = 1.0;
                if (coarse.ok)
                    oldNear = local_sun(coarse, dc, tcc, footprint, lh/lhl, jitter, el);
            }
            o.vis = lerp(min(oldNear, disc_fraction((el - hc) / su.sun.w)), o.vis, wf);
        }
    }
    if (su.sky.x == 0u || sky_lane > 4u)
        return o;
    bool sky_near = near_on && su.sky.y > 0u;
    if (sky_lane < 4u)
    {
        [unroll] for (uint i = 0u; i < 4u; i++)
        {
            uint k = sky_lane + 4u * i;
            float h = far_sector(d, tc, k, 0.0);
            if (wf < 1.0)
                h = lerp(far_sector(dc, tcc, k, 0.0), h, wf);
            if (sky_near)
                h = max(h, near_march(ns, dn, north * sector_cs(k).x + east * sector_cs(k).y, su.sky.y, jitter, -0.5 * PI, 0.0, false));
            o.sky += sky_sector(h, sector_cs(k), n_up, up, north, east, l);
        }
        return o;
    }
    Horizon16 hs = far_all(d, tc);
    if (wf < 1.0)
    {
        Horizon16 hc = far_all(dc, tcc);
        hs.a = lerp(hc.a, hs.a, wf);
        hs.b = lerp(hc.b, hs.b, wf);
        hs.c = lerp(hc.c, hs.c, wf);
        hs.e = lerp(hc.e, hs.e, wf);
    }
    if (sky_near)
    {
        // Near horizons of the 8 even sectors (n0: sectors 0, 2, 4, 6; n1: 8, 10, 12, 14);
        // each odd sector takes the mean of its two even neighbours.
        float4 n0, n1;
        [ForceUnroll] for (uint j = 0u; j < 4u; j++)
        {
            n0[j] = near_march(ns, dn, north * sector_cs(2u * j).x + east * sector_cs(2u * j).y, su.sky.y, jitter, -0.5 * PI, 0.0, false);
            n1[j] = near_march(ns, dn, north * sector_cs(2u * j + 8u).x + east * sector_cs(2u * j + 8u).y, su.sky.y, jitter, -0.5 * PI, 0.0, false);
        }
        float4 n0r = float4(n0.yzw, n1.x); // the next even sector after each of n0
        float4 n1r = float4(n1.yzw, n0.x);
        float4 m0 = 0.5 * (n0 + n0r);
        float4 m1 = 0.5 * (n1 + n1r);
        hs.a = max(hs.a, float4(n0.x, m0.x, n0.y, m0.y));
        hs.b = max(hs.b, float4(n0.z, m0.z, n0.w, m0.w));
        hs.c = max(hs.c, float4(n1.x, m1.x, n1.y, m1.y));
        hs.e = max(hs.e, float4(n1.z, m1.z, n1.w, m1.w));
    }
    [ForceUnroll] for (uint k = 0u; k < 16u; k++)
        o.sky += sky_sector(hz_get(hs, k), sector_cs(k), n_up, up, north, east, l);
    return o;
}

// lighting-gi-0010: the horizon terms on the finest page covering p. While that page fades
// in or out (north.w = w < 1), its far horizons are blended with the next coarser page's
// by w. View-targeted pages (slot.y bit 16) take the near march from the coarser page
// under them, always: its range covers theirs (occluders seen by both count once under
// the max), and the near term then does not change when a target page comes or goes
// (switching it at the end of a fade was the remaining pop). The march runs once per
// pixel: a per-pixel blend of two full evaluations, or a dither between them, ran both
// paths in a warp (up to +0.44 ms during fades); a per-frame alternation flickered. A
// fading page with no coarser page under it counts fully (never unoccluded in its place).
HorizonOut horizon_terms(float3 p, float3 n_up, float footprint, float jitter, bool do_sun, uint sky_lane)
{
    HorizonDesc d0, d1;
    float2 tc0, tc1;
    uint nf = find_pages(p, d0, tc0, d1, tc1);
    if (nf == 0u)
    {
        HorizonOut o;
        o.vis = -1.0;
        o.vnear = 1.0;
        o.texel_m = 0.0;
        o.sky = float3(0.0, 0.0, 0.0);
        o.ok = false;
        return o;
    }
    if (nf == 2u)
    {
        bool nc = ((d0.slot.y >> 16u) & 1u) != 0u;
        return horizon_eval(d0, tc0, nc ? d1 : d0, nc ? tc1 : tc0, d1, tc1, saturate(d0.north.w), p, n_up, footprint, jitter, do_sun, sky_lane);
    }
    return horizon_eval(d0, tc0, d0, tc0, d0, tc0, 1.0, p, n_up, footprint, jitter, do_sun, sky_lane);
}

// ---- normals ---------------------------------------------------------------------------

// `nd`: the depth-derivative normal, computed by the caller in uniform control flow.
float3 vis_normal(uint2 px, float3 nd)
{
    if (su.flags.y != 0u)
    {
        uint id = vis[px.y * su.size.x + px.x].x;
        ClusterHeader h = clusters[id >> 7u];
        uint packed = triangles[h.index_offset + (id & 127u)];
        float3 a = vertices[h.vertex_offset + (packed & 0xffu)].xyz;
        float3 b = vertices[h.vertex_offset + ((packed >> 8u) & 0xffu)].xyz;
        float3 c = vertices[h.vertex_offset + ((packed >> 16u) & 0xffu)].xyz;
        float3 n = cross(b - a, c - a);
        float len = length(n);
        if (len > 0.0)
            return n / len;
    }
    float len = length(nd);
    return len > 0.0 ? nd / len : su.sun.xyz;
}

// Normal from the nearer neighbour on each axis. The 2 x 2 quad derivative spans a blade and
// the ground behind it, which gave thin leaves random normals and random self-shadows.
float3 near_normal(int2 px, float3 p, float depth, float3 fallback)
{
    float3 e[2];
    [unroll] for (int a = 0; a < 2; ++a)
    {
        int2 o = a == 0 ? int2(1, 0) : int2(0, 1);
        int2 q0 = max(px - o, int2(0, 0)), q1 = min(px + o, int2(su.size.xy) - 1);
        float z0 = vis_depth.Load(int3(q0, 0)), z1 = vis_depth.Load(int3(q1, 0));
        // Never the pixel itself (border of the picture) nor the sky (depth 0, 1e29 m away).
        bool ok0 = z0 > 0.0 && any(q0 != px), ok1 = z1 > 0.0 && any(q1 != px);
        if (!ok0 && !ok1)
            return fallback;
        bool fwd = ok1 && (!ok0 || abs(z1 - depth) < abs(z0 - depth));
        int2 q = fwd ? q1 : q0;
        float2 ndc = float2((float(q.x) + 0.5) / float(su.size.x) * 2.0 - 1.0, 1.0 - (float(q.y) + 0.5) / float(su.size.y) * 2.0);
        float4 w = mul(su.inv_view_proj, float4(ndc, max(fwd ? z1 : z0, 1e-30), 1.0));
        e[a] = (w.xyz / w.w - p) * (fwd ? 1.0 : -1.0);
    }
    float3 n = cross(e[0], e[1]);
    float len = length(n);
    if (!(len > 0.0))
        return fallback;
    n /= len;
    return dot(n, p) > 0.0 ? -n : n; // towards the camera
}

// ---- landscape bounce (ADR 0171) ---------------------------------------------------------

float3 bounce_level(uint l, float2 c, float3 n, float beam)
{
    float3 uv = float3((c + 0.5) / 192.0, 0.0);
    float4 e = float4(1.0, n);
    float3 sun, sky;
    [unroll] for (uint q = 0u; q < 3u; q++)
    {
        uv.z = float(l * 6u + q);
        sun[q] = max(dot(bounce_probes.SampleLevel(cloud_sampler, uv, 0.0), e), 0.0);
        uv.z += 3.0;
        sky[q] = max(dot(bounce_probes.SampleLevel(cloud_sampler, uv, 0.0), e), 0.0);
    }
    return sun * su.bounce_sun.rgb * beam + sky;
}

// Light from the surrounding land on normal n at p, over the open sky's on level ground.
float3 land_bounce(float3 p, float3 n)
{
    float2 q = float2(dot(p, su.bounce_uv[0].xyz) + su.bounce_uv[0].w, dot(p, su.bounce_uv[1].xyz) + su.bounce_uv[1].w);
    uint l = 6u;
    float2 c = q / 64.0 + su.bounce_off[6].xy;
    float edge = 0.0;
    [unroll] for (int k = 5; k >= 0; k--)
    {
        float2 ck = q / float(1u << uint(k)) + su.bounce_off[k].xy;
        float m = min(min(ck.x, ck.y), 191.0 - max(ck.x, ck.y));
        if (m > 1.0)
        {
            l = uint(k);
            c = ck;
            edge = saturate((m - 1.0) / 16.0);
        }
    }
    if (l == 6u)
        edge = 1.0;
    // the sun that reaches the land around: the cloud map's mean over rings of 0.3 and 1.2 km
    float beam = 1.0;
    if (su.flags.z != 0u)
    {
        float3 e = normalize(cross(su.bounce_up.xyz, float3(0.0, 0.0, 1.0)) + float3(1e-4, 0.0, 0.0));
        float3 f = cross(su.bounce_up.xyz, e);
        beam = 0.0;
        [unroll] for (uint i = 0u; i < 8u; i++)
        {
            float a = 0.7853982 * float(i);
            float3 s = p + (e * cos(a) + f * sin(a)) * ((i & 1u) != 0u ? 300.0 : 1200.0);
            beam += 0.125 * cloud_map.SampleLevel(cloud_sampler, float2(dot(s, su.cloud_u.xyz) + su.cloud_u.w, dot(s, su.cloud_v.xyz) + su.cloud_v.w), 0.0);
        }
    }
    float3 b = bounce_level(l, c, n, beam);
    if (edge < 1.0)
        b = lerp(bounce_level(l + 1u, q / float(2u << l) + su.bounce_off[l + 1u].xy, n, beam), b, edge);
    return b;
}

[shader("fragment")]
FsOut fs_sun(VsOut i)
{
    uint2 px = uint2(i.pos.xy);
    FsOut o;
    float depth = vis_depth.Load(int3(int2(px), 0));
    // Positions for every pixel (sky included) so the depth-derivative normal is defined
    // in all 2 x 2 quads.
    float2 ndc = float2((float(px.x) + 0.5) / float(su.size.x) * 2.0 - 1.0, 1.0 - (float(px.y) + 0.5) / float(su.size.y) * 2.0);
    float4 wp = mul(su.inv_view_proj, float4(ndc, max(depth, 1e-30), 1.0));
    float3 p = wp.xyz / wp.w;
    float3 nd = cross(ddx(p), ddy(p));
    float3 n = vis_normal(px, nd);
    if (depth <= 0.0)
    {
        o.sun_vis = 1.0;
        o.resolved_scale = 0.0;
        o.sky_vis = float4(0.5, 1.0, 1.0, 0.0);
        o.bounce = float4(0.0, 0.0, 0.0, 0.0);
        return o;
    }
    float footprint = length(p) * su.view.x;

    // Per-pixel rotation and jitter: blue noise in Live, fixed in HistoryFree.
    float rot_a = 0.0;
    float jitter = 0.5;
    float jitter2 = 0.5;
    if (su.size.z == 0u)
    {
        rot_a = 2.0 * PI * light_blue_noise(blue_noise, su.layer_state, px, su.size.w, PASS_SUN);
        jitter = light_blue_noise(blue_noise, su.layer_state, px + uint2(17u, 31u), su.size.w, PASS_SUN);
        jitter2 = light_blue_noise(blue_noise, su.layer_state, px + uint2(41u, 7u), su.size.w, PASS_SUN);
    }
    float2 rot = float2(cos(rot_a), sin(rot_a));

    float3 n_cam = dot(n, p) > 0.0 ? -n : n;
    float3 l = su.sun.xyz;
    if (dot(n, l) < 0.0)
        n = -n;
    // Sun and sky terms from the horizons (sky: lighting-gi-0010, the side facing the camera).
    float3 n_sky = n_cam;
    HorizonOut ho = horizon_terms(p, n_sky, footprint, jitter, true, 4u);
    o.sky_vis = float4(0.5, 0.5, 1.0, 0.0);
    if (su.sky.x != 0u && ho.ok)
        o.sky_vis = float4(0.5, 0.5, saturate(ho.sky.x / 8.0), ho.sky.y > 1e-6 ? saturate(ho.sky.z / ho.sky.y) : 0.0);

    o.bounce = float4(0.0, 0.0, 0.0, 0.0);
    if (su.bounce_sun.w > 0.0)
        o.bounce = float4(land_bounce(p, near_normal(int2(px), p, depth, su.bounce_up.xyz)), su.bounce_sun.w);

    float vc = contact_vis(p, n, footprint, jitter, jitter2, rot);

    float vm = 1.0;
    float scale = footprint;
    bool in_cascade = false;
    if (su.flags.x != 0u)
    {
        const float BIG = 1e30;
        // D0: occluder distance whose penumbra half-width fills the largest kernel of
        // cascade 0.
        float d0 = su.bias.z * su.casc[0].info.x / su.view.w;
        float e0;
        float v0 = cascade_vis(0u, p, n, rot, 0.0, d0, e0);
        if (v0 >= 0.0)
        {
            in_cascade = true;
            scale = max(scale, 2.0 * su.casc[0].info.x);
            float e1;
            float vfar = cascade_vis(1u, p, n, rot, d0, BIG, e1);
            vm = vfar >= 0.0 ? min(v0, vfar) : v0;
            if (e0 > 0.0)
            {
                float v1 = cascade_vis(1u, p, n, rot, 0.0, BIG, e1);
                if (v1 >= 0.0)
                    vm = lerp(vm, v1, e0);
            }
        }
        else
        {
            float e1;
            float v1 = cascade_vis(1u, p, n, rot, 0.0, BIG, e1);
            if (v1 >= 0.0)
            {
                in_cascade = true;
                scale = max(scale, 2.0 * su.casc[1].info.x);
                vm = lerp(v1, 1.0, e1);
            }
        }
    }

    float hz_texel = ho.texel_m;
    float vnear = ho.vnear;
    float vh = ho.vis;

    if (vh < 0.0)
        vh = 1.0;
    else if (!in_cascade)
        scale = max(scale, 4.0 * hz_texel);
    if (!in_cascade && hz_texel <= 0.0)
        scale = 65504.0;

    float vcloud = 1.0;
    if (su.flags.z != 0u)
    {
        float2 uv = float2(dot(p, su.cloud_u.xyz) + su.cloud_u.w, dot(p, su.cloud_v.xyz) + su.cloud_v.w);
        vcloud = cloud_map.SampleLevel(cloud_sampler, uv, 0.0);
    }
    // y: how much of the sun reaches the ground around the pixel, for light that comes by way of
    // nearby sunlit surfaces: the cloud's and the terrain's shadow, not this pixel's own
    // occluders. The occluders' sun cosine (w) is scaled by the cloud here.
    o.sky_vis.y = vcloud * vh;
    o.sky_vis.w *= vcloud;

    float v = min(vc, min(vm, vh)) * vcloud;
    switch (su.flags.w)
    {
    case 1u: v = vc; break;
    case 2u: v = vm; break;
    case 3u: v = vh; break;
    case 4u: v = vcloud; break;
    case 5u: v = vnear; break;
    default: break;
    }
    o.sun_vis = v;
    o.resolved_scale = min(scale, 65504.0);
    return o;
}
