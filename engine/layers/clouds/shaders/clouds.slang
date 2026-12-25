// Cloud density, GPU side, storage-buffer backend (clouds-0005): the parity reference for
// tests/gpu_density.rs. Same function as layers/clouds/src/density.rs (f64 reference);
// input packing in src/gpu.rs. Storage buffers with manual interpolation, so texel fetches
// are exact. The render passes use the texture backend (cloud_field.slang, clouds-0006);
// both share clouds_common.slang.
//
// Bindings (set 0): 0 params (uint), 1 volume (uint, RGBA8 per texel), 2 tables (float),
// 3 window (float, 31 per snapshot node: per layer cover_lod0, cover, offset1, offset2, base,
// top, wp, ice, wind_u, wind_v; then land).

#include "clouds_common.slang"

[[vk::binding(1, CLOUDS_SET)]] StructuredBuffer<uint> cl_volume;
[[vk::binding(3, CLOUDS_SET)]] StructuredBuffer<float> cl_window;

// Raw trilinear value (0 to 255) of channel ch of volume `vol` (0 noise, 1 puffs) at y.
float cl_volume_tap(uint vol, uint ch, float3 y)
{
    float3 s = y * float(CL_VOL_N) - 0.5;
    float3 fl = floor(s);
    float3 f = s - fl;
    int3 ii = int3(fl);
    int n = int(CL_VOL_N);
    uint3 i0 = uint3(((ii % n) + n) % n);
    uint3 i1 = (i0 + 1u) % CL_VOL_N;
    uint sh = ch * 8u;
    float t[8];
    for (uint k = 0u; k < 8u; k++)
    {
        uint x = (k & 1u) != 0u ? i1.x : i0.x;
        uint yy = (k & 2u) != 0u ? i1.y : i0.y;
        uint z = (k & 4u) != 0u ? i1.z : i0.z;
        t[k] = float((cl_volume[((vol * CL_VOL_N + z) * CL_VOL_N + yy) * CL_VOL_N + x] >> sh) & 0xffu);
    }
    float c00 = lerp(t[0], t[1], f.x);
    float c10 = lerp(t[2], t[3], f.x);
    float c01 = lerp(t[4], t[5], f.x);
    float c11 = lerp(t[6], t[7], f.x);
    return lerp(lerp(c00, c10, f.y), lerp(c01, c11, f.y), f.z);
}

// Sample of noise channel ch at y (periods, wraps), decoded to zero-mean noise.
float cl_sample(uint ch, float3 y)
{
    return (cl_volume_tap(0u, ch, y) - cl_pf(23u + ch)) / CL_Q_SCALE;
}

// The parity kernel has no ridge map (orography.rs).
float cl_ridge(float3 o) { return 0.0; }

// Three cellular octaves at y (0 to 1 each).
float3 cl_puff_tap(float3 y)
{
    return float3(cl_volume_tap(1u, 0u, y), cl_volume_tap(1u, 1u, y), cl_volume_tap(1u, 2u, y)) / 255.0;
}

// Snapshot node field (window-relative indices).
float cl_node(uint i, uint j, uint field)
{
    uint nw = cl_params[19u];
    return cl_window[(i * nw + j) * CL_NODE + field];
}

// Cloud density at offset o (metres, ECEF axes) from the anchor, footprint fp (metres).
CloudSample cloud_density(float3 o, float fp)
{
    CloudSample res;
    res.sigma_t = 0.0;
    res.ice_fraction = 0.0;
    float dt = cl_pf(15u);
    float h = cl_height(o);
    float2 ll = cl_lat_lon(o);
    float lat = ll.x;
    float lon = ll.y;
    // Bilinear taps in the window.
    float lon_deg = degrees(lon);
    if (lon_deg < 0.0) lon_deg += 360.0;
    float gy = (90.0 - degrees(lat)) / 0.25 - float(cl_params[16u]);
    float gx = lon_deg / 0.25 - float(cl_params[17u]);
    uint nh = cl_params[18u];
    uint nw = cl_params[19u];
    gy = clamp(gy, 0.0, float(nh - 1u));
    gx = clamp(gx, 0.0, float(nw - 1u));
    uint i0 = min(uint(floor(gy)), nh - 2u);
    uint j0 = min(uint(floor(gx)), nw - 2u);
    float ty = gy - float(i0);
    float tx = gx - float(j0);
    float wts[4] = { (1.0 - tx) * (1.0 - ty), tx * (1.0 - ty), (1.0 - tx) * ty, tx * ty };
    // Advection directions at the sample.
    float sl = sin(lat), cl = cos(lat), so = sin(lon), co = cos(lon);
    float3 e = float3(-so, co, 0.0);
    float3 nn = float3(-sl * co, -sl * so, cl);
    float3 dcov_geom = cl_dcov(o);
    float land = 0.0;
    // Every loop over a local array is unrolled, as in cl_column: with plain loops this function
    // returned 0 for all points on an RTX PRO 4500 (driver 595.112.13), and only there.
    [ForceUnroll]
    for (uint k = 0u; k < 4u; k++)
        land += wts[k] * cl_node(i0 + (k >> 1u), j0 + (k & 1u), 30u);
    float r_liq = lerp(cl_pf(21u), cl_pf(20u), land);
    float r_ice = cl_pf(22u);
    float sigma = 0.0;
    float3 wind_below = 0.0;
    ClLayer layers[3];
    [ForceUnroll]
    for (uint l = 0u; l < 3u; l++)
    {
        float v[10];
        [ForceUnroll]
        for (uint fi = 0u; fi < 10u; fi++)
        {
            float acc = 0.0;
            [ForceUnroll]
            for (uint k = 0u; k < 4u; k++)
                acc += wts[k] * cl_node(i0 + (k >> 1u), j0 + (k & 1u), l * CL_LAYER_FIELDS + fi);
            v[fi] = acc;
        }
        layers[l] = cl_layer_from_fields(v, r_liq, r_ice, e, nn, dt, l, land, wind_below);
    }
    cl_deck_shear(layers[0], layers[1]);
    float ice_acc = 0.0;
    [ForceUnroll]
    for (uint l = 0u; l < 3u; l++)
    {
        ClLayer L = layers[l];
        float icl;
        float val = cl_layer_sigma(L, l, h, o, dcov_geom, fp, icl);
        sigma += val;
        ice_acc += val * icl;
    }
    res.sigma_t = sigma;
    res.ice_fraction = sigma > 0.0 ? ice_acc / sigma : 0.0;
    return res;
}
