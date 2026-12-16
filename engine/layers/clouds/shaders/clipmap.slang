// Include-only (clouds-0010). The baked density clipmap around the camera: src/clipmap.rs
// plans it, bake.slang fills it, the march and the parity probe sample it.
//
// Layout: levels L = 0..7 with horizontal voxel v_L = v_0 2^L. Horizontal axes are gnomonic
// coordinates (X, Y) on a tangent plane at a fixed frame anchor (a, e, n), so a texel column
// is a true vertical column of the cloud field (one snapshot column, one 2D coverage value
// per bake thread); the vertical axis is height above the ellipsoid. Each level is 256 x 256
// columns x 32 slices, toroidal on all three axes (camera-centred box, scrolled by baking only
// the new slabs). The 32 slices are packed 4 per Rgba16Float texel (8 groups), so a level is
// 8 layers of one Texture2DArray (64 layers in all): hardware bilinear horizontally, the
// vertical lerp by hand between channels (1.25 fetches per sample on average). Rgba16Float is
// a core storage format, so the bake writes the array directly.
//
// A sample at offset p (camera-relative, ECEF axes) and footprint fp uses level
// lod = max(lod_fp, lod_contain): lod_fp = log2(fp / v_0) (a level is baked at footprint v_L,
// so it matches the direct density at that footprint), lod_contain = finest valid level whose
// box holds p, plus a blend into the next level over the outer 20% of the box. Outside every
// valid box the caller evaluates the density directly (clouds.slang functions).

struct ClipLevel
{
    float4 box;  // xy: box centre (dX, dY) relative to the camera (m); z: box centre height (m); w: 1 = valid
    float4 ext;  // x: usable half extent, horizontal (m); y: vertical (m; 0 = the box spans zr); z: 1 / (v N); w: 1 / dz
    float4 org;  // xy: frac(X_camera / (v N)), frac(Y_camera / (v N)); z: first layer (8 L); w: bake footprint (m)
    float4 bake; // xy: camera offset inside its cell (X_c - floor(X_c / v) v, same for Y) (m); z: dz (m); w: v (m)
    float4 zr;   // xy: the level's cloud range (lowest base, highest top under its box; x > y: clear)
};

struct ClipFrame
{
    float4 ga;    // xyz: frame anchor a (unit, ECEF); w: R0 (gnomonic radius, m)
    float4 ge;    // xyz: east e at the anchor; w: dot(camera, a) (m)
    float4 gn;    // xyz: north n at the anchor; w: dot(camera, e) / dot(camera, a)
    float4 misc;  // x: dot(camera, n) / dot(camera, a); y: level count (0 = clipmap off); z: 1 / v_0; w: blend start (fraction of the box)
    float4 shell; // x: lowest base, y: highest top (m above the ellipsoid); z: camera height (m); w: unused
    float4 qual;  // x: most levels a sample may be coarser than its footprint level; y: a level up to
                  // this one is always fine enough (the density has no detail below ~50 m)
    ClipLevel L[8];
};

[[vk::binding(27, 0)]] ConstantBuffer<ClipFrame> clip;

static const uint CLIP_NZ = 32u;

// The bake (which writes the array) defines CLIP_NO_SAMPLING: no sampled binding of it then.
#ifndef CLIP_NO_SAMPLING
[[vk::binding(25, 0)]] Texture2DArray<float4> clip_tex;
[[vk::binding(26, 0)]] SamplerState clip_sampler;

// Gnomonic coordinates of the point at camera offset p, relative to the camera's (m):
// X(P) - X(C) = R0 (p.e - t_x p.a) / (C.a + p.a), cancellation free.
float2 clip_dxy(float3 p)
{
    float pa = dot(p, clip.ga.xyz);
    float inv = clip.ga.w / (clip.ge.w + pa);
    return float2((dot(p, clip.ge.xyz) - clip.gn.w * pa) * inv, (dot(p, clip.gn.xyz) - clip.misc.x * pa) * inv);
}

float clip_channel(float4 t, uint c)
{
    return c == 0u ? t.x : (c == 1u ? t.y : (c == 2u ? t.z : t.w));
}

