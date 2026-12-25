// atmosphere.shafts (ADR 0132): sunbeams and the shade between them.
//
// Every aerial perspective in the engine (atmosphere.composite, clouds.reconstruct) assumes
// the air in front of the scene is sunlit all the way. This pass marches the same single
// scattering integrand and removes the part whose air lies in the shadow of a cloud or of
// the terrain. What stays lit between the shadows is a sunbeam. Nothing is added: the haze,
// its phase function and its colour are the atmosphere's own.
#define ATMOSPHERE_SET 1
#include "atmosphere_frame.slang"

struct ShaftFrame
{
    float4x4 inv_view_proj;
    float4 east;       // xyz: map east; w: camera offset east of the map centre (m)
    float4 north;      // xyz: map north; w: the same, north
    float4 up;         // xyz: map up; w: camera altitude (m)
    float4 sun;        // xyz: unit direction to the light; w: its sine of elevation at the map centre
    float4 grid;       // x: half width of the map (m), y: texel (m), z: strength, w: 1 = cloud map bound
    float4 size;       // xy: render size, zw: march size
    float4 cloud_u;    // cloud map coordinates: u = dot(p, xyz) + w (lighting-gi's mapping)
    float4 cloud_v;
    float4 layers[3];  // cloud layers: base (m), top (m), share of the cloud opacity
};

[[vk::binding(0, 0)]] ConstantBuffer<ShaftFrame> sf;
[[vk::binding(1, 0)]] Texture2D<float> ground;       // altitude (m)
[[vk::binding(2, 0)]] SamplerState lin;
[[vk::binding(3, 0)]] [[vk::image_format("rgba16f")]] WTexture2D<float4> shade_out;
[[vk::binding(4, 0)]] Texture2D<float4> shade_map;   // x: altitude under which terrain hides the light, y: penumbra half height
[[vk::binding(5, 0)]] Texture2D<float> cloud_map;    // ADR 0037 transmittance
[[vk::binding(6, 0)]] Texture2D<float> scene_depth;
[[vk::binding(7, 0)]] Texture2D<float> cloud_depth;  // mean distance of the cloud on this ray (m)
[[vk::binding(8, 0)]] Texture2D<float4> cloud_rad;   // a: cloud transmittance of this ray
[[vk::binding(9, 0)]] [[vk::image_format("rgba16f")]] WTexture2D<float4> loss_out;  // rgb: light to remove over the aerosol phase, a: log2 of the ray's end (m)
[[vk::binding(10, 0)]] Texture2D<float4> loss_in;

static const float EARTH_R = 6371000.0;
static const float SUN_RADIUS = 0.00465;
static const float SKY_END = 90000.0;

// ---- the altitude of the terrain's shadow over every map texel ----

[shader("compute")]
[numthreads(8, 8, 1)]
void shade_main(uint3 id : SV_DispatchThreadID)
{
    uint2 n;
    shade_out.GetDimensions(n.x, n.y);
    if (any(id.xy >= n))
        return;
    float2 q = ((float2(id.xy) + 0.5) / float2(n) * 2.0 - 1.0) * sf.grid.x;
    float2 toward = float2(dot(sf.sun.xyz, sf.east.xyz), dot(sf.sun.xyz, sf.north.xyz));
    float flat_len = max(length(toward), 1e-3);
    float slope = sf.sun.w / flat_len;
    toward /= flat_len;
    float line = -2000.0;
    float reach = 0.0;
    float s = 0.75 * sf.grid.y;
    for (uint i = 0u; i < 112u; i++)
    {
        float2 a = q + toward * s;
        float h = ground.SampleLevel(lin, a / (2.0 * sf.grid.x) + 0.5, 0.0);
        float z = h - s * slope - s * s / (2.0 * EARTH_R);
        bool inside = max(abs(a.x), abs(a.y)) < sf.grid.x;
        if (inside && z > line)
        {
            line = z;
            reach = s;
        }
        s += max(0.75 * sf.grid.y, 0.022 * s);
    }
    shade_out.Store(id.xy, float4(line, max(reach * SUN_RADIUS, 0.25 * sf.grid.y * slope + 4.0), 0.0, 0.0));
}

// ---- the march ----

// The render pixel a march texel traces: the two diagonal ones of its 2 x 2 block in turn.
int2 march_px(uint2 id)
{
    return min(int2(id) * 2 + int2(int((id.x ^ id.y) & 1u), 0), int2(sf.size.xy) - 1);
}

// Texel of clouds.radiance and clouds.depth at a render pixel. They have the render size or,
// before ADR 0098, the march size: ask the texture.
int3 cloud_texel(int2 px)
{
    uint2 n;
    cloud_rad.GetDimensions(n.x, n.y);
    return int3(n.x < uint(sf.size.x) ? px / 2 : px, 0);
}

