#include "particles.slang"
// A distance-integrated scattering veil plus explicitly resolved crystals.
// Render after opaque TAA so its stationary history cannot trail moving snow.
struct Flurry
{
    float4x4 vp;
    float4 east, north, up; // w carries east wind, north wind and seconds
    float4 screen; // resolution, near plane and focal length in pixels
    float4 habit; // diameter mm, terminal speed, flutter m, extinction per metre
    float4 light; // pre-exposed scatter and density
    float4 origin[3]; // ECEF metres modulo side, then side
    float4 band[3];
    float4 amplitude;
    float4 transport;
    float4 sun, direct; // sun.w is precipitation depth in metres
    float4 bed[2];
    float4 shower[3];
    float4 particle_sources[65];
    float4 source[1000];
};
[[vk::binding(0,0)]] ConstantBuffer<Flurry> sf;
[[vk::binding(1,0)]] Texture2D<float> snow_depth_test;
[[vk::binding(2,0)]] Texture2D<float4> launch_surface;

struct Falling
{
    float4 pos : SV_Position;
    float2 uv : TEXCOORD0;
    nointerpolation float4 profile : TEXCOORD1;
    nointerpolation float scatter : TEXCOORD2;
    nointerpolation float2 dry : TEXCOORD3; // mineral tint and projected litter width
};

uint flake_key(uint n)
{
    n ^= n >> 16;
    n *= 0x7feb352du;
    n ^= n >> 15;
    n *= 0x846ca68bu;
    return n ^ (n >> 16);
}
float flake_sample(uint n) { return float(flake_key(n) >> 8) / 16777216.0; }