// Baked extinction of level l at gnomonic offset d and height h (zero outside its cloud range).
float clip_fetch(uint l, float2 d, float h)
{
    ClipLevel lv = clip.L[l];
    if (h < lv.zr.x || h > lv.zr.y) return 0.0;
    float2 uv = lv.org.xy + d * lv.ext.z;
    float zf = h * lv.ext.w - 0.5;
    float k0 = floor(zf);
    float t = zf - k0;
    int ki = int(k0);
    uint s0 = uint(((ki % 32) + 32) % 32);
    float layer = lv.org.z;
    float4 a = clip_tex.SampleLevel(clip_sampler, float3(uv, layer + float(s0 >> 2u)), 0.0);
    uint c0 = s0 & 3u;
    float v0 = clip_channel(a, c0);
    float v1;
    if (c0 < 3u)
    {
        v1 = clip_channel(a, c0 + 1u);
    }
    else
    {
        uint s1 = (s0 + 1u) & 31u;
        v1 = clip_tex.SampleLevel(clip_sampler, float3(uv, layer + float(s1 >> 2u)), 0.0).x;
    }
    return max(lerp(v0, v1, t), 0.0);
}

// Normalized distance of the point (d, h) from the centre of level l's box (<= 1: inside the
// usable part); 1e9 when the level is not valid.
float clip_q(uint l, float2 d, float h)
{
    ClipLevel lv = clip.L[l];
    if (lv.box.w < 0.5) return 1e9;
    float2 r = abs(d - lv.box.xy) / lv.ext.x;
    float q = max(r.x, r.y);
    // outside the level's cloud range the box holds the point (as clear air)
    if (lv.ext.y > 0.0 && h >= lv.zr.x && h <= lv.zr.y) q = max(q, abs(h - lv.box.z) / lv.ext.y);
    return q;
}

// Baked extinction at camera offset p (height h above the ellipsoid, footprint fp).
// ok = false when no valid level holds p: the caller evaluates the density directly.
// `lod`: the level used plus the blend weight into the next one (-1 when not baked).
float clip_sigma_lod(float3 p, float h, float fp, out bool ok, out float lod_used)
{
    ok = false;
    lod_used = -1.0;
    uint nl = uint(clip.misc.y + 0.5);
    if (nl == 0u) return 0.0;
    ok = true;
    if (h < clip.shell.x || h > clip.shell.y) return 0.0;
    lod_used = 0.0;
    float2 d = clip_dxy(p);
    // Search from the coarser of the footprint level and a lower bound of the containment
    // level (boxes are centred within a voxel of the camera, usable half extent 127 voxels),
    // so a sample usually reads 1 or 2 level records, not all 8.
    float lod_fp = log2(max(fp * clip.misc.z, 1.0));
    float rmax = max(abs(d.x), abs(d.y));
    float lg = floor(log2(max(rmax * clip.misc.z / 128.0, 1.0)));
    uint l = uint(max(lg, floor(lod_fp)));
    float q = 1e9;
    while (l < nl)
    {
        q = clip_q(l, d, h);
        if (q < 1.0) break;
        l++;
    }
    if (l >= nl)
    {
        ok = false;
        return 0.0;
    }
    float qb = clip.misc.w;
    float lod = max(float(l) + clamp((q - qb) / (1.0 - qb), 0.0, 1.0), lod_fp);
    uint li = uint(floor(lod));
    float f = lod - float(li);
    // The level must hold the point (a coarser footprint level may still be baking).
    while (li > l && li < nl && clip_q(li, d, h) >= 1.0)
    {
        li++;
        f = 0.0;
    }
    // Too coarse for the footprint (the box holding the point is 2^qual.x times the footprint
    // level or more): the caller evaluates the density directly.
    if (li >= nl || (float(li) > lod_fp + clip.qual.x && float(li) > clip.qual.y))
    {
        ok = false;
        return 0.0;
    }
    float s = clip_fetch(li, d, h);
    if (f > 0.01 && li + 1u < nl && clip_q(li + 1u, d, h) < 1.0)
        s = lerp(s, clip_fetch(li + 1u, d, h), f);
    else
        f = 0.0;
    lod_used = float(li) + f;
    return s;
}

float clip_sigma(float3 p, float h, float fp, out bool ok)
{
    float lod;
    return clip_sigma_lod(p, h, fp, ok, lod);
}
#endif
