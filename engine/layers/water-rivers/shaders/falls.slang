// Instanced parabolic sheets between a surveyed brink and the impact
// plane. Positions are camera relative. The face gets narrow filaments
// moving at their actual time of flight, not a vertical UV scroll.
struct FallVertex
{
    [[vk::location(0)]] float4 lip;    // xyz camera-relative, w half width
    [[vk::location(1)]] float4 dir;    // horizontal direction and throw
    [[vk::location(2)]] float4 up;     // geodetic up and fall height
    [[vk::location(8)]] float4 leftFlow;
    [[vk::location(9)]] float4 rightFlow;
    [[vk::location(11)]] float4 bank; // contact fractions at -1, -.5, .5, 1
    [[vk::location(10)]] float4 receiver; // downslope tangent, normal impact speed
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
    float share : SHARE;
    nointerpolation float4 flow : FLOW;
    nointerpolation float4 dir : DIRECTION;
    nointerpolation float4 up : VERTICAL;
    nointerpolation float width : WIDTH;
    nointerpolation float spray : SPRAY;
};

float brink_share(FallVertex v, float across)
{
    float x = clamp(across * 4. + 3.5, 0., 7.);
    uint a = uint(x);
    uint b = min(a + 1u, 7u);
    float qa = a < 4u ? v.leftFlow[a & 3u] : v.rightFlow[a & 3u];
    float qb = b < 4u ? v.leftFlow[b & 3u] : v.rightFlow[b & 3u];
    return lerp(qa, qb, frac(x));
}

// A thicker tongue crosses the crest higher. Taper the difference
// linearly over the flight to keep the original landing position.
float3 crest(FallVertex v, float share, float rib)
{
    float depth = min(.24, v.flow.y * v.flow.x / max(.1, v.dir.w));
    return v.up.xyz * depth * clamp(.6 * (share - 1.) + 1.6 * rib, -1., 1.);
}

