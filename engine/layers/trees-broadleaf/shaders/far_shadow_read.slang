// Reads the far shadow rings (src/far_shadow.rs). q: map metres (xy) and height over the
// plane through the trees' feet (km, z).

// rise: the leaves' mean height over the receiver at which they start to count, and count in full (m).
float far_ring(Texture2DArray<float4> map, SamplerState smp, float3 q, float2 rise, float half_m, float layer)
{
    float2 uv = q.xy * float2(0.5, -0.5) / half_m + 0.5;
    float2 t = map.SampleLevel(smp, float3(uv, layer), 0.0).rg;
    // Leaves below the receiver lie down the ray, not between it and the sun.
    float above = (t.y / max(t.x, 1e-4) - q.z) * 1000.0;
    return exp(-t.x * smoothstep(rise.x, rise.y, above));
}

// Sun transmitted by the placed broadleaves between q and the sun.
float far_tree_sun(Texture2DArray<float4> map, SamplerState smp, float3 q, float2 rise)
{
    float d = max(abs(q.x), abs(q.y));
    if (d >= 2750.0) return 1.0;
    float inner = d < 910.0 ? far_ring(map, smp, q, rise, 921.6, 0.0) : 1.0;
    if (d <= 700.0) return inner;
    float outer = lerp(far_ring(map, smp, q, rise, 2764.8, 1.0), 1.0, smoothstep(2600.0, 2750.0, d));
    return lerp(inner, outer, smoothstep(700.0, 910.0, d));
}
