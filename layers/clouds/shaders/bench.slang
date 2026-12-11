// clouds_bench glue (examples/clouds_bench.rs), never used by the engine: the material
// resolve stand-in the Dive app uses (terrain's lit colour x sun irradiance / pi), and a
// non-finite pixel counter over color.hdr and clouds.radiance.

struct VsOut
{
    float4 pos : SV_Position;
};

[shader("vertex")]
VsOut fs_vs(uint vid: SV_VulkanVertexID)
{
    float2 p = float2(float((vid << 1u) & 2u), float(vid & 2u));
    VsOut o;
    o.pos = float4(p * 2.0 - 1.0, 0.0, 1.0);
    return o;
}

struct ResolveParams
{
    float4 scale; // rgb: radiance per unit of terrain's shade, times pre_exposure
};

[[vk::binding(0, 0)]] ConstantBuffer<ResolveParams> rp;
[[vk::binding(1, 0)]] Texture2D<float4> surface_ldr; // Rgba8UnormSrgb: loads as linear
[[vk::binding(2, 0)]] Texture2D<float> vis_depth;    // reversed Z, 0 = nothing drawn

[shader("fragment")]
float4 resolve_fs(VsOut i) : SV_Target0
{
    int2 px = int2(i.pos.xy);
    if (vis_depth.Load(int3(px, 0)) <= 0.0)
        return float4(0.0, 0.0, 0.0, 1.0);
    float3 c = surface_ldr.Load(int3(px, 0)).rgb;
    return float4(c * rp.scale.rgb, 1.0);
}

// Non-finite pixels: counts[frame slot] += pixels of color.hdr (rgb) and clouds.radiance
// (rgba) with an Inf or NaN channel.
[[vk::binding(3, 0)]] Texture2D<float4> nf_color;
[[vk::binding(4, 0)]] Texture2D<float4> nf_clouds;
[[vk::binding(5, 0)]] RWStructuredBuffer<uint> nf_counts;
[[vk::binding(6, 0)]] ConstantBuffer<uint4> nf_slot; // x: slot

bool bad(float x)
{
    return (asuint(x) & 0x7f800000u) == 0x7f800000u;
}

[shader("compute")]
[numthreads(16, 16, 1)]
void nonfinite_main(uint3 id: SV_DispatchThreadID)
{
    uint w, h;
    nf_color.GetDimensions(w, h);
    uint n = 0u;
    if (id.x < w && id.y < h)
    {
        float4 c = nf_color.Load(int3(int2(id.xy), 0));
        n += (bad(c.r) || bad(c.g) || bad(c.b)) ? 1u : 0u;
    }
    uint cw, ch;
    nf_clouds.GetDimensions(cw, ch);
    if (id.x < cw && id.y < ch)
    {
        float4 c = nf_clouds.Load(int3(int2(id.xy), 0));
        n += (bad(c.r) || bad(c.g) || bad(c.b) || bad(c.a)) ? 1u : 0u;
    }
    if (n > 0u)
        InterlockedAdd(nf_counts[nf_slot.x], n);
}
