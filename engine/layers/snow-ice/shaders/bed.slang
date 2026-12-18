// Near snow bed. Signed metre offsets from the existing snow surface.
// The grid is snapped to 25 mm cells in a fixed tangent frame.
[[vk::binding(12, 0)]] [[vk::image_format("rgba16f")]] WTexture2D<float4> bed_out;
[[vk::binding(13, 0)]] Texture2D<float4> bed_map;

float bed_noise(float3 p, uint octave)
{
    float3 r = p*256. + F.cam_frac.xyz;
    LatticePoint3 lp;
    lp.p = F.cam_units.xyz + int3(floor(r));
    lp.sub = frac(r);
    OctaveSeed3 os;
    os.s = F.oct[2].xyz;
    os.off = F.off[2].xyz;
    return gnoise3(lp,octave,os).x;
}

float2 boot(float2 q, float4 stepData, float3 p, float3 origin, float loose)
{
    float2 toe = float2(cos(stepData.z),sin(stepData.z));
    float x = dot(q,toe);
    float y = dot(q,float2(toe.y,-toe.x))*sign(stepData.w);
    // Rounded heel and forefoot, narrow inside arch and raised rim.
    // The boot is unchanged. Stance, the local crust and which end of
    // the sole takes the load change how much powder gets displaced.
    float balance = clamp(bed_noise(origin,7u)*2.2,-1.,1.);
    float roll = clamp(bed_noise(origin,6u)*2.,-1.,1.);
    float chip = bed_noise(p,4u);
    float load = clamp(.61+.46*loose + 2.9*x*balance+4.*y*roll,.25,1.4);
    float arch = exp(-490.*(x+.025)*(x+.025));
    float2 d = float2(x,y-.011*arch);
    float2 edge = abs(d)-float2(.099,.017+.006*smoothstep(-.09,.04,x)-.009*arch);
    float sd = length(max(edge,0.))+min(max(edge.x,edge.y),0.)-.040;
    sd += .016*chip+.010*bed_noise(p,5u)+.026*(1.-load);
    float inside = 1.-smoothstep(-.025,.009,sd);
    float rim = exp(-1850.*(sd-.016)*(sd-.016));
    float lug = .5+.5*cos(106.*x-36.*abs(y));
    float lip = (.003+.012*loose)*rim*clamp(.93+1.35*chip+5.*y*roll,.1,1.8);
    float press = (.016+.014*loose+.004*lug-.013*arch)*load;
    return abs(stepData.w)*float2(lip-inside*press,inside*saturate(load));
}

[shader("compute")]
[numthreads(8,8,1)]
void bed_cs(uint3 tid : SV_DispatchThreadID)
{
    if (F.bed[0].w == 0.) return;
    float2 uv = (float2(tid.xy)+.5)/512.;
    float2 q = (uv-float2(F.bed[0].w,F.bed[1].w))*12.8;
    float3 east = F.bed[0].xyz*12.8, north = F.bed[1].xyz*12.8;
    float3 p = east*q.x+north*q.y - cross(east,north)*F.weather.w;
    float2 wind = F.trackCount.yz;
    float speed = length(wind);
    float3 flow = (wind.x*east+wind.y*north)/max(speed,.01);
    float mobile = 1.-exp(-speed/16000.);
    float shelter = 0., mound = 0.;
    if (F.egrid.x > .5)
    {
        float3 rel = p-F.e_anchor.xyz;
        float2 tc = float2(dot(rel,F.e_basis_e.xyz),dot(rel,F.e_basis_n.xyz))/(F.drift.x*F.drift.y)+.5;
        float3 tuft = drift_map.SampleLevel(lin,tc,0.).xyz;
        shelter = saturate(tuft.y);
        mound = min(.042,tuft.x*.52);
        float2 ds = wind/max(.01,speed)*.25/(F.drift.x*F.drift.y);
        // Move a bounded fraction of the apron downwind behind the stems.
        float lee = drift_map.SampleLevel(lin,tc-ds,0.).y;
        float exposed = drift_map.SampleLevel(lin,tc+ds,0.).y;
        mound += .019*mobile*(saturate(lee)-saturate(exposed));
    }
    // Equal and opposite transport between an exposed point and its
    // downwind neighbour. Bound displacement by the available pack.
    float a = bed_noise(p,8u);
    float b = bed_noise(p-flow*.32,8u);
    float drift = F.weather.z*.0007;
    float offset = fmod(drift,16.);
    float ripple = lerp(bed_noise(p-flow*offset,6u),bed_noise(p-flow*(offset-16.),6u),
                        smoothstep(0.,16.,offset));
    // Broken crust on the windward side, broad low-frequency lee pillows.
    // Stretch the receiver along the accumulated transport direction.
    float c = bed_noise(p,9u);
    float ridge = bed_noise(p-.43*flow,7u);
    float scour = smoothstep(-.21,.36,c+.47*a+.32*ridge)*(1.-shelter);
    float crust = smoothstep(-.09,.32,bed_noise(p,7u)+.27*b);
    float transfer = mobile*((b-a)*.041 + ripple*.016*scour + .023*(.5-crust)*scour);
    float loose = saturate(.53+transfer*14.+.42*shelter-.45*mobile*scour);
    float height = .048*c + .023*a + .010*ridge + transfer + mound;
    float2 mark = 0.;
    float owner = 0.;
    for (uint i=0u; i<uint(F.trackCount.x); i++)
    {
        float4 t = F.steps[i];
        float2 d = q-t.xy;
        if (dot(d,d) < .05)
        {
            float2 hit = boot(d,t,p,p-east*d.x-north*d.y,loose);
            if (abs(hit.x)>abs(mark.x)) { mark = hit; owner = float(i+1u); }
        }
    }
    float depth = F.weather.x;
    float scale = smoothstep(.002,.08,depth);
    height += mark.x*(1.-.45*F.weather.y);
    bed_out.Store(tid.xy,float4(clamp(height*scale,-.75*depth,.65*depth),
                                mark.y*scale,transfer*scale,owner*2.+shelter));
}