float ray_end(float2 px, out float3 dir)
{
    float z = scene_depth.Load(int3(int2(px), 0));
    float2 ndc = float2(px.x / sf.size.x * 2.0 - 1.0, 1.0 - px.y / sf.size.y * 2.0);
    float4 w = mul(sf.inv_view_proj, float4(ndc, z > 0.0 ? z : 1.0, 1.0));
    float3 p = w.xyz / w.w;
    float d = length(p);
    dir = p / d;
    return z > 0.0 ? min(d, SKY_END) : SKY_END;
}

// Light reaching the air at camera-relative p, z m above the ellipsoid. x: share the terrain lets by,
// y: cloud transmittance of the unscattered sun.
float2 air_lit(float3 p, float2 q, float z)
{
    float v = 1.0;
    float edge = max(abs(q.x), abs(q.y)) / sf.grid.x;
    if (edge < 1.0)
    {
        float2 s = shade_map.SampleLevel(lin, q / (2.0 * sf.grid.x) + 0.5, 0.0).xy;
        float lit = smoothstep(-s.y, s.y, z - s.x);
        v = lerp(lit, 1.0, smoothstep(0.85, 1.0, edge));
    }
    float cloud = 1.0;
    if (sf.grid.w > 0.0)
    {
        float below = 0.0;
        [unroll] for (int i = 0; i < 3; i++)
            below += sf.layers[i].z * (1.0 - smoothstep(sf.layers[i].x, max(sf.layers[i].y, sf.layers[i].x + 1.0), z));
        float2 uv = float2(dot(p, sf.cloud_u.xyz) + sf.cloud_u.w, dot(p, sf.cloud_v.xyz) + sf.cloud_v.w);
        cloud = lerp(1.0, cloud_map.SampleLevel(lin, uv, 0.0), saturate(below));
    }
    return float2(v, cloud);
}

[shader("compute")]
[numthreads(8, 8, 1)]
void march_main(uint3 id : SV_DispatchThreadID)
{
    if (any(id.xy >= uint2(sf.size.zw)))
        return;
    int2 at = march_px(id.xy);
    float2 px = float2(at) + 0.5;
    float3 dir;
    float end = ray_end(px, dir);
    float rise = dot(dir, sf.up.xyz);
    // Above every cloud and ridge the air is lit: stop there.
    float ceiling = max(max(sf.layers[0].y, sf.layers[1].y), max(sf.layers[2].y, 4500.0));
    float stop = end;
    if (rise > 1e-4)
        stop = min(stop, max(ceiling - sf.up.w, 0.0) / rise);
    float cd = cloud_depth.Load(cloud_texel(at));
    float ct = sf.grid.w > 0.0 ? cloud_rad.Load(cloud_texel(at)).a : 1.0; // no clouds: 1 x 1 stand-ins

    float nu = dot(dir, atmo_frame.sun.xyz);
    float ph_r = rayleigh_phase(nu);
    float3 ph_m = mie_phase_from_lut(atmo_mie_phase_lut, atmo_sampler, nu);
    float3 fwd = atmo.misc.xyz;
    float h = atmo_frame.cam.x;
    float r = atmo.radii.x + h;
    float r_mu = r * dot(dir, atmo_frame.up.xyz);

    // Ordered offsets of a 4 x 4 block; the composite averages the whole block.
    uint2 b = id.xy & 3u;
    uint2 m = uint2(b.x ^ b.y, b.y);
    float jitter = (float(((m.x & 1u) << 3u) | ((m.y & 1u) << 2u) | (m.x & 2u) | ((m.y & 2u) >> 1u)) + 0.5) / 16.0;

    // [0] in front of the cloud on this ray, [1] behind it: in-scatter in the shade, and all.
    float3 lost[2] = { float3(0.0), float3(0.0) };
    float3 all[2] = { float3(1e-12), float3(1e-12) };
    float3 depth = 0.0; // optical depth so far (delta-M)
    const uint STEPS = 28u;
    float prev = 0.0;
    for (uint i = 1u; i <= STEPS; i++)
    {
        float u = float(i) / float(STEPS);
        float s1 = stop * u * lerp(u, 1.0, 0.25);
        float dt = s1 - prev;
        float t = prev + dt * jitter;
        prev = s1;
        float3 p = dir * t;
        float2 q = float2(dot(p, sf.east.xyz) + sf.east.w, dot(p, sf.north.xyz) + sf.north.w);
        float2 qc = q - float2(sf.east.w, sf.north.w);
        float z = sf.up.w + dot(p, sf.up.xyz) + dot(qc, qc) / (2.0 * EARTH_R);
        float t_km = t * 1e-3;
        float hs = height_from_rho2(atmo, rho2_along(atmo, h, r_mu, t_km));
        Medium med = sample_medium(atmo, hs);
        float3 ext = max(med.extinction - fwd * med.sca_mie, 1e-9);
        float dt_km = dt * 1e-3;
        float2 lit = air_lit(p, q, z);
        float mu_s = clamp((r * atmo_frame.sun.w + t_km * nu) / (atmo.radii.x + hs), -1.0, 1.0);
        float3 beam = sun_transmittance_dm_h(hs, mu_s);
        float3 direct = beam * (med.sca_ray * ph_r + med.sca_mie * ph_m);
        // The cloud map holds exp(-tau), the light no droplet touched. Droplets scatter forward
        // (g = 0.85): the share g^2 stays in the beam (delta scaling), and of the rest the cloud
        // passes 1 / (1 + 0.75 (1 - g) tau) in all, spread over every direction (two streams).
        float tau = -log(max(lit.y, 6e-8));
        float ahead = exp(-(1.0 - 0.7225) * tau);
        float spread = max(1.0 / (1.0 + 0.1125 * tau) - ahead, 0.0);
        float3 kept = lit.x * (ahead * direct + spread * beam * (med.sca_ray + (1.0 - fwd) * med.sca_mie) / (4.0 * PI));
        float3 many = multiscatter_h(hs, mu_s) * (med.sca_ray + (1.0 - fwd) * med.sca_mie);
        if (atmo_frame.twilightLight.w > 0.0)
        {
            // The haze also holds the dusk while the Moon is the key (ap_integrate_parts). The
            // Moon's shade takes none of it.
            float nu2 = dot(dir, atmo_frame.twilightDir.xyz);
            float mu2 = clamp((r * atmo_frame.twilightDir.w + t_km * nu2) / (atmo.radii.x + hs), -1.0, 1.0);
            float3 phase = med.sca_ray * rayleigh_phase(nu2) + med.sca_mie * mie_phase_from_lut(atmo_mie_phase_lut, atmo_sampler, nu2);
            float3 ratio = atmo_frame.twilightLight.rgb / max(atmo_frame.solar.rgb, 1e-15);
            many += ratio * (sun_transmittance_dm_h(hs, mu2) * phase + multiscatter_h(hs, mu2) * (med.sca_ray + (1.0 - fwd) * med.sca_mie));
        }
        float3 weight = exp(-depth) * (1.0 - exp(-ext * dt_km)) / ext;
        uint part = t > cd ? 1u : 0u;
        lost[part] += weight * max(direct - kept, 0.0);
        all[part] += weight * (direct + many);
        depth += ext * dt_km;
    }
    // The shaded share times the haze the picture holds, split at the cloud as the picture is
    // (clouds.reconstruct): neither part can fall below zero.
    float2 uv = px / sf.size.xy;
    float3 far_haze = aerial_inscatter_scaled(uv, dir, stop * 1e-3);
    float3 near_haze = cd < stop ? min(aerial_inscatter_scaled(uv, dir, cd * 1e-3), far_haze) : far_haze;
    float3 loss = near_haze * (lost[0] / all[0]) + ct * (far_haze - near_haze) * (lost[1] / all[1]);
    // Stored without the aerosol phase: beside the sun it changes too much within a block to average.
    loss_out.Store(id.xy, float4(loss * sf.grid.z / ph_m, log2(end)));
}

