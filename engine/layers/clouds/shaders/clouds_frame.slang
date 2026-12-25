// Include-only. Per-frame uniform of the cloud passes (src/pass.rs `CloudFrameGpu`) and
// helpers shared by march, reconstruct and composite. Positions and directions are in the
// camera-relative world frame of frame.uniforms (ECEF axes, origin at the camera), metres.

struct CloudFrame
{
    float4x4 inv_view_proj;  // clip -> camera-relative world, current camera (column-major)
    float4x4 prev_view_proj; // camera-relative world of the previous camera -> clip
    float4 prev_delta;       // xyz: camera now minus camera before (m); w: 1 = history valid
    // Ray shells, each an ellipsoid (a + z, a + z, b + z) intersected in coordinates where it is
    // a sphere (z axis scaled by s = (a + z) / (b + z)): x = A - r', y = A + r' (A = a + z,
    // r' = |scaled camera|, both from f64 on the CPU), z = s, w = r'; *_up: unit scaled
    // camera direction, w = shell height z.
    float4 shell_bot;
    float4 shell_bot_up;
    float4 shell_top;
    float4 shell_top_up;
    float4 shell_gnd;
    float4 shell_gnd_up;
    float4 cam;              // x: camera height above the ellipsoid (m); y: D_near (m); z: pixel angle at march resolution (rad); w: golden-ratio phase of the frame, 0..1 (from f64)
    float4 ctl;              // x: temporal blend alpha; y: pre_exposure now / before; z: far steps max; w: near steps max
    float4 light;            // x: sun samples; y: octave count; z: weight of the high-camera ambient (0 = atmosphere SH9 at the camera); w: column refetch distance (m)
    float4 ms;               // Wrenninge a, b, c; w: ice asymmetry g
    float4 drop;             // x, y: droplet diameter land, ocean (um); z: mode (0 temporal, 1 converged reference, 2 no history); w: reference sample index
    float4 light2;           // x: sun-sample footprint scale (footprint = max(view footprint, x * sample spacing)); y: far update interleave (1, or 4 = one pixel per 2 x 2 block per frame); z: interleave phase 0..3; w: column refetch distance as a fraction of the ray distance
    uint4 size;              // xy: march size; zw: render size
    // clouds-0011 regional shells, tier k: reg[4k] bottom, reg[4k + 1] bottom up, reg[4k + 2]
    // top, reg[4k + 3] top up (as shell_*); region: xy tier radii (m), zw 1 where the tier has cloud.
    float4 reg[8];
    float4 region;
    float4 thick;            // clouds-0012: x = 1 for thick-cloud lighting (diffusion term, surface search); z: base vprob; w: diffusion k
    float4 orbit;            // clouds-0021: x = footprint (m) of full independent-column compositing (0 = off); y = 1: slab multiple scattering at every footprint (without thick)
    float4 cost;             // x: 1 = steps inside a proven clear ball take no density sample; y: transmittance below which a lit sample keeps the last sun path; z: optical depth per step below which steps inside a cloud are doubled
};

static const float CL_PI = 3.14159265358979;
static const float CL_NONE = 1e30;

// Pixel of each 2 x 2 block whose far segment is marched this frame (sparse update).
uint2 cf_phase(CloudFrame f)
{
    uint k = uint(f.light2.z + 0.5) & 3u;
    return uint2(k == 1u || k == 2u ? 1u : 0u, k == 1u || k == 3u ? 1u : 0u);
}

float2 cf_ndc(float2 uv) { return float2(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0); }

// Unit view ray through screen position uv (0..1).
float3 cf_ray_dir(CloudFrame f, float2 uv)
{
    float4 wp = mul(f.inv_view_proj, float4(cf_ndc(uv), 1.0, 1.0));
    return normalize(wp.xyz / wp.w);
}

// Distance (m) along the ray at uv to the surface with reversed-Z depth d; CL_NONE for sky.
float cf_depth_distance(CloudFrame f, float2 uv, float d)
{
    if (d <= 0.0) return CL_NONE;
    float4 wp = mul(f.inv_view_proj, float4(cf_ndc(uv), d, 1.0));
    return length(wp.xyz / wp.w);
}
