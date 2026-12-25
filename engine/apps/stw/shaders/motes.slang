// Seed fluff lit by a low sun, within some metres of the eye (ADR 0302). One instance per cell of
// the lattice of layers/atmosphere/src/motes.rs: same key, same place. Drawn after TAA, so a
// drifting tuft leaves no trail.
struct Motes
{
    float4x4 vp;     // camera relative
    float4 corner;   // first cell relative to the eye, m; w: cell edge, m
    uint4 first;     // address of the first cell; w: key limit
    float4 drift;    // air velocity, m/s; w: clock, s modulo 4096
    float4 screen;   // resolution, near plane, focal length in pixels
    float4 sun;      // direction; w: distance where motes have faded out, m
    float4 beam;     // pre-exposed sun irradiance; w: scattering area, m^2
    float4 sky;      // pre-exposed light of the sky scattered by a white card; w: asymmetry
};
[[vk::binding(0, 0)]] ConstantBuffer<Motes> mt;
[[vk::binding(1, 0)]] Texture2D<float> mote_depth;

static const uint MOTE_SIDE = 16;

struct Mote
{
    float4 pos : SV_Position;
    float2 uv : TEXCOORD0;
    nointerpolation float4 light : TEXCOORD1; // radiance at the centre; w: distance along the view axis, m
    nointerpolation float cover : TEXCOORD2;
};

uint mote_hash(uint n)
{
    n ^= n >> 16;
    n *= 0x7feb352du;
    n ^= n >> 15;
    n *= 0x846ca68bu;
    return n ^ (n >> 16);
}
float mote_unit(uint k, uint n) { return float(mote_hash(k + n) >> 8) / 16777216.0; }

[shader("vertex")]
Mote vs_motes(uint vertex : SV_VulkanVertexID, uint instance : SV_VulkanInstanceID)
{
    Mote o;
    o.uv = float2(vertex & 1u, vertex >> 1u) * 2.0 - 1.0;
    o.pos = float4(0, 0, 0, 1);
    o.light = 0.0;
    o.cover = 0.0;
    uint3 i = uint3(instance % MOTE_SIDE, instance / MOTE_SIDE % MOTE_SIDE, instance / (MOTE_SIDE * MOTE_SIDE));
    uint3 c = mt.first.xyz + i;
    uint k = mote_hash(mote_hash(mote_hash(c.x ^ 0x0302f1ffu) + c.y) + c.z);
    if (k >= mt.first.w)
        return o;
    float3 p = mt.corner.xyz + (float3(i) + float3(mote_unit(k, 1), mote_unit(k, 2), mote_unit(k, 3))) * mt.corner.w;
    float t = 6.2831853 * mt.drift.w / 4096.0;
    float3 turns = 200.0 + float3(mote_hash(k + 4) >> 24, mote_hash(k + 5) >> 24, mote_hash(k + 6) >> 24);
    p += 0.3 * sin(turns * t + 6.2831853 * float3(mote_unit(k, 7), mote_unit(k, 8), mote_unit(k, 9)));
    float range = length(p);
    // Fade in from 0.3 m: nothing may flash up on the lens.
    float shown = smoothstep(0.25, 0.7, range) * (1.0 - smoothstep(0.7 * mt.sun.w, mt.sun.w, range));
    float4 clip = mul(mt.vp, float4(p, 1.0));
    if (shown <= 0.0 || clip.w <= 0.1 || any(abs(clip.xy) > 1.1 * clip.w))
        return o;

    // Footprint in pixels: the tuft (8 mm), at least one pixel, and its sweep in 1/120 s.
    float tuft = 0.004 * mt.screen.w / clip.w;
    float minor = sqrt(tuft * tuft + 0.8);
    float4 rate = mul(mt.vp, float4(mt.drift.xyz, 0.0));
    float2 sweep = (rate.xy - clip.xy * (rate.w / clip.w)) * (0.5 * mt.screen.xy / clip.w) / 240.0;
    float along = length(sweep);
    float2 axis = along > 0.01 ? sweep / along : float2(1, 0);
    float major = minor + min(along, 12.0);
    float2 offset = axis * (major * o.uv.x) + float2(-axis.y, axis.x) * (minor * o.uv.y);

    // Energy: the scattered intensity over the area the footprint covers at that distance.
    // (1 - r^2)^2 over an ellipse integrates to a third of its area.
    float metres = clip.w / mt.screen.w;
    float area = 3.14159265 / 3.0 * major * minor * metres * metres;
    float g = mt.sky.w;
    float kk = 1.0 + g * g - 2.0 * g * dot(p / range, mt.sun.xyz);
    float phase = (1.0 - g * g) / (12.5663706 * kk * sqrt(kk));
    float share = mt.beam.w / area * shown;
    o.pos = clip;
    o.pos.xy += offset * (2.0 * clip.w / mt.screen.xy);
    o.light = float4((mt.beam.rgb * phase + mt.sky.rgb) * share, clip.w);
    o.cover = min(share, 1.0);
    return o;
}

[shader("fragment")]
float4 fs_motes(Mote i) : SV_Target0
{
    float d = mote_depth.Load(int3(int2(i.pos.xy), 0));
    float k = saturate(1.0 - dot(i.uv, i.uv));
    k *= k * (i.light.w < mt.screen.z / max(d, 1e-10) ? 1.0 : 0.0);
    return float4(i.light.rgb * k, i.cover * k);
}
