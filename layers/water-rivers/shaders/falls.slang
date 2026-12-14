// Instanced parabolic sheets between a surveyed brink and the impact
// plane. Positions are camera relative. The face gets narrow filaments
// moving at their actual time of flight, not a vertical UV scroll.
struct FallVertex
{
    [[vk::location(0)]] float4 lip;    // xyz camera-relative, w half width
    [[vk::location(1)]] float4 dir;    // horizontal direction and throw
    [[vk::location(2)]] float4 up;     // geodetic up and fall height
    [[vk::location(4)]] float4 rock0;
    [[vk::location(5)]] float4 rock1;
    [[vk::location(6)]] float4 rock2;
    [[vk::location(7)]] float4 rock3;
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
    nointerpolation float spray : SPRAY;
};

// A parcel keeps its launch velocity until impact. Displace along
// the landing slope and across it so the toe stays on the same plane.
// Reconstruct the same parcel at spray birth, including the clock wrap.
float3 fall_offset(FallVertex v, float3 side, float across, float release, out float rib)
{
    uint key = uint(v.flow.w);
    float y = across * v.lip.w;
    rib = gnoise(float2(0.43, y / 0.37), key).x;
    float pulse = gnoise(float2(-release * 2., across * 3.), key + 59u, 4095).x;
    float3 path = v.dir.xyz * v.dir.w - v.up.xyz * v.up.w;
    float run = min(0.16 * length(path), 0.85 * v.flow.x);
    float spread = min(0.36 * v.lip.w, 0.46 * v.flow.x);
    return normalize(path) * (run * (rib + 0.55 * pulse))
        + side * (spread * (across + 0.8 * pulse));
}

