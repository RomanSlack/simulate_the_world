// The far pass as it is, plus one entry that lists the crowns of the lattice for the near pass.
#include "shrubs.slang"
struct ProbeCrown { float4 base_h; float4 tint_r; uint seed; float closed; float u; float on; };
[[vk::binding(20, 0)]] RWStructuredBuffer<ProbeCrown> crowns;
[[vk::binding(21, 0)]] StructuredBuffer<float4> plane; // 0 point on the plane (camera-relative), w hbar; 1 normal, w rc; 2 cum, w occ_mean; 3 x c_in
[[vk::binding(22, 0)]] StructuredBuffer<int4> cells;
[numthreads(1, 1, 1)]
void probe_crowns(uint3 id : SV_DispatchThreadID)
{
    // twin of src/near.rs `place` and lib.rs `Crown::of`
    int3 cc = cells[id.x].xyz;
    ProbeCrown o;
    o.on = 0.0; o.base_h = 0.0; o.tint_r = 0.0; o.seed = 0u; o.closed = 0.0; o.u = 0.0;
    float cell = F.crown.x;
    uint3 hs = pcg3d(asuint(cc) ^ F.crown_seed.xyz);
    uint3 h2 = pcg3d(hs ^ F.crown_seed.zxy);
    float3 j = float3(h2 >> 8u) * (1.0 / 16777216.0);
    int sh = int(F.crown.y);
    float3 q = (float3((cc << sh) - F.cam_units.xyz) - F.cam_frac.xyz) / 256.0 + j * cell;
    float3 g = plane[0].xyz, n = plane[1].xyz;
    float hn = dot(q - g, n);
    float3 base = q - n * hn;
    float occ_mean = plane[2].w, zt = occ_mean < 0.999 ? phi_inv(1.0 - occ_mean) : -10.0;
    float keep2;
    float4 zz = patch_noise(lattice_at(base), 1e-3, keep2);
    float pp = noise_cdf((zz.x - zt) / F.clump.x);
    if (abs(hn) < 0.5 * cell && float(hs.x >> 8u) / 16777216.0 < pp)
    {
        uint3 cl = pcg3d(asuint((cc + int3(h2 & 7u)) >> 3) ^ F.crown_seed.yzx);
        float uh = float(((h2.y >> 3u) & 255u) < 170u ? cl.x >> 8u : hs.z >> 8u) / 16777216.0;
        float3 cum = plane[2].xyz;
        float hk = uh < cum.x ? H_CLASS.x : uh < cum.y ? H_CLASS.y : uh < cum.z ? H_CLASS.z : H_CLASS.w;
        hk *= (0.75 + 0.5 * float(hs.y & 1023u) / 1023.0) * lerp(0.45, 1.0, smoothstep(0.3, 0.9, pp));
        hk *= lerp(0.70, 1.20, smoothstep(0.0, 1.6, zz.x - zt));
        float tone = float(cl.y >> 8u) / 16777216.0;
        float lum = (0.80 + 0.40 * float(cl.z >> 8u) / 16777216.0) * (0.86 + 0.28 * float((hs.y >> 10u) & 1023u) / 1023.0);
        o.on = 1.0;
        o.base_h = float4(base, hk * stand_height(base));
        o.tint_r = float4(lum * float3(0.90 + 0.20 * tone, 0.98 + 0.04 * tone, 1.04 - 0.10 * tone), min(plane[1].w * sqrt(hk / max(plane[0].w, 0.5)), 1.4 * cell));
        o.seed = hs.y ^ h2.z;
        o.closed = pp * plane[3].x;
        o.u = float(((h2.x & 255u) << 8u) | (h2.y & 255u)) / 65536.0;
    }
    crowns[id.x] = o;
}
