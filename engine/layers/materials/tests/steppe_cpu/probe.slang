// Entry points of tests/steppe_shader.rs: functions of materials.slang, compiled to C++.
#include "materials.slang"

[[vk::binding(30, 0)]] StructuredBuffer<float4> pin;
[[vk::binding(31, 0)]] RWStructuredBuffer<float4> pout;

// y 0: one march, sagebrush for odd x (pin: origin, length; direction, footprint per metre); hit, t, leaf noise
// y 1: steppe() at a ground point (pin: point, footprint per metre); ratio, green light on it
// y 2: headcount (pin: du, along, plants per m2)
// y 3: one sagebrush march (pin: origin, length; direction, footprint per metre); hit, t, leaf noise, rise
// y 4: shrub_on (pin as y 3); the same ray through both lattices without a limit of steps: hit, t, hit, t
[shader("compute")]
[numthreads(1, 1, 1)]
void steppe_probe(uint3 id : SV_DispatchThreadID)
{
    uint i = id.x;
    float4 a = pin[2u * i], d = pin[2u * i + 1u];
    float3 up = F.steppe_up.xyz, l = F.steppe_sun.xyz;
    if (id.y == 0u)
    {
        bool shrub = (i & 1u) == 1u;
        SteppeHit h = march(lattice_of(false), a.xyz, d.xyz, a.w, up, false, shrub, d.w, shrub ? 10u : 8u, 24u);
        pout[i] = float4(h.hit, h.t, h.hit > 0.5 ? leaf_noise(h.leaf, 0.01).x : 0.0, 0.0);
    }
    else if (id.y == 1u)
    {
        SteppeOut o = steppe(int2(0, 0), a.xyz, up, length(a.xyz) * a.w);
        pout[i] = float4(o.ratio, o.ratio.y * (max(dot(o.n, l), 0.0) + 0.2 * (0.6 + 0.4 * dot(o.n, up))));
    }
    else if (id.y == 3u)
    {
        SteppeHit h = march(lattice_of(false), a.xyz, d.xyz, a.w, up, false, true, d.w, 10u, 24u);
        pout[i] = float4(h.hit, h.t, h.hit > 0.5 ? leaf_noise(h.leaf, max(d.w * length(a.xyz + d.xyz * h.t), 0.001)).x : 0.0, h.rise);
    }
    else if (id.y == 4u)
    {
        Lattice la = lattice_of(false), lb = lattice_of(true);
        SteppeHit h = shrub_on(la, lb, a.xyz, d.xyz, a.w, up, d.w);
        SteppeHit e = nearest(march(la, a.xyz, d.xyz, a.w, up, false, true, d.w, 10u, 4096u), march(lb, a.xyz, d.xyz, a.w, up, true, true, d.w, 12u, 4096u));
        pout[i] = float4(h.hit, h.t, e.hit, e.t);
    }
    else
        pout[i] = float4(headcount(a.xy, 0x3401u, a.z, a.w));
}
