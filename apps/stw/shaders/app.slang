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
    float4 micro;           // x: 1 applies terrain_micro's outputs (--micro); y: 1 applies materials' (--materials);
                            // z: 1 applies light.sky_vis to the sky term (lighting-gi-0010), w: 1 adds terrain bounce
    float4 snow;            // x: 1 mixes snow_ice.surface over terrain's shade (--snow)
    float4 trees;           // x: 1 shades trees_broadleaf.surface where drawn (--trees); y: 1 reads grass.surface (--grass); z: 1 mixes trees_conifer.stand (--forest)
    float4 rock;            // x: 1 unmixes terrain's albedo with geology.rock (--rock); y: 1 shows the rock cover (debug)
    float4 rock_rgb[9];     // per lithology id: rock albedo end member (linear rgb), w 1 where measured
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
[[vk::binding(14, 0)]] Texture2D<float4> grass_surface; // grass.surface: r blade coverage, g r x direct share, a canopy coverage
#include "rock_unmix.slang"
[[vk::binding(21, 0)]] Texture2D<float4> geology_rock;  // geology.rock: cover, cell fraction, lithology / 255, valid
[[vk::binding(22, 0)]] Texture2D<float4> rock_albedo;   // geology.rock_albedo: the rock's albedo ratio (quartzite, mean 1), w 1 = evaluated
[[vk::binding(23, 0)]] Texture2D<float4> rock_normal;   // geology.rock_normal: the rock's shading normal (ECEF)
[[vk::binding(15, 0)]] Texture2D<float4> stand_surface; // trees_conifer.stand: stand radiance (terrain shade units, sun_vis applied), weight
[[vk::binding(20, 0)]] Texture2D<float4> sky_vis;       // light.sky_vis: z cosine-weighted sky visibility, w occluders' sun cosine

