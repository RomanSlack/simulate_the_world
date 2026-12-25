// Stand-in for the atmosphere's consumer functions: constant sun, a simple sky.
struct XcAtmo { float4 east; float4 north; float4 up; };
static XcAtmo atmo_frame;
SamplerState atmo_sampler;
static const float3 XC_SKY = float3(0.045, 0.060, 0.090);
float3 sun_radiance(float3 p) { return float3(1.0, 0.95, 0.86); }
float3 sky_irradiance(float3 n) { return 1.3 * 3.14159265 * XC_SKY; }
float3 sky_radiance(float3 dir)
{
    float mu = saturate(dot(dir, normalize(float3(-0.2813, -0.7044, 0.6517))));
    return XC_SKY * (1.0 + 1.5 * pow(1.0 - mu, 3.0));
}
