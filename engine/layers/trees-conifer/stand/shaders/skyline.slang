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

static const float BAND_M = 18.0;      // crowns stand this far before and behind the crest line
static const float BEND_M = 40.0;      // radius of the crest: the ground falls away from the ray that grazes it

// Crowns the map does not hold (broadleaf trees, oak, conifers past it) on the crest of pixel
// (px.x, row). Trees stand on the planet-fixed cells of the tree map's lattice, one at most in
// each. Whether a tree exists, its size and its foot (the crest where the tree itself stands, not
// where this pixel looks) do not depend on the pixel, so a tree is one shape.
float4 crest_crowns(int2 px, uint2 size, float3 pe, float3 off, float3 dir, float t, float foot, float back, RimStand st)
{
    float4 o = float4(0.0, 0.0, 0.0, 0.0);
    float3x3 enu = float3x3(F.map_e.xyz, F.map_n.xyz, F.map_u.xyz);
    MapPoint m = map_point(pe);
    float3 d = mul(enu, dir), q = mul(enu, off);
    float hl = max(length(d.xy), 0.05);
    float2 e = d.xy / hl;
    float g = d.z / hl;
    float det = m.je.x * m.jn.y - m.jn.x * m.je.y;
    float area = 1.0 / max(abs(det), 1e-6);
    // Trees per cell; where one per cell is too few, wider crowns keep the cover.
    float need = -log(1.0 - st.cover) * area;
    float r0 = max(st.form.x, sqrt(need / PI));
    float pe_cell = need / (PI * r0 * r0);
    float2 dc = m.je * e.x + m.jn * e.y;
    bool swap = abs(dc.y) > abs(dc.x);
    float2 L = swap ? m.cell.yx : m.cell;
    float2 D = swap ? dc.yx : dc;
    float reach = BAND_M + 6.0;
    int ks = D.x > 0.0 ? 1 : -1;
    int k0 = int(floor(L.x - abs(D.x) * reach * float(ks)));
    int n = min(int(2.0 * abs(D.x) * reach) + 2, 18);
    float grow = 0.5 * foot;
    for (int i = 0; i < n * 5; i++)
    {
        int k = k0 + ks * (i / 5);
        float along = (float(k) + 0.5 - L.x) / D.x;
        int c1 = int(floor(L.y + D.y * along)) + i % 5 - 2;
        int2 c = swap ? int2(c1, k) : int2(k, c1);
        uint3 h = pcg3d(uint3(asuint(c + F.map_cell.xy), F.crown_seed.x));
        // A tree at the edge of the cover fades instead of being cut.
        float w = saturate((pe_cell * 1.04 - float(h.x >> 8u) / 16777216.0) / 0.08);
        float2 rel = float2(c) + (float2(float(h.y & 65535u), float(h.y >> 16u)) + 0.5) / 65536.0 - m.cell;
        float2 x = float2(m.jn.y * rel.x - m.jn.x * rel.y, -m.je.y * rel.x + m.je.x * rel.y) / det; // metres east, north
        float a = dot(x, e), b = e.y * x.x - e.x * x.y; // along the ray, to the right of it
        float sz = 0.6 + 0.6 * float(h.z >> 8u) / 16777216.0;
        float R = r0 * (0.75 + 0.25 * sz / 0.9);
        if (w > 0.0 && abs(b) < R * 1.4 + grow && o.a < 0.99)
        {
            // The crest in the tree's own column.
            int cx = clamp(px.x + int(round(b / foot)), 0, int(size.x) - 1);
            uint rows = crest_rows.Load(int3(cx, px.y, 0));
            float3 foot_p = pe;
            float best = 60.0;
            for (int s = 0; s < 3; s++)
            {
                uint row = s < 2 ? (rows >> (16u * uint(s))) & 0xffffu : uint(px.y);
                if (row != 0xffffu)
                {
                    float3 pc = rel_at(int2(cx, int(row)), size);
                    float gap = abs(dot(pc, dir) - t);
                    if (gap < best)
                    {
                        best = gap;
                        foot_p = pc;
                    }
                }
            }
            float3 f = mul(enu, foot_p - pe);
            float dist = a - dot(f.xy, e); // the tree behind (+) or before the crest line
            w *= (1.0 - smoothstep(0.75 * BAND_M, BAND_M, abs(dist))) * (a < back ? 1.0 : 0.0);
            float z = q.z - f.z + dot(f.xy - q.xy, e) * g + dist * dist / (2.0 * BEND_M);
            float H = (st.form.z + st.form.y) * sz;
            bool cone = float(h.z & 255u) >= st.dec * 256.0;
            float hb = max(st.form.z - st.form.y, 0.0) * sz * (cone ? 0.45 : 1.0);
            float zn = clamp((z - hb) / max(H - hb, 0.5), 0.0, 1.0);
            // Uneven outline: every limb tier reaches out by its own amount on either side.
            float tier = max(0.22 * (H - hb), 0.5);
            float side = b > 0.0 ? 1.0 : 0.0;
            float tz = z / tier;
            float u0 = float(pcg3d(uint3(h.y, uint(int(floor(tz)) + 64), uint(side))).x >> 8u) / 16777216.0;
            float u1 = float(pcg3d(uint3(h.y, uint(int(floor(tz)) + 65), uint(side))).x >> 8u) / 16777216.0;
            float lump = 0.72 + 0.5 * lerp(u0, u1, smoothstep(0.0, 1.0, frac(tz)));
            float2 dome = float2(2.0 * zn - 1.0, 0.0);
            float Rz = R * lump * (cone ? 1.25 * (1.0 - zn) : sqrt(max(1.0 - dome.x * dome.x, 0.0)));
            float cov = saturate(0.5 + (Rz - abs(b)) / foot) * saturate(0.5 + (H - z) / foot) * saturate(0.5 + (z - hb) / foot) * w;
            // Lit tops over shaded skirts, mean 1 over the crown.
            float shade = lerp(0.62, 1.3, zn) * (0.85 + 0.3 * float((h.x ^ h.z) & 255u) / 255.0);
            o += float4(st.light * shade, 1.0) * (cov * (1.0 - o.a));
        }
    }
    return o;
}

