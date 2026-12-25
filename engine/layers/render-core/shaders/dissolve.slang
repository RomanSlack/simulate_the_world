// Include-only. How a plant changes from its near form (leaves, shoots) to its far form (a traced
// crown) without a one-frame switch (proposed ADR 0148; Rust twin: src/dissolve.rs).
// `u`: the plant's hash (0..1), `f`: share of the plants in their near form at this distance.
// The near form gains its elements in front of the far form until it is whole, then the far form
// leaves pixel by pixel, so the plant is never see-through on the way.

static const float DISSOLVE_BAND = 0.25; // src/dissolve.rs BAND

// 0: only the far form, 1: only the near form.
float dissolve_progress(float u, float f) { return saturate((f * (1.0 + DISSOLVE_BAND) - u) / DISSOLVE_BAND); }
// Share of the near form's elements drawn.
float dissolve_near(float s) { return saturate(2.0 * s); }
// Share of the far form's pixels drawn.
float dissolve_far(float s) { return saturate(2.0 - 2.0 * s); }

// Threshold of a pixel, 0..1: interleaved gradient noise (Jimenez 2014), moved every frame so
// render.taau averages it. `phase`: 0..63, 0 without temporal accumulation.
float dissolve_pattern(uint2 px, float phase)
{
    return frac(52.9829189 * frac(dot(float2(px) + 5.588238 * phase, float2(0.06711056, 0.00583715))));
}
