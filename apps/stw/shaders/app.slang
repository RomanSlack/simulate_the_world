// stw-app glue passes (apps/stw/src/glue.rs). Bindings are unique across entry points
// because each pipeline derives its layout from the bindings its entry point uses.

struct VsOut
{
    float4 pos : SV_Position;
};

// One triangle covering the target.
[shader("vertex")]
VsOut fs_vs(uint vid : SV_VulkanVertexID)
{
    float2 p = float2(float((vid << 1) & 2u), float(vid & 2u));
    VsOut o;
    o.pos = float4(p * 2.0 - 1.0, 0.0, 1.0);
    return o;
}

// ---- app.surface_resolve: material-resolve placeholder ----

struct ResolveParams
{
    float4 scale;           // rgb: radiance per unit of terrain's shade x pre_exposure; w: sun_vis on
    float4x4 inv_view_proj; // camera-relative clip -> position
    float4 sun;             // xyz: unit direction to the sun terrain shades with
    float4 sun_w;           // rgb: terrain's direct weight S (sun_intensity x tint)
    float4 sky_w;           // rgb: terrain's sky weight K
    float4 camera;          // xyz: camera ECEF (f32)
    float4 micro;           // x: 1 applies terrain_micro's outputs (--micro); y: 1 applies materials' (--materials)
    float4 snow;            // x: 1 mixes snow_ice.surface over terrain's shade (--snow)
    float4 trees;           // x: 1 shades trees_broadleaf.surface where drawn (--trees); y: 1 reads grass.surface (--grass); z: 1 mixes trees_conifer.stand (--forest)
};

[[vk::binding(0, 0)]] ConstantBuffer<ResolveParams> rp;
[[vk::binding(1, 0)]] Texture2D<float4> surface_ldr; // Rgba8UnormSrgb: loads as linear
[[vk::binding(2, 0)]] Texture2D<float> vis_depth;    // reversed Z, 0 = nothing drawn
[[vk::binding(7, 0)]] Texture2D<float> sun_vis;      // light.sun_vis (lighting-gi-0004)
[[vk::binding(8, 0)]] Texture2D<float4> micro_surface;  // terrain_micro.surface: xyz normal (ECEF axes)
[[vk::binding(9, 0)]] Texture2D<float4> micro_material; // terrain_micro.material: albedo ratio, sun factor (< 0: none)
[[vk::binding(10, 0)]] Texture2D<float4> snow_surface;  // snow_ice.surface: cover x albedo x terrain weights, cover
[[vk::binding(11, 0)]] Texture2D<float4> mat_albedo;    // materials.albedo: albedo ratio (mean 1), roughness
[[vk::binding(12, 0)]] Texture2D<float4> mat_normal;    // materials.normal: shading normal (ECEF), w 1 = detail evaluated

// Hook for every ground shading path (materials-0002): the surface detail at this pixel.
// `n` (in: the base normal the pixel is shaded with) becomes the detail normal and the
// returned factor multiplies the albedo. Returns false where materials has no detail.
bool materials_detail(int2 px, inout float3 n, out float3 albedo_ratio)
{
    albedo_ratio = float3(1.0, 1.0, 1.0);
    if (rp.micro.y < 0.5)
        return false;
    float4 mn = mat_normal.Load(int3(px, 0));
    if (mn.w < 0.5)
        return false;
    n = mn.xyz;
    albedo_ratio = mat_albedo.Load(int3(px, 0)).rgb;
    return true;
}
[[vk::binding(13, 0)]] Texture2D<float4> trees_surface; // trees_broadleaf.surface: shade, 1 + direct share (0: none)
[[vk::binding(14, 0)]] Texture2D<float4> grass_surface; // grass.surface: blade shade, 1 + direct share; canopy: a = coverage < 1
[[vk::binding(15, 0)]] Texture2D<float4> stand_surface; // trees_conifer.stand: stand radiance (terrain shade units, sun_vis applied), weight