// ---- over the scene: color - loss ----

struct VsOut { float4 pos : SV_Position; };

[shader("vertex")]
VsOut shafts_vs(uint vid : SV_VulkanVertexID)
{
    VsOut o;
    o.pos = float4(float2(float((vid << 1u) & 2u), float(vid & 2u)) * 2.0 - 1.0, 0.0, 1.0);
    return o;
}

[shader("fragment")]
float4 shafts_fs(VsOut i) : SV_Target0
{
    float3 dir;
    float here = log2(ray_end(i.pos.xy, dir));
    // 5 x 5 march texels: the 4 x 4 block of offsets, its edge weights following the pixel.
    float2 p = i.pos.xy * 0.5 - 0.5;
    int2 b = int2(floor(p));
    float2 f = p - float2(b);
    float3 sum = 0.0;
    float total = 0.0;
    float3 near_v = 0.0;
    float cloud_here = 1.0;
    if (sf.grid.w > 0.0)
        cloud_here = cloud_rad.SampleLevel(lin, i.pos.xy / sf.size.xy, 0.0).a;
    float near_d = 1e9;
    [unroll] for (int y = -1; y <= 3; y++)
    [unroll] for (int x = -1; x <= 3; x++)
    {
        int2 q = clamp(b + int2(x, y) - 1, int2(0, 0), int2(sf.size.zw) - 1);
        float wx = x == -1 ? 1.0 - f.x : (x == 3 ? f.x : 1.0);
        float wy = y == -1 ? 1.0 - f.y : (y == 3 ? f.y : 1.0);
        float4 v = loss_in.Load(int3(q, 0));
        float d = abs(v.a - here);
        float w = wx * wy * exp2(-10.0 * d);
        if (sf.grid.w > 0.0)
            w *= exp2(-12.0 * abs(cloud_rad.Load(cloud_texel(march_px(uint2(q)))).a - cloud_here)); // clear sky loses far more than a cloud
        sum += v.rgb * w;
        total += w;
        if (d < near_d)
        {
            near_d = d;
            near_v = v.rgb;
        }
    }
    float3 ph_m = mie_phase_from_lut(atmo_mie_phase_lut, atmo_sampler, dot(dir, atmo_frame.sun.xyz));
    return float4((total > 1e-3 ? sum / total : near_v) * ph_m, 0.0);
}
