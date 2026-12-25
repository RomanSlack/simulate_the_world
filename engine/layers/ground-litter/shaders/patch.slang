// examples/patch.rs only: a bare sloping plane under the litter.
#include "litter_field.slang"

struct Patch
{
    float4x4 inv_view_proj;
    float4x4 view_proj;
    float4 normal; // of the plane (ECEF), distance of the camera above it
    float4 up;     // w: pixels per radian
    float4 sun;
    float4 sun_w;
    float4 sky_w;
};
[[vk::binding(0, 0)]] ConstantBuffer<Patch> P;
[[vk::binding(1, 0)]] ConstantBuffer<LitterView> view;
[[vk::binding(2, 0)]] Texture2DArray<float4> field;
[[vk::binding(3, 0)]] SamplerState lin;

struct V { float4 pos : SV_Position; float2 ndc : NDC; };

[shader("vertex")]
V patch_vs(uint vid : SV_VulkanVertexID)
{
    float2 p = float2(float((vid << 1) & 2u), float(vid & 2u)) * 2.0 - 1.0;
    V o;
    o.pos = float4(p, 0.5, 1.0);
    o.ndc = p;
    return o;
}

struct Out { float4 ldr : SV_Target0; float4 surf : SV_Target1; float depth : SV_Depth; };

[shader("fragment")]
Out patch_fs(V i)
{
    float4 h = mul(P.inv_view_proj, float4(i.ndc, 0.5, 1.0));
    float3 d = normalize(h.xyz / h.w);
    float down = -dot(d, P.normal.xyz);
    Out o;
    o.surf = float4(0.0, 0.0, 0.0, 0.0);
    o.ldr = float4(0.45, 0.55, 0.70, 1.0);
    o.depth = 0.0;
    float t = P.normal.w / max(down, 1e-5);
    if (down > 0.0 && t < 400.0)
    {
        float3 p = d * t;
        float4 c = mul(P.view_proj, float4(p, 1.0));
        o.depth = c.z / c.w;
        float foot = t / P.up.w * min(1.0 / sqrt(down), 3.0);
        LitterAt a = litter_at(view, field, lin, p, P.normal.xyz, P.up.xyz, foot);
        float3 soil = float3(0.089, 0.059, 0.036);
        float3 E = P.sky_w.rgb * (0.6 + 0.4 * dot(a.n, P.up.xyz)) + P.sun_w.rgb * saturate(dot(a.n, P.sun.xyz));
        float3 E0 = P.sky_w.rgb + P.sun_w.rgb * saturate(dot(P.normal.xyz, P.sun.xyz));
        o.ldr = float4(lerp(soil * E0, a.rho * E, a.cover), 1.0);
    }
    return o;
}
