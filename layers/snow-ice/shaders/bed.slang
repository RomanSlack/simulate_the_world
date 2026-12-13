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

float2 boot(float2 q, float4 stepData)
{
    float2 toe = float2(cos(stepData.z),sin(stepData.z));
    float x = dot(q,toe);
    float y = dot(q,float2(toe.y,-toe.x))*sign(stepData.w);
    // Rounded heel and forefoot, narrow inside arch and raised rim.
    float arch = exp(-490.*(x+.025)*(x+.025));
    float2 d = float2(x,y-.011*arch);
    float2 edge = abs(d)-float2(.099,.017+.006*smoothstep(-.09,.04,x)-.009*arch);
    float sd = length(max(edge,0.))+min(max(edge.x,edge.y),0.)-.040;
    float inside = 1.-smoothstep(-.029,.013,sd);
    float rim = exp(-1850.*(sd-.016)*(sd-.016));
    float lug = .5+.5*cos(106.*x-36.*abs(y));
    return abs(stepData.w)*float2(.007*rim-inside*(.024+.005*lug-.008*arch),inside);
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
    float transfer = mobile*((b-a)*.039 + ripple*.012*(1.-shelter));
    float height = .019*a + .009*bed_noise(p,7u) + transfer + mound;
    float2 mark = 0.;
    float owner = 0.;
    for (uint i=0u; i<uint(F.trackCount.x); i++)
    {
        float4 t = F.steps[i];
        float2 d = q-t.xy;
        if (dot(d,d) < .05)
        {
            float2 hit = boot(d,t);
            if (abs(hit.x)>abs(mark.x)) { mark = hit; owner = float(i+1u); }
        }
    }
    float depth = F.weather.x;
    float scale = smoothstep(.002,.08,depth);
    height += mark.x*(1.-.45*F.weather.y);
    bed_out.Store(tid.xy,float4(clamp(height*scale,-.75*depth,.65*depth),
                                mark.y*scale,transfer*scale,owner*2.+shelter));
}
