// Light inside a crown from the table made by stw_materials::crown_light (proposed ADR 0188).
// Twin of the layout in src/light.rs. Included by leaves.slang.
//
// light_tab: [0] x 1 = table on; [1, 57) hot spot, angle x sun depth, one lane per eye depth;
// then per crown 40 cells (radius x cosine to the light) of 2 rows for the sun and 40 of 3 for
// the dome. Row 1: mean and flux (outward, to the light) of the first order; row 2: the same of
// the next; w of each: third order, ratio of the later ones. Dome row 3 x: mean local access.

static const uint CL_CELLS = 64u, CL_STRIDE = 200u;
static const float CL_RHO[5] = { 0.34, 0.56, 0.73, 0.86, 0.96 };
static const float CL_DEG[8] = { 0.0, 4.0, 9.0, 17.0, 30.0, 50.0, 90.0, 180.0 };
static const float CL_TS[7] = { 0.12, 0.37, 0.74, 1.24, 1.95, 3.15, 5.0 };
static const float CL_TE[4] = { 0.14, 0.52, 1.3, 2.8 };

struct CrownField
{
    float4 a, b, c;
    float3 outward, light;

    // Irradiance on a face turned to n among leaves that scatter w; the first order is not scaled by w.
    float3 on(float3 n, float3 w)
    {
        float2 d = 0.5 * float2(dot(n, outward), dot(n, light));
        return max(a.x + dot(a.yz, d), 0.0) + w * max(b.x + dot(b.yz, d), 0.0) + w * w * a.w / (1.0 - b.w * w);
    }
    float first(float3 n) { return max(a.x + 0.5 * (a.y * dot(n, outward) + a.z * dot(n, light)), 0.0); }
};

// `q` place in the unit crown, `mu` its cosine to the light there.
CrownField crown_field(uint base, uint rows, float rho, float mu, float3 outward, float3 light)
{
    uint i = uint(rho > CL_RHO[1]) + uint(rho > CL_RHO[2]) + uint(rho > CL_RHO[3]);
    float f = saturate((rho - CL_RHO[i]) / (CL_RHO[i + 1u] - CL_RHO[i]));
    float x = clamp((mu + 1.0) * 4.0 - 0.5, 0.0, 6.999);
    uint j = uint(x);
    float g = x - float(j);
    uint k = base + (i * 8u + j) * rows;
    float4 w = float4((1.0 - f) * (1.0 - g), (1.0 - f) * g, f * (1.0 - g), f * g);
    CrownField o;
    o.a = w.x * light_tab[k] + w.y * light_tab[k + rows] + w.z * light_tab[k + 8u * rows] + w.w * light_tab[k + 9u * rows];
    o.b = w.x * light_tab[k + 1u] + w.y * light_tab[k + rows + 1u] + w.z * light_tab[k + 8u * rows + 1u] + w.w * light_tab[k + 9u * rows + 1u];
    o.c = rows < 3u ? 1.0 : w.x * light_tab[k + 2u] + w.y * light_tab[k + rows + 2u] + w.z * light_tab[k + 8u * rows + 2u] + w.w * light_tab[k + 9u * rows + 2u];
    o.outward = outward;
    o.light = light;
    return o;
}

// Share in the sun of the leaves seen at depths ts (sun) and te (eye), x the cosine between both.
float crown_lit(float ts, float te, float x)
{
    float deg = degrees(acos(clamp(x, -1.0, 1.0)));
    uint i = 0u, j = 0u, k = 0u;
    [unroll] for (uint a = 1u; a < 7u; a++) i += uint(deg > CL_DEG[a]);
    [unroll] for (uint b = 1u; b < 6u; b++) j += uint(ts > CL_TS[b]);
    [unroll] for (uint c = 1u; c < 3u; c++) k += uint(te > CL_TE[c]);
    float f = saturate((deg - CL_DEG[i]) / (CL_DEG[i + 1u] - CL_DEG[i]));
    float g = saturate((ts - CL_TS[j]) / (CL_TS[j + 1u] - CL_TS[j]));
    float h = saturate((te - CL_TE[k]) / (CL_TE[k + 1u] - CL_TE[k]));
    uint r = 1u + i * 7u + j;
    float4 v = lerp(lerp(light_tab[r], light_tab[r + 1u], g), lerp(light_tab[r + 7u], light_tab[r + 8u], g), f);
    float p = lerp(v[k], v[k + 1u], h);
    p = ts < CL_TS[0] ? lerp(1.0, p, ts / CL_TS[0]) : p;
    return p * exp(-0.5 * max(ts - CL_TS[6], 0.0));
}

// Alpha of 4 or more: two packed 5 bit luminance shares, straight and bounced sunlight. The
// same code as fol_shares on swarm/foliage-light; decoded in app.slang.
float crown_shares(float3 straight, float3 bounced, float3 sky)
{
    const float3 y = float3(0.25, 0.6, 0.15);
    float all = max(dot(straight + bounced + sky, y), 1e-8);
    return 4.0 + (32.0 * floor(31.0 * saturate(dot(straight, y) / all) + 0.5) + floor(31.0 * saturate(dot(bounced, y) / all) + 0.5)) / 256.0;
}
