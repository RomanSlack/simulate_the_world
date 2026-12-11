// clouds.bake (clouds-0010): evaluates the cloud density (cloud_field.slang, the same
// function the march used per sample in clouds-0006) into the clipmap (clipmap.slang) for the
// jobs src/clipmap.rs planned this frame: new slabs of scrolled levels, chunks of full level
// bakes, and the rows refreshed for advection. One thread per texel (column and group of 4
// slices): it fetches the snapshot column and evaluates the 4 slices, written as one
// Rgba16Float texel. (One thread per column looping over the 8 groups was latency bound:
// 0.35 ms for 131k texels on the L40S.) A level is baked at footprint v_L.

#define CLIP_NO_SAMPLING
#include "cloud_field.slang"
#include "clipmap.slang"

// Header: [job count, total texels, threads per dispatch row, 0]; then 12 words per job:
// level, nx, ny, ng, dx0 (i32: first column minus the camera's cell), dy0, sx0, sy0 (texel slot
// of the first column), g0 (i32: first absolute group), first texel index, 0, 0.
[[vk::binding(31, 0)]] StructuredBuffer<uint> bake_jobs;
[[vk::binding(32, 0)]] [[vk::image_format("rgba16f")]] WTexture2DArray<float4> clip_out;

static const uint JOB_WORDS = 12u;

// Camera offset of the point at gnomonic offset d from the camera, height h: on the radial
// line through the gnomonic point, at radius r0 + h + dr (dr: correction so that cl_height,
// the density's own height, equals h).
float3 bake_point(float3 u, float r, float3 cam)
{
    return u * r - cam;
}

[shader("compute")]
[numthreads(64, 1, 1)]
void bake_main(uint3 id: SV_DispatchThreadID)
{
    uint total = bake_jobs[1];
    uint g = id.y * bake_jobs[2] + id.x;
    if (g >= total) return;
    uint nj = bake_jobs[0];
    uint j = 0u;
    for (uint k = 1u; k < nj; k++)
    {
        if (bake_jobs[4u + k * JOB_WORDS + 9u] <= g) j = k;
    }
    uint b = 4u + j * JOB_WORDS;
    uint l = bake_jobs[b];
    uint nx = bake_jobs[b + 1u];
    uint ng = bake_jobs[b + 3u];
    int dx0 = asint(bake_jobs[b + 4u]);
    int dy0 = asint(bake_jobs[b + 5u]);
    uint sx0 = bake_jobs[b + 6u];
    uint sy0 = bake_jobs[b + 7u];
    int g0 = asint(bake_jobs[b + 8u]);
    uint c = g - bake_jobs[b + 9u];
    uint gi = c % ng;
    uint ci = c / ng;
    uint ix = ci % nx;
    uint iy = ci / nx;
    ClipLevel lv = clip.L[l];
    float v = lv.bake.w;
    float dz = lv.bake.z;
    int ga = g0 + int(gi);
    uint layer = uint(lv.org.z + 0.5) + (uint(((ga % 8) + 8) % 8));
    // uint2 kept as a vector: naga's SPIR-V reader needs a vec2<u32> type in the module for
    // the arrayed image write's coordinate split (it panics otherwise).
    uint2 sxy = (uint2(sx0, sy0) + uint2(ix, iy)) & uint2(255u, 255u);
    // A group wholly outside the level's cloud range (with a slice of margin) is clear air.
    if (float(4 * ga + 4) * dz < lv.zr.x - dz || float(4 * ga) * dz > lv.zr.y + dz)
    {
        clip_out.Store(uint3(sxy, layer), float4(0.0, 0.0, 0.0, 0.0));
        return;
    }
    float2 d = float2((float(dx0 + int(ix)) + 0.5) * v - lv.bake.x, (float(dy0 + int(iy)) + 0.5) * v - lv.bake.y);
    float r0g = clip.ga.w;
    float2 gxy = float2(clip.gn.w, clip.misc.x) + d / r0g;
    float3 u = normalize(clip.ga.xyz + gxy.x * clip.ge.xyz + gxy.y * clip.gn.xyz);
    float3 cam = cl_pf3(0u);
    float hc = clip.shell.z;
    float r0 = length(cam) - hc;
    float h_mid = (float(4 * ga) + 2.0) * dz;
    // Two corrections of the radius so the density's own height matches h (the ellipsoid's
    // radius changes along the box, the normal-section height is what the density uses).
    float dr = 0.0;
    for (uint it = 0u; it < 2u; it++)
        dr += h_mid - cl_height(bake_point(u, r0 + h_mid + dr, cam));
    CloudCol col = cl_column(bake_point(u, r0 + h_mid + dr, cam));
    float fp = lv.org.w;
    {
        float4 val = float4(0.0, 0.0, 0.0, 0.0);
        for (uint ch = 0u; ch < 4u; ch++)
        {
            float h = (float(4 * ga + int(ch)) + 0.5) * dz;
            float icef, hn;
            float s = cl_density_col(col, bake_point(u, r0 + h + dr, cam), fp, icef, hn);
            if (ch == 0u) val.x = s;
            else if (ch == 1u) val.y = s;
            else if (ch == 2u) val.z = s;
            else val.w = s;
        }
        clip_out.Store(uint3(sxy, layer), val);
    }
}
