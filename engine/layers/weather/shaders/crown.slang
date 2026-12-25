// ADR 0076. Relative ECEF metres, with phase and response gain from wind.rs.
float crown_pressure(float3 root, float4 waves[2])
{
    float3 phase = waves[0].xyz + root * float3(.31, .47, .63);
    return 1. + dot(sin(phase), waves[1].xyz);
}
