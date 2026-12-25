// weather.air: fog, haze, canyon mist and rain between the eye and the scene,
// marched at half resolution, then laid over color.hdr before temporal AA.
#include "air_common.slang"
#include "pool.slang"
#define ATMOSPHERE_SET 1
#include "atmosphere_frame.slang"

[[vk::binding(0, 0)]] ConstantBuffer<AirFrame> af;
[[vk::binding(1, 0)]] Texture2D<float4> ground;   // height, 6 km basin floor, 1.4 km hollow floor, mean rise above the basin floor
[[vk::binding(2, 0)]] SamplerState lin;
[[vk::binding(3, 0)]] Texture2D<float4> sky_map;  // cloud tau, base, rain, terrain shade line
[[vk::binding(4, 0)]] Texture3D<float2> air_noise;
[[vk::binding(5, 0)]] SamplerState wrap;
[[vk::binding(6, 0)]] Texture2D<float> air_depth;
[[vk::binding(7, 0)]] [[vk::image_format("rgba16f")]] WTexture2D<float4> air_out;
[[vk::binding(8, 0)]] [[vk::image_format("r32f")]] WTexture2D<float> air_dist;
[[vk::binding(9, 0)]] Texture2D<float4> air_in;
[[vk::binding(10, 0)]] Texture2D<float> dist_in;

static const float FAR = 1e30;

float3 view_ray(float2 uv)
{
    float4 w = mul(af.inv_view_proj, float4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 1.0, 1.0));
    return normalize(w.xyz / w.w);
}
float surface_distance(float2 uv, float d)
{
    if (d <= 0.0) return FAR;
    float4 w = mul(af.inv_view_proj, float4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, d, 1.0));
    return length(w.xyz / w.w);
}

float2 map_uv(float2 q) { return q / (2.0 * af.grid.x) + 0.5; }
float map_edge(float2 q)
{
    return 1.0 - smoothstep(0.80, 0.98, max(abs(q.x), abs(q.y)) / af.grid.x);
}

// Drifting ECEF noise: the anchor's phase plus the offset from it. `flat`
// compresses the pattern vertically, since stable air lies in sheets.
float2 field(uint k, float3 l, float flat)
{
    float3 e = af.east.xyz * l.x + af.north.xyz * l.y + af.up.xyz * (l.z * flat);
    return air_noise.SampleLevel(wrap, af.phase[k].xyz + e / af.phase[k].w, 0.0);
}

float hg(float g, float mu)
{
    float d = 1.0 + g * g - 2.0 * g * mu;
    return (1.0 - g * g) / (12.566371 * d * sqrt(d));
}

struct Air
{
    float fog;
    float rain;
};

// Extinction of the still-air parts: valley pool, haze lid, hillside mist.
float still_air(float3 l, float4 g)
{
    float above = l.z - g.x;
    float k = 0.0;
    if (af.fog.x > 0.0)
    {
        float2 broad = field(0u, l, 2.0);
        float2 fine = field(1u, l, 1.6);
        // The pool fills the lowest ground first. Its lid undulates.
        float lid = g.y + af.fog.y * (1.0 + 1.5 * broad.x + 0.45 * fine.x);
        float in_pool = smoothstep(0.0, 0.42 * af.fog.y, lid - l.z);
        float patch = smoothstep(-0.34, 0.30, broad.y + 0.35 * fine.y + 0.55 - af.fog.z);
        k += af.fog.x * in_pool * patch * (0.7 + 0.6 * saturate(fine.x + 0.5));
    }
    if (af.haze.x > 0.0)
    {
        float2 sheet = field(0u, l, 9.0);
        float lid = af.band.x + af.haze.y * (1.0 + 0.10 * sheet.y);
        k += af.haze.x * smoothstep(-0.12, 0.10, (lid - l.z) / af.haze.y) * (1.0 + 0.8 * sheet.x);
    }
    if (af.fog.w > 0.0)
    {
        // Mist fills wet hollows to a common level, and torn scraps of it
        // climb the slopes above, thin and close to the ground.
        float2 broad = field(0u, l, 1.0);
        float2 body = field(1u, l, 2.4);
        float2 wisp = field(2u, l, 1.3);
        float hollow = smoothstep(120.0, 340.0, g.w);
        float lid = g.z + 170.0 + 190.0 * broad.y + 60.0 * wisp.x;
        float level = smoothstep(-15.0, 85.0, lid - l.z);
        float scrap = 0.55 * smoothstep(0.0, 260.0, 620.0 - (l.z - g.z)) * exp(-max(above, 0.0) / 55.0);
        float cover = smoothstep(0.0, 0.34, body.x + 0.6 * wisp.x - 0.02);
        k += af.fog.w * hollow * max(level, scrap) * cover * (0.35 + 1.2 * saturate(wisp.y + 0.5));
    }
    return k;
}

