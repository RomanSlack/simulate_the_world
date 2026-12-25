// Pass `atmosphere.sky`, second dispatch: sums the per-workgroup SH9 partials written by
// sky_view_main (sky.slang) into `atmosphere.sky_sh9` (10 x float4, rgb = sky radiance SH
// coefficients in W m^-2 sr^-1, basis order of atmosphere_frame.slang's sh9_basis; the tenth is
// the irradiance on a level surface, W m^-2).

[[vk::binding(0, 0)]] StructuredBuffer<float4> sh_partials;
[[vk::binding(1, 0)]] RWStructuredBuffer<float4> sky_sh9;

groupshared float3 gs[10][64];

[shader("compute")]
[numthreads(64, 1, 1)]
void sky_sh9_main(uint gi : SV_GroupIndex)
{
    uint n, stride;
    sh_partials.GetDimensions(n, stride);
    uint groups = n / 10;
    float3 acc[10];
    [ForceUnroll]
    for (int k = 0; k < 10; k++)
        acc[k] = float3(0.0, 0.0, 0.0);
    for (uint g = gi; g < groups; g += 64)
    {
        [ForceUnroll]
        for (int k = 0; k < 10; k++)
            acc[k] += sh_partials[g * 10 + k].rgb;
    }
    [ForceUnroll]
    for (int k = 0; k < 10; k++)
        gs[k][gi] = acc[k];
    GroupMemoryBarrierWithGroupSync();
    for (uint s = 32; s > 0; s >>= 1)
    {
        if (gi < s)
        {
            [ForceUnroll]
            for (int k = 0; k < 10; k++)
                gs[k][gi] += gs[k][gi + s];
        }
        GroupMemoryBarrierWithGroupSync();
    }
    if (gi < 10)
        sky_sh9[gi] = float4(gs[gi][0], 0.0);
}
