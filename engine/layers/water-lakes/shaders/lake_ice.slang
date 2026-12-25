// Explicit freshwater freeze stages. All distances in metres. The shore
// field is fixed, only disconnected fragments and blowing snow can drift.
float ice_field(float2 p, float scale, float fp, uint seed)
{
    return value_noise(p / scale, seed) * (1.0 - smoothstep(.18, .5, fp / scale));
}

// Nearest and second-nearest jittered nuclei give the edges of broken
// plates. Retain the crystal seed across the interior of a plate.
float4 ice_plate(float2 x)
{
    int2 tile = int2(floor(x));
    float d1 = 9.0, d2 = 9.0, tone = 0.0;
    float2 a = 0.0, b = 0.0;
    [unroll] for (int j = -1; j <= 1; ++j)
    [unroll] for (int i = -1; i <= 1; ++i)
    {
        int2 cell = tile + int2(i,j);
        float2 q = float2(cell) + .5 + .43 * float2(lattice_value(cell, 431u), lattice_value(cell, 432u)) - x;
        float d = dot(q,q);
        if (d < d1)
        {
            b = a; d2 = d1;
            a = q; d1 = d; tone = lattice_value(cell,433u);
        }
        else if (d < d2) { b = q; d2 = d; }
    }
    float scale = rsqrt(max(1.e-6,dot(b-a,b-a)));
    return float4((d2-d1)*scale, tone, (b-a)*scale);
}