[shader("vertex")]
FallOut vs_fall(FallVertex v, uint vid : SV_VulkanVertexID)
{
    uint cell = vid / 6u;
    uint k = vid % 6u;
    uint2 corner = uint2(k == 1u || k == 2u || k == 4u, k == 2u || k >= 4u);
    FallOut o;
    o.flow = v.flow;
    o.flow.z *= 1.0 - smoothstep(95.0, 180.0, length(v.lip.xyz));
    o.dir = v.dir;
    o.up = v.up;
    o.width = v.lip.w;
    o.spray = 0.0;
    float T = v.flow.x;
    float3 side = cross(v.up.xyz, v.dir.xyz);
    bool mist = cell >= 12u * 16u + 128u + 192u;
    if (!mist && cell >= 12u * 16u + 128u)
    {
        // Sparse fragments leave individual streamlines with a small
        // lateral impulse. Integer cycles keep positions periodic at 2048 s.
        uint key = uint(v.flow.w);
        uint seed = hash3(int2(cell, 1), key);
        float cycles = max(1., round(2048. / T));
        float phase = pf.misc.y * (cycles / 2048.) + float(seed & 65535u) / 65536.;
        float f = frac(phase);
        float across = (float(seed >> 16) / 32768. - 1.) * .92;
        float rib;
        float3 offset = fall_offset(v, side, across, pf.misc.y - f * T, rib);
        float2 r = float2(hash3(int2(cell, 2), key) & 65535u,
                          hash3(int2(cell, 3), key) & 65535u) / 32768. - 1.;
        float3 scatter = side * r.x + v.dir.xyz * (.5 + .65 * r.y);
        float3 travel = v.dir.xyz * v.dir.w - v.up.xyz * v.up.w + offset
            + side * (.14 * across * v.lip.w) + scatter * min(.7 * T, .6 * v.lip.w);
        float3 center = v.lip.xyz + side * (.91 * across * v.lip.w) + f * travel
            + v.up.xyz * (.5 * G * T * T * f * (1. - f));
        float3 view = normalize(-center);
        float3 velocity = travel / T + v.up.xyz * (G * T * (.5 - f));
        float3 transverse = cross(view, velocity);
        float projected = length(transverse);
        float3 axis = transverse / max(projected, .001);
        float2 st = float2(corner) * 2. - 1.;
        float radius = (.009 + .034 * r.y * r.y) * min(1., v.lip.w);
        o.rel = center + st.x * axis * radius
            + st.y * cross(axis, view) * (radius + min(.045, .0025 * projected));
        o.pos = mul(pf.view_proj, float4(o.rel, 1.));
        o.sheet = st;
        o.spray = .00001 + smoothstep(.08, .44, f) * (1. - smoothstep(.88, 1., f))
            * (1. - smoothstep(25., 65., length(v.lip.xyz))) * saturate(.84 + rib);
        o.flow.w = float(seed & 65535u);
        return o;
    }
    if (cell >= 12u * 16u)
    {
        // At re-entry the slope-normal component of velocity is
        // gT/2 / sqrt(1 + grade^2). Divert a fraction into the spray.
        // Packet lifetime is capped at 0.5 s. Rebirth is hidden at
        // zero opacity and the integer seed wraps with the world clock.
        uint key = uint(v.flow.w);
        float birth = float(hash3(int2(cell, 0), key) & 65535u) / 65536.0;
        float cycle = pf.misc.y * (mist ? 1. : 2.) + birth;
        float age = frac(cycle);
        int2 address = int2(cell, int(cycle) & (mist ? 2047 : 4095));
        uint a = hash3(address, key + 83u);
        uint b = hash3(address, key + 89u);
        float2 r = float2(a & 65535u, a >> 16) / 32768.0 - 1.0;
        float2 j = float2(b & 65535u, b >> 16) / 65536.0;
        float vn = 0.5 * G * T * v.dir.w / length(float2(v.dir.w, v.up.w));
        float kick = min(2.7, (0.36 + 0.51 * j.x) * vn);
        float3 launch = kick * (v.dir.xyz * (0.22 + 0.54 * j.y) + v.up.xyz + side * r.y);
        // Fan out the impacts along the slope. Breakup at the brink
        // produces clusters of jets, rather than a straight spray line.
        float dt = age * (mist ? 1. : .5);
        float rib;
        float across = 0.85 * r.x;
        float3 offset = fall_offset(v, side, across, pf.misc.y - dt - T, rib);
        float3 path = v.dir.xyz * v.dir.w - v.up.xyz * v.up.w;
        float3 origin = v.lip.xyz + path + offset + side * (across * v.lip.w * 1.05)
            + v.up.xyz * 0.045;
        // Trace the last metre back from the receiving plane. Rocks
        // divert only those parcels whose trajectory meets their proxy.
        float3 incoming = (path + offset) / T - v.up.xyz * (.5 * G * T);
        float3 back = -normalize(incoming);
        float4 rocks[4] = { v.rock0, v.rock1, v.rock2, v.rock3 };
        float first = 0.;
        float3 normal = v.up.xyz;
        [unroll] for (int n = 0; n < 4; n++)
        {
            float4 rock = rocks[n];
            float3 d = origin - v.lip.xyz - rock.xyz;
            float b = dot(back, d);
            float disc = b*b - dot(d,d) + rock.w*rock.w;
            float hit = sqrt(max(0., disc)) - b;
            if (rock.w > 0. && disc > 0. && hit > first && hit < min(1.5, length(path)))
            {
                first = hit;
                normal = normalize(d + back * hit);
            }
        }
        if (first > 0.)
        {
            origin += first * back + .02 * normal;
            float impulse = max(0., -dot(incoming, normal));
            float3 tangent = incoming + normal * impulse;
            launch = .35 * launch + .24 * tangent + normal * min(3.5, impulse * (.18 + .23 * j.y));
            vn = max(vn, .6 * impulse);
        }
        float3 center = origin + dt * (launch - v.up.xyz * (0.5 * G * dt));
        // Fine droplets entrain with the surrounding air. Integrate
        // linear drag analytically with a small settling velocity.
        if (mist)
        {
            float response = .15 + .19 * j.y;
            float3 drift = pf.air_velocity.xyz - .23 * v.up.xyz;
            float3 jet = launch * 1.6 + v.up.xyz * (1. + j.x);
            center = origin + dt * drift + (jet - drift) * (response * (1. - exp(-dt / response)));
        }
        float3 view = normalize(-center);
        float3 axis = normalize(cross(view, abs(dot(view, v.up.xyz)) < 0.99 ? v.up.xyz : side));
        float3 vertical = cross(axis, view);
        float radius = (0.014 + 0.067 * j.x * j.x + 0.043 * age) * min(1.0, v.lip.w);
        if (mist)
            radius = (.16 + .36 * age + .21 * j.y) * min(1., v.lip.w);
        float2 st = float2(corner) * 2.0 - 1.0;
        o.rel = center + (st.x * axis + st.y * vertical) * radius;
        o.pos = mul(pf.view_proj, float4(o.rel, 1.0));
        o.sheet = st;
        o.spray = 0.00001 + smoothstep(0.0, 0.1, age) * (1.0 - smoothstep(0.35, 1.0, age))
            * saturate(0.60 + 1.5 * rib);
        if (mist)
        {
            float energy = smoothstep(.55, 2.4, vn) * smoothstep(.025, .22, v.flow.y);
            float fade = 1. - smoothstep(28., 65., length(v.lip.xyz));
            o.spray = -.00001 - .14 * energy * fade * o.spray;
            o.flow.y = radius;
        }
        o.flow.w = float(a & 65535u);
        return o;
    }
    float2 uv = (float2(cell % 16u, cell / 16u) + float2(corner)) / float2(16.0, 12.0);
    float across = uv.x * 2.0 - 1.0;
    float f = uv.y;
    float down = f * v.up.w - 0.5 * G * T * T * f * (1.0 - f);
    float rib;
    float3 offset = fall_offset(v, side, across, pf.misc.y - f * T, rib);
    float fold = (4.0 * f * (1.0 - f)) * min(0.36, 0.15 * v.dir.w) * rib;
    float3 rel = v.lip.xyz + v.dir.xyz * (f * v.dir.w + fold) - v.up.xyz * down
        + side * (v.lip.w * across * (0.91 + 0.14 * f) + 0.34 * fold);
    o.rel = rel + f * offset;
    o.pos = mul(pf.view_proj, float4(rel, 1.0));
    o.sheet = float2(f, across);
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
    if (i.spray != 0.0)
    {
        float r2 = dot(i.sheet, i.sheet);
        if (r2 >= 1.4 || abs(i.spray) < .0001) discard;
        float fluff = gnoise(i.sheet * 3.7, uint(i.flow.w)).x;
        float weight = i.flow.z * i.spray * saturate(0.56 - 0.66 * r2 + 0.45 * fluff);
        if (i.spray < 0.)
        {
            // Soft intersection with the receiving rocks in reverse Z.
            float gap = length(i.rel) * (i.pos.z / max(depth, 1e-9) - 1.);
            float cloud = saturate(1. - r2 + .42 * fluff);
            weight = -i.flow.z * i.spray * cloud * cloud * smoothstep(0., i.flow.y, gap);
        }
        if (weight < .0001) discard;
        float vis = pf.sun.w > 0.5 ? saturate(sun_vis.Load(int3(px, 0))) : 1.0;
        float3 light = (sky_irradiance(up) * pf.sky_ratio.rgb) + sun_radiance(i.rel) * (vis * saturate(dot(up, pf.sun.xyz)));
        float3 rad = float3(0.43, 0.48, 0.50) * light / 3.14159265;
        return float4(rad * pf.cam.w * weight, weight);
    }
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
    float material = 0.47 + 1.30 * lip.x + 0.60 * burst.x + 0.75 * thread.x + 0.74 * beads.x;
    float edge = 1.0 - smoothstep(0.52, 1.0, abs(i.sheet.y) + 0.22 * burst.x);
    float alpha = i.flow.z * edge * smoothstep(0.0, 0.16, f) * (1.0 - smoothstep(0.87, 1.0, f + 0.035 * lip.x));
    float breakup = dispersed * smoothstep(0.12, 0.85, f);
    alpha *= smoothstep(-0.02, 0.7, material + 0.16 * impact
        + breakup * (0.54 * burst.x + 0.46 * thread.x - 0.13));
    if (pf.misc.z == 3.0)
        return float4(float3(0.9, 0.08, 0.35) * 1e3 * pf.cam.w * alpha, alpha);
    float3 base = (up * vx + i.dir.xyz * vz) / speed;
    float3 along = (i.dir.xyz * vx - up * vz) / speed;
    float3 m = normalize(base - side * (0.46 * thread.z + 0.33 * beads.z + 0.18 * lip.z)
        - along * (0.27 * burst.y + 0.35 * beads.y));
    float vis = pf.sun.w > 0.5 ? saturate(sun_vis.Load(int3(px, 0))) : 1.0;
    float3 sun = sun_radiance(i.rel) * vis;
    float3 sky = (sky_irradiance(up) * pf.sky_ratio.rgb);
    float aer = saturate(0.24 + 0.61 * dispersed + 0.36 * impact + 0.24 * material);
    float3 diffuse = sky * (0.58 + 0.32 * dot(up, m))
        + sun * (0.20 * saturate(dot(up, pf.sun.xyz)) + 0.72 * saturate(dot(m, pf.sun.xyz)));
    float3 rad = float3(0.44, 0.48, 0.5) * (aer / 3.14159265) * diffuse;
    return float4(rad * alpha * pf.cam.w, alpha);
}
