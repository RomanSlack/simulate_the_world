// This year's leaves on the ground (proposed ADR 0130): how many follows the plants' own
// leaf fall (season.ground), what they look like follows the species. Needs chip_corner.
#include "../../ecology/shaders/autumn.slang"

// q: metres from the whole-metre ECEF `origin`; fp: pixel footprint (m); cover: share of the ground.
// Returns the leaves' reflectance and their share of the pixel; tilt: the leaf's lean.
float4 fallen_leaves(float3 q, int3 origin, float3 up, float fp, uint kind, float cover, out float3 tilt)
{
    float3 u = abs(up.x) > abs(up.y) && abs(up.x) > abs(up.z) ? float3(0.0, 1.0, 0.0) : float3(1.0, 0.0, 0.0);
    float3 v = abs(up.z) > max(abs(up.x), abs(up.y)) ? float3(0.0, 1.0, 0.0) : float3(0.0, 0.0, 1.0);
    float2 uv = float2(dot(u, q), dot(v, q));
    int2 ij = int2(dot(u, float3(origin)), dot(v, float3(origin)));
    float3 mean = lerp(0.5 * (AUT_LEAF0[kind] + AUT_LEAF1[kind]), float3(0.227, 0.157, 0.096), 0.62);
    tilt = float3(0.0, 0.0, 0.0);
    float3 col = mean;
    float hit = 0.0;
    // Three sheets of leaves, one leaf at most per cell and sheet, the last sheet on top.
    [unroll]
    for (int k = 0; k < 3; k++)
    {
        int freq = kind == AUT_VALLEY ? 9 + 2 * k : 13 + 3 * k; // blades about 8 and 5 cm
        float2 g = uv * float(freq) + float2(0.31, 0.67) * float(k);
        int3 key = int3(int2(floor(g)) + ij * freq, 71 + k);
        float a = chip_corner(key), b = chip_corner(key + int3(0, 0, 29)), c = chip_corner(key + int3(0, 0, 53));
        // chip_corner is -1 to 1
        float there = 0.5 * a + 0.5 < 1.0 - pow(1.0 - min(cover, 0.98), 0.75) ? 1.0 : 0.0;
        float ang = 3.14159 * b;
        float2 ax = float2(cos(ang), sin(ang)), si = float2(-ax.y, ax.x);
        float2 r = frac(g) - 0.5 + 0.10 * float2(c, a);
        float x = dot(r, ax) / 0.40, y = dot(r, si) / (kind == AUT_OAK ? 0.22 : 0.29);
        float lobes = kind == AUT_OAK || kind == AUT_MAPLE ? 0.16 * cos(9.0 * x + 2.0 * c) : 0.0;
        float edge = 1.0 - x * x - y * y * (1.0 + 0.45 * x + lobes * 3.0);
        float aa = max(3.0 * fp * float(freq), 0.02);
        float m = there * saturate(0.5 + edge / aa);
        float hue = saturate(0.5 + 0.5 * c);
        float dry = smoothstep(-0.75, 0.55, chip_corner(key + int3(0, 0, 97)));
        float3 leaf = lerp(lerp(AUT_LEAF0[kind], AUT_LEAF1[kind], hue), float3(0.227, 0.157, 0.096) * (0.75 + 0.35 * b), dry);
        leaf *= 1.0 - 0.28 * exp(-abs(y) * 14.0); // midrib crease
        // the shade a curled leaf keeps under its rim
        float rim = there * saturate(0.5 + (edge + 0.35) / (aa + 0.3)) * (1.0 - m);
        col = lerp(col * (1.0 - 0.35 * rim), leaf, m);
        hit = lerp(hit, 1.0, m);
        tilt = lerp(tilt, (u * (ax.x * x + si.x * y) + v * (ax.y * x + si.y * y)) * (0.35 * a), m);
    }
    float seen = 1.0 - smoothstep(0.010, 0.035, fp);
    tilt *= seen;
    return float4(lerp(mean * 0.82, col, seen), lerp(cover * 0.8, hit, seen));
}
