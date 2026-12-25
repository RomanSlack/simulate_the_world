// Include-only (ADR 0115). Light inside a stand of thin blades or leaves, fitted to the CPU
// path tracer examples/canopy-ref.rs (bunchgrass, leaf area 0.5 to 1.3, sun at 65 and 20 deg).
// `h`: height in the tuft, 0 at the soil, 1 at the tips.

// Mean share of the sun's disc a blade at height h sees, `mu` the sine of the sun's elevation.
// Truth at 65 / 20 deg: 0.75 / 0.50 at the base of an open stand, 0.57 / 0.23 of a dense one.
float foliage_sun(float h, float mu)
{
    return exp(-0.45 * pow(saturate(1.0 - h), 3.5) / max(mu, 0.12));
}

// Sky light reaching a blade at height h over the same blade in the open.
float foliage_sky(float h)
{
    return 1.0 - 0.62 * pow(saturate(1.0 - h), 2.2);
}

// All scattering orders over the first, per channel, for a leaf of reflectance + transmittance
// `omega` above soil of reflectance `soil`: 1 / (1 - p omega) (recollision probability,
// Knyazikhin et al. 1998; Smolander and Stenberg 2005) times the soil's share. Shade inside a
// stand is warmer than its tips because red and green survive more bounces than blue.
// Truth for cured blades: 1.62 1.46 1.20 at the base, 1.24 1.18 1.08 at the tips.
float3 foliage_gain(float3 omega, float3 soil, float h)
{
    float t = smoothstep(0.0, 0.65, h);
    return (1.0 + lerp(0.8, 0.4, t) * soil) / (1.0 - lerp(0.55, 0.22, t) * saturate(omega));
}
