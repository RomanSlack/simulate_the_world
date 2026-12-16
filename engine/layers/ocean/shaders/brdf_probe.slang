// ocean-0002 probe: evaluates water_surface.water_brdf_glint for N samples.
import water_surface;

struct BrdfSample
{
    float4 wind_n_surf; // wind east, wind north, n_water, surfactant
    float4 l;           // xyz
    float4 v;           // xyz
};

struct ProbeParams
{
    uint count;
    uint pad0;
    uint pad1;
    uint pad2;
};

[[vk::binding(0, 0)]] StructuredBuffer<BrdfSample> samples;
[[vk::binding(1, 0)]] RWStructuredBuffer<float> results;
[[vk::binding(2, 0)]] ConstantBuffer<ProbeParams> params;

[shader("compute")]
[numthreads(64, 1, 1)]
void cs_main(uint3 tid : SV_DispatchThreadID)
{
    uint i = tid.x;
    if (i >= params.count)
        return;
    BrdfSample smp = samples[i];
    float3 s = slope_variance_total(smp.wind_n_surf.xy, smp.wind_n_surf.w);
    results[i] = water_brdf_glint(smp.wind_n_surf.z, s, smp.l.xyz, smp.v.xyz);
}