// A parcel keeps its launch velocity until impact. Displace along
// the landing slope and across it so the toe stays on the same plane.
// Reconstruct the same parcel at spray birth, including the clock wrap.
float3 fall_offset(FallVertex v, float3 side, float across, float share, float release, out float rib)
{
    uint key = uint(v.flow.w);
    float y = across * v.lip.w;
    rib = gnoise(float2(0.43, y / 0.37), key).x;
    float pulse = gnoise(float2(-release * 2., across * 3.), key + 59u, 4095).x;
    float3 path = v.dir.xyz * v.dir.w - v.up.xyz * v.up.w;
    float run = min(0.16 * length(path), 0.85 * v.flow.x);
    float spread = min(0.36 * v.lip.w, 0.46 * v.flow.x);
    spread *= 1. + .9 * smoothstep(7., 20., v.up.w);
    // Local critical speed varies as q^(1/3). Only the critical
    // component of the brink speed varies across the channel. Keep
    // the shared upstream head, limit reach on unresolved slopes.
    float brink = pow(G * v.flow.y, 1. / 3.) / .71;
    float speed = v.dir.w / v.flow.x;
    float fraction = saturate(brink * brink / (speed * speed));
    float ratio = sqrt(lerp(1., pow(max(.001, share), 2. / 3.), fraction));
    float shift = clamp((ratio - 1.) * v.dir.w, -1.6 * run, 1.6 * run);
    shift *= smoothstep(3., 10., v.up.w);
    return v.receiver.xyz * (shift + run * (rib + 0.55 * pulse))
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
    o.dir = v.dir;
    o.up = v.up;
    o.width = v.lip.w;
    o.spray = 0.0;
    o.share = 1.;
    float T = v.flow.x;
    float tall = smoothstep(7., 20., v.up.w);
    float3 side = cross(v.up.xyz, v.dir.xyz);
    // Bound the spray-wetted receiver by a projected sphere. Only
    // solid scene hits inside the volume receive the film.
    if (cell == 0u)
    {
        float3 toe = v.lip.xyz + v.dir.xyz * v.dir.w - v.up.xyz * v.up.w;
        float energy = smoothstep(2., 10., v.up.w) * smoothstep(.025, .19, v.flow.y);
        float radius = v.lip.w + min(5., .21 * v.up.w) * energy;
        float2 st = float2(corner) * 2. - 1.;
        o.rel = toe;
        o.sheet = float2(radius, energy);
        // Enclose the original plunge volume and the damp headwall.
        float3 halfPath = v.up.w > 3. ? .5 * (v.lip.xyz - toe) : float3(0.);
        toe += halfPath;
        radius += length(halfPath);
        float d = length(toe);
        o.spray = -2.;
        o.pos = float4(st, .5, 1.);
        if (d > 1.25 * radius)
        {
            float3 eye = -toe / d;
            float3 axis = normalize(cross(eye, abs(dot(eye, v.up.xyz)) < .99 ? v.up.xyz : side));
            float span = radius * d * rsqrt(d * d - radius * radius);
            float3 rel = toe + span * (axis * st.x + cross(axis, eye) * st.y);
            o.pos = mul(pf.view_proj, float4(rel, 1.));
        }
        if (energy < .001) o.pos = float4(0., 0., 0., 1.);
        return o;
    }
    cell--;
    // The broad cloud remains legible after individual spray is
    // subpixel. Submit it first, preserving the original particle IDs.
    if (cell >= 12u * 16u)
        cell = cell < 12u * 16u + 48u ? cell + 128u + 192u : cell - 48u;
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
        o.share = brink_share(v, across);
        float3 offset = fall_offset(v, side, across, o.share, pf.misc.y - f * T, rib);
        float2 r = float2(hash3(int2(cell, 2), key) & 65535u,
                          hash3(int2(cell, 3), key) & 65535u) / 32768. - 1.;
        // A torn packet keeps the local stream velocity plus a small
        // launch perturbation. Allow it to peel off either face.
        float3 scatter = side * r.x + v.dir.xyz * lerp(.5 + .65 * r.y, 1.65 * r.y, tall);
        float3 lift = crest(v, o.share, rib);
        float3 travel = -lift + v.dir.xyz * v.dir.w - v.up.xyz * v.up.w + offset
            + side * (.14 * across * v.lip.w) + scatter * min(.7 * T, .6 * v.lip.w);
        float3 center = v.lip.xyz + lift + side * (.91 * across * v.lip.w) + f * travel
            + v.up.xyz * (.5 * G * T * T * f * (1. - f));
        float3 velocity = travel / T + v.up.xyz * (G * T * (.5 - f));
        // A fraction of the fragments atomize in flight. Rewind to
        // separation and integrate linear drag toward moving air.
        float veil = cell % 3u == 0u ? smoothstep(3., 10., v.up.w) : 0.;
        float dt = max(0., f - (.60 + .26 * r.x)) * T * veil;
        float response = .49 + .17 * r.y;
        float3 accel = -G * v.up.xyz;
        float3 slip = velocity - accel * dt - pf.air_velocity.xyz - accel * response;
        float drag = 1. - exp(-dt / response);
        center += slip * (response * drag - dt) - .5 * accel * dt * dt;
        velocity -= slip * drag + accel * dt;
        float3 view = normalize(-center);
        float3 transverse = cross(view, velocity);
        float projected = length(transverse);
        float3 axis = transverse / max(projected, .001);
        float2 st = float2(corner) * 2. - 1.;
        float radius = (.009 + .034 * r.y * r.y) * min(1., v.lip.w);
        // The axial extent of a packet grows as its head accelerates
        // away from the tail. Keep a dense core until atomisation.
        float haze = smoothstep(0., .11, dt);
        float torn = tall * (1. - haze);
        radius *= 1. + torn * (1.3 + abs(r.x));
        radius += min(.36 * v.lip.w, .31 * dt + .57 * sqrt(dt)) * haze;
        o.rel = center + st.x * axis * radius
            + st.y * cross(axis, view) * (radius + min(.045 + dt + .47 * torn, (.0025 + .05 * dt + .025 * torn) * projected));
        o.pos = mul(pf.view_proj, float4(o.rel, 1.));
        o.sheet = st;
        o.spray = .00001 + smoothstep(.08, .44, f) * (1. - smoothstep(.88, 1., f))
            * (1. - smoothstep(25., 65., length(v.lip.xyz))) * saturate(.84 + rib);
        if (dt > 0.)
        {
            o.spray *= lerp(1., -.22, haze);
            o.flow.y = radius;
        }
        o.flow.w = float(seed & 65535u);
        return o;
    }
    if (cell >= 12u * 16u)
    {
        o.flow.z *= 1. - smoothstep(mist ? 95. : 28., mist ? 180. : 65., length(v.lip.xyz));
        // Divert part of the receiver-normal speed into spray.
        // Mist lives twice as long as splash. Rebirth is hidden at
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
        // Fan out the impacts along the slope. Breakup at the brink
        // produces clusters of jets, rather than a straight spray line.
        float dt = age * (mist ? 1. : .5);
        float rib;
        float across = 0.85 * r.x;
        o.share = brink_share(v, across);
        // Interpolate the two bank samples on this side of the jet.
        // The centre lane retains its original surveyed landing.
        float2 bank = across < 0. ? v.bank.yx : v.bank.zw;
        float u = 2. * abs(across);
        float hitTime = u < 1. ? lerp(1., bank.x, u) : lerp(bank.x, bank.y, u - 1.);
        float3 offset = fall_offset(v, side, across, o.share, pf.misc.y - dt - hitTime * T, rib);
        float3 lift = crest(v, o.share, rib);
        float3 travel = v.dir.xyz * v.dir.w - v.up.xyz * v.up.w;
        float3 path = hitTime * travel + v.up.xyz * (.5 * G * T * T * hitTime * (1. - hitTime));
        float3 landing = v.lip.xyz + path + lerp(lift, offset, hitTime)
            + side * (across * v.lip.w * (.91 + .14 * hitTime));
        float3 origin = landing + v.up.xyz * .045;
        // Trace back from this contact, using the velocity at impact.
        float3 incoming = (travel + offset - lift) / T + v.up.xyz * (G * T * (.5 - hitTime));
        float vn = v.receiver.w;
        float kick = min(2.7 + tall * 2.4, .78 * vn) * (.30 + .70 * j.x * j.x);
        // Resolve the rebound in the receiver frame. A sloping
        // shelf turns part of the jet downstream instead of skyward.
        float3 bedNormal = cross(v.receiver.xyz, side);
        // Earlier contact on one side implies a rising bank. Turn the
        // splash toward the channel along the local cross-stream slope.
        float slope = lerp(bank.x - 1., bank.y - bank.x, smoothstep(.5, 1.5, u));
        float tilt = sign(across) * 2. * slope * T * vn / max(.1, v.lip.w);
        bedNormal = normalize(bedNormal + side * clamp(tilt, -1., 1.) * smoothstep(0., .4, u));
        float3 launch = kick * (v.receiver.xyz * (0.22 + 0.54 * j.y)
            + bedNormal + cross(bedNormal, v.receiver.xyz) * r.y);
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
        // Scale the fine spray by normal kinetic power per unit width.
        // A fast river hitting a ledge can atomize well before the pool.
        float power = v.flow.y * vn * vn * o.share;
        float plume = smoothstep(2., 24., power);
        float3 center = origin + dt * (launch - v.up.xyz * (0.5 * G * dt));
        // Fine droplets entrain with the surrounding air. Integrate
        // linear drag analytically with a small settling velocity.
        if (mist)
        {
            float response = .15 + .19 * j.y;
            float3 drift = pf.air_velocity.xyz - .23 * v.up.xyz;
            // Air is turned out along the receiver at the stagnation
            // line. Keep the rebound direction on exposed rocks.
            float3 jet = launch * 1.6 + v.up.xyz * (1. + j.x);
            if (first <= 0.)
            {
                float3 outflow = v.receiver.xyz * (.32 + .49 * j.y) + side * r.y;
                jet = lerp(jet, min(vn * .52, 9.) * outflow + v.up.xyz * (.5 + 3. * j.x * j.x), tall);
            }
            center = origin + dt * drift + (jet - drift) * (response * (1. - exp(-dt / response)));
        }
        float3 view = normalize(-center);
        float3 velocity = launch - v.up.xyz * (G * dt);
        float3 transverse = cross(view, velocity);
        float speed = length(transverse);
        float3 axis = !mist && speed > .001 ? transverse / speed
            : normalize(cross(view, abs(dot(view, v.up.xyz)) < 0.99 ? v.up.xyz : side));
        float3 vertical = cross(axis, view);
        float radius = (0.012 + 0.041 * j.x * j.x + 0.025 * age) * min(1.0, v.lip.w);
        if (mist)
            radius = (.16 + .36 * age + .21 * j.y) * min(1., v.lip.w);
        radius *= 1. + (mist ? max(1.9 * tall, .68 * plume) : 1.15 * tall);
        float2 st = float2(corner) * 2.0 - 1.0;
        // Narrow airborne splashes stretch along their flight path.
        float lengthAlong = radius + (mist ? 0. : min(.15, speed * .027));
        o.rel = center + st.x * axis * radius + st.y * vertical * lengthAlong;
        o.pos = mul(pf.view_proj, float4(o.rel, 1.0));
        o.sheet = st;
        o.spray = 0.00001 + smoothstep(0.0, 0.1, age) * (1.0 - smoothstep(0.35, 1.0, age))
            * saturate(0.60 + 1.5 * rib);
        if (!mist)
        {
            // Fade as a parcel re-enters water, including the initial
            // clearance gained by hitting a rock above the surface.
            float separation = dot(center - landing, bedNormal);
            o.spray = max(.00001, o.spray * smoothstep(-radius, radius, separation));
        }
        if (mist)
        {
            float energy = smoothstep(.55, 2.4, vn) * smoothstep(.025, .22, v.flow.y);
            o.spray = -.00001 - (.10 + max(.23 * tall, .14 * plume)) * energy * o.spray;
            o.flow.y = radius;
        }
        o.flow.w = float(a & 65535u);
        return o;
    }
    float2 uv = (float2(cell % 16u, cell / 16u) + float2(corner)) / float2(16.0, 12.0);
    float across = uv.x * 2.0 - 1.0;
    o.share = brink_share(v, across);
    float f = uv.y;
    float down = f * v.up.w - 0.5 * G * T * T * f * (1.0 - f);
    float rib;
    float3 offset = fall_offset(v, side, across, o.share, pf.misc.y - f * T, rib);
    float fold = (4.0 * f * (1.0 - f)) * min(0.36, 0.15 * v.dir.w) * rib;
    float3 rel = v.lip.xyz + v.dir.xyz * (f * v.dir.w + fold) - v.up.xyz * down
        + side * (v.lip.w * across * (0.91 + 0.14 * f) + 0.34 * fold);
    o.rel = rel + f * offset + (1. - f) * crest(v, o.share, rib);
    o.pos = mul(pf.view_proj, float4(o.rel, 1.0));
    o.sheet = float2(f, across);
    return o;
}