// The cold pool's top where the ray crosses it: height of its slow swell (m) and
// how much sunlight that slope catches. One lookup per ray, at the crossing, so
// the surface carries no march noise. `pixel`: angle between neighbouring pixels.
float2 pool_swell(float3 ray, float rise, float pixel)
{
    float s = (af.pool.x - af.up.w) / (abs(rise) > 1e-3 ? rise : 1e-3);
    if (af.pool.z + af.pool.w <= 0.0 || s <= 0.0 || s > af.grid.x) return float2(0.0, 1.0);
    float2 q = air_local(af, ray * s).xy;
    float2 toward = float2(dot(af.sun.xyz, af.east.xyz), dot(af.sun.xyz, af.north.xyz));
    float flat_len = max(length(toward), 1e-3);
    float foot = s * pixel / max(abs(rise), 0.02);
    const float3 size = float3(50.0, 24.0, 10.0);
    float2 sum = 0.0;
    for (uint k = 0u; k < 3u; k++)
    {
        float period = af.phase[k].w;
        float seen = size[k] * (1.0 - smoothstep(0.2, 0.6, foot * 4.0 / period));
        float apart = period / 32.0;
        float here = field(k, float3(q, 0.0), 0.0).x;
        float next = field(k, float3(q + toward / flat_len * apart, 0.0), 0.0).x;
        sum += seen * float2(here, (next - here) / apart);
    }
    return float2(sum.x, clamp(1.0 - 0.7 * sum.y * flat_len / max(af.sun.w, 0.08), 0.35, 1.8));
}

// Mean extinction of the cold pool over one march step, from altitude z0 to z1:
// haze (x) and cloud (y). `roofed`: optical depth of the cloud over the place in
// the step where its light comes from, one free path behind the entry.
float2 cold_pool(float swell, float z0, float z1, float dt, out float roofed)
{
    float d0 = af.pool.x + swell - z0;
    float d1 = af.pool.x + swell - z1;
    float enter = max(d0, 0.0);
    float across = max(d1, 0.0) - enter;
    float path = abs(d1 - d0) / max(dt * af.pool.w, 1e-6);
    roofed = af.pool.w * pool_cloud_above(enter + sign(across) * min(0.5 * abs(across), path), af.band.z);
    return af.pool.zw * pool_mean(d0, d1, af.pool.y, af.band.z);
}

// `along` is the march step on the map. Detail finer than it is averaged out.
float rain_at(float3 l, float4 g, float2 along, out float under)
{
    float4 here = sky_map.SampleLevel(lin, map_uv(l.xy), 0.0);
    float fallen = here.y - l.z;
    under = 0.0;
    if (af.haze.z <= 0.0 || fallen <= -150.0) return 0.0;
    fallen = max(fallen, 0.0);
    // Where this drop left the cloud: the shaft trails back with the shear.
    float2 q = l.xy - af.wind.zw * fallen * (0.45 + 0.55 * saturate(fallen / 2000.0));
    float src = (sky_map.SampleLevel(lin, map_uv(q - along / 3.0), 0.0).z + sky_map.SampleLevel(lin, map_uv(q), 0.0).z
               + sky_map.SampleLevel(lin, map_uv(q + along / 3.0), 0.0).z) / 3.0;
    float gap = length(along);
    under = src;
    if (src <= 0.0) return 0.0;
    // Streaks belong to the source, so a filament keeps its identity all the
    // way down and leans as one piece.
    float3 s = float3(q, 0.0);
    float cells = field(0u, s, 0.0).y;
    float streak = field(1u, s, 0.0).x;
    float thread = field(2u, s, 0.0).y;
    float core = saturate(src * (0.75 + 1.6 * cells + 1.1 * streak * saturate(1.5 - gap / 900.0) + 0.35 * thread * saturate(1.5 - gap / 250.0)));
    // Light rain evaporates before it lands. Heavy cores reach the ground.
    float drop = max(here.y - g.x, 200.0);
    float reach = lerp(0.30, 1.7, smoothstep(0.08, 0.55, core));
    float left = 1.0 - smoothstep(0.55 * reach, reach, fallen / drop);
    float start = smoothstep(-150.0, 250.0, here.y - l.z);
    return af.haze.z * core * core * left * start * 0.0006;
}

