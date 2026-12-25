// Is a sphere behind what is already in this frame's depth? Include this file, bind
// `depth.hiz` (render-core `hiz::HIZ`) and call hiz_hides. See src/hiz.rs.
//
// Exact on one side: the rectangle and the nearest depth are bounds over every point of the
// sphere, the rectangle grows by a pixel (jitter), and the pyramid holds the farthest depth of
// each block, so a hidden sphere is hidden in the picture. Anything unsure (near plane, wider
// than 64 pixels, off screen, sky behind) is not hidden.

uint hiz_width(uint w, uint k) { return (w + (1u << k) - 1u) >> k; }

// Level k = 1 to 6 starts here; two words of size (width, height) come first.
uint hiz_offset(uint2 size, uint k)
{
    uint off = 2u;
    [unroll] for (uint j = 1u; j < 6u; j++)
        off += j < k ? hiz_width(size.x, j) * hiz_width(size.y, j) : 0u;
    return off;
}

// view_proj: camera-relative metres to reversed-Z clip, as mul(view_proj, float4(p, 1)).
bool hiz_hides(StructuredBuffer<uint> hiz, float4x4 view_proj, float3 centre, float radius)
{
    float4 c = mul(view_proj, float4(centre, 1.0));
    float3 axis = view_proj[3].xyz;
    float nearest_w = c.w - radius * length(axis);
    if (nearest_w <= 0.0)
        return false;
    // x / w of any point of the sphere is within r |row - x0 axis| / nearest_w of the centre's x0
    float3 n = c.xyz / c.w;
    float3 e = radius / nearest_w * float3(length(view_proj[0].xyz - n.x * axis), length(view_proj[1].xyz - n.y * axis), length(view_proj[2].xyz - n.z * axis));
    float z = (n.z + e.z) * 1.0001;
    if (z >= 1.0)
        return false;
    uint2 size = uint2(hiz[0], hiz[1]);
    float2 mid = float2(n.x * 0.5 + 0.5, 0.5 - n.y * 0.5) * float2(size);
    float2 half = e.xy * 0.5 * float2(size) + 1.0;
    float2 lo = mid - half;
    float2 hi = mid + half;
    if (any(hi < 0.0) || any(lo >= float2(size)))
        return false;
    uint2 a = uint2(clamp(lo, 0.0, float2(size) - 1.0));
    uint2 b = uint2(clamp(hi, 0.0, float2(size) - 1.0));
    uint wide = max(b.x - a.x, b.y - a.y) + 1u;
    if (wide > 64u)
        return false;
    // blocks at least as wide as the rectangle: it touches 2 x 2 of them at most
    uint k = wide <= 2u ? 1u : firstbithigh(wide - 1u) + 1u;
    uint w = hiz_width(size.x, k);
    uint off = hiz_offset(size, k);
    a >>= k;
    b >>= k;
    uint far = min(min(hiz[off + a.y * w + a.x], hiz[off + a.y * w + b.x]), min(hiz[off + b.y * w + a.x], hiz[off + b.y * w + b.x]));
    return asuint(z) < far;
}
