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