[shader("vertex")]
Falling vs_snowfall(uint vertex : SV_VulkanVertexID, uint instance : SV_VulkanInstanceID)
{
    Falling o;
    o.uv = float2(vertex & 1u, vertex >> 1u) * 2.0 - 1.0;
    o.pos = float4(0,0,0,1);
    o.profile = 0.0;
    o.scatter = 0.;
    o.dry = 0.;
    if(instance == 0u) {
        if (sf.habit.w > 0.) o.pos.xy = o.uv;
        return o;
    }

    if (instance >= uint(sf.transport.x))
    {
        uint index = instance - uint(sf.transport.x);
        bool individual = index >= uint(sf.transport.z);
        if (individual) index -= uint(sf.transport.z);
        uint lanes = individual ? uint(sf.transport.w) : 24u;
        uint slot = index / lanes;
        if (individual) slot = uint(sf.particle_sources[slot >> 2u][slot & 3u]);
        uint j = slot * 2u;
        float4 src = sf.source[j];
        float4 data = sf.source[j+1u];
        uint id = flake_key(uint(data.y) ^ ((index % lanes) * 31337u));
        float3 wind = sf.east.xyz*sf.east.w + sf.north.xyz*sf.north.w;
        float speed = length(wind);
        float3 side = normalize(cross(sf.up.xyz,wind));
        float span = src.w;
        float time = sf.up.w;
        float phase = 6.2831853*flake_sample(id);
        bool canopy = data.w > .5;
        bool dry = data.w < 0.;
        if (dry) o.dry.x = .45 + .55 * flake_sample(id + 19u);
        float nearWeight = 1.-smoothstep(6.,21.,length(src.xyz));
        if (individual)
        {
            if (nearWeight <= 0. || speed < .001) return o;
            float3 forward = wind/speed;
            // A sparse subset represents tumbling pieces of dry litter.
            // Their path is slower and shorter than suspended fines.
            bool litter = dry && (id & 127u) == 1u;
            bool suspended = canopy || (id & 3u) == 0u;
            float drag = (suspended ? .66 : .33) + .24*flake_sample(id+4u);
            float run = (suspended ? 3.2 : 1.15) * (.68+.65*flake_sample(id+6u));
            if (litter) drag *= .58;
            float clock = sf.transport.y*(drag/run) + flake_sample(id+7u);
            // The cycle wraps at zero coverage. Vary release positions
            // and arc heights so a lane cannot retrace the same hop.
            uint birth = flake_key(id ^ flake_key(asuint(int(floor(clock)))));
            float3 start = src.xyz + span*(side*(flake_sample(birth+1u)-.5)
                          + forward*(flake_sample(birth+2u)-.5));
            float slope = canopy ? 0. : clamp(data.z,-.18,.18);
            if (dry) start += sf.up.xyz * ((data.w + 1.) * dot(start-src.xyz,side));
            start += sf.up.xyz*(.004 + slope*dot(start-src.xyz,forward));
            float entrainment = 1.;
            if (!canopy && sf.bed[0].w > 0. && dot(start,start) < 36.)
            {
                float2 st = float2(dot(sf.bed[0],float4(start,1.)),dot(sf.bed[1],float4(start,1.)));
                float4 local = launch_surface.Load(int3(st*512.,0));
                local.w = fmod(local.w,2.);
                local *= 1.-smoothstep(4.,6.,length(start));
                start += sf.up.xyz * local.x;
                // Loose scoured snow lifts more easily than the packed
                // tread or the sheltered base of a grass tuft.
                entrainment = (1.-.90*local.y)*(1.-.75*local.w)*clamp(1.-local.z*23.,.5,1.6);
            }
            float rise = suspended ? .09+.51*flake_sample(birth+5u) : .008+.128*pow(flake_sample(birth+5u),2.);
            if (litter) rise = .035 + .34 * flake_sample(birth+5u);
            float fall = canopy ? span*2.8 : 0.;
            ParticleFlight grain = particle_flight(start,forward,side,sf.up.xyz,
                frac(clock),speed,run,drag,rise,fall,slope,suspended ? .23 : .054,phase);
            // Advected pressure modes sampled along the trajectory.
            // Extra harmonics break the front into streamers which roll
            // across multiple emitters without a screen-space texture.
            float gust = 0.;
            [unroll] for (uint m=0u; m<3u; ++m)
            {
                float angle = dot(sf.band[m].xyz,grain.position)+sf.band[m].w;
                gust += sf.amplitude[m]*((.49-.12*m)*cos(angle)+.15*cos(3.*angle));
            }
            float pulse = smoothstep(-.32,.72,gust+.09*sin(phase));
            float4 c = mul(sf.vp,float4(grain.position,1.));
            if (c.w <= .04 || any(abs(c.xy) > 1.08*c.w)) return o;
            float a = time * (6.2831853 / 4096.) * 431.;
            float shutterSpeed = 1. + .31*sin(a) + .115*sin(3.*a);
            float4 rate = mul(sf.vp,float4(grain.velocity * shutterSpeed,0.));
            float4 trail = particle_extent(c, rate, sf.screen.xy, .0012);
            float radius = (.00014+.00056*flake_sample(birth+8u))*sf.screen.w/c.w;
            if (litter)
            {
                // Project the rotating fragment, keeping its physical size
                // independent of shutter velocity and distance.
                o.dry.y = .12 + .48 * abs(cos(phase + 14. * frac(clock)));
                radius = (.003 + .007 * flake_sample(birth+8u))*sf.screen.w/c.w;
            }
            float support = clamp(sqrt(1.65 + radius*radius),1.28,litter ? 15. : 3.5);
            float2 offset = trail.xy*o.uv.x*(support+trail.z) + float2(-trail.y,trail.x)*o.uv.y*support;
            o.pos = c;
            o.pos.xy += offset*(2.*c.w/sf.screen.xy);
            float mu = clamp(dot(normalize(grain.position),sf.sun.xyz),-1.,1.);
            float g = suspended ? .68 : .79;
            float den = 1.+g*g-2.*g*mu;
            o.scatter = .67*((1.-g*g)*rsqrt(den)/den-1.);
            float energy = min(1., (radius*radius + .095)/(support*(support+trail.w)));
            float opacity = entrainment*data.x*grain.weight*nearWeight*(.10+2.55*pulse*pulse);
            if (dry) opacity *= litter ? 1.65 : (suspended ? .84 : .18);
            opacity *= smoothstep(.04,.24,c.w);
            o.profile = float4(-c.w,1.-exp(-energy*opacity*1.65),-1.-trail.z,support);
            return o;
        }
        // Existing aggregate plumes take over beyond the inspection range.
        float aggregate = span < 9. || canopy ? 1.-nearWeight : 1.;
        if (aggregate <= 0.) return o;
        bool grain = !canopy && span < 9. && (id & 3u) != 0u;
        // Different drag and residence times keep the two populations
        // from sliding together. Phase comes from integrated wind travel.
        float drag = (grain ? .54 : .84) + .13*flake_sample(id+3u);
        float age = frac(sf.transport.y*drag/(2.4*span) + flake_sample(id+1u));
        float envelope = 4.*age*(1.-age);
        float upslope = smoothstep(.03,.4,data.z);
        float along = age*span*2.4;
        float3 parcel = src.xyz + wind/speed*along + side*span*(flake_sample(id+2u)-.5);
        // Use the same advected ECEF modes as the suspended veil. Sample
        // at the moving parcel so adjacent sources share a gust front.
        float gust = 0.;
        for (uint m=0u; m<3u; ++m)
            gust += sf.amplitude[m]*(.54-.14*m)*cos(dot(sf.band[m].xyz,parcel)+sf.band[m].w);
        float pulse = smoothstep(-.55,.72,gust+.11*sin(phase+age*6.28));
        float mixHeight = canopy ? span : min(span, 3.4 + 17.0*upslope);
        float hop = frac(age*max(1.,floor(span*1.8)));
        float height = grain ? .012 + .115*4.*hop*(1.-hop)
                             : (.025 + (.19+.26*upslope)*envelope)*mixHeight;
        float climb = canopy ? -.65*span*age*age : clamp(data.z,-.12,.5)*along;
        if (dry) climb += (data.w + 1.) * dot(parcel-src.xyz,side);
        float3 p = parcel + sf.up.xyz * (height*(.46+.73*pulse) + climb)
                 + side*min(span,4.)*envelope*(.064*gust+.035*sin(phase+age*6.28));
        float4 c = mul(sf.vp,float4(p,1.));
        if (c.w < .2) return o;
        float4 dir = mul(sf.vp,float4(wind/speed,0.));
        float2 axis = normalize((dir.xy - c.xy*dir.w/c.w)*sf.screen.xy + 1e-5);
        float width = grain ? max(.003*span, 1.1*c.w/sf.screen.w)
                            : min(span, mixHeight + .016*c.w)*(.032+.088*age);
        float viewFade = smoothstep(3.0, 10.0, c.w / width);
        // A distant source can advect a broad plume past the eye.
        viewFade *= smoothstep(5.,16.,length(p));
        float projected = saturate(length(dir.xy - c.xy*dir.w/c.w));
        float stretch = 1. + projected*(grain ? min(5.,speed*drag/(180.*width))
                                            : (1.4+2.6*pulse)*saturate(speed/10.));
        float2 offset = axis*o.uv.x*width*stretch + float2(-axis.y,axis.x)*o.uv.y*width;
        o.pos = c;
        o.pos.xy += offset * (2.*sf.screen.w/sf.screen.xy);
        float optical = grain ? .70 : (span < 9. ? .34 : .10) * (1.+2.3*upslope);
        float depth = aggregate*viewFade*data.x*envelope*optical*(.13+1.65*pulse*pulse);
        if (dry) depth *= grain ? .17 : .64;
        // Redistribute only the direct beam into a forward lobe.
        // Integrated HG mean is one. Preserve the diffuse sky fill.
        float mu = clamp(dot(normalize(p),sf.sun.xyz),-1.,1.);
        float g = grain ? .78 : .62;
        float den = 1. + g*g - 2.*g*mu;
        float hg = (1.-g*g) * rsqrt(den) / den;
        o.scatter = (grain ? .72 : .24) * (hg - 1.);
        o.profile = float4(-c.w,1.-exp(-depth),phase,width);
        return o;
    }

    // Equal random prefixes for every intensity. Each tier samples a
    // different shell with an overlap to avoid a wall of disappearing flakes.
    uint seed = flake_key(instance ^ 0x3cb27d4bu);
    uint tier = min(instance & 3u,2u);
    float4 tile = sf.origin[tier];
    float t = sf.up.w;
    float age = t * .125 + flake_sample(seed);
    float life = frac(age) - .5;
    uint id = flake_key(seed + (uint(floor(age)) & 511u));
    float3 p = float3(flake_sample(id),flake_sample(id+1u),flake_sample(id+2u)) * tile.w - tile.xyz;
    float scale = .46 + 1.38 * pow(flake_sample(id+3u),2.3);
    float phase = flake_sample(id+4u) * 6.2831853;
    float angle = t * (6.2831853 / 4096.0) * 431.0;
    float2 air = float2(sf.east.w,sf.north.w);
    float2 gust = air * (.31*sin(angle) + .115*sin(3.0*angle)) + float2(-air.y,air.x)*.14*cos(angle);
    // Integrate the gust analytically. Scaling wind by absolute time
    // would make a change in speed teleport the whole field.
    float2 drift = air * (life*8.0 - .31*cos(angle)/.66116 - .115*cos(3.0*angle)/1.98348)
                 + float2(-air.y,air.x)*(.14/.66116)*sin(angle);
    float fall = sf.habit.y * (.58 + .43*sqrt(scale));
    // Small drops fall more slowly. Vary both length and angle under wind.
    float terminal = 9.65 - 10.3 * exp(-.6 * sf.habit.x * scale);
    fall = lerp(fall, max(1.0,terminal), sf.amplitude.w);
    float omega = 4.0 + 3.3 * flake_sample(id+5u);
    float turn = phase + life*8.0*omega;
    float3 flutter = float3(sin(turn),cos(.74*turn),.31*cos(turn)) * sf.habit.z;
    float3 move = float3(drift,-fall*life*8.0)+flutter;
    p += sf.east.xyz*move.x + sf.north.xyz*move.y + sf.up.xyz*move.z;
    p -= tile.w * floor(p/tile.w + .5);
    float range = length(p);
    float clipNear = tier==0u ? smoothstep(.14,.48,range) : smoothstep(.122,.166,range/tile.w);
    float weight = clipNear * (1.0-smoothstep(.366,.5,range/tile.w)) * (1.0-smoothstep(.36,.5,abs(life)));
    float4 c = mul(sf.vp,float4(p,1));
    if(weight<=0.0 || c.w<=.01 || any(abs(c.xy)>1.28*c.w)) return o;

    // Integrate a short shutter in projected pixels, including the
    // lateral sweep of the tumbling aggregate. Normalize covered area.
    float3 rate = float3(air+gust,-fall)+float3(cos(turn),-.74*sin(.74*turn),-.31*sin(turn))*(sf.habit.z*omega);
    float3 v = sf.east.xyz*rate.x + sf.north.xyz*rate.y + sf.up.xyz*rate.z;
    float4 dc = mul(sf.vp,float4(v,0));
    float2 streak = (dc.xy-c.xy*(dc.w/c.w)) * (.5*sf.screen.xy/c.w) / lerp(190.0,90.0,sf.amplitude.w);
    float blur = length(streak);
    float2 axis = blur>.001 ? streak/blur : float2(1,0);
    float radius = .0005*sf.habit.x*scale*sf.screen.w/c.w;
    float minor = sqrt(.55 + radius*radius + 1.5/(c.w*c.w));
    float major = minor + min(blur*.5,18.0);
    float energy = radius*radius / (minor * major);
    float compensate = tier==0u ? 1.0 : (tier==1u ? 7.0 : 32.0);
    // A resolved fine speck represents many unresolved grains. Scale
    // the extinction contribution of compact particles at fixed flux.
    compensate *= lerp(3.4,1.0,smoothstep(1.5,4.7,sf.habit.x));
    float opacity = saturate(energy*compensate*1.7)*weight*sf.light.w;
    // Water transmits most of the background, with a narrow sky highlight.
    opacity = lerp(opacity, min(.36, opacity * (2.0 - 1.4 * smoothstep(6.,23.,range))), sf.amplitude.w);
    float2 offset = axis*(major*o.uv.x) + float2(-axis.y,axis.x)*(minor*o.uv.y);
    o.pos = c;
    o.pos.xy += offset*(2.0*c.w/sf.screen.xy);
    o.profile = float4(c.w,opacity,.59+.37*abs(cos(turn)),min(1.0,radius*.34));
    return o;
}

