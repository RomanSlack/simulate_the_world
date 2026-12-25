// Include-only. The light every surface at one point shares (lane one-light): the resolve, the
// stand, the shrubs and the water passes call these instead of keeping copies.

// Terrain's own shade per unit albedo at normal `ns` (terrain.slang fs_color): the resolve
// divides terrain's colour by it to recover the albedo. With terrain's stored normal it is exact
// on every slope (never below 0.2 of the sky), and a floor would darken slopes that face away
// from the sun. Only the depth-derivative fallback (`stored` false) keeps the floor, a quarter of
// flat ground: that normal is garbage across silhouettes and dividing by it drew a bright fringe.
float3 terrain_shade(float3 sun, float3 sky, float3 sun_dir, float3 ns, float3 up, bool stored)
{
    float3 e = sun * max(dot(ns, sun_dir), 0.0) + sky * (0.6 + 0.4 * dot(ns, up));
    return stored ? e : max(e, 0.25 * (sun * max(dot(up, sun_dir), 0.0) + sky));
}

// Sky light at a point, over the same light under a flat horizon, from light.sky_vis (`sv`). The
// hidden part of the sky is terrain of albedo `rho` lit by its own sun and half the sky (`bounce`
// off: black). `sun`, `sky`: the point's direct and sky light, in one unit.
//
// For a surface with a normal: `nu` its cosine to the vertical, sv.z traced for that normal.
float3 sky_on_ground(float4 sv, float nu, float3 rho, float3 sun, float3 sky, bool bounce)
{
    float v0 = max(0.5 * (1.0 + nu), 0.05);
    float3 b = bounce ? clamp(rho, 0.02, 0.8) * (sun * sv.w + 0.5 * sky) / max(sky, 1e-6) : float3(0.0);
    return clamp((sv.z + max(v0 - sv.z, 0.0) * b) / v0, 0.0, 1.25);
}

// For plants, foam and water, whose depth has no useful normal: sv.x, the sky a level receiver
// sees there over the terrain. The ground under them is soil and litter (the leaves' own bounce).
float3 sky_on_level(float4 sv, float3 sun, float3 sky, bool bounce)
{
    float3 b = bounce ? float3(0.20, 0.17, 0.11) * (sun * sv.w + 0.5 * sky) / max(sky, 1e-6) : float3(0.0);
    return min(sv.x + (1.0 - sv.x) * b, 1.25);
}

// Radiance along a ray that leaves the point at elevation sine `s`, `clear` where it meets the sky:
// the terrain around the point as one ring at the horizon sv.x implies (cos^2 h = sv.x).
// `sun`, `sky`: irradiance at the point, open.
float3 over_the_horizon(float4 sv, float s, float3 clear, float3 sun, float3 sky)
{
    float h = sqrt(saturate(1.0 - sv.x));
    float3 land = float3(0.14, 0.13, 0.09) / 3.14159265 * (sun * sv.w + 0.5 * sky);
    // One step of sv.x's 8 bits below open is already a horizon of 3.6 degrees: fade the ring in.
    float ring = smoothstep(0.0, 0.03, 1.0 - sv.x);
    return lerp(clear, land, ring * (1.0 - smoothstep(0.6 * h, 1.4 * h + 1e-3, s)));
}

// Entry of a table of the sun by height (atmosphere-0017) at camera-relative `p`. `info`: x step
// (m), y height of the camera above entry 0 (m), w |camera| (m); `camera`: ECEF.
float sun_height_entry(float4 info, float3 camera, float3 p)
{
    // |p + camera| - |camera| without cancellation
    float dh = dot(p, 2.0 * camera + p) / (length(p + camera) + info.w);
    return clamp((info.y + dh) / info.x, 0.0, 14.999);
}