// Trees of the crest pixel (px.x, row) as pixel px sees them: hazed light times opacity, opacity.
float4 crest_trees(int2 px, uint2 size, int row, float behind)
{
    int2 e = int2(px.x, row);
    float3 pe = rel_at(e, size);
    // The stand is read three rows lower where that is the same slope: at the very edge the normal,
    // and the reflectance worked out with it, are unreliable.
    int2 es = int2(px.x, min(row + 3, int(size.y) - 1));
    float3 ps = rel_at(es, size);
    if (length(ps) < 0.8 * length(pe) || length(ps) > length(pe) + 5.0 || tree_instances.Load(int3(es, 0)).a >= 1.0)
    {
        es = e;
        ps = pe;
    }
    float2 ndc = float2((float(px.x) + 0.5) / float(size.x) * 2.0 - 1.0, 1.0 - (float(px.y) + 0.5) / float(size.y) * 2.0);
    float4 w0 = mul(F.inv_view_proj, float4(ndc, 1.0, 1.0));
    float4 wx = mul(F.inv_view_proj, float4(ndc + float2(2.0 / float(size.x), 0.0), 1.0, 1.0));
    float4 wy = mul(F.inv_view_proj, float4(ndc - float2(0.0, 2.0 / float(size.y)), 1.0, 1.0));
    float3 dir = normalize(w0.xyz / w0.w);
    float t = dot(pe, dir);
    Rim rim;
    rim.on = true;
    float3 off = dir * t - pe;
    rim.off = dir * t - ps;
    rim.v = -dir;
    rim.back = max(behind - t - 2.0, 0.0);
    rim.dx = (normalize(wx.xyz / wx.w) - dir) * t;
    rim.dy = (normalize(wy.xyz / wy.w) - dir) * t;
    float4 c = stand_pixel(es, size, rim);
    RimStand st = rim_stand;
    if (st.cover * st.weight > 1e-3 && c.a < 0.99)
    {
        float foot = t * F.camera.w;
        float wc = F.map_o.w > 0.5 ? smoothstep(F.crowns.z, F.crowns.w, st.form.x / foot) : 0.0;
        float4 b = float4(0.0, 0.0, 0.0, 0.0);
        if (wc > 0.0)
            b = crest_crowns(px, size, pe, off, dir, t, foot, rim.back, st) * wc;
        if (wc < 1.0)
        {
            // Crowns below a pixel: their mean opacity over the pixel's height.
            float z = dot(off, normalize(F.camera.xyz + pe)), top = st.form.z + st.form.y;
            float a = 0.0;
            for (int q = 0; q < 3; q++)
            {
                float zq = z + foot * (float(q) / 3.0 - 0.8333);
                a += zq < top ? veg_skyline(st.cover, st.form, max(zq, 0.0), BEND_M) / 3.0 : 0.0;
            }
            b += float4(st.light, 1.0) * (a * (1.0 - wc));
        }
        c += b * (st.weight * (1.0 - c.a));
    }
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
            float best = 0.1 * t;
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
