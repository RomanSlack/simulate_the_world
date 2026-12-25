// How plants answer the shared wind (layers/plant-motion, ADR 0100). Offsets only: every
// function returns zero at the root and in still air, for the camera and the shadow alike.
#ifndef STW_SWAY
#define STW_SWAY
#include "../../wind/shaders/wind.slang"

// Mean bend of a woody stem per m/s of wind at height z (m): pinned at the root in position
// and slope. Streamlining limits it in strong wind.
float stem_bend(float z, float speed)
{
    return z * z / ((3.0 + z) * (1.0 + 0.035 * speed));
}

// Offset (east, north, up; m) of a point of a tree. `root`: camera-relative ECEF base.
// `p`: the point from the base (east, north, up; m). `tall`: tree height (m). `rnd`: per tree.
// Trunk: bend under the gust plus sway at the stem's own frequency (falls with height; Moore
// and Maguire 2004, about 0.2 to 0.3 Hz at 20 m). Branches bob faster, in patches of the crown
// so that wood and leaves stay joined.
// `air`: the wind at the root in the same frame, from wind_velocity or wind_pair with a lag of
// 0.9 s for conifers and 1.2 s for broadleaf trees. Scale the result by `wind_drawn` at the root.
float3 tree_sway_in(float4 w[WIND_ROWS], uint prev, float2 air, float3 p, float tall, float4 rnd, bool conifer)
{
    if (w[8].z < 0.01 || p.z <= 0.0)
        return float3(0.0, 0.0, 0.0);
    float speed = length(air);
    float2 cross_air = float2(-air.y, air.x);
    float s = saturate(p.z / tall);
    float hz = clamp(4.8 / tall, 0.17, 1.1) * (0.88 + 0.24 * rnd.y);
    float2 a = wind_beat(w, prev, hz, rnd.z);
    float2 b = wind_beat(w, prev, hz * 1.17, rnd.w);
    float flex = (0.0012 + 0.0008 * rnd.x) * (conifer ? lerp(0.45, 1.5, s * s) : 1.7);
    float2 h = (air * (1.0 + 0.42 * a.x) + cross_air * (0.26 * b.x)) * (flex * stem_bend(p.z, speed));
    float3 o = float3(h, -0.5 * dot(h, h) / max(p.z, 1.0)); // the stem keeps its length

    float reach = length(p.xy);
    float over = max(reach - 0.25, 0.0) * smoothstep(0.3, 1.5, p.z);
    float2 out_dir = p.xy / max(reach, 0.01);
    float phase = rnd.y + dot(out_dir, float2(0.31, 0.19)) + 0.11 * p.z;
    float2 c = wind_beat(w, prev, (conifer ? 0.85 : 1.05) * (0.85 + 0.3 * rnd.x), phase);
    float2 e = wind_beat(w, prev, (conifer ? 1.35 : 1.75) * (0.85 + 0.3 * rnd.z), phase * 2.3);
    float lift = over * speed / (1.0 + 0.08 * speed) * (conifer ? 0.0030 : 0.0085);
    o.z += lift * (c.x + 0.45 * e.x);
    o.xy += float2(-out_dir.y, out_dir.x) * (lift * (0.6 * c.y + 0.4 * e.y));
    o.xy += air * (over * (conifer ? 0.0012 : 0.0040)); // limbs trail downwind
    return o;
}

float3 tree_sway(float4 w[WIND_ROWS], uint prev, float3 root, float3 p, float tall, float4 rnd, bool conifer)
{
    return tree_sway_in(w, prev, wind_velocity(w, root, prev, conifer ? 0.9 : 1.2), p, tall, rnd, conifer) * wind_drawn(w, root);
}

// The same bend for a crown the conifer stand draws analytically: ECEF offset (m) of the crown
// centre at height z, with the mean stem and without its resonance (unresolved there).
float3 stand_sway(float4 w[WIND_ROWS], float3 root, float z)
{
    float2 air = wind_velocity(w, root, 0u, 0.9);
    float2 h = air * (0.0016 * 0.83 * stem_bend(z, length(air)) * wind_drawn(w, root));
    return h.x * w[0].xyz + h.y * w[1].xyz;
}

// Flutter of one leaf card or leaf (-1..1 times strength): cottonwood and aspen leaves hang on
// flat stalks and tremble at 3 to 5 Hz in air that barely moves the branch.
float leaf_flutter(float4 w[WIND_ROWS], uint prev, float speed, float rnd)
{
    float2 a = wind_beat(w, prev, 2.9 + 1.7 * rnd, rnd * 7.0);
    float2 b = wind_beat(w, prev, 4.7 + 1.1 * rnd, rnd * 13.0);
    return (0.7 * a.x + 0.45 * b.x) * (speed / (1.6 + speed));
}

// Honami: gusts lay grass over and turn glossy sides to the light, so a paler wave runs
// downwind. Factor on the direct sun of blades in the wind `air` where the local mean speed is
// `mean`; averages about 1 over the passing gusts.
float honami(float2 air, float mean)
{
    if (mean < 0.01)
        return 1.0;
    return 1.0 + 0.5 * clamp(length(air) / mean - 1.0, -0.7, 1.2) * mean / (5.0 + mean);
}

// Screen offset (NDC) of a point from this frame to the last caused by its own motion: the
// extra term render.taau adds to the camera's motion (`vis.motion`).
float2 object_motion(float4x4 view_proj, float3 now, float3 before)
{
    float4 a = mul(view_proj, float4(now, 1.0));
    float4 b = mul(view_proj, float4(before, 1.0));
    if (a.w <= 1e-3 || b.w <= 1e-3)
        return float2(0.0, 0.0);
    return clamp(b.xy / b.w - a.xy / a.w, -0.2, 0.2);
}
#endif
