// Runs shaders/include/light_shares.slang on the CPU (tests/light_shares.rs).
#include "../../shaders/include/light_shares.slang"

export __extern_cpp float share_at(float x, float y) { return sun_map_share(float2(x, y)); }
export __extern_cpp float raw(float seen, float share) { return unfaded(seen, share); }
export __extern_cpp float plants(float share, float map, float rays, float far, float stand)
{
    return sun_past_plants(share, map, rays, far, stand);
}
export __extern_cpp float around(float dome, float plain, float v, float v0, float rim, float land, float on)
{
    return light_around(float3(dome), float3(plain), v, v0, float3(rim), float3(land), on).x;
}
export __extern_cpp float2 place(float3 p, float3 sun) { return sun_map_place(p, sun); }
