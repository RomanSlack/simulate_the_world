// stw-geology: loose and rooted blocks as geometry (ADR 0093). Each stone is the intersection of
// 14 half-spaces (three joint pairs and eight hashed corner cuts): a convex polyhedron with flat
// broken faces. The mesh is an icosphere pushed onto that surface; the pixel picks its own plane,
// so faces and edges are exact however coarse the mesh. Drawn into terrain's targets before the
// depth copy, with alpha 2/3 in terrain.normal, which tells geology.rock that the pixel is rock:
// the same rock material as the face it fell from is then evaluated on it.

struct TalusFrame
{
    float4x4 vp;
    float4 offset;  // batch origin - camera (m, ECEF axes), w unused
    float4 sun;     // direction, w intensity
    float4 sky;     // rgb, w ambient
    float4 up;      // vertical at the camera
};
struct Stone
{
    float4 p;       // centre from the batch origin (m), w seed (uint bits)
    float4 x, y, z; // half axes (m), w of x: distance where the stone has shrunk to nothing
};

[[vk::binding(0, 0)]] ConstantBuffer<TalusFrame> F;
[[vk::binding(1, 0)]] StructuredBuffer<Stone> stones;
[[vk::binding(2, 0)]] StructuredBuffer<float4> sphere;

struct TalusOut
{
    float4 pos : SV_Position;
    float3 dir : DIR;                     // in the stone's own axes
    nointerpolation uint id : STONE;
};

uint th(uint x)
{
    x ^= x >> 16u; x *= 0x7feb352du; x ^= x >> 15u; x *= 0x846ca68bu;
    return x ^ (x >> 16u);
}
float tu(uint x) { return float(th(x) >> 8u) / 16777216.0; }

// Plane k of the stone: outward normal, w distance from the centre.
float4 stone_plane(uint seed, uint k)
{
    if (k < 6u)
    {
        float3 n = 0.0;
        n[k >> 1u] = (k & 1u) != 0u ? -1.0 : 1.0;
        float3 lean = float3(tu(seed + 11u * k + 1u), tu(seed + 11u * k + 2u), tu(seed + 11u * k + 3u)) - 0.5;
        return float4(normalize(n + 0.42 * lean), 0.72 + 0.28 * tu(seed + 11u * k + 4u));
    }
    uint c = k - 6u;
    float3 n = float3((c & 1u) != 0u ? 1.0 : -1.0, (c & 2u) != 0u ? 1.0 : -1.0, (c & 4u) != 0u ? 1.0 : -1.0);
    n *= 0.25 + float3(tu(seed + 11u * k + 1u), tu(seed + 11u * k + 2u), tu(seed + 11u * k + 3u));
    return float4(normalize(n), 0.80 + 0.45 * tu(seed + 11u * k + 4u));
}

// Distance to the surface along dir (unit), and the plane hit.
float stone_radius(uint seed, float3 dir, out float3 n)
{
    float r = 10.0;
    n = dir;
    [unroll] for (uint k = 0u; k < 14u; ++k)
    {
        float4 pl = stone_plane(seed, k);
        float d = dot(dir, pl.xyz);
        float t = d > 1e-3 ? pl.w / d : 10.0;
        n = t < r ? pl.xyz : n;
        r = min(r, t);
    }
    return r;
}

[shader("vertex")]
TalusOut vs_talus(uint vid : SV_VulkanVertexID, uint iid : SV_VulkanInstanceID)
{
    Stone s = stones[iid];
    TalusOut o;
    o.id = iid;
    o.dir = sphere[vid].xyz;
    float3 c = s.p.xyz + F.offset.xyz;
    float scale = 1.0 - smoothstep(0.75, 1.0, length(c) / s.x.w);
    float4 clip = mul(F.vp, float4(c, 1.0));
    float reach = length(s.x.xyz) + length(s.y.xyz) + length(s.z.xyz);
    if (scale <= 0.0 || clip.w < -reach)
    {
        o.pos = float4(0.0, 0.0, -1.0, 1.0);
        return o;
    }
    float3 n;
    float3 q = o.dir * (stone_radius(asuint(s.p.w), o.dir, n) * scale);
    o.dir = q;
    o.pos = mul(F.vp, float4(c + s.x.xyz * q.x + s.y.xyz * q.y + s.z.xyz * q.z, 1.0));
    return o;
}

struct TalusPixel { float4 color : SV_Target0; float4 normal : SV_Target1; };

[shader("fragment")]
TalusPixel fs_talus(TalusOut i)
{
    Stone s = stones[i.id];
    float3 nl;
    stone_radius(asuint(s.p.w), normalize(i.dir), nl);
    float3 n = normalize(nl.x * s.x.xyz / dot(s.x.xyz, s.x.xyz) + nl.y * s.y.xyz / dot(s.y.xyz, s.y.xyz) + nl.z * s.z.xyz / dot(s.z.xyz, s.z.xyz));
    // terrain's own shade over a rock grey: the resolve divides it out again
    float3 light = F.sun.w * float3(1.0, 0.96, 0.90) * max(dot(n, F.sun.xyz), 0.0) + F.sky.w * F.sky.rgb * (0.6 + 0.4 * dot(n, F.up.xyz));
    TalusPixel o;
    o.color = float4(float3(0.24, 0.21, 0.17) * light, 1.0);
    o.normal = float4(n * 0.5 + 0.5, 2.0 / 3.0);
    return o;
}
