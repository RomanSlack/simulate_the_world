// Trees above the terrain's own edges (ADR 0141; Rust side src/skyline.rs).
//
// The stand (stand.slang) shades pixels that hit ground, so a tree standing on a crest was cut
// off where the crest ends. Three steps, run after the sky, the haze and the clouds:
//   1. crest_main walks every screen column from the bottom up and gives each pixel the rows of
//      up to two crests below it whose trees could reach it;
//   2. skyline_main asks the stand of each such crest pixel for the crowns the pixel's own ray
//      meets over and behind the crest: the same trees, colours, snow and seasons as the slope
//      in front. Haze and clouds are those of the crest's distance;
//   3. skyline_fs lays the result over color.hdr, and gives the temporal filter a depth that
//      moves these pixels with their crest.
// No `continue` or `break` in loops.

#define PI ATMO_PI
#define ATMOSPHERE_SET 2
#include "../../../atmosphere/shaders/atmosphere_frame.slang"
#undef PI

#define SKYLINE
#include "stand.slang"

[[vk::binding(10, 0)]] [[vk::image_format("r32ui")]] WTexture2D<uint> crest_out;
[[vk::binding(11, 0)]] Texture2D<uint> crest_rows;          // low and high half: rows of the nearer and the farther crest, 0xffff none
[[vk::binding(12, 0)]] Texture2D<float4> tree_instances;    // trees_broadleaf.surface: a >= 1 a drawn tree
[[vk::binding(13, 0)]] Texture2D<float4> cloud_radiance;    // clouds.radiance (half size), rgb light, a transmittance
[[vk::binding(14, 0)]] Texture2D<float4> cloud_aux;         // clouds.march_aux: z distance the texel was marched to
[[vk::binding(15, 0)]] Texture2D<float4> skyline;           // what skyline_main wrote

static const float NEAREST_M = 250.0;  // nearer trees are drawn as geometry
static const float GAP_M = 40.0;       // the slope in front already shows the trees this close before it

struct Crest
{
    int y;       // -1: none
    float dist;
    float top;   // highest row its trees reach
};

[numthreads(16, 1, 1)]
void crest_main(uint3 id : SV_DispatchThreadID)
{
    uint2 size;
    vis_depth.GetDimensions(size.x, size.y);
    if (id.x >= size.x)
        return;
    int x = int(id.x);
    Crest near_c, far_c;
    near_c.y = -1; near_c.dist = 0.0; near_c.top = 0.0;
    far_c = near_c;
    int last_y = -1;
    float last_d = 0.0, step_d = 0.0;
    for (int y = int(size.y) - 1; y >= 0; y--)
    {
        int2 px = int2(x, y);
        float z = vis_depth.Load(int3(px, 0));
        float d = z > 0.0 ? length(rel_at(px, size)) : 1e9;
        bool tree = z > 0.0 && tree_instances.Load(int3(px, 0)).a >= 1.0;
        if (float(y) < near_c.top)
        {
            near_c = far_c;
            far_c.y = -1;
        }
        if (float(y) < near_c.top)
            near_c.y = -1;
        // A crest: the ground jumps back far more than it did row by row below.
        if (!tree && last_y >= 0 && last_d > NEAREST_M && d - last_d > max(GAP_M, 4.0 * step_d))
        {
            Crest c;
            c.y = last_y;
            c.dist = last_d;
            c.top = float(last_y) - 1.0 - 1.15 * F.rim.w / (last_d * F.camera.w);
            if (near_c.y < 0)
                near_c = c;
            else
                far_c = c;
        }
        uint a = near_c.y >= 0 && d - near_c.dist > GAP_M ? uint(near_c.y) : 0xffffu;
        uint b = near_c.y >= 0 && far_c.y >= 0 && d - far_c.dist > GAP_M ? uint(far_c.y) : 0xffffu;
        crest_out.Store(uint2(px), a | (b << 16u));
        if (!tree)
        {
            step_d = last_y >= 0 && z > 0.0 ? max(d - last_d, 0.0) / float(last_y - y) : 0.0;
            last_y = z > 0.0 ? y : -1;
            last_d = d;
        }
    }
}

