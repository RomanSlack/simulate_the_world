// Test-only material stand-in: reads every light input through the `lighting` module and
// writes 16 words per pixel (seed4, blue noise, and the five contract functions), so the
// GPU tests check Rust vs Slang sample sequences and hash a frame of light inputs.

#include "lighting.slang"

struct ProbeParams
{
    uint2 size;
    uint frame_index;
    uint pass_id;
};

[[vk::binding(0, 0)]] RWStructuredBuffer<uint> probe_out;
[[vk::binding(1, 0)]] StructuredBuffer<uint> blue_noise_ranks;
[[vk::binding(2, 0)]] ConstantBuffer<ProbeParams> probe;

[shader("compute")]
[numthreads(8, 8, 1)]
void probe_main(uint3 id: SV_DispatchThreadID)
{
    if (id.x >= probe.size.x || id.y >= probe.size.y)
        return;
    uint2 p = id.xy;
    uint4 ls = light_key.sample_layer_state;
    uint4 s = light_seed4(ls, p, probe.frame_index, probe.pass_id, 0u);
    float bn = light_blue_noise(blue_noise_ranks, ls, p, probe.frame_index, probe.pass_id);
    float3 n = normalize(float3(bn - 0.5, rand01(s.x) - 0.5, 0.5));
    KeyLight k = key_light(p, float3(0.0, 0.0, -1.0));
    float3 e = sky_irradiance(p, n);
    float3 r = sky_specular(p, n, rand01(s.y));
    float3 w = reflect_radiance(p, n, 0.0);
    float rs = resolved_scale(p);
    uint o = (p.y * probe.size.x + p.x) * 16u;
    probe_out[o + 0u] = s.x;
    probe_out[o + 1u] = s.y;
    probe_out[o + 2u] = s.z;
    probe_out[o + 3u] = s.w;
    probe_out[o + 4u] = asuint(bn);
    probe_out[o + 5u] = asuint(k.radiance.x);
    probe_out[o + 6u] = asuint(k.radiance.y);
    probe_out[o + 7u] = asuint(k.radiance.z);
    probe_out[o + 8u] = asuint(e.x);
    probe_out[o + 9u] = asuint(e.y);
    probe_out[o + 10u] = asuint(e.z);
    probe_out[o + 11u] = asuint(r.x);
    probe_out[o + 12u] = asuint(r.y);
    probe_out[o + 13u] = asuint(r.z);
    probe_out[o + 14u] = asuint(w.x + w.y + w.z);
    probe_out[o + 15u] = asuint(rs);
}