[shader("fragment")]
float4 resolve_fs(VsOut i) : SV_Target0
{
    int2 px = int2(i.pos.xy);
    uint2 size;
    vis_depth.GetDimensions(size.x, size.y);
    float depth = vis_depth.Load(int3(px, 0));
    // Positions for every pixel so the depth-derivative normal is defined in all quads.
    float2 ndc = float2((float(px.x) + 0.5) / float(size.x) * 2.0 - 1.0, 1.0 - (float(px.y) + 0.5) / float(size.y) * 2.0);
    float4 wp = mul(rp.inv_view_proj, float4(ndc, max(depth, 1e-30), 1.0));
    float3 p = wp.xyz / wp.w;
    float3 n = cross(ddx(p), ddy(p));
    if (depth <= 0.0)
        return float4(0.0, 0.0, 0.0, 1.0);
    if (rp.trees.x > 0.5)
    {
        // trees-broadleaf-0001: the tree's own shade (terrain's units); light.sun_vis
        // scales its direct share.
        float4 tr = trees_surface.Load(int3(px, 0));
        if (tr.a >= 1.0)
        {
            float v = rp.scale.w > 0.5 ? saturate(sun_vis.Load(int3(px, 0))) : 1.0;
            return float4(tr.rgb * (1.0 - (tr.a - 1.0) * (1.0 - v)) * rp.scale.rgb, 1.0);
        }
    }
    // grass-0002: a blade is shaded by grass itself (like a tree); the canopy covers a
    // fraction of a ground pixel, and ground detail applies only to the rest.
    float grass_cov = 0.0;
    if (rp.trees.y > 0.5)
    {
        float4 gs = grass_surface.Load(int3(px, 0));
        if (gs.a >= 1.0)
        {
            float v = rp.scale.w > 0.5 ? saturate(sun_vis.Load(int3(px, 0))) : 1.0;
            return float4(gs.rgb * (1.0 - (gs.a - 1.0) * (1.0 - v)) * rp.scale.rgb, 1.0);
        }
        grass_cov = gs.a;
    }
    float3 c = surface_ldr.Load(int3(px, 0)).rgb;
    if (rp.snow.x > 0.5)
    {
        // snow-ice-0001: cover over terrain's shade, same units; light.sun_vis below applies to both.
        float4 sn = snow_surface.Load(int3(px, 0));
        c = c * (1.0 - sn.a) + sn.rgb;
    }
    float3 f = float3(1.0, 1.0, 1.0);
    if (rp.scale.w > 1.5) // --sun-vis-debug: the term as a grey 0.3 albedo
        return float4(0.3 * saturate(sun_vis.Load(int3(px, 0))) * rp.scale.rgb, 1.0);
    float4 mm = rp.micro.x > 0.5 ? micro_material.Load(int3(px, 0)) : float4(0.0, 0.0, 0.0, -1.0);
    float3 mat_n = float3(0.0, 0.0, 0.0);
    float3 mat_ratio;
    bool mat_on = materials_detail(px, mat_n, mat_ratio);
    if (mm.w >= 0.0 || mat_on)
    {
        // terrain-micro: terrain's albedo (its shade over its own sun and sky weights at
        // the depth-derivative normal) times the ground's albedo ratio, shaded with the
        // ground's normal; direct sun times the ground's sun factor and light.sun_vis.
        float nl = length(n);
        n = nl > 0.0 ? n / nl : float3(0.0, 0.0, 0.0);
        if (dot(n, p) > 0.0)
            n = -n;
        float3 up = normalize(p + rp.camera.xyz);
        // floor: a quarter of flat ground's shading (the depth-derivative normal is
        // garbage across silhouettes, and dividing by it there drew a bright fringe)
        float3 flat = rp.sun_w.rgb * max(dot(up, rp.sun.xyz), 0.0) + rp.sky_w.rgb;
        float3 den = max(rp.sun_w.rgb * max(dot(n, rp.sun.xyz), 0.0) + rp.sky_w.rgb * (0.6 + 0.4 * dot(n, up)), 0.25 * flat);
        // ground normal and albedo ratio: terrain-micro's grain where it drew one, then
        // materials' detail on top (it was evaluated on the same surface)
        float3 nm = mm.w >= 0.0 ? normalize(micro_surface.Load(int3(px, 0)).xyz) : n;
        float3 ratio = mm.w >= 0.0 ? mm.rgb : float3(1.0, 1.0, 1.0);
        float sunf = mm.w >= 0.0 ? mm.w : 1.0;
        if (mat_on)
        {
            nm = mat_n;
            ratio *= mat_ratio;
        }
        float v = rp.scale.w > 0.5 ? saturate(sun_vis.Load(int3(px, 0))) : 1.0;
        float3 num = rp.sun_w.rgb * max(dot(nm, rp.sun.xyz), 0.0) * sunf * v + rp.sky_w.rgb * (0.6 + 0.4 * dot(nm, up));
        f = ratio * num / max(den, 1e-6);
        if (grass_cov > 0.0)
        {
            // the grass-covered part: light.sun_vis only, at the ground normal
            float3 s = rp.sun_w.rgb * max(dot(n, rp.sun.xyz), 0.0);
            float3 k = rp.sky_w.rgb * (0.6 + 0.4 * dot(n, up));
            float3 g = select(s + k > 1e-6, (s * v + k) / max(s + k, 1e-6), float3(1.0, 1.0, 1.0));
            f = lerp(f, g, grass_cov);
        }
    }
    else if (rp.scale.w > 0.5)
    {
        float nl = length(n);
        n = nl > 0.0 ? n / nl : float3(0.0, 0.0, 0.0);
        if (dot(n, p) > 0.0)
            n = -n; // face the camera
        float3 up = normalize(p + rp.camera.xyz);
        float ndl = max(dot(n, rp.sun.xyz), 0.0);
        float3 s = rp.sun_w.rgb * ndl;
        float3 k = rp.sky_w.rgb * (0.6 + 0.4 * dot(n, up));
        float v = saturate(sun_vis.Load(int3(px, 0)));
        float3 den = s + k;
        f = select(den > 1e-6, (s * v + k) / max(den, 1e-6), float3(1.0, 1.0, 1.0));
    }
    float3 outc = c * f;
    if (rp.trees.z > 0.5)
    {
        // trees-conifer-0015: the stand over terrain's shading; materials' albedo ratio
        // (mean 1) still carries the sub-stand detail.
        float4 st = stand_surface.Load(int3(px, 0));
        if (st.a > 0.0)
            outc = lerp(outc, st.rgb * (mat_on ? mat_ratio : float3(1.0, 1.0, 1.0)), st.a);
    }
    return float4(outc * rp.scale.rgb, 1.0);
}