// Trees of the crest pixel (px.x, row) as pixel px sees them: hazed light times opacity, opacity.
float4 crest_trees(int2 px, uint2 size, int row, float behind)
{
    int2 e = int2(px.x, row);
    float3 pe = rel_at(e, size);
    float2 ndc = float2((float(px.x) + 0.5) / float(size.x) * 2.0 - 1.0, 1.0 - (float(px.y) + 0.5) / float(size.y) * 2.0);
    float4 w0 = mul(F.inv_view_proj, float4(ndc, 1.0, 1.0));
    float4 wx = mul(F.inv_view_proj, float4(ndc + float2(2.0 / float(size.x), 0.0), 1.0, 1.0));
    float4 wy = mul(F.inv_view_proj, float4(ndc - float2(0.0, 2.0 / float(size.y)), 1.0, 1.0));
    float3 dir = normalize(w0.xyz / w0.w);
    float t = dot(pe, dir);
    Rim rim;
    rim.on = true;
    rim.off = dir * t - pe;
    rim.v = -dir;
    rim.back = max(behind - t - 2.0, 0.0);
    rim.dx = (normalize(wx.xyz / wx.w) - dir) * t;
    rim.dy = (normalize(wy.xyz / wy.w) - dir) * t;
    float4 c = stand_pixel(e, size, rim);
    if (c.a > 0.0)
    {
        c.a = min(c.a, 1.0);
        float km = t * 1e-3;
        float2 uv = (float2(px) + 0.5) / float2(size);
        c.rgb = c.rgb * F.rim.rgb * aerial_transmittance(dir, km) + aerial_inscatter_scaled(uv, dir, km) * c.a;
        // Clouds between the eye and the crest, from the march that ended at it.
        uint2 cs;
        cloud_aux.GetDimensions(cs.x, cs.y);
        if (cs.x > 1u)
        {
            int2 b = e / 2;
            float best = 1e30;
            float4 cl = float4(0.0, 0.0, 0.0, 1.0);
            for (int k = 0; k < 6; k++)
            {
                int2 q = clamp(b + int2(k % 3 - 1, k / 3), int2(0, 0), int2(cs) - 1);
                float off = abs(cloud_aux.Load(int3(q, 0)).z - t);
                if (off < best)
                {
                    best = off;
                    cl = cloud_radiance.Load(int3(q, 0));
                }
            }
            c.rgb = c.rgb * saturate(cl.a) + cl.rgb * c.a;
        }
    }
    return c;
}

[numthreads(8, 8, 1)]
void skyline_main(uint3 id : SV_DispatchThreadID)
{
    uint2 size;
    vis_depth.GetDimensions(size.x, size.y);
    if (any(id.xy >= size))
        return;
    int2 px = int2(id.xy);
    uint rows = crest_rows.Load(int3(px, 0));
    float4 o = float4(0.0, 0.0, 0.0, 0.0);
    if (rows != 0xffffffffu)
    {
        float z = vis_depth.Load(int3(px, 0));
        float behind = z > 0.0 ? length(rel_at(px, size)) : 1e9;
        [loop]
        for (uint k = 0u; k < 2u; k++)
        {
            uint row = (rows >> (16u * k)) & 0xffffu;
            if (row != 0xffffu && o.a < 0.99)
                o += crest_trees(px, size, int(row), behind) * (1.0 - o.a);
        }
    }
    out_stand.Store(id.xy, o);
}

struct VsOut
{
    float4 pos : SV_Position;
};

[shader("vertex")]
VsOut skyline_vs(uint vid : SV_VulkanVertexID)
{
    float2 p = float2(float((vid << 1) & 2u), float(vid & 2u));
    VsOut o;
    o.pos = float4(p * 2.0 - 1.0, 0.0, 1.0);
    return o;
}

struct FsOut
{
    float4 color : SV_Target0; // blend: src + dst (1 - a)
    float depth : SV_Target1;  // vis.depth, or the crest's where its trees cover the pixel
};

[shader("fragment")]
FsOut skyline_fs(VsOut i)
{
    int2 px = int2(i.pos.xy);
    FsOut o;
    o.color = skyline.Load(int3(px, 0));
    int row = px.y;
    if (o.color.a > 0.05)
    {
        uint rows = crest_rows.Load(int3(px, 0));
        row = int((rows & 0xffffu) != 0xffffu ? rows & 0xffffu : rows >> 16u);
    }
    o.depth = vis_depth.Load(int3(px.x, row, 0));
    return o;
}