[shader("compute")]
[numthreads(8, 8, 1)]
void air_main(uint3 id : SV_DispatchThreadID)
{
    if (any(id.xy >= uint2(af.size.zw))) return;
    float2 uv = (float2(id.xy) * 2.0 + 1.0) / af.size.xy;
    int2 px = int2(id.xy) * 2;
    // March to the farthest surface of the block. The overlay matches depth.
    float dmin = FAR;
    float dmax = 0.0;
    for (int j = 0; j < 4; j++)
    {
        int2 s = min(px + int2(j & 1, j >> 1), int2(af.size.xy) - 1);
        float d = surface_distance((float2(s) + 0.5) / af.size.xy, air_depth.Load(int3(s, 0)));
        dmin = min(dmin, d);
        dmax = max(dmax, d);
    }
    float hit = ((id.x + id.y) & 1u) == 0u ? dmin : dmax;
    float3 ray = view_ray(uv);
    float rise = dot(ray, af.up.xyz);
    float bend = (1.0 - rise * rise) / (2.0 * AIR_R);
    float2 swell = pool_swell(ray, rise, length(view_ray(uv + float2(0.0, 2.0 / af.size.y)) - ray));
    float limit = min(hit, 1.05 * af.grid.x);
    float mu = dot(ray, af.sun.xyz);
    // Forward lobe of droplets plus the broad share left by many scatterings.
    float phase_fog = 0.42 * hg(0.78, mu) + 0.58 * hg(0.12, mu);
    float phase_rain = 0.34 * hg(0.70, mu) + 0.66 * hg(0.05, mu);
    float3 lum = 0.0;
    float trans = 1.0;
    float n = frac(52.9829189 * frac(dot(float2(id.xy) + 5.588238 * fmod(af.grid.w, 64.0), float2(0.06711056, 0.00583715))));

    const uint STEPS = 48u;
    // From above a deck, the cloud below the eye hides the air under it.
    float veil = 1.0;
    float prev = 0.0;
    for (uint i = 0u; i < STEPS; i++)
    {
        // Dense near the eye and again where the ray meets the ground.
        float u0 = float(i + 1u) / float(STEPS);
        float curve = u0 * u0 * (1.7 - 0.7 * u0);
        float tail = 1.0 - (1.0 - u0) * (1.0 - u0);
        float s1 = limit * (hit < FAR ? lerp(curve, tail, 0.35 + 0.3 * u0) : curve);
        float dt = max(s1 - prev, 0.0);
        float t = prev + dt * n;
        float s0 = prev;
        prev = s1;
        float3 l = air_local(af, ray * t);
        float edge = map_edge(l.xy);
        if (edge > 0.0 && trans > 0.004 && l.z < 9000.0)
        {
            float4 g = ground.SampleLevel(lin, map_uv(l.xy), 0.0);
            float under;
            float wet = rain_at(l, g, float2(dot(ray, af.east.xyz), dot(ray, af.north.xyz)) * dt, under) * edge;
            float still = still_air(l, g) * edge;
            float roofed = 0.0;
            float2 pool = 0.0;
            if (af.pool.z + af.pool.w > 0.0) pool = edge * cold_pool(swell.x, af.up.w + s0 * (rise + s0 * bend), af.up.w + s1 * (rise + s1 * bend), dt, roofed);
            still += pool.x + pool.y;
            float k = wet + still;
            if (k > 1e-8)
            {
                float4 above = sky_map.SampleLevel(lin, map_uv(l.xy), 0.0);
                float lit = smoothstep(-40.0 - 0.012 * t, 60.0 + 0.012 * t, l.z - above.w);
                // Cloud between this parcel and the sun.
                float2 toward = float2(dot(af.sun.xyz, af.east.xyz), dot(af.sun.xyz, af.north.xyz));
                float2 cq = l.xy + toward * max(above.y + 500.0 - l.z, 0.0) / max(af.sun.w, 0.06);
                float shade = sky_map.SampleLevel(lin, map_uv(cq), 0.0).x;
                float sunlit = lit * (l.z < above.y + 500.0 ? exp(-min(shade, 60.0) * 0.55) : 1.0);
                float open = lerp(0.42, 1.0, exp(-0.02 * above.x));
                float3 fill = af.sky.rgb * (0.62 * open / 3.14159265)
                            + af.beam.rgb * (sunlit * max(af.sun.w, 0.0) * 0.42 / 3.14159265);
                float3 j = fill + af.beam.rgb * sunlit * lerp(phase_rain, phase_fog, still / k);
                // Under the pool's cloud the sun is gone and its light arrives spread out.
                j = lerp(j, fill, 1.0 - exp(-roofed / max(af.sun.w, 0.1))) / (1.0 + 0.11 * roofed);
                // A deep cloud over snow sends back most of what falls on it (two-stream, 0.75).
                if (pool.y > 0.0)
                {
                    float3 cloud = (af.sky.rgb * open + af.beam.rgb * (sunlit * max(af.sun.w, 0.0) * swell.y)) * (0.75 / 3.14159265 / (1.0 + 0.11 * roofed))
                                 + af.beam.rgb * (0.5 * sunlit * phase_fog * exp(-roofed / max(af.sun.w, 0.1)));
                    j = lerp(j, cloud, pool.y / k);
                }
                float3 apl, apt;
                ap_froxel(uv, t * 0.001, apl, apt);
                apl = max(apl - air_deficit_scaled(uv, ray, t * 0.001), 0.0); // shaded air (ADR 0305)
                if (af.up.w > above.y && l.z < above.y)
                {
                    float2 through = lerp(l.xy, float2(af.east.w, af.north.w), saturate((above.y + 400.0 - l.z) / max(af.up.w - l.z, 1.0)));
                    veil = min(veil, exp(-0.5 * min(sky_map.SampleLevel(lin, map_uv(through), 0.0).x, 60.0)));
                }
                float a = (1.0 - exp(-k * dt)) * veil;
                lum += trans * a * (j * apt + apl);
                trans *= 1.0 - a;
            }
        }
    }
    air_out.Store(id.xy, float4(lum, trans));
    air_dist.Store(id.xy, hit);
}