// ---- app.present: color.display scaled to the target, plus the overlay text ----

struct PresentParams
{
    uint4 dims; // source w, h, target w, h
    uint4 text; // columns, rows, pixel scale (0 = no overlay), target encodes sRGB
};

[[vk::binding(3, 0)]] ConstantBuffer<PresentParams> pp;
[[vk::binding(4, 0)]] Texture2D<float4> display; // camera-optics: sRGB-encoded bytes
[[vk::binding(5, 0)]] StructuredBuffer<uint> text;
[[vk::binding(6, 0)]] StructuredBuffer<uint2> font;

static const float3 PALETTE[6] = {
    float3(1.0, 1.0, 1.0),    // white
    float3(0.45, 1.0, 0.45),  // green: within budget
    float3(1.0, 0.88, 0.30),  // yellow: near budget
    float3(1.0, 0.40, 0.35),  // red: over budget
    float3(0.62, 0.62, 0.62), // grey: placeholder
    float3(0.40, 0.88, 1.0),  // cyan: headings
};

float to_linear(float c)
{
    return c <= 0.04045 ? c / 12.92 : pow((c + 0.055) / 1.055, 2.4);
}

[shader("fragment")]
float4 present_fs(VsOut i) : SV_Target0
{
    uint2 p = uint2(i.pos.xy);
    uint2 src = min(uint2(float2(p) * float2(pp.dims.xy) / float2(pp.dims.zw)), pp.dims.xy - 1u);
    float3 c = display.Load(int3(int2(src), 0)).rgb;
    uint scale = pp.text.z;
    if (scale > 0u)
    {
        uint2 q = p / scale;
        if (q.x >= 4u && q.y >= 4u)
        {
            uint2 r = q - 4u;
            uint col = r.x / 6u;
            uint row = r.y / 9u;
            if (col < pp.text.x && row < pp.text.y)
            {
                uint cell = text[row * pp.text.x + col];
                uint ch = cell & 0xffu;
                if (ch != 0u)
                {
                    c *= 0.35;
                    uint gx = r.x % 6u;
                    uint gy = r.y % 9u;
                    if (gx < 5u && gy >= 1u && gy < 8u)
                    {
                        uint bit = (gy - 1u) * 5u + gx;
                        uint2 g = font[min(ch, 127u)];
                        uint w = bit < 32u ? g.x : g.y;
                        if (((w >> (bit & 31u)) & 1u) != 0u)
                            c = PALETTE[min((cell >> 8u) & 0xffu, 5u)];
                    }
                }
            }
        }
    }
    if (pp.text.w != 0u)
        c = float3(to_linear(c.r), to_linear(c.g), to_linear(c.b));
    return float4(c, 1.0);
}
