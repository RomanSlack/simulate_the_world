// stw-ground-litter: the litter under a point, from the field texture that pass.rs publishes.

#include "litter_floor.slang"

struct LitterView // pass.rs ViewGpu
{
    float4 anchor;  // local origin minus camera (ECEF, m), 1 when ready
    float4 basis_e; // local axes in ECEF; w camera height modulo 700 m
    float4 basis_n; // w finest units per metre
    float4 basis_u; // w share of broadleaf litter hidden by the green herb layer today
    float4 l2f;     // local east, north metres -> finest units
    int4 window;    // texels, shift, first texel minus origin (units)
    uint4 cell0;    // origin (finest units)
};

struct LitterAt
{
    float cover;  // share of the pixel to replace: litter, and trodden soil on trails
    float3 rho;
    float3 n;     // ground normal with the litter's relief
    float rough;
    float leafy;  // how much of the litter is broad leaves
};

// `p`: the point minus the camera (ECEF, m), `ns`: ground normal, `up`: unit vector up.
LitterAt litter_at(LitterView V, Texture2DArray<float4> field, SamplerState linear_sampler, float3 p, float3 ns, float3 up, float foot_m)
{
    LitterAt r;
    r.cover = 0.0;
    r.rho = float3(0.0, 0.0, 0.0);
    r.n = ns;
    r.rough = 0.95;
    r.leafy = 0.0;
    float3 rel = p - V.anchor.xyz;
    float2 l = float2(dot(rel, V.basis_e.xyz), dot(rel, V.basis_n.xyz));
    float2 f = float2(dot(V.l2f.xy, l), dot(V.l2f.zw, l));
    float texel = float(1 << V.window.y);
    float2 uv = (f - float2(V.window.zw)) / (texel * float(V.window.x));
    float2 e = saturate(min(uv, 1.0 - uv) * 16.0);
    float4 cov = field.SampleLevel(linear_sampler, float3(uv, 0.0), 0.0);
    float nu = dot(ns, up);
    // litter slides off anything steeper than about 45 degrees
    float w = e.x * e.y * smoothstep(0.62, 0.80, nu);
    if (cov.a * w < 0.004)
        return r;
    float4 needle = field.SampleLevel(linear_sampler, float3(uv, 1.0), 0.0);
    float4 leaf = field.SampleLevel(linear_sampler, float3(uv, 2.0), 0.0);
    float2 fi = floor(f);
    LitterIn i;
    i.u = V.cell0.xy + uint2(int2(fi));
    i.sub = f - fi;
    i.foot = foot_m * V.basis_n.w;
    // which leaf lies here: the texel is dithered per 0.28 m, so stands mix at their border
    uint4 h = lf_pcg4d(uint4(i.u.x >> 7u, i.u.y >> 7u, 0x666f726du, 0u));
    int2 t = int2(floor((f - float2(V.window.zw)) / texel + float2(h.xy >> 8u) / 16777216.0 - 0.5));
    uint code = uint(field.Load(int4(clamp(t, int2(0), int2(V.window.x - 1)), 2, 0)).a * 255.0 + 0.5);
    i.leaf_form = code >> 5u;
    i.leaf_len = float(code & 31u) * 4.0e-3 * V.basis_n.w;
    float trail = 0.85 * litter_trail(i.u, i.sub, V.basis_e.w + dot(p, up), nu, foot_m);
    i.needles = cov.r * (1.0 - trail);
    i.leaves = cov.g * (1.0 - trail);
    i.twigs = cov.b * (1.0 - trail);
    i.needle_rgb = needle.rgb * needle.rgb;
    i.needle_len = needle.a * 255.0 * 0.25e-3 * V.basis_n.w;
    i.leaf_rgb = leaf.rgb * leaf.rgb;
    r.leafy = cov.g / max(cov.r + cov.g, 1e-3);
    LitterOut o = litter_floor(i);
    // trodden soil under the trail: soil_mountain, measured, not quite dry
    float c = lerp(o.cover, 1.0, trail);
    r.rho = (o.rho * o.cover * (1.0 - trail) + float3(0.080, 0.053, 0.032) * trail) / max(c, 1e-3);
    r.cover = c * w;
    float3 ai = normalize(V.basis_e.xyz * V.l2f.x + V.basis_n.xyz * V.l2f.y); // lattice axes on the ground
    float3 aj = normalize(V.basis_e.xyz * V.l2f.z + V.basis_n.xyz * V.l2f.w);
    float3 d = ai * o.tilt.x + aj * o.tilt.y;
    r.n = normalize(ns + d - ns * dot(d, ns));
    r.rough = o.rough;
    return r;
}
