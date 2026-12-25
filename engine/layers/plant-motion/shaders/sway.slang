// How plants answer the shared wind (layers/plant-motion, ADR 0100). Offsets only: every
// function returns zero at the root and in still air, for the camera and the shadow alike.
#ifndef STW_SWAY
#define STW_SWAY
#include "../../wind/shaders/wind.slang"

// Plants as damped oscillators (ADR 0191). The answer to the field is a closed function of
// place and clock: every eddy size passes through the plant's own gain and lag, and what the
// eddies hold near its natural frequency comes back as ringing of the matching size. Checked
// against the integrated equation by tools/oscillator_check.py.
bool plant_osc(float4 w[WIND_ROWS]) { return w[28].x > 0.5; }

// The slow, forced part: wind (this frame xy, last zw) as a plant of natural frequency `hz` has
// answered it. Slow gusts arrive late, those faster than the plant fade.
float4 osc_air(float4 w[WIND_ROWS], float3 root, float hz)
{
    const float Q = 0.6; // damping with the resonance taken out: `ring` adds that part
    float3 beat = 0.55 * max(w[8].z, 0.01) * WIND_CARRY * WIND_INV_CELL; // eddies per second (Hz)
    float3 r = beat / hz;
    float3 re = 1.0 - r * r, im = 2.0 * Q * r;
    float3 ago = atan2(im, re) / (WIND_TAU * beat);
    return wind_pair_past(w, root, WIND_AMP / sqrt(re * re + im * im), ago);
}

// Size of the ringing over the mean bend: the field's variance near `hz` times the resonance
// width, with the -5/3 tail of eddies smaller than the field draws.
float ring_size(float4 w[WIND_ROWS], float hz, float damping)
{
    float3 v = max(w[8].z, 0.01) * WIND_CARRY * WIND_INV_CELL;
    float3 k = hz / (0.72 * v);
    float3 s = 1.33 / (1.0 + float3(pow(min(k.xy, 20.0), float2(6.0, 6.0)), pow(k.z, 1.667)));
    float variance = 0.0354 * dot(WIND_AMP * WIND_AMP, s / v) * 0.785 * hz * (1.0 / damping - 1.67);
    return min(1.35 * sqrt(variance), 0.6);
}

// Ringing along (x) and across (y) the wind, rms 1: three lines within the width of the
// resonance, so it swells and dies away instead of beating like a clock. `hz`, `damping` and
// `phase` must not change with time: the clock multiplies them, and a small step would jump.
float2 ring(float4 w[WIND_ROWS], uint prev, float hz, float damping, float phase)
{
    float2 a = wind_beat(w, prev, hz * (1.0 - 1.3 * damping), phase);
    float2 b = wind_beat(w, prev, hz * (1.0 + 0.3 * damping), phase * 2.7 + 0.31);
    float2 c = wind_beat(w, prev, hz * (1.0 + 1.6 * damping), phase * 4.3 + 0.77);
    return 0.816 * float2(a.x + b.x + c.x, 0.7 * (a.y - b.y + c.y));
}

// Drag grows slower than the square of the wind because plants fold: about U^1.2 (1 at 5 m/s).
float2 plant_drag(float2 air) { return air * pow(max(length(air), 0.05) * 0.2, 0.2); }

// Natural frequency (Hz) of a stem from its height; measured trees follow diameter over height
// squared (Moore and Maguire 2004, 602 conifers; 0.2 to 0.3 Hz at 20 m).
float stem_hz(float tall, float rnd) { return clamp(4.8 / tall, 0.17, 1.1) * (0.88 + 0.24 * rnd); }

// The air a tree answers, for tree_sway_in.
float4 tree_air(float4 w[WIND_ROWS], float3 root, float tall, float4 rnd, bool conifer)
{
    if (plant_osc(w))
        return osc_air(w, root, stem_hz(tall, rnd.y));
    return wind_pair(w, root, conifer ? 0.9 : 1.2);
}

// The smallest eddies at a point (east, north; m) of a crown: they shake limbs and leaves of one
// tree one after the other. Relative wind of this frame and the last.
float2 crown_eddy(float4 w[WIND_ROWS], float3 root, float2 at)
{
    float4 m = wind_map(w, root);
    float2 e = (w[7].zw - w[4].zw) + (w[7].xy - w[4].xy);
    e = max(abs(e.x), abs(e.y)) < 0.25 ? e : float2(0.0, 0.0);
    return wind_eddy2(wind_lattice(w, 0u, 2u, m.z), m.xy + at, e, 2u).xz * (1.35 * 1.6);
}

float limb_hz(bool conifer, float rnd) { return (conifer ? 1.1 : 0.9) * (0.85 + 0.3 * rnd); }

// Sizes of the ringing of a tree's stem and limbs. Damping of the stem: conifers 3 to 8 %,
// broadleaf trees in leaf 8.6 % (Jackson et al. 2019); the air adds to it.
float2 tree_ring_size(float4 w[WIND_ROWS], float tall, float4 rnd, bool conifer)
{
    return float2(ring_size(w, stem_hz(tall, rnd.y), (conifer ? 0.045 : 0.075) + 0.003 * w[8].z),
                  ring_size(w, limb_hz(conifer, rnd.x), 0.12));
}