float4 freeze_lake(LakeGpu lake, float3 q, float3 pos,
                   float3 n, float3 east, float3 north, float3 v, float3 l, float foot,
                   float shore, float depth, float3 sun, float3 sky, float2 size)
{
    float3 state = lake.ice.xyz;
    float2 wind = lake.wind.xy;
    float stage = state.x;
    float speed = length(wind);
    float2 axis = speed > .01 ? wind / speed : float2(1,0);
    float2 p = float2(dot(q,lf.anchor_e.xyz), dot(q,lf.anchor_n.xyz));
    float2 along = float2(dot(p,axis), dot(p,float2(-axis.y,axis.x)));
    float fp = foot * rsqrt(max(.04, v.z));
    float aa = max(.005, fp);
    float bank = ice_field(p, 14.0, fp, 10u);
    float rough = ice_field(p, 2.4, fp, 11u);
    float frost = ice_field(p, .22, fp, 12u);
    float grit = ice_field(p, .047, fp, 13u);
    // Fixed ice expands through the shallow margin first. Thickness is
    // independent of this extent, because snow and mixing alter growth.
    float edge = stage * (4.0 + 55.0 * stage * stage) * (1.0 + .58*bank + .17*rough) - shore;
    edge += .16*frost + .045*grit;
    float solid = max(smoothstep(-aa, aa, edge), smoothstep(.82, 1.0, stage));
    float rim = (1.0 - smoothstep(.01, .13+aa, abs(edge))) * (1.0 - solid * smoothstep(.82,1.0,stage));

    // Wind packs loose fragments. Use a bounded, continuous drift on
    // the engine clock, fading to still ice as the pack locks together.
    float phase = sin(lf.anchor_rel.w * .024543693);
    float drift = phase * .82 * (1.0 - smoothstep(.35,.83,stage));
    float2 adv = p - wind * drift;
    float grains = ice_field(adv,.12,fp,439u);
    float2 distort = float2(ice_field(adv,3.5,fp,441u), ice_field(adv,4.6,fp,442u));
    float4 plate = ice_plate((adv + .24*distort + .032*grains) / 2.2);
    float gap = 1.1 * plate.x;
    float scatter = smoothstep(.45,3.2,speed);
    float loose = smoothstep(.12,.5,stage) * scatter;
    float open = (.22 * (1.0-stage) + .025) * (1.0 + .72*plate.y);
    // Floating freshwater slab, density ratios 917/1000 for ice and
    // 300/1000 for snow. Intersect the top along the eye ray, exposing
    // the near wall in the strip between the raised top and waterline.
    float freeboard = max(.0, .083*state.y - .30*state.z);
    float rise = min(.12, freeboard + state.z);
    float edge_shift = clamp(dot(plate.zw,v.xy)*rise / max(v.z,.08),-.8*open,.8*open);
    float available = loose * smoothstep(.6-1.3*stage,.8-1.3*stage,plate.y+.36*bank);
    float base = smoothstep(open-aa,open+aa,gap);
    float top = smoothstep(open-aa,open+aa,gap-edge_shift);
    float side = available * (1.0-solid) * max(.0,base-top);
    float pan = available * max(base,top);
    // Small broken fragments collect around the larger plates.
    float fragments = ice_field(adv,.31,fp,440u) + .34*grains;
    float chips = loose * smoothstep(.60,.79,fragments) * smoothstep(-.6,.2,bank + .4*plate.y);
    pan = max(pan, chips);
    float cover = lerp(pan,1.0,solid);
    if (cover <= 0.0) return float4(0.0);

    // Bottom transmission through a static sheet has no moving wave
    // offset. The shared optics still account for metre-scale depth.
    UpwellingSample ice_us;
    ice_us.rrs_deep = lake.rrs.xyz;
    ice_us.k = lake.k.xyz;
    float ni = 1.0 / (lake.rrs.w * lake.rrs.w);
    float2 mu = sqrt(1.0 - ni * (1.0 - float2(l.z*l.z,v.z*v.z)));
    float3 rrs = water_upwelling_rrs(ice_us,max(depth,.01),lake.bed.yzw,mu.x,mu.y);
    float crack = (1.0 - smoothstep(.0,.015+aa,gap)) * (.015 / (.015+aa));
    float seam = 1.0 - smoothstep(.0, .055+aa, abs(gap-open-edge_shift));
    // A consolidated sheet has clear areas and local bands of
    // refrozen fragments. Keep free drift out of the attached sheet.
    float lock = smoothstep(.77,.84,stage);
    float remains = lerp(1.0,lock*.38*smoothstep(.0,.65,rough + bank),solid);
    float white = saturate(.12 + .17*rough + .23*bank + .55*rim
                         + (.13*plate.y*scatter + (.55 + .69*seam + .18*grains)*pan + 1.3*crack)*remains);
    float cloudy = saturate(white + .09*frost + .065*grit);

    // Under-ice upwelling loses light on the inward and outward paths.
    // Scattered light from inclusions fills in the lost transmission.
    float optical = lerp(1.0,5.0,cloudy) * state.y;
    float path = rsqrt(.417 + .583*l.z*l.z) + rsqrt(.417 + .583*v.z*v.z);
    float tau = exp(-optical*path);
    float3 normal = normalize(n + east*(.004*rough+.008*frost+.012*grit) + north*(.004*bank-.007*frost+.01*grit));
    float3 ray = reflect(normalize(pos), normal);
    float3 mirror = water_sky_light(ray, sky_radiance(ray));
    if (lf.fine.w > .5 && length(pos) < 3000.0)
        mirror = lake_reflection(pos,ray,n,mirror,mirror_land(pos,ray,mirror,sun,sky),size);
    float F = water_fresnel(saturate(dot(-normalize(pos),normal)), 1.31);
    float3 diff = sky + sun * max(l.z,0.0);
    float3 back = float3(.68,.83,.91) * (.055 + .42*cloudy + .045*frost + .025*grit);
    float sigma = lerp(.00007,.002,cloudy*cloudy);
    float3 var = float3(sigma,sigma,0.0);
    float2 tilt = -float2(dot(normal,east),dot(normal,north));
    float sun_glint = glint_shifted(1.31, var, var, tilt, l, v) * max(l.z,0.0);
    float3 ice = sun_glint * sun + F * lerp(mirror, sky*.31831, .6*cloudy) +
                 (1.0-F) * diff * (rrs*tau + (1.0-tau)*back*.31831);

    // Static wind-aligned drifts and thinner scoured gaps. Thin layers
    // transmit some of the underlying slab's signal.
    float drifted = ice_field(along*float2(.23,1.0),6.0,fp,31u)
                  + .45*ice_field(along*float2(.15,1.0),.8,fp,32u) + .14*frost;
    float gust = smoothstep(3.0,8.0,speed) * ice_field(along * float2(.14,1.0) - float2(36.0*phase,0.0),.24,fp,33u);
    float snow = state.z * max(0.0,1.0 + scatter * 2.25 * drifted + .27*rough + .09*grit + .12*gust);
    float opacity = 1.0 - exp(-42.0*snow);
    float3 sn = normalize(n + (.12*frost + .075*grit)*east + (.1*rough-.06*grit)*north);
    float3 snow_lit = (sky + sun*max(0.0,dot(sn,lf.sun.xyz))) * .31831;
    float3 albedo = float3(.88,.91,.94) * (.96 + .035*grit + .022*frost);
    float3 wall = (.5*sky + sun*max(.0,dot(l.xy,plate.zw))) * .31831;
    float3 face = wall * lerp(float3(.19,.31,.36),albedo,opacity) * (1.0+.14*grains);
    float3 surface = lerp(ice,albedo*snow_lit,opacity);
    return float4(surface*cover + side*(face-surface),cover);
}
