// examples/look.rs only: a bare slope under the dead wood, both with the sun map's shadows.
struct Bench
{
    float4x4 inv_view_proj;
    float4x4 sun_proj;
    float4 normal; // of the plane (ECEF), distance of the camera above it
    float4 sun;
    float4 sun_w;
    float4 sky_w;
};
[[vk::binding(0, 0)]] ConstantBuffer<Bench> P;
[[vk::binding(1, 0)]] Texture2D<float4> surface;
[[vk::binding(2, 0)]] Texture2D<float> depth;
[[vk::binding(3, 0)]] Texture2D<float> sun_map;

struct V { float4 pos : SV_Position; float2 ndc : NDC; };

[shader("vertex")]
V bench_vs(uint vid : SV_VulkanVertexID)
{
    float2 p = float2(float((vid << 1) & 2u), float(vid & 2u)) * 2.0 - 1.0;
    V o;
    o.pos = float4(p, 0.5, 1.0);
    o.ndc = p;
    return o;
}

float lit(float3 p, float bias)
{
    float4 c = mul(P.sun_proj, float4(p + P.sun.xyz * bias, 1.0));
    float2 uv = float2(c.x * 0.5 + 0.5, 0.5 - c.y * 0.5) * 2048.0 - 0.5;
    float2 f = frac(uv);
    int2 q = int2(floor(uv));
    float4 s;
    [unroll] for (int k = 0; k < 4; k++)
        s[k] = sun_map.Load(int3(q + int2(k & 1, k >> 1), 0)) > c.z ? 0.0 : 1.0;
    return lerp(lerp(s.x, s.y, f.x), lerp(s.z, s.w, f.x), f.y);
}

float h01(int2 p) { uint x = uint(p.x) * 73856093u ^ uint(p.y) * 19349663u; x ^= x >> 15; x *= 0x846ca68bu; x ^= x >> 16; return float(x >> 8) / 16777216.0; }

[shader("fragment")]
float4 bench_fs(V i) : SV_Target0
{
    int3 px = int3(int2(i.pos.xy), 0);
    float4 near = mul(P.inv_view_proj, float4(i.ndc, 0.5, 1.0));
    float3 d = normalize(near.xyz / near.w);
    float down = -dot(d, P.normal.xyz);
    float t = down > 0.0 ? P.normal.w / down : 1e9;
    float z = depth.Load(px);
    float4 s = surface.Load(px);
    if (z > 0.0)
    {
        float4 h = mul(P.inv_view_proj, float4(i.ndc, z, 1.0));
        float3 p = h.xyz / h.w;
        if (length(p) < t && s.a > 0.5)
            return float4(s.rgb * (1.0 - (s.a - 1.0) * (1.0 - lit(p, 0.35))), 1.0);
    }
    if (t > 500.0)
        return float4(0.45, 0.55, 0.70, 1.0);
    float3 p = d * t;
    float3 soil = float3(0.110, 0.080, 0.050) * (0.8 + 0.4 * h01(int2(floor(p.xy * 40.0))) * saturate(1.0 - t * 0.02));
    return float4(soil * (P.sky_w.rgb + P.sun_w.rgb * saturate(dot(P.normal.xyz, P.sun.xyz)) * lit(p, 0.05)), 1.0);
}