// lighting-gi-0010: factor on terrain's sky term from light.sky_vis. The terrain shade
// assumes a flat horizon, whose cosine-weighted visibility is V0 = (1 + n.up) / 2; the
// occluded part V0 - V sees terrain instead, of radiance albedo x (its sun + half the sky)
// / pi, with the surrounding albedo taken as this pixel's (`rho`) and the occluders'
// mean sun cosine from lighting.sun (sky_vis.w).
float3 sky_term_factor(int2 px, float nu, float3 rho)
{
    if (rp.micro.z < 0.5)
        return float3(1.0, 1.0, 1.0);
    float4 sv = sky_vis.Load(int3(px, 0));
    float v = sv.z;
    float v0 = max(0.5 * (1.0 + nu), 0.05);
    float3 b = float3(0.0, 0.0, 0.0);
    if (rp.micro.w > 0.5)
        b = clamp(rho, 0.02, 0.8) * (rp.sun_w.rgb * sv.w + 0.5 * rp.sky_w.rgb) / max(rp.sky_w.rgb, float3(1e-6, 1e-6, 1e-6));
    return clamp((v + max(v0 - v, 0.0) * b) / v0, 0.0, 1.25);
}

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
    float3 n_dd = n; // the depth-derivative normal (n is normalised in place below)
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
    // grass-0002: blades are shaded by grass itself and cover gb.r of the pixel (their
    // direct share is gb.g / gb.r); the canopy covers gb.a of the ground, and ground detail
    // applies only to the rest.
    float4 gb = rp.trees.y > 0.5 ? grass_surface.Load(int3(px, 0)) : float4(0.0, 0.0, 0.0, 0.0);
    float grass_cov = gb.a;
    float3 c = surface_ldr.Load(int3(px, 0)).rgb;
    // geology-0001 (ADR 0025): terrain's 38 m albedo is a mix of bare rock (cell fraction f, at
    // the lithology's end member) and the rest; geology.rock says which pixels of the cell are
    // rock (cover e, cell mean f). rock_unmix (stw-geology, shared with the stand) gives the
    // pixel's albedo. The pixel is split, not lerped: c becomes the rest's shade (a_rest) and
    // c_rock the rock's (A_r); the stand covers only the rest, composited at the end as
    // e T_rock + (1 - e) lerp(T_rest, S, w) (ADR 0025 decision 4).
    float rock_m = 0.0;
    float rock_f = 0.0;
    float3 c_rock = float3(0.0, 0.0, 0.0);
    float4 rock_nm = float4(0.0, 0.0, 0.0, 0.0); // the rock's material normal, w 1 where evaluated
    if (rp.rock.x > 0.5)
    {
        float4 rk = geology_rock.Load(int3(px, 0));
        float3 nn = normalize(n);
        if (dot(nn, p) > 0.0)
            nn = -nn;
        float3 up = normalize(p + rp.camera.xyz);
        float3 flat = rp.sun_w.rgb * max(dot(up, rp.sun.xyz), 0.0) + rp.sky_w.rgb;
        float3 den = max(rp.sun_w.rgb * max(dot(nn, rp.sun.xyz), 0.0) + rp.sky_w.rgb * (0.6 + 0.4 * dot(nn, up)), 0.25 * flat);
        float3 rho = max(c / max(den, 1e-6), 1e-4);
        RockMix mix = rock_unmix(rk, rho, rp.rock_rgb);
        if (mix.valid)
        {
            rock_m = mix.e;
            rock_f = mix.f;
            float f = mix.f;
            uint lith = mix.lith;
            c_rock = c * clamp(mix.a_rock / rho, 0.0, 8.0);
            // the quartzite material (geology.rock_albedo, ratio of mean 1): beds, joints,
            // lichen, varnish and grain; its normal shades the rock part below
            float4 ra = rock_albedo.Load(int3(px, 0));
            if (ra.w > 0.5)
            {
                c_rock *= ra.rgb;
                rock_nm = float4(rock_normal.Load(int3(px, 0)).xyz, 1.0);
            }
            c *= clamp(mix.a_rest / rho, 0.0, 4.0);
            if (rp.rock.y > 1.5) // --rock-debug coverage: dithered cover (r) and fraction (g), counted offline
            {
                uint hsh = (uint(px.x) * 73856093u) ^ (uint(px.y) * 19349663u);
                hsh = hsh * 747796405u + 2891336453u;
                float u1 = float((hsh >> 8u) & 65535u) / 65536.0;
                float u2 = float(hsh >> 24u) / 256.0 + 0.5 / 256.0;
                return float4(float3(rock_m > u1 ? 1.0 : 0.0, f > u2 ? 1.0 : 0.0, 1.0) * 0.3 * rp.scale.rgb, 1.0);
            }
            if (rp.rock.y > 0.5)
                return float4(float3(rock_m, f, 0.2 * float(lith == 2u)) * 0.3 * rp.scale.rgb, 1.0);
        }
    }
    if (rp.snow.x > 0.5)
    {
        // snow-ice-0001: cover over terrain's shade, same units; light.sun_vis below applies to both.
        float4 sn = snow_surface.Load(int3(px, 0));
        c = c * (1.0 - sn.a * (1.0 - gb.r)) + sn.rgb * (1.0 - gb.r);
        c_rock = c_rock * (1.0 - sn.a * (1.0 - gb.r)) + sn.rgb * (1.0 - gb.r);
    }
    float3 f = float3(1.0, 1.0, 1.0);
    // trees-conifer-0018: the bare terrain's shade at the ground normal over its shade at the
    // depth-derivative normal (the stand lights its gaps at the latter), so the stand's mean
    // follows the terrain it replaces.
    float3 stand_k = float3(1.0, 1.0, 1.0);
    if (rp.scale.w > 2.5) // --sky-vis-debug: light.sky_vis visibility as a grey 0.3 albedo
        return float4(0.3 * sky_vis.Load(int3(px, 0)).z * rp.scale.rgb, 1.0);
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
        float3 skf = sky_term_factor(px, dot(n, up), c / max(den, 1e-6));
        float3 num = rp.sun_w.rgb * max(dot(nm, rp.sun.xyz), 0.0) * sunf * v + rp.sky_w.rgb * (0.6 + 0.4 * dot(nm, up)) * skf;
        f = ratio * num / max(den, 1e-6);
        float3 num_n = rp.sun_w.rgb * max(dot(n, rp.sun.xyz), 0.0) * v + rp.sky_w.rgb * (0.6 + 0.4 * dot(n, up)) * skf;
        stand_k = clamp(num / max(num_n, 1e-6), 0.5, 2.0);
        if (grass_cov > 0.0)
        {
            // the grass-covered part: light.sun_vis only, at the ground normal
            float3 s = rp.sun_w.rgb * max(dot(n, rp.sun.xyz), 0.0);
            float3 k = rp.sky_w.rgb * (0.6 + 0.4 * dot(n, up));
            float3 g = select(s + k > 1e-6, (s * v + k * skf) / max(s + k, 1e-6), float3(1.0, 1.0, 1.0));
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
        float3 skf = sky_term_factor(px, dot(n, up), c / max(den, 1e-6));
        f = select(den > 1e-6, (s * v + k * skf) / max(den, 1e-6), float3(1.0, 1.0, 1.0));
    }
    if (gb.r > 0.0)
    {
        float vb = rp.scale.w > 0.5 ? saturate(sun_vis.Load(int3(px, 0))) : 1.0;
        float share = saturate(gb.g / gb.r);
        f = lerp(f, float3(1.0, 1.0, 1.0) * (1.0 - share * (1.0 - vb)), saturate(gb.r));
    }
    float3 outc = c * f;
    if (rp.trees.z > 0.5)
    {
        // trees-conifer-0015: the stand over terrain's shading; materials' albedo ratio
        // (mean 1) still carries the sub-stand detail.
        float4 st = stand_surface.Load(int3(px, 0));
        if (st.a > 0.0)
            outc = lerp(outc, st.rgb * (mat_on ? mat_ratio : float3(1.0, 1.0, 1.0)) * stand_k, rock_f > 0.0 ? min(st.a / (1.0 - rock_f), 1.0) : st.a); // geology-0001 interim, until the stand reads geology.rock (trees-conifer-0019): its cover is a share of the whole cell, moved onto the rest (/(1 - f), mean kept)
    }
    if (rock_m > 0.0) // geology-0001: the rock part of the pixel
    {
        float3 f_rock = f;
        if (rock_nm.w > 0.5)
        {
            // shaded with the rock material's normal, over the same terrain weights
            float3 n0 = n_dd;
            float nl = length(n0);
            n0 = nl > 0.0 ? n0 / nl : float3(0.0, 0.0, 0.0);
            if (dot(n0, p) > 0.0)
                n0 = -n0;
            float3 up = normalize(p + rp.camera.xyz);
            float3 flat = rp.sun_w.rgb * max(dot(up, rp.sun.xyz), 0.0) + rp.sky_w.rgb;
            float3 den = max(rp.sun_w.rgb * max(dot(n0, rp.sun.xyz), 0.0) + rp.sky_w.rgb * (0.6 + 0.4 * dot(n0, up)), 0.25 * flat);
            float v = rp.scale.w > 0.5 ? saturate(sun_vis.Load(int3(px, 0))) : 1.0;
            float3 skf = sky_term_factor(px, dot(n0, up), c_rock / max(den, 1e-6));
            float3 nr = rock_nm.xyz;
            f_rock = (rp.sun_w.rgb * max(dot(nr, rp.sun.xyz), 0.0) * v + rp.sky_w.rgb * (0.6 + 0.4 * dot(nr, up)) * skf) / max(den, 1e-6);
        }
        outc = rock_m * c_rock * f_rock + (1.0 - rock_m) * outc;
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

// ---- app.taa: temporal anti-aliasing (stand-in for render-core's render.taau, ADR 0024) ----
//
// Every layer renders with the camera rotated by a sub-pixel Halton offset (rotation
// jitter: a homography, so the jittered image position of any direction is exact whatever
// its depth). For each output pixel (unjittered frame):
//   1. its view direction, projected into the jittered frame, gives the current sample
//      position q; the current colour is a Blackman-Harris weighted 3 x 3 around q;
//   2. depth at q gives the camera-relative point, moved by the camera translation and
//      projected with last frame's unjittered view-projection: the history position
//      (camera motion only; per-object motion such as grass sway is left to the clamp);
//   3. history (Catmull-Rom) is clipped to the 3 x 3 neighbourhood's colour box in YCoCg
//      (variance clipping) and blended with the current colour, luminance weighted.
// Sky pixels (depth 0) reproject as directions (w = 0), so camera rotation keeps them.

struct TaaParams
{
    float4x4 inv_vp;      // unjittered camera-relative clip -> position (this frame)
    float4x4 vp;          // unjittered view-projection (this frame)
    float4x4 vp_jit;      // jittered view-projection (this frame, what the layers drew with)
    float4x4 inv_vp_jit;  // its inverse
    float4x4 vp_prev;     // last frame's unjittered view-projection
    float4 delta;         // xyz: camera position this frame minus last frame (m), w: weight at speed
    float4 params;        // x: blend weight of the current frame, y: 1 resets the history, zw: size
    float4 tune;          // x: clip box half-width in sigma, y: speed (px/frame) of full weight
};

[[vk::binding(15, 0)]] ConstantBuffer<TaaParams> tp;
[[vk::binding(16, 0)]] Texture2D<float4> taa_cur;   // color.hdr
[[vk::binding(17, 0)]] Texture2D<float> taa_depth;  // vis.depth (reversed Z, 0 = sky)
[[vk::binding(18, 0)]] Texture2D<float4> taa_hist;  // last frame's output
[[vk::binding(19, 0)]] SamplerState taa_lin;

float3 rgb_to_ycocg(float3 c)
{
    return float3(0.25 * c.r + 0.5 * c.g + 0.25 * c.b, 0.5 * c.r - 0.5 * c.b, -0.25 * c.r + 0.5 * c.g - 0.25 * c.b);
}

float3 ycocg_to_rgb(float3 c)
{
    return float3(c.x + c.y - c.z, c.x + c.z, c.x - c.y - c.z);
}

// Catmull-Rom history fetch with 5 bilinear taps (Jimenez 2016, "Filmic SMAA").
float4 history_catmull_rom(float2 uv, float2 size)
{
    float2 pos = uv * size;
    float2 c = floor(pos - 0.5) + 0.5;
    float2 f = pos - c;
    float2 w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    float2 w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    float2 w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    float2 w3 = f * f * (-0.5 + 0.5 * f);
    float2 w12 = w1 + w2;
    float2 tc12 = (c + w2 / w12) / size;
    float2 tc0 = (c - 1.0) / size;
    float2 tc3 = (c + 2.0) / size;
    float4 r = taa_hist.SampleLevel(taa_lin, float2(tc12.x, tc0.y), 0) * (w12.x * w0.y)
             + taa_hist.SampleLevel(taa_lin, float2(tc0.x, tc12.y), 0) * (w0.x * w12.y)
             + taa_hist.SampleLevel(taa_lin, float2(tc12.x, tc12.y), 0) * (w12.x * w12.y)
             + taa_hist.SampleLevel(taa_lin, float2(tc3.x, tc12.y), 0) * (w3.x * w12.y)
             + taa_hist.SampleLevel(taa_lin, float2(tc12.x, tc3.y), 0) * (w12.x * w3.y);
    float wsum = w12.x * w0.y + w0.x * w12.y + w12.x * w12.y + w3.x * w12.y + w12.x * w3.y;
    return max(r / wsum, float4(0.0, 0.0, 0.0, 0.0));
}

[shader("fragment")]
float4 taa_fs(VsOut i) : SV_Target0
{
    float2 size = tp.params.zw;
    int2 lim = int2(size) - 1;
    float2 pc = i.pos.xy; // pixel centre, unjittered output frame
    float2 ndc = float2(pc.x / size.x * 2.0 - 1.0, 1.0 - pc.y / size.y * 2.0);
    // 1. direction of this pixel, into the jittered frame
    float4 dn = mul(tp.inv_vp, float4(ndc, 1.0, 1.0));
    float4 cj = mul(tp.vp_jit, float4(dn.xyz / dn.w, 0.0));
    float2 qn = cj.xy / cj.w;
    float2 q = float2((qn.x * 0.5 + 0.5) * size.x, (0.5 - qn.y * 0.5) * size.y);
    int2 qi = clamp(int2(floor(q)), int2(0, 0), lim);
    float2 off = q - (float2(qi) + 0.5);

    float3 m1 = float3(0.0, 0.0, 0.0);
    float3 m2 = float3(0.0, 0.0, 0.0);
    float4 cur = float4(0.0, 0.0, 0.0, 0.0);
    float wsum = 0.0;
    float dmax = 0.0;
    int2 dpx = qi;
    for (int y = -1; y <= 1; y++)
    {
        for (int x = -1; x <= 1; x++)
        {
            int2 p = clamp(qi + int2(x, y), int2(0, 0), lim);
            float4 c = taa_cur.Load(int3(p, 0));
            c.rgb = max(c.rgb, float3(0.0, 0.0, 0.0));
            float3 yc = rgb_to_ycocg(c.rgb / (1.0 + c.r * 0.2126 + c.g * 0.7152 + c.b * 0.0722));
            m1 += yc;
            m2 += yc * yc;
            float2 d = float2(x, y) - off;
            float w = exp(-2.29 * dot(d, d)); // Blackman-Harris fit (Karis 2014)
            cur += c * w;
            wsum += w;
            // nearest depth of the 3 x 3 (reversed Z: largest) for the motion vector,
            // so thin foreground edges reproject with the foreground
            float dz = taa_depth.Load(int3(p, 0));
            if (dz > dmax)
            {
                dmax = dz;
                dpx = p;
            }
        }
    }
    cur /= wsum;
    if (tp.params.y > 0.5)
        return cur;

    // 2. reprojection: the point at dpx (jittered frame), moved into last frame's camera
    float2 dn2 = float2((float(dpx.x) + 0.5) / size.x * 2.0 - 1.0, 1.0 - (float(dpx.y) + 0.5) / size.y * 2.0);
    float4 wp = mul(tp.inv_vp_jit, float4(dn2, dmax, 1.0));
    // shift the depth point back to this pixel's own direction (dpx can be a neighbour)
    float4 pprev = mul(tp.vp_prev, float4(wp.xyz + tp.delta.xyz * wp.w, wp.w));
    float4 pcur = mul(tp.vp, wp);
    if (pprev.w <= 1e-12 || pcur.w <= 1e-12)
        return cur;
    // motion of the depth sample between the two unjittered frames, applied to this pixel
    float2 motion_ndc = pprev.xy / pprev.w - pcur.xy / pcur.w;
    float2 pndc = ndc + motion_ndc;
    float2 uv = float2(pndc.x * 0.5 + 0.5, 0.5 - pndc.y * 0.5);
    if (any(uv < 0.0) || any(uv > 1.0))
        return cur;

    // 3. clip and blend
    float4 hist = history_catmull_rom(uv, size);
    float3 mean = m1 / 9.0;
    float3 sigma = sqrt(max(m2 / 9.0 - mean * mean, float3(0.0, 0.0, 0.0)));
    float3 hy = rgb_to_ycocg(hist.rgb / (1.0 + dot(hist.rgb, float3(0.2126, 0.7152, 0.0722))));
    float3 bmin = mean - tp.tune.x * sigma;
    float3 bmax = mean + tp.tune.x * sigma;
    float3 r = hy - mean;
    float3 ext = max(abs(r) / max(bmax - mean, float3(1e-6, 1e-6, 1e-6)), float3(1.0, 1.0, 1.0));
    float s = max(ext.x, max(ext.y, ext.z));
    hy = mean + r / s;
    float3 hrgb = ycocg_to_rgb(hy);
    hrgb = hrgb / max(1.0 - dot(hrgb, float3(0.2126, 0.7152, 0.0722)), 1e-4); // undo the luma weight
    float speed = length(motion_ndc * size * 0.5);
    float a = lerp(tp.params.x, tp.delta.w, saturate(speed / tp.tune.y));
    float wc = a / (1.0 + dot(cur.rgb, float3(0.2126, 0.7152, 0.0722)));
    float wh = (1.0 - a) / (1.0 + dot(hrgb, float3(0.2126, 0.7152, 0.0722)));
    float3 outc = (cur.rgb * wc + hrgb * wh) / (wc + wh);
    float outa = lerp(hist.a, cur.a, a);
    return float4(outc, outa);
}
