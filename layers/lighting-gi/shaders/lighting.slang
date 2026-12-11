// Include-only. The Slang module `lighting`: what material resolve passes call to get
// their light (lighting spec "Outputs", ADR 0011). Never re-implement these in a material.
//
// Binding contract: the light inputs are bind group 1 (descriptor set 1). Group 0 belongs
// to the material. Build the group with `stw_lighting_gi::LightInputs::bind_group`.
//
// Mirrors src/lib.rs (`KeyLightUniform`, SH9 basis order and constants).

#include "procgen.slang"
#include "lighting_samples.slang"

struct KeyLightUniform
{
    float4 key_dir_radius;       // xyz: unit direction to the key body (camera-relative frame), w: angular radius, rad
    float4 key_radiance;         // rgb: atmosphere::sun_radiance at the camera (stub: CPU value), w: 0 Sun, 1 Moon
    float4 second_dir_radius;    // the other body, same layout
    float4 second_irradiance;    // rgb: its irradiance, w: 1 when above the horizon
    float4 sky_sh9[9];           // rgb: sky radiance SH9 (provisional, until atmosphere.sky_sh9 exists)
    uint4 sample_layer_state;    // LayerSeed state of the lighting layer (n_words = 3)
    uint4 frame;                 // x: frame index, y: mode (0 Live, 1 HistoryFree), z: spp, w: 0
};

[[vk::binding(0, 1)]] ConstantBuffer<KeyLightUniform> light_key;
[[vk::binding(1, 1)]] Texture2D<float> light_sun_vis;
[[vk::binding(2, 1)]] Texture2D<float4> light_sky_vis;
[[vk::binding(3, 1)]] Texture2D<float> light_resolved_scale;
[[vk::binding(4, 1)]] TextureCube<float4> light_env;
[[vk::binding(5, 1)]] SamplerState light_env_sampler;
[[vk::binding(6, 1)]] Texture2D<float4> light_reflection;

static const float LIGHT_ENV_MIPS = 7.0;

struct KeyLight
{
    float3 dir;          // unit, towards the body
    float3 radiance;     // sun_radiance(pos) x light.sun_vis; two-sided, no n.l
    float disc_radius;   // angular radius, rad
};

// Real SH basis, order [Y00, Y1-1, Y10, Y11, Y2-2, Y2-1, Y20, Y21, Y22].
void light_sh9_basis(float3 d, out float b[9])
{
    b[0] = 0.282095;
    b[1] = 0.488603 * d.y;
    b[2] = 0.488603 * d.z;
    b[3] = 0.488603 * d.x;
    b[4] = 1.092548 * d.x * d.y;
    b[5] = 1.092548 * d.y * d.z;
    b[6] = 0.315392 * (3.0 * d.z * d.z - 1.0);
    b[7] = 1.092548 * d.x * d.z;
    b[8] = 0.546274 * (d.x * d.x - d.y * d.y);
}

// Irradiance from the SH9 radiance for normal n (Ramamoorthi and Hanrahan 2001:
// band factors pi, 2 pi / 3, pi / 4).
float3 light_sh9_irradiance(float3 n)
{
    float b[9];
    light_sh9_basis(n, b);
    float3 e = float3(0.0, 0.0, 0.0);
    [ForceUnroll]
    for (int i = 0; i < 9; i++)
    {
        float a = (i == 0) ? 3.14159265 : ((i < 4) ? 2.09439510 : 0.78539816);
        e += a * b[i] * light_key.sky_sh9[i].xyz;
    }
    return max(e, float3(0.0, 0.0, 0.0));
}

KeyLight key_light(uint2 pixel, float3 pos_rel_camera)
{
    KeyLight k;
    float v = light_sun_vis.Load(int3(int2(pixel), 0));
    k.dir = light_key.key_dir_radius.xyz;
    // Stub: radiance at the camera. Becomes atmosphere::sun_radiance(pos_rel_camera).
    k.radiance = light_key.key_radiance.xyz * v;
    k.disc_radius = light_key.key_dir_radius.w;
    return k;
}

// Any normal, including -n for transmission. Stub: sky SH9 irradiance x sky visibility.
// The bent normal and the terrain bounce term land with lighting-0005.
float3 sky_irradiance(uint2 pixel, float3 n)
{
    float4 sv = light_sky_vis.Load(int3(int2(pixel), 0));
    return light_sh9_irradiance(n) * sv.z;
}

// Prefiltered environment for reflection direction r, attenuated by specular occlusion.
// Stub occlusion: the sky visibility (the cone test lands with lighting-0005).
float3 sky_specular(uint2 pixel, float3 r, float roughness)
{
    float4 sv = light_sky_vis.Load(int3(int2(pixel), 0));
    float mip = saturate(roughness) * (LIGHT_ENV_MIPS - 1.0);
    return light_env.SampleLevel(light_env_sampler, r, mip).xyz * sv.z;
}

// Radiance reflected by water at this pixel (water-lakes request, lighting-0008).
float3 reflect_radiance(uint2 pixel, float3 dir, float roughness)
{
    return light_reflection.Load(int3(int2(pixel), 0)).xyz;
}

// Metres: occluders larger than this are shadowed by lighting, smaller ones by the
// material's statistical term (lighting spec Decision 4).
float resolved_scale(uint2 pixel)
{
    return light_resolved_scale.Load(int3(int2(pixel), 0));
}