[shader("fragment")]
float4 fs_snowfall(Falling i) : SV_Target0
{
    float d = snow_depth_test.Load(int3(int2(i.pos.xy),0));
    float dist = sf.screen.z/max(d,1e-10);
    if(i.profile.x==0.0)
    {
        float2 xy = i.uv * (.5*sf.screen.xy/sf.screen.w);
        float path = min(10000.0,dist*sqrt(1.0+dot(xy,xy)));
        float3 ray = normalize(sf.vp[3].xyz + xy.x * normalize(sf.vp[0].xyz) + xy.y * normalize(sf.vp[1].xyz));
        path = min(path, sf.sun.w / max(.01, dot(ray, sf.up.xyz)));
        float density = 1.0;
        float gust = smoothstep(1.8,10.0,length(float2(sf.east.w,sf.north.w)));
        if (gust > 0.0)
        {
            // Analytic path average of the wind-advected field. Each
            // harmonic falls toward its mean over long view distances.
            [unroll] for (int m=0;m<3;++m)
            {
                float4 wave = sf.band[m];
                float halfPhase = .5 * path * dot(ray,wave.xyz);
                float sinc = abs(halfPhase)<.001 ? 1.0 : sin(halfPhase)/halfPhase;
                density += gust * sf.amplitude[m] * (.37 - .075*m) * cos(wave.w + halfPhase) * sinc;
            }
        }
        if (sf.amplitude.w > 0.0)
        {
            // Integrate three squared cosine lobes analytically. Nearby drops
            // follow the local forcing, distant sightlines cross gaps in rain.
            float cover = 0.;
            [unroll] for (int m=0;m<3;++m)
            {
                float4 wave = sf.shower[m];
                float a = .5 * path * dot(ray,wave.xyz);
                float s = abs(a)<.001 ? 1.0 : sin(a)/a;
                float c = cos(wave.w + a);
                cover += (.375 + .5*s*c + .125*s*cos(a)*(2.*c*c-1.)) / 3.;
            }
            density *= lerp(1., .12 + .88*cover, sf.amplitude.w * smoothstep(0.,1800.,path));
        }
        // The storm volume already integrates distant shafts. Taper
        // local extinction with distance to avoid a second valley-wide fog.
        float localPath = path / (1. + sf.direct.w * path / 1200.);
        float mist = 1.0-exp(-localPath*sf.habit.w*density);
        // Low sunlight is filtered by the precipitation before reaching
        // the scatterers. Diffuse skylight still illuminates the column.
        float beam = exp(-.5 * sf.sun.w * sf.habit.w / max(.05, dot(sf.up.xyz, sf.sun.xyz)));
        float3 ambient = max(0., sf.light.rgb - sf.direct.rgb);
        float phase = .6 + 1.2 * pow(saturate(dot(ray, sf.sun.xyz)), 4.);
        return float4((ambient + sf.direct.rgb * beam * phase) * .32, mist);
    }
    if (i.profile.x < 0.)
    {
        float3 tint = 1.;
        if (i.dry.x > 0.)
            tint = lerp(float3(.24,.14,.078),float3(.61,.47,.31),i.dry.x);
        if (i.profile.z < 0.)
        {
            float dz = max(.001,-i.profile.x/sf.screen.w);
            float visible = smoothstep(-dz,dz,dist+i.profile.x);
            float2 q = i.uv;
            if (i.dry.y > 0.)
            {
                float width = max(i.dry.y, .85 / i.profile.w);
                q.y = (q.y + .16 * (q.x*q.x - .5)) / width;
                tint *= (.38 + .46 * i.dry.y) * saturate(1. - .22 * abs(q.y));
                visible *= i.dry.y / width;
            }
            float alpha = visible*i.profile.y*particle_kernel(q,-i.profile.z-1.,i.profile.w);
            return float4(tint * (sf.light.rgb + i.scatter*sf.direct.rgb),alpha);
        }
        float edge = smoothstep(-.6, .6, (dist+i.profile.x)/i.profile.w);
        float eddy = sin(7.*i.uv.x+i.profile.z)*sin(5.*i.uv.y+sf.up.w);
        // Keep crosswind filaments below the pixel Nyquist frequency.
        float v = i.uv.y + .09 * eddy;
        float fine = 1.0 - smoothstep(.05, .24, fwidth(v));
        eddy += fine * .76 * sin(13.*v + 2.4*i.uv.x - i.profile.z);
        float2 q = float2(i.uv.x, v + .055*fine*eddy);
        float rim = saturate(1.-dot(q,q));
        float alpha = edge*i.profile.y*rim*rim*(1.+.43*eddy);
        return float4(tint * (sf.light.rgb + i.scatter*sf.direct.rgb)*(.64+.08*eddy),alpha);
    }
    if(i.profile.x>=dist) discard;
    float contact = lerp(1.0, smoothstep(0.0,.085,dist-i.profile.x), sf.amplitude.w);
    float2 p=i.uv;
    float radius=dot(p,p);
    float feather = (1.0-sf.amplitude.w) * .09 * i.profile.w * sin(6.0*atan2(p.y,p.x)+i.profile.z*8.0);
    float mask = 1.0-smoothstep(.03,1.0+feather,radius);
    // A falling drop integrates along the shutter direction, with a
    // narrow cross section and smoothly tapered ends.
    float streak = exp(-4.0*p.y*p.y)*(1.0-smoothstep(.52,1.0,abs(p.x)));
    mask = lerp(mask,streak,sf.amplitude.w);
    float gain = lerp(i.profile.z + .15*mask, .26 + .48*i.profile.z, sf.amplitude.w);
    return float4(sf.light.rgb*gain,mask*i.profile.y*contact);
}