// tree_sway_in as an oscillator: a stem that carries its bend in the upper part, limbs that swing
// about their own joints without stretching.
float3 tree_osc(float4 w[WIND_ROWS], uint prev, float2 air, float3 p, float tall, float4 rnd, bool conifer, float eddy, float2 size)
{
    if (w[8].z < 0.01 || p.z <= 0.0)
        return float3(0.0, 0.0, 0.0);
    float s = saturate(p.z / tall);
    float2 r = ring(w, prev, stem_hz(tall, rnd.y), conifer ? 0.06 : 0.09, rnd.z) * size.x;
    float2 f = plant_drag(air);
    f += r.x * f + r.y * float2(-f.y, f.x);
    float tip = tall * tall / (3.0 + tall) * (0.0012 + 0.0008 * rnd.x) * (conifer ? 1.5 : 1.45);
    float2 h = f * (tip * pow(s, conifer ? 2.2 : 1.7));
    float3 o = float3(h, -0.6 * dot(h, h) / max(p.z, 1.0));

    // Limbs: stiffer and faster than the stem, so they answer a gust before it does.
    float reach = length(p.xy);
    float2 out_dir = p.xy / max(reach, 0.01);
    float over = max(reach - 0.25, 0.0) * smoothstep(0.3, 1.5, p.z);
    float phase = rnd.y + 0.55 * sin(2.0 * out_dir.x + 5.0 * rnd.w + 0.5 * p.z) + 0.55 * sin(2.3 * out_dir.y + 5.0 * rnd.z - 0.37 * p.z);
    float2 q = ring(w, prev, limb_hz(conifer, rnd.x), 0.12, phase) * size.y;
    float2 g = plant_drag(air) * max(1.0 + eddy, 0.1);
    float3 pull = float3(g * (1.0 + q.x), 0.9 * length(g) * q.y);
    float3 limb = float3(out_dir * 0.86, 0.5);
    o += (pull - limb * dot(pull, limb)) * (over * sqrt(over) * (conifer ? 0.0035 : 0.0075));
    return o;
}

// Trembling of a leaf (rad, about its stalk). Flat stalks of cottonwood and aspen let go near
// 1.5 m/s, others near 3; above that the size hardly grows with the wind (Tadrist et al. 2018).
float leaf_tremble(float4 w[WIND_ROWS], uint prev, float speed, float rnd, bool flat_stalk)
{
    float start = (flat_stalk ? 1.2 : 2.6) * (0.75 + 0.7 * rnd);
    float loose = smoothstep(start, start + 1.6, speed);
    if (loose <= 0.0)
        return 0.0;
    float hz = flat_stalk ? 3.0 + 2.0 * rnd : 4.5 + 2.0 * rnd;
    float2 a = wind_beat(w, prev, hz, rnd * 7.0);
    float2 b = wind_beat(w, prev, hz * 1.13, rnd * 13.0);
    float2 c = wind_beat(w, prev, hz * 0.81, rnd * 23.0);
    return loose * 0.42 * (a.x + b.x + c.x);
}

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
// 0.9 s for conifers and 1.2 s for broadleaf trees.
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
    return tree_sway_in(w, prev, wind_velocity(w, root, prev, conifer ? 0.9 : 1.2), p, tall, rnd, conifer);
}

// Sway of this frame and the last, and the air the tree answers (as wind_pair). `root`:
// camera-relative ECEF; the rest as tree_sway_in. Wood, leaves and shadows must all call this.
float4 tree_sway_pair(float4 w[WIND_ROWS], float3 root, float3 p, float tall, float4 rnd, bool conifer, out float3 now, out float3 was)
{
    float4 air = tree_air(w, root, tall, rnd, conifer);
    if (plant_osc(w))
    {
        float2 eddy = crown_eddy(w, root, p.xy);
        float2 size = tree_ring_size(w, tall, rnd, conifer);
        now = tree_osc(w, 0u, air.xy, p, tall, rnd, conifer, eddy.x, size);
        was = tree_osc(w, 1u, air.zw, p, tall, rnd, conifer, eddy.y, size);
        return air * float4((1.0 + eddy.x).xx, (1.0 + eddy.y).xx);
    }
    now = tree_sway_in(w, 0u, air.xy, p, tall, rnd, conifer);
    was = tree_sway_in(w, 1u, air.zw, p, tall, rnd, conifer);
    return air;
}

// The same bend for a crown the conifer stand draws analytically: ECEF offset (m) of the crown
// centre at height z, with the mean stem and without its resonance (unresolved there).
float3 stand_sway(float4 w[WIND_ROWS], float3 root, float z)
{
    if (plant_osc(w))
    {
        // The stem of tree_osc at its mean random numbers, for a crown centre at 0.55 of the height.
        float tall = z / 0.55;
        float2 f = plant_drag(osc_air(w, root, stem_hz(tall, 0.5)).xy);
        f *= 0.0024 * tall * tall / (3.0 + tall) * 0.268;
        return f.x * w[0].xyz + f.y * w[1].xyz;
    }
    float2 air = wind_velocity(w, root, 0u, 0.9);
    float2 h = air * (0.0016 * 0.83 * stem_bend(z, length(air)));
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
