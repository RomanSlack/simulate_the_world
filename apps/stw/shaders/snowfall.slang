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
    float4 source[1000];
};
[[vk::binding(0,0)]] ConstantBuffer<Flurry> sf;
[[vk::binding(1,0)]] Texture2D<float> snow_depth_test;

struct Falling
{
    float4 pos : SV_Position;
    float2 uv : TEXCOORD0;
    nointerpolation float4 profile : TEXCOORD1;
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
    if(instance == 0u) {
        o.pos.xy = o.uv;
        return o;
    }

    if (instance >= uint(sf.transport.x))
    {
        uint index = instance - uint(sf.transport.x);
        uint j = (index / 24u) * 2u;
        float4 src = sf.source[j];
        float4 data = sf.source[j+1u];
        uint id = flake_key(uint(data.y) ^ ((index % 24u) * 31337u));
        float3 wind = sf.east.xyz*sf.east.w + sf.north.xyz*sf.north.w;
        float speed = length(wind);
        float3 side = normalize(cross(sf.up.xyz,wind));
        float span = src.w;
        float time = sf.up.w;
        float phase = 6.2831853*flake_sample(id);
        float age = frac(sf.transport.y/(2.7*span) + flake_sample(id+1u));
        float envelope = sin(3.14159*age);
        float gust = .64+.36*sin(2.2*time+phase);
        float upslope = smoothstep(.03,.4,data.z);
        float pulse = smoothstep(-.8,.7,sin(3.1*time+6.2831853*flake_sample(uint(data.y))));
        // Detached canopy tufts descend. Near the ground, saltating grains
        // follow shallower trajectories than the diffuse suspended plume.
        bool grain = span < 9. && (id & 3u) != 0u;
        // A wide source samples more ground, not a taller column of air.
        // Keep saltation close to the snow. Only exposed slopes loft spindrift.
        float mixHeight = data.w > .5 ? span : min(span, 3.4 + 17.0*upslope);
        float height = grain ? (.018 + .095*envelope)*min(span,1.65)
                             : (.04 + (.23+.26*upslope)*envelope)*mixHeight;
        float climb = data.w > .5 ? -.65*age*age : max(-.05,data.z)*age;
        float3 p = src.xyz + wind/speed * (age*span*2.4)
                 + sf.up.xyz * (height*gust + span*climb)
                 + side*span*(flake_sample(id+2u)-.5+.18*sin(phase+age*6.28));
        float4 c = mul(sf.vp,float4(p,1.));
        if (c.w < .2) return o;
        float4 dir = mul(sf.vp,float4(wind/speed,0.));
        float2 axis = normalize((dir.xy - c.xy*dir.w/c.w)*sf.screen.xy + 1e-5);
        float width = grain ? max(.003*span, 1.1*c.w/sf.screen.w)
                            : min(span, mixHeight + .016*c.w)*(.032+.088*age);
        float viewFade = smoothstep(3.0, 10.0, c.w / width);
        float stretch = lerp(1.0, 3.2, saturate(length(dir.xy - c.xy*dir.w/c.w)));
        float2 offset = axis*o.uv.x*width*stretch + float2(-axis.y,axis.x)*o.uv.y*width;
        o.pos = c;
        o.pos.xy += offset * (2.*sf.screen.w/sf.screen.xy);
        float optical = grain ? .70 : (span < 9. ? .34 : .10) * (1.+2.3*upslope);
        float depth = viewFade*data.x*envelope*gust*optical*(.36+1.6*pulse);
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
        float density = 1.0;
        float gust = smoothstep(1.8,10.0,length(float2(sf.east.w,sf.north.w)));
        if (gust > 0.0)
        {
            // Analytic path average of the wind-advected field. Each
            // harmonic falls toward its mean over long view distances.
            float3 ray = normalize(sf.vp[3].xyz + xy.x * normalize(sf.vp[0].xyz) + xy.y * normalize(sf.vp[1].xyz));
            [unroll] for (int m=0;m<3;++m)
            {
                float4 wave = sf.band[m];
                float halfPhase = .5 * path * dot(ray,wave.xyz);
                float sinc = abs(halfPhase)<.001 ? 1.0 : sin(halfPhase)/halfPhase;
                density += gust * sf.amplitude[m] * (.37 - .075*m) * cos(wave.w + halfPhase) * sinc;
            }
        }
        float mist = 1.0-exp(-path*sf.habit.w*density);
        return float4(sf.light.rgb*.32, mist);
    }
    if (i.profile.x < 0.)
    {
        float edge = smoothstep(-.6, .6, (dist+i.profile.x)/i.profile.w);
        float eddy = sin(7.*i.uv.x+i.profile.z)*sin(5.*i.uv.y+sf.up.w);
        // Keep crosswind filaments below the pixel Nyquist frequency.
        float v = i.uv.y + .09 * eddy;
        float fine = 1.0 - smoothstep(.05, .24, fwidth(v));
        eddy += fine * .76 * sin(13.*v + 2.4*i.uv.x - i.profile.z);
        float alpha = edge*i.profile.y*pow(saturate(1.-dot(i.uv,i.uv)),2.)*(1.+.38*eddy);
        return float4(sf.light.rgb*(.64+.08*eddy),alpha);
    }
    if(i.profile.x>=dist) discard;
    float2 p=i.uv;
    float radius=dot(p,p);
    float feather = (1.0-sf.amplitude.w) * .09 * i.profile.w * sin(6.0*atan2(p.y,p.x)+i.profile.z*8.0);
    float mask = 1.0-smoothstep(.03,1.0+feather,radius);
    // A falling drop integrates along the shutter direction, with a
    // narrow cross section and smoothly tapered ends.
    float streak = exp(-4.0*p.y*p.y)*(1.0-smoothstep(.52,1.0,abs(p.x)));
    mask = lerp(mask,streak,sf.amplitude.w);
    return float4(sf.light.rgb*(i.profile.z + .15*mask),mask*i.profile.y);
}
