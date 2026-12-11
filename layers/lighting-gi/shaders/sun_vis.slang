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

struct HorizonDesc
{
    float4 origin;  // xyz: corner of texel (0, 0) relative to the camera, w: 1 / texel
    float4 axis_u;  // xyz: unit, w: texel m
    float4 axis_v;  // xyz: unit, w: texels per side
    float4 up;      // xyz: geodetic up at the origin, w: 1 / Earth radius
    float4 north;   // xyz: geodetic north at the origin
    uint4 slot;     // x: page slot in light.horizon_pages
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
        float lit[4];
        [ForceUnroll]
        for (int j = 0; j < 4; j++)
        {
            int2 tj = t + int2(j & 1, j >> 1);
            float2 off = float2(tj) + 0.5 - float2(u, v);
            lit[j] = occludes(cascade_depth(c, tj), zb + dot(grad, off), c.info.y, dlo, dhi) ? 0.0 : 1.0;
        }
        float s = lerp(lerp(lit[0], lit[1], w.x), lerp(lit[2], lit[3], w.x), w.y);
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

// Visibility of the disc above the horizon pages, or -1 where no page covers p.
float horizon_vis(float3 p, out float texel_m)
{
    texel_m = 0.0;
    float3 l = su.sun.xyz;
    // Written without `continue`: the continue-and-return form of this loop hung the
    // GPU on the L40S pod (Slang -> SPIR-V -> naga, lighting-gi-0004 log).
    uint nd = min(su.counts.w, 64u);
    for (uint i = 0u; i < nd; i++)
    {
        HorizonDesc d = horizon_descs[i];
        float3 r = p - d.origin.xyz;
        float side = d.axis_v.w;
        float2 tc = float2(dot(r, d.axis_u.xyz), dot(r, d.axis_v.xyz)) * d.origin.w;
        if (all(tc >= 0.0) && all(tc < side))
        {
            texel_m = d.axis_u.w;
            float3 up = normalize(d.up.xyz + r * d.up.w);
            float3 north = normalize(d.north.xyz - up * dot(d.north.xyz, up));
            float3 east = cross(north, up);
            float el = asin(clamp(dot(l, up), -1.0, 1.0));
            float az = atan2(dot(l, east), dot(l, north));
            float sx = (az < 0.0 ? az + 2.0 * PI : az) / (2.0 * PI) * 16.0;
            uint k = min(uint(sx), 15u);
            float fx = sx - float(k);
            float2 f = tc - 0.5;
            float2 b = floor(f);
            float2 w = f - b;
            int2 t = int2(b);
            uint s = uint(side);
            float h00 = texel_horizon(d.slot.x, s, t, fx, k);
            float h10 = texel_horizon(d.slot.x, s, t + int2(1, 0), fx, k);
            float h01 = texel_horizon(d.slot.x, s, t + int2(0, 1), fx, k);
            float h11 = texel_horizon(d.slot.x, s, t + int2(1, 1), fx, k);
            float h = lerp(lerp(h00, h10, w.x), lerp(h01, h11, w.x), w.y);
            return disc_fraction((el - h) / su.sun.w);
        }
    }
    return -1.0;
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
        return o;
    }
    float3 l = su.sun.xyz;
    if (dot(n, l) < 0.0)
        n = -n;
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

    float hz_texel;
    float vh = horizon_vis(p, hz_texel);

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

    float v = min(vc, min(vm, vh)) * vcloud;
    switch (su.flags.w)
    {
    case 1u: v = vc; break;
    case 2u: v = vm; break;
    case 3u: v = vh; break;
    case 4u: v = vcloud; break;
    default: break;
    }
    o.sun_vis = v;
    o.resolved_scale = min(scale, 65504.0);
    return o;
}
