// weather.air: fog, haze, canyon mist and rain between the eye and the scene,
// marched at half resolution, then laid over color.hdr before temporal AA.
#include "air_common.slang"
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
        // Thickest on the valley floor, so the feet of the ranges pale first.
        float under = (lid - l.z) / af.haze.y;
        k += af.haze.x * smoothstep(-0.12, 0.10, under) * (0.45 + 1.1 * saturate(under)) * (1.0 + 0.8 * sheet.x);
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

// Rain leaves the cloud as threads. Each thread belongs to its source, so it
// keeps its identity all the way down and leans as one piece. Finer ones than
// the sampling distance `gap` fade out.
float threads(float2 q, float gap)
{
    float3 w = saturate(1.6 - gap / float3(400.0, 120.0, 30.0));
    float e = 0.0;
    if (w.x > 0.0) e += 1.5 * w.x * field(1u, float3(q, 0.0), 0.0).x;
    if (w.y > 0.0) e += 1.7 * w.y * field(2u, float3(q, 0.0), 0.0).y;
    if (w.z > 0.0) e += 1.4 * w.z * field(2u, float3(q * 4.7, 0.0), 0.0).x;
    // One broad curtain, streaked, not a row of separate beams.
    return 0.4 + 0.6 * exp(e);
}

// Rain extinction averaged over one march step. `along` is the step on the map,
// `sink` its change of altitude, `n` where in the step this point lies, `here`
// the sky map at this point.
float rain_at(float3 l, float4 g, float4 here, float2 along, float sink, float n)
{
    float fallen = here.y - l.z;
    if (af.haze.z <= 0.0 || fallen <= -350.0) return 0.0;
    // Where these drops left the cloud. The wind weakens towards the ground, so
    // a shaft trails behind its cloud and bends as it falls.
    float2 q = l.xy - af.wind.zw * max(fallen, 0.0) * (0.35 + 0.65 * saturate(fallen / 1600.0));
    float src = sky_map.SampleLevel(lin, map_uv(q), 0.0).z;
    // Steps longer than half a texel of the map average it.
    if (dot(along, along) > 0.25 * af.grid.z * af.grid.z)
        src = (src + sky_map.SampleLevel(lin, map_uv(q - along / 3.0), 0.0).z + sky_map.SampleLevel(lin, map_uv(q + along / 3.0), 0.0).z) / 3.0;
    if (src <= 0.02) return 0.0;
    src = saturate(src * (0.85 + 1.5 * field(0u, float3(q, 0.0), 0.0).y));
    // The curtain is far finer than a march step, so sample it inside the step.
    float2 lean = along + af.wind.zw * sink;
    float gap = length(lean) / 3.0;
    float t = 0.0;
    [unroll] for (int i = 0; i < 2; i++)
        t += threads(q + lean * ((float(i) + n) / 2.0 - n), gap) / 2.0;
    float core = src * src * t;
    // Light rain evaporates before it lands. Heavy cores reach the ground, at
    // about half their strength in this deep dry air.
    float reach = lerp(0.45, 1.6, smoothstep(0.02, 0.5, src * src * lerp(1.0, t, 0.5)));
    float drop = max(fallen, 0.0) / (max(here.y - g.x, 200.0) * reach);
    float left = exp(-2.0 * drop * drop);
    // Melting snow makes the shaft densest where it hangs from the cloud. It
    // starts inside the cloud, whose visible base is ragged.
    float top = smoothstep(-350.0, 100.0, fallen) * (1.0 + 2.0 * exp(-max(fallen, 0.0) / 500.0));
    return af.haze.z * core * left * top * 0.0006;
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
    float2 level = float2(dot(ray, af.east.xyz), dot(ray, af.north.xyz));
    // There is no weather above band.y. Spend every step under it.
    float to_top = (af.band.y - af.up.w) / (abs(rise) > 1e-4 ? rise : 1e-4);
    float limit = min(hit, 1.05 * af.grid.x);
    float first = 0.0;
    if (af.up.w < af.band.y)
        limit = rise > 1e-4 ? min(limit, to_top) : limit;
    else
        first = rise < -1e-4 ? min(to_top, limit) : limit;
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
    float prev = first;
    // Path through weather so far, and the part of it outside terrain shadow.
    float2 path = 0.0;
    for (uint i = 0u; i < STEPS; i++)
    {
        // Dense near the eye and again where the ray meets the ground.
        float u0 = float(i + 1u) / float(STEPS);
        float curve = u0 * u0 * (1.7 - 0.7 * u0);
        float tail = 1.0 - (1.0 - u0) * (1.0 - u0);
        float s1 = first + (limit - first) * (hit < FAR ? lerp(curve, tail, 0.35 + 0.3 * u0) : curve);
        float dt = max(s1 - prev, 0.0);
        float t = prev + dt * n;
        prev = s1;
        float3 l = air_local(af, ray * t);
        float edge = map_edge(l.xy);
        if (edge > 0.0 && trans > 0.004)
        {
            float4 g = ground.SampleLevel(lin, map_uv(l.xy), 0.0);
            float4 above = sky_map.SampleLevel(lin, map_uv(l.xy), 0.0);
            float wet = rain_at(l, g, above, level * dt, rise * dt, n) * edge;
            float still = still_air(l, g) * edge;
            float k = wet + still;
            if (k > 1e-8)
            {
                float lit = smoothstep(-40.0 - 0.012 * t, 60.0 + 0.012 * t, l.z - above.w);
                // Cloud between this parcel and the sun.
                float2 toward = float2(dot(af.sun.xyz, af.east.xyz), dot(af.sun.xyz, af.north.xyz));
                float2 cq = l.xy + toward * max(above.y + 500.0 - l.z, 0.0) / max(af.sun.w, 0.06);
                float shade = sky_map.SampleLevel(lin, map_uv(cq), 0.0).x;
                if (l.z >= above.y + 500.0) shade = 0.0;
                float sunlit = lit * exp(-min(shade, 60.0) * 0.55);
                // Cloud passes most of what it takes from the beam on as diffuse light:
                // two streams, conservative scattering, asymmetry 0.85.
                float passed = lit * max(1.0 / (1.0 + 0.11 * shade), exp(-min(shade, 60.0) * 0.55));
                float open = lerp(0.42, 1.0, exp(-0.02 * above.x));
                float3 fill = af.sky.rgb * (0.62 * open / 3.14159265)
                            + af.beam.rgb * (passed * max(af.sun.w, 0.0) * 0.42 / 3.14159265);
                float3 j = fill + af.beam.rgb * sunlit * lerp(phase_rain, phase_fog, still / k);
                float3 apl, apt;
                ap_froxel(uv, t * 0.001, apl, apt);
                // The froxels know no ridges. Clear air in their shadow keeps only sky light,
                // or a sun behind a mountain shines through it.
                path += dt * float2(1.0, lit);
                apl *= lerp(0.3, 1.0, path.y / max(path.x, 1e-3));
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
