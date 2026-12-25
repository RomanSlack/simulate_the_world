// Include-only. The winter cold-air pool (ADR 0303): haze under a flat top and the
// cloud that hangs from it. src/pool.rs holds the CPU twin and its tests.
// Its edges are tens of metres thick and march steps are kilometres long, so each
// step takes the closed-form integral over altitude instead of a sample.
// All depths are metres under the top.

static const float3 POOL_EDGE = float3(60.0, 20.0, 50.0);

float pool_ramp(float x, float e)
{
    x = max(x, 0.0);
    return x < e ? 0.5 * x * x / e : x - 0.5 * e;
}

float pool_haze_above(float d, float top)
{
    float e = min(POOL_EDGE.x, 0.5 * top);
    float x = clamp(d, 0.0, e);
    float y = clamp(d, e, top);
    return 0.45 * x * x / (2.0 * e) + 1.1 * x * x * x / (3.0 * e * top)
         + 0.45 * (y - e) + 0.55 * (y * y - e * e) / top + 1.55 * max(d - top, 0.0);
}

float pool_cloud_above(float d, float thick)
{
    return pool_ramp(d, POOL_EDGE.y) - pool_ramp(d - thick, POOL_EDGE.z);
}

// Mean relative density of haze (x) and cloud (y) between depths d0 and d1.
float2 pool_mean(float d0, float d1, float top, float thick)
{
    // Level rays: widen the interval so the difference keeps its precision.
    float mid = 0.5 * (d0 + d1);
    float half_width = max(0.5 * abs(d1 - d0), 0.5);
    float a = mid - half_width;
    float b = mid + half_width;
    return float2(pool_haze_above(b, top) - pool_haze_above(a, top),
                  pool_cloud_above(b, thick) - pool_cloud_above(a, thick)) / (2.0 * half_width);
}
