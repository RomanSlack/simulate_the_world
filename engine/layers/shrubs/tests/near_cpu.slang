// Draws the crowns of near.slang on the CPU, seen from straight above, for src/contract.rs: its own
// vertex and fragment functions between a small rasteriser. Derivatives read as 0 (all in detail).
#define fwidth(x) 0.0
#define discard return (FsOut)0
#include "near.slang"

struct View { float4 east; float4 north; float4 up; }; // w: camera height over the ground, half the side, pixels a side
[[vk::binding(1, 0)]] ConstantBuffer<View> V;
[[vk::binding(2, 0)]] StructuredBuffer<float> crowns;    // NearShrub, 18 floats
[[vk::binding(3, 0)]] RWStructuredBuffer<float4> image;  // rgb shade, height over the camera (0: nothing)

float3 on_screen(float3 wp)
{
    float z = dot(wp, V.up.xyz), k = V.east.w / -z;
    float2 q = float2(dot(wp, V.east.xyz), -dot(wp, V.north.xyz)) * k / V.north.w;
    return float3((q * 0.5 + 0.5) * V.up.w, z);
}

[shader("compute")] [numthreads(1, 1, 1)]
void near_draw(uint3 id : SV_DispatchThreadID)
{
    uint b = id.x * 18u;
    float c[18];
    for (uint k = 0u; k < 18u; k++)
        c[k] = crowns[b + k];
    int side = int(V.up.w);
    for (uint e = 0u; e < uint(c[14]) + 45u; e++)
    {
        VOut v[3];
        for (uint t = 0u; t < 2u; t++)
        {
            for (uint k = 0u; k < 3u; k++)
                v[k] = near_vs(6u * e + 3u * t + k, float4(c[0], c[1], c[2], c[3]), float4(c[4], c[5], c[6], c[7]), float4(c[8], c[9], c[10], c[11]), asuint(c[12]), c[13], c[14], c[15], float2(c[16], c[17]));
            float3 p0 = on_screen(v[0].wp), p1 = on_screen(v[1].wp), p2 = on_screen(v[2].wp);
            float2 u1 = p1.xy - p0.xy, u2 = p2.xy - p0.xy;
            float area = u1.x * u2.y - u1.y * u2.x;
            bool drawn = v[0].pos.x != 2.0 || v[0].pos.y != 2.0; // near_vs puts what it leaves out there
            int2 lo = max(int2(floor(min(p0.xy, min(p1.xy, p2.xy)))), int2(0, 0));
            int2 hi = min(int2(ceil(max(p0.xy, max(p1.xy, p2.xy)))), int2(side - 1, side - 1));
            if (drawn && abs(area) > 1e-9)
                for (int y = lo.y; y <= hi.y; y++)
                    for (int x = lo.x; x <= hi.x; x++)
                    {
                        float2 q = float2(float(x) + 0.5, float(y) + 0.5) - p0.xy;
                        float b1 = (q.x * u2.y - q.y * u2.x) / area, b2 = (u1.x * q.y - u1.y * q.x) / area;
                        float z = p0.z + b1 * (p1.z - p0.z) + b2 * (p2.z - p0.z);
                        float4 old = image[uint(y * side + x)];
                        if (b1 >= 0.0 && b2 >= 0.0 && b1 + b2 <= 1.0 && (old.w == 0.0 || z > old.w))
                        {
                            VOut i = v[0];
                            i.n = v[0].n + b1 * (v[1].n - v[0].n) + b2 * (v[2].n - v[0].n);
                            i.wp = v[0].wp + b1 * (v[1].wp - v[0].wp) + b2 * (v[2].wp - v[0].wp);
                            i.uv = v[0].uv + b1 * (v[1].uv - v[0].uv) + b2 * (v[2].uv - v[0].uv);
                            FsOut o = near_fs(i);
                            if (o.shade.w > 0.0)
                                image[uint(y * side + x)] = float4(o.shade.rgb, z);
                        }
                    }
        }
    }
}
