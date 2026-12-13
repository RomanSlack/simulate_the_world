#include "rain_impacts.slang"
// A wet substrate and a mobile dielectric film are separate. Use the
// existing local illumination and rock normals even under the film.
[[vk::binding(34, 0)]] Texture2D<float4> runoff_map;

float3 surface_runoff(float3 dry, float3 p, float3 n, float foot, float rock, float sun, float exposed, float relief)
{
    float3 local = p + rp.runoff.xyz;
    float3 east = rp.runoff_e.xyz;
    float3 north = rp.runoff_n.xyz;
    float3 up = cross(east, north);
    float2 q = float2(dot(local,east), dot(local,north));
    float2 uv = q * rp.runoff_e.w + .5;
    float edge = min(min(uv.x,uv.y), min(1.0-uv.x,1.0-uv.y));
    float weight = exposed * rp.runoff.w * smoothstep(.01,.12,edge) * (1.0 - smoothstep(.09,.26,foot));
    if (weight < .001) return dry;
    // Two stacked planes share a sampler. Edge fades before the seam.
    uv.y *= .5;
    float4 data = runoff_map.SampleLevel(substrate_sampler, uv, 0);
    float2 fines = runoff_map.SampleLevel(substrate_sampler, uv + float2(0,.5), 0).xy;
    float2 velocity = (data.xy * 255.0 - 128.0) / 32.0;
    float mm = data.z * data.z * 100.0;
    if (mm < .001 && data.w < .001) return dry;
    float3 eye = normalize(-p);
    float t = rp.runoff_n.w;
    float coarse = chip_plane(local * 6.0).w * (1.0 - smoothstep(.045,.10,foot));
    float grain = chip_plane(local * 29.0).w * (1.0 - smoothstep(.008,.025,foot));
    float micro = coarse * .65 + grain * .35;
    float damp = saturate(data.w * (1.0 + micro * .45));
    float3 base = dry * (1.0 - damp * lerp(.53,.38,rock));
    base *= lerp(float3(1.0),float3(1.13,.89,.68), fines.y * (.68+.21*micro));
    // Water first fills roughness valleys. Exposed mineral grains
    // retain their diffuse response until a continuous film forms.
    // A shallow sheet parts around exposed cobbles. Keep residual
    // dampness on their faces and the grid's mass budget unchanged.
    float column_mm = mm;
    float edge_mm = clamp(foot * 220.0, 0.15, 3.0);
    float clearance = mm - max(0.0, relief * 1000.0);
    mm = max(0.0, clearance);
    float fill = mm * (1.0 + micro * .83);
    float film = smoothstep(.045,.90,fill) * lerp(.58,1.0,smoothstep(.45,2.5,fill));
    film *= smoothstep(0.0, edge_mm, clearance);
    if (film < .001) return lerp(dry, base, weight);

    // Local advection with overlapping windows, so changing velocity
    // never stretches a sample over the full duration of the event.
    float u = frac(t * 2.0);
    float b = frac(u + .5);
    float2 p0 = q - velocity * (.5 * (u - .5));
    float2 p1 = q - velocity * (.5 * (b - .5));
    float4 crest = lerp(chip_plane(float3(p1 * 9.0, 13.7 + floor(2.0*t + .5))), chip_plane(float3(p0 * 9.0, 2.3 + floor(2.0*t))), 1.0 - abs(2.0*u-1.0));
    float speed = saturate(length(velocity));
    float keep = 1.0 - smoothstep(.025,.055,foot);
    float deep = smoothstep(.7,6.0,mm);
    float3 ripple = (east * crest.x + north * crest.y) * ((.045 + .10 * deep) * keep * speed);
    if (rp.rain.x > 0.0 && deep > 0.0)
    {
        float2 impact = rain_impacts(q,t,foot,rp.rain.x) * deep;
        ripple += east * impact.x + north * impact.y;
    }
    float3 nf = normalize(lerp(n,up,deep * (.94 - .34 * speed)) + ripple);
    float nv = saturate(dot(nf, eye));
    float nl = saturate(dot(nf, rp.sun.xyz));
    float3 h = normalize(eye + rp.sun.xyz);
    float nh = saturate(dot(nf,h));
    float a = lerp(.21,.058,film) + .052 * speed + .03 * micro + .065 * (1.0 - keep);
    float d = a / max(.0001,1.0 + (a*a - 1.0) * nh*nh);
    float f = .0204 + .9796 * pow(1.0 - nv,5.0);
    float fs = .0204 + .9796 * pow(1.0 - saturate(dot(h,eye)),5.0);
    float vis = .5 / max(.001, nl * sqrt(nv*nv*(1.0-a*a)+a*a) + nv * sqrt(nl*nl*(1.0-a*a)+a*a));
    float3 glint = rp.sun_w.rgb * sun_height_k(p) * sun * min(4.0, nl * fs * d*d * vis);
    float3 sky = slope_sky(nf, up);
    float3 reflected = sky * (.45 + .55 * saturate(dot(reflect(-eye,nf),up)));
    // Fast water running over shallow roughness entrains air along
    // the crests. Fade whitewater to its mean as the packet shrinks.
    float froude = length(velocity) * rsqrt(.00981 * max(mm,1.0));
    float energy = smoothstep(.5,1.6,length(velocity)) * smoothstep(.85,2.4,froude) * deep;
    float packet = smoothstep(.32,.83,crest.w + .22 * coarse);
    float aeration = energy * lerp(.055,packet,keep);
    float3 light = rp.sun_w.rgb * sun_height_k(p) * sun * nl + sky;
    // Area load in g/m² already integrates concentration through
    // the water column. Only the refracted path takes sediment loss.
    float load = 64.0 * fines.x * fines.x * mm / max(column_mm,.001);
    float path = rsqrt(.4375 + .5625*nv*nv) + rsqrt(.4375 + .5625*nl*nl);
    float3 through = exp(-float3(.074,.096,.145) * load * path);
    float3 scatter = light * float3(.088,.054,.026) * (1.0 + .16*micro + .13*crest.w*keep);
    float3 column = lerp(scatter, base, through);
    float3 wet = lerp(lerp(column, reflected, f) + glint, .47 * light, aeration);
    return lerp(dry, lerp(base,wet,film), weight);
}
