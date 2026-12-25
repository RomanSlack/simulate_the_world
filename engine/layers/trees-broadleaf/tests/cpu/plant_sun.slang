// Runs plant_sun.slang on the CPU (tests/plant_sun.rs): the shader's own text, with the maps
// answered by plant_sun.cpp, which counts the loads.
__target_intrinsic(cpp, "map_load($0, $1, $2)")
float map_load(int map, int x, int y);
__target_intrinsic(cpp, "range_load($0, $1, $2, $3)")
float range_load(int map, int x, int y, int low);

struct SunMap
{
    int id;
    float Load(int3 t) { return map_load(id, t.x, t.y); }
};
struct SunRange
{
    float2 Load(int4 t) { return float2(range_load(t.z, t.x, t.y, 0), range_load(t.z, t.x, t.y, 1)); }
};
static const SunMap tree_depth = { 0 };
static const SunMap tree_near = { 1 };
static const SunRange tree_sun_range = {};
static const int tree_far = 0;
static const int substrate_sampler = 0;
float far_tree_sun(int map, int sampler, float3 q, float2 rise) { return 1.0; }
#include "../../shaders/plant_sun.slang"

// p: metres across the sun ray (xy) and up it (z). ahead: middle of the fine map.
export __extern_cpp float sun_at(float3 p, float2 ahead, bool on_plant, out float high)
{
    float4x4 coarse = float4x4(1.0 / 256.0, 0, 0, 0, 0, 1.0 / 256.0, 0, 0, 0, 0, 1.0 / 1024.0, 0.5, 0, 0, 0, 1);
    float4x4 fine = float4x4(1.0 / 28.0, 0, 0, -ahead.x / 28.0, 0, 1.0 / 28.0, 0, -ahead.y / 28.0, 0, 0, 1.0 / 1024.0, 0.5, 0, 0, 0, 1);
    return plant_sun(p, coarse, fine, on_plant, high);
}