// Sky light at the pixel, less what the terrain hides (one_light.slang).
float3 sky_here(int2 px, float3 rel, float3 up)
{
    float3 open = sky_irradiance(up) * pf.sky_ratio.rgb;
    return open * sky_on_level(sky_vis.Load(int3(px, 0)), water_sun(rel), open, true);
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
    if (i.spray == -2.)
    {
        uint w, h;
        depth_tex.GetDimensions(w, h);
        float2 ndc = i.pos.xy / float2(w,h) * float2(2.,-2.) + float2(-1.,1.);
        float4 world = mul(pf.inv_view_proj, float4(ndc,depth,1.));
        float3 rel = world.xyz / max(1e-8, world.w);
        float3 delta = rel - i.rel;
        float z = dot(delta, i.up.xyz);
        float3 grad = cross(ddx(rel), ddy(rel));
        float2 lateral = float2(dot(delta, cross(i.up.xyz, i.dir.xyz)), dot(delta, i.dir.xyz));
        float fp = max(fwidth(lateral.x), .19 * fwidth(z));
        float height = i.up.w;
        float u = saturate(z / height);
        float bend = lateral.y + u * i.dir.w;
        float radius = i.sheet.x;
        float wall = smoothstep(3., 5., height) * smoothstep(.4, 2., z)
            * (1. - smoothstep(.96, 1., u)) * (1. - smoothstep(.38, 1., (bend * bend + lateral.x * lateral.x) / (radius * radius)));
        if (depth <= 0. || z < -.75 || abs(lateral.x) >= radius
            || (wall <= 0. && (z >= 3.8 || dot(delta,delta) >= radius * radius))) discard;
        float2 rock = lateral + float2(0., .8 * z);
        float3 band = gnoise(rock * 1.7, uint(i.flow.w));
        float bank = smoothstep(.95, 1.16, abs(rock.x) / i.width);
        float radial = length(delta) / i.sheet.x;
        float wet = (1. - smoothstep(.54, 1., radial + .22 * band.x))
            * smoothstep(-.75 * bank, .09, z) * (1. - smoothstep(.65, 3.8, z));
        wet *= 1. - smoothstep(.86, 1., radial);
        if (wall > 0.)
        {
            // Gravity streaks above the pool. The coarser damp zone
            // survives after individual runnels become subpixel.
            uint seed = uint(i.flow.w);
            float2 p = float2(lateral.x, z);
            float stain = gnoise(p * float2(.67, .125), seed + 43u).x * (1. - smoothstep(.32, 1.2, fp));
            float runnel = gnoise(p * float2(3.7, .29), seed + 47u).x
                * (1. - smoothstep(.06, .23, fp));
            float extent = abs(lateral.x) / radius;
            float fringe = extent + .32 * stain + .23 * runnel;
            wall *= (1. - smoothstep(.39, .89, fringe)) * (1. - smoothstep(.8, 1., extent));
            wet = max(wet, wall * saturate(.92 + .46 * stain + .88 * runnel));
        }
        wet *= i.sheet.y * i.flow.z;
        float grazing = 1. - saturate(abs(dot(grad, normalize(rel))) / max(1e-9, length(grad)));
        float spec = (.006 + .032 * pow(grazing, 4.)) * saturate(.75 + .48 * band.x);
        float3 sky = sky_here(px, i.rel, i.up.xyz);
        return float4(sky * (spec * wet * pf.cam.w / 3.14159265), .57 * wet);
    }
    if (i.pos.z <= depth)
        discard;
    float3 up = i.up.xyz;
    // The opaque visibility sample belongs to the cliff behind us.
    // Only use that shadow while the water is close to its receiver.
    float gap = length(i.rel) * (i.pos.z / max(depth, 1e-9) - 1.);
    // Rough receivers can sit metres below a cliff-scale jet.
    float reach = clamp(1.5 * i.up.w, .65, 12.);
    float contact = 1. - smoothstep(.2 * reach, reach, gap);
    // A sun behind the brink cannot light the underside of the
    // trajectory. Smooth the grazing transition over the fan.
    float3 face = normalize(i.dir.xyz * i.up.w + up * i.dir.w);
    float exposed = smoothstep(-.16, .23, dot(face, pf.sun.xyz));
    float local = saturate(sun_vis.Load(int3(px, 0)));
    // Reduce projection of tiny terrain shadows onto detached water.
    // Mix a second footprint only on the sheet, never on contact foam.
    float spread = smoothstep(.04, .65, gap) * smoothstep(2., 6., i.up.w);
    if (i.spray == 0. && pf.sun.w > .5 && contact * spread > 0.)
    {
        uint w, h;
        depth_tex.GetDimensions(w, h);
        int r = clamp(int(.5 + .014 * h), 1, 16);
        int2 offsets[4] = { int2(r,0), int2(-r,0), int2(0,r), int2(0,-r) };
        float sum = local;
        [unroll] for (int n = 0; n < 4; ++n)
        {
            int2 q = clamp(px + offsets[n], int2(0), int2(w,h) - 1);
            float d = depth_tex.Load(int3(q, 0));
            sum += d > 0. && d < i.pos.z ? saturate(sun_vis.Load(int3(q, 0))) : local;
        }
        local = lerp(local, sum * .2, spread);
    }
    // Free of the cliff only the cloud and the terrain still shade it (sky_vis.y).
    float vis = pf.sun.w > .5 ? lerp(exposed * sky_vis.Load(int3(px, 0)).y, local, contact) : 1.;
    if (i.spray != 0.0)
    {
        float r2 = dot(i.sheet, i.sheet);
        if (r2 >= 1.4 || abs(i.spray) < .0001) discard;
        float fluff = gnoise(i.sheet * 3.7, uint(i.flow.w)).x;
        float weight = i.flow.z * i.spray * saturate(0.56 - 0.66 * r2 + 0.45 * fluff);
        if (i.spray < 0.)
        {
            // Soft intersection with the receiving rocks in reverse Z.
            float cloud = saturate(.91 - r2 + .61 * fluff);
            cloud *= saturate(.86 + .58 * gnoise(i.sheet * 8.2, uint(i.flow.w) + 1u).x);
            weight = -i.flow.z * i.spray * cloud * cloud * smoothstep(0., i.flow.y, gap);
        }
        weight *= min(1.4, i.share);
        if (weight < .0001) discard;
        float3 light = sky_here(px, i.rel, up) + water_sun(i.rel) * (vis * saturate(dot(up, pf.sun.xyz)));
        float3 rad = float3(0.43, 0.48, 0.50) * light / 3.14159265;
        return float4(rad * pf.cam.w * weight, weight);
    }
    float3 side = cross(up, i.dir.xyz);
    float vx = i.dir.w / T;
    float vz = i.up.w / T + G * (tau - 0.5 * T);
    float speed = length(float2(vx, vz));
    // A narrowing water core q/U, rim entrainment and eventual breakup.
    // Coefficients are visual proxies, not a calibrated spray model.
    float core = i.flow.y * i.share / speed;
    float dispersed = 1.0 - exp(-tau * 0.14 / max(core, 0.012));
    float impact = smoothstep(0.73, 1.0, f);
    uint key = uint(i.flow.w);
    float3 lip = gnoise(float2(0.43, y / 0.37), key);
    float3 burst = gnoise(float2(t * 4.0, y / 0.25), key + 19u, 8191);
    y += 0.074 * burst.x + 0.058 * lip.x;
    float strands = 1. - smoothstep(.024, .065, footprint);
    float3 thread = strands * gnoise(float2(t * 16.0, y / 0.082), key + 27u, 32767);
    float fine = 1.0 - smoothstep(0.006, 0.018, footprint);
    float3 beads = fine * gnoise(float2(t * 64.0, (y + 0.035 * thread.x) / 0.026), key + 37u, 131071);
    // Longer falls mix across streamlines. Break the initially
    // coherent lip pattern into groups of packets with age.
    float mixing = smoothstep(.08, .95, tau);
    float packet = gnoise(float2(t * 8. + .35 * burst.x, y / .53 + .20 * thread.x), key + 71u, 16383).x;
    float material = 0.55 + 1.05 * lip.x + 0.60 * burst.x + 0.75 * thread.x + 0.74 * beads.x;
    material += mixing * (.79 * packet - .89 * lip.x + .36 * burst.x);
    float edge = 1.0 - smoothstep(0.52, 1.0, abs(i.sheet.y) + 0.22 * burst.x);
    // Fade over the last splash depth. A fixed share of flight time
    // can dissolve several metres of water before a tall jet lands.
    float distanceLeft = (1. - f) * (i.up.w + .5 * G * T * T * f);
    float toe = min(.42, .12 * i.up.w);
    // A dispersed packet has a finite arrival interval. Break the
    // water into spray over its last few hundredths of a second.
    float arrival = min(.52, .045 * speed) * dispersed * mixing;
    toe += arrival * saturate(.65 + packet + .4 * thread.x);
    float alpha = i.flow.z * edge * smoothstep(0.0, 0.16 - .13 * smoothstep(2.,8.,i.up.w), f)
        * smoothstep(0., toe, distanceLeft - .3 * toe * lip.x);
    float breakup = dispersed * smoothstep(0.12, 0.85, f);
    alpha *= smoothstep(-0.02, 0.7, material + 0.16 * impact
        + breakup * (0.54 * burst.x + 0.46 * thread.x - 0.13));
    // Low discharge exposes gaps between strands as the core thins.
    float optical = 1. - exp(-core / .007);
    alpha *= lerp(1., optical, dispersed);
    if (pf.misc.z == 3.0)
        return float4(float3(0.9, 0.08, 0.35) * 1e3 * pf.cam.w * alpha, alpha);
    // Unresolved fine droplets fill some of the gaps between broken
    // strands as the sheet aerates. Retain the edge and dry rock gaps.
    float veil = smoothstep(3., 10., i.up.w) * mixing * dispersed;
    float haze = veil * edge * i.flow.z * saturate(.36 + .24 * packet + .12 * burst.x)
        * (1. - smoothstep(.86, 1., f));
    alpha = (alpha * (1. - .18 * mixing) * (1. - haze) + haze) * smoothstep(.01, .64, i.share);
    // The front of a broken jet clears an inclined bank before
    // its trailing spray. Lose coverage over the turbulent thickness.
    float thickness = min(.42, core + .16 * tau * dispersed);
    float shore = smoothstep(0., thickness * (1. + .45 * packet), gap);
    alpha *= lerp(1., shore, mixing);
    material += .23 * (i.share - 1.);
    float3 base = (up * vx + i.dir.xyz * vz) / speed;
    float3 along = (i.dir.xyz * vx - up * vz) / speed;
    float3 m = normalize(base - side * (0.46 * thread.z + 0.33 * beads.z + 0.18 * lip.z)
        - along * (0.27 * burst.y + 0.35 * beads.y));
    float3 sun = water_sun(i.rel) * vis;
    float3 sky = sky_here(px, i.rel, up);
    float aer = saturate(0.24 + 0.61 * dispersed + 0.36 * impact + 0.24 * material);
    float3 diffuse = sky * (0.58 + 0.32 * dot(up, m))
        + sun * (0.20 * saturate(dot(up, pf.sun.xyz)) + 0.72 * saturate(dot(m, pf.sun.xyz)));
    float3 rad = float3(0.44, 0.48, 0.5) * (aer / 3.14159265) * diffuse;
    return float4(rad * alpha * pf.cam.w, alpha);
}