struct VsOut { float4 pos : SV_Position; };

[shader("vertex")]
VsOut air_vs(uint vid : SV_VulkanVertexID)
{
    VsOut o;
    o.pos = float4(float2(float((vid << 1u) & 2u), float(vid & 2u)) * 2.0 - 1.0, 0.0, 1.0);
    return o;
}

[shader("fragment")]
float4 air_fs(VsOut i) : SV_Target0
{
    float2 uv = i.pos.xy / af.size.xy;
    float here = min(surface_distance(uv, air_depth.Load(int3(int2(i.pos.xy), 0))), 1.05 * af.grid.x);
    float2 p = i.pos.xy * 0.5 - 0.5;
    int2 b = int2(floor(p));
    float2 f = p - float2(b);
    float4 sum = 0.0;
    float total = 0.0;
    [unroll] for (int y = -1; y <= 2; y++)
    [unroll] for (int x = -1; x <= 2; x++)
    {
        int2 q = clamp(b + int2(x, y), int2(0, 0), int2(af.size.zw) - 1);
        float2 e = (float2(x, y) - f) * 0.62;
        float d = min(dist_in.Load(int3(q, 0)), 1.05 * af.grid.x);
        float rel = abs(d - here) / max(min(d, here), 1.0);
        float w = exp(-dot(e, e) * 1.6) * (1e-4 + 1.0 / (1.0 + 400.0 * rel * rel + 12.0 * rel));
        sum += air_in.Load(int3(q, 0)) * w;
        total += w;
    }
    return sum / total;
}
