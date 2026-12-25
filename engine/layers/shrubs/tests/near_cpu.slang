
// Appended to near.slang by src/look.rs: its vertex and pixel shaders behind a plain rasteriser, one
// group per crown. The picture holds near_fs's rgb and 1 + direct share, 0 where nothing is drawn.
[[vk::binding(1, 0)]] StructuredBuffer<uint> crowns; // near.rs NearShrub, 18 words
[[vk::binding(2, 0)]] RWStructuredBuffer<float4> picture;
[[vk::binding(3, 0)]] RWStructuredBuffer<float> nearest; // depth of what is drawn (m)
[[vk::binding(4, 0)]] StructuredBuffer<uint> extent;

float crown_f(uint i, uint k) { return asfloat(crowns[i * 18u + k]); }
float4 crown_f4(uint i, uint k) { return float4(crown_f(i, k), crown_f(i, k + 1u), crown_f(i, k + 2u), crown_f(i, k + 3u)); }

VOut corner_of(uint i, uint vid)
{
    return near_vs(vid, crown_f4(i, 0u), crown_f4(i, 4u), crown_f4(i, 8u), crowns[i * 18u + 12u], crown_f(i, 13u), crown_f(i, 14u), crown_f(i, 15u), float2(crown_f(i, 16u), crown_f(i, 17u)));
}

float cross2(float2 a, float2 b) { return a.x * b.y - a.y * b.x; }

[shader("compute")]
[numthreads(1, 1, 1)]
void soft(uint3 id : SV_DispatchThreadID)
{
    uint i = id.x;
    int size = int(extent[0]);
    uint elements = max(uint(ceil(crown_f(i, 14u))), 44u);
    for (uint t = 0u; t < elements * 2u; t++)
    {
        VOut v[3];
        float2 s[3];
        [unroll] for (uint c = 0u; c < 3u; c++)
        {
            v[c] = corner_of(i, t * 3u + c);
            s[c] = (float2(v[c].pos.x, -v[c].pos.y) / v[c].pos.w * 0.5 + 0.5) * float(size) - 0.5;
        }
        float area = cross2(s[1] - s[0], s[2] - s[0]);
        if (abs(area) > 1e-9)
        {
            int2 lo = max(int2(ceil(min(s[0], min(s[1], s[2])))), int2(0, 0));
            int2 hi = min(int2(floor(max(s[0], max(s[1], s[2])))), int2(size - 1, size - 1));
            for (int y = lo.y; y <= hi.y; y++)
                for (int x = lo.x; x <= hi.x; x++)
                {
                    float2 q = float2(float(x), float(y));
                    float3 b = float3(cross2(s[1] - q, s[2] - q), cross2(s[2] - q, s[0] - q), cross2(s[0] - q, s[1] - q)) / area;
                    if (b.x >= 0.0 && b.y >= 0.0 && b.z >= 0.0)
                    {
                        b /= float3(v[0].pos.w, v[1].pos.w, v[2].pos.w);
                        b /= b.x + b.y + b.z;
                        VOut o = v[0];
                        o.n = v[0].n * b.x + v[1].n * b.y + v[2].n * b.z;
                        o.wp = v[0].wp * b.x + v[1].wp * b.y + v[2].wp * b.z;
                        o.uv = v[0].uv * b.x + v[1].uv * b.y + v[2].uv * b.z;
                        float d = length(o.wp);
                        uint at = uint(y * size + x);
                        if (d < nearest[at])
                        {
                            float4 shade = near_fs(o).shade;
                            if (shade.a > 0.0)
                            {
                                picture[at] = shade;
                                nearest[at] = d;
                            }
                        }
                    }
                }
        }
    }
}
