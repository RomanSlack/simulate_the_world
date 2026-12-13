// Instanced parabolic sheets between a surveyed brink and the impact
// plane. Positions are camera relative. The face gets narrow filaments
// moving at their actual time of flight, not a vertical UV scroll.
struct FallVertex
{
    [[vk::location(0)]] float4 lip;    // xyz camera-relative, w half width
    [[vk::location(1)]] float4 dir;    // horizontal direction and throw
    [[vk::location(2)]] float4 up;     // geodetic up and fall height
    [[vk::location(3)]] float4 flow;   // flight s, q per metre, confidence, id
};

struct FallOut
{
    float4 pos : SV_Position;
    float3 rel : POSITION_REL;
    float2 sheet : SHEET;
    nointerpolation float4 flow : FLOW;
    nointerpolation float4 dir : DIRECTION;
    nointerpolation float4 up : VERTICAL;
    nointerpolation float width : WIDTH;
};

[shader("vertex")]
FallOut vs_fall(FallVertex v, uint vid : SV_VulkanVertexID)
{
    uint cell = vid / 6u;
    uint k = vid % 6u;
    uint2 corner = uint2(k == 1u || k == 2u || k == 4u, k == 2u || k >= 4u);
    float2 uv = (float2(cell % 16u, cell / 16u) + float2(corner)) / float2(16.0, 12.0);
    float across = uv.x * 2.0 - 1.0;
    float f = uv.y;
    float T = v.flow.x;
    float down = f * v.up.w - 0.5 * G * T * T * f * (1.0 - f);
    float3 side = cross(v.up.xyz, v.dir.xyz);
    float rib = gnoise(float2(0.5, across * 4.0), uint(v.flow.w)).x;
    float fold = (4.0 * f * (1.0 - f)) * min(0.36, 0.15 * v.dir.w) * rib;
    float3 rel = v.lip.xyz + v.dir.xyz * (f * v.dir.w + fold) - v.up.xyz * down
        + side * (v.lip.w * across * (0.91 + 0.14 * f) + 0.34 * fold);
    FallOut o;
    o.rel = rel;
    o.pos = mul(pf.view_proj, float4(rel, 1.0));
    o.sheet = float2(f, across);
    o.flow = v.flow;
    o.flow.z *= 1.0 - smoothstep(95.0, 180.0, length(v.lip.xyz));
    o.dir = v.dir;
    o.up = v.up;
    o.width = v.lip.w;
    return o;
}

[shader("fragment")]
float4 fs_fall(FallOut i) : SV_Target0
{
    int2 px = int2(i.pos.xy);
    float f = i.sheet.x;
    float y = i.sheet.y * i.width;
    float T = i.flow.x;
    float tau = f * T;
    float t = tau - pf.misc.y;
    float footprint = max(fwidth(y), fwidth(tau) * 1.5);
    float depth = depth_tex.Load(int3(px, 0));
    if (i.pos.z <= depth)
        discard;
    float3 up = i.up.xyz;
    float3 side = cross(up, i.dir.xyz);
    float vx = i.dir.w / T;
    float vz = i.up.w / T + G * (tau - 0.5 * T);
    float speed = length(float2(vx, vz));
    // A narrowing water core q/U, rim entrainment and eventual breakup.
    // Coefficients are visual proxies, not a calibrated spray model.
    float core = i.flow.y / speed;
    float dispersed = 1.0 - exp(-tau * 0.14 / max(core, 0.012));
    float impact = smoothstep(0.73, 1.0, f);
    uint key = uint(i.flow.w);
    float3 lip = gnoise(float2(0.43, y / 0.37), key);
    float3 burst = gnoise(float2(t * 4.0, y / 0.25), key + 19u, 8191);
    y += 0.074 * burst.x + 0.058 * lip.x;
    float3 thread = gnoise(float2(t * 16.0, y / 0.082), key + 27u, 32767);
    float fine = 1.0 - smoothstep(0.006, 0.018, footprint);
    float3 beads = fine * gnoise(float2(t * 64.0, (y + 0.035 * thread.x) / 0.026), key + 37u, 131071);
    float material = 0.48 + 0.95 * lip.x + 0.63 * burst.x + 0.74 * thread.x + 0.59 * beads.x;
    float edge = 1.0 - smoothstep(0.62, 1.0, abs(i.sheet.y));
    float alpha = i.flow.z * edge * smoothstep(0.0, 0.08, f) * (1.0 - smoothstep(0.9, 1.0, f));
    alpha *= smoothstep(-0.02, 0.7, material + 0.16 * impact);
    if (pf.misc.z == 3.0)
        return float4(float3(0.9, 0.08, 0.35) * 1e3 * pf.cam.w * alpha, alpha);
    float3 base = (up * vx + i.dir.xyz * vz) / speed;
    float3 along = (i.dir.xyz * vx - up * vz) / speed;
    float3 m = normalize(base - side * (0.46 * thread.z + 0.33 * beads.z + 0.18 * lip.z)
        - along * (0.27 * burst.y + 0.35 * beads.y));
    float vis = pf.sun.w > 0.5 ? saturate(sun_vis.Load(int3(px, 0))) : 1.0;
    float3 sun = sun_radiance(i.rel) * vis;
    float3 sky = sky_irradiance(up);
    float aer = saturate(0.24 + 0.61 * dispersed + 0.36 * impact + 0.24 * material);
    float3 diffuse = sky * (0.58 + 0.32 * dot(up, m))
        + sun * (0.20 * saturate(dot(up, pf.sun.xyz)) + 0.72 * saturate(dot(m, pf.sun.xyz)));
    float3 rad = float3(0.44, 0.48, 0.5) * (aer / 3.14159265) * diffuse;
    return float4(rad * alpha * pf.cam.w, alpha);
}
