// Bench scene ocean/glint-700km (ocean-0002): one thread per pixel.
// Geometry as stw_ocean::scene::local_geometry, evaluated in f32 at the pixel
// centre; output L / E0 = water_brdf_glint * cos(local sun zenith).
import water_surface;

struct SceneGpu
{
    uint4 dims;    // width, height
    float4 cam;    // |o|, c = |o|^2 - R^2 (from f64), tan(hfov/2), n_water
    float4 sun;    // world
    float4 wind0;  // world, horizontal at nadir
    float4 slopes; // sigma2_up, sigma2_cross
};

[[vk::binding(0, 0)]] ConstantBuffer<SceneGpu> scene;
[[vk::binding(1, 0)]] RWStructuredBuffer<float> image;

[shader("compute")]
[numthreads(8, 8, 1)]
void cs_main(uint3 tid : SV_DispatchThreadID)
{
    uint w = scene.dims.x;
    uint h = scene.dims.y;
    if (tid.x >= w || tid.y >= h)
        return;
    float th = scene.cam.z;
    float dx = ((float(tid.x) + 0.5) / float(w) * 2.0 - 1.0) * th;
    float dy = -((float(tid.y) + 0.5) / float(h) * 2.0 - 1.0) * th * float(h) / float(w);
    float3 d = normalize(float3(dx, dy, -1.0));
    float b = scene.cam.x * d.z;
    float disc = b * b - scene.cam.y;
    float result = 0.0;
    if (disc > 0.0)
    {
        float t = -b - sqrt(disc);
        float3 p = float3(t * d.x, t * d.y, scene.cam.x + t * d.z);
        float3 up = normalize(p);
        float3 w0 = scene.wind0.xyz;
        float3 wx = normalize(w0 - dot(w0, up) * up);
        float3 wy = cross(up, wx);
        float3 sw = scene.sun.xyz;
        float3 l = float3(dot(sw, wx), dot(sw, wy), dot(sw, up));
        float3 v = float3(dot(-d, wx), dot(-d, wy), dot(-d, up));
        float3 s = float3(scene.slopes.x, scene.slopes.y, 0.0);
        result = water_brdf_glint(scene.cam.w, s, l, v) * max(l.z, 0.0);
    }
    image[tid.y * w + tid.x] = result;
}
