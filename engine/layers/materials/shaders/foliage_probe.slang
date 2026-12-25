// Test probe for include/foliage.slang (tests/foliage.rs): runs every function on random input.
// The entry points named cost_* hold one call site each, for tools/foliage_cost.py.
#include "include/foliage.slang"

struct ProbeIn
{
    float4 n; // unit normal or axis; w: recollision p
    float4 l; // w: leaf width x density
    float4 v; // w: erect
    float4 r; // w: tau
    float4 t; // w: ts
};

[[vk::binding(0, 0)]] StructuredBuffer<ProbeIn> inputs;
[[vk::binding(1, 0)]] RWStructuredBuffer<float4> outputs;

[shader("compute")]
[numthreads(64, 1, 1)]
void probe_main(uint3 id : SV_DispatchThreadID)
{
    uint count, stride;
    inputs.GetDimensions(count, stride);
    if (id.x >= count)
        return;
    ProbeIn q = inputs[id.x];
    float3 n = q.n.xyz, l = q.l.xyz, v = q.v.xyz, r = q.r.xyz, t = q.t.xyz;
    float p = q.n.w, kappa = q.l.w, erect = q.v.w, tau = q.r.w, ts = q.t.w;
    float x = dot(l, v);
    float3 w = r + t;
    float m0 = fol_mu(l.z, erect), m = fol_mu(v.z, erect);
    float hot = fol_hot(m0, m, x, kappa);
    float3 nf = dot(n, v) < 0.0 ? -n : n;
    float3 one = fol_lean(fol_phase(r, t, x), fol_fibre_body(float3(0.0, 0.0, 1.0), l, v, r, t), erect);
    uint o = 8u * id.x;
    outputs[o] = float4(fol_leaf(nf, l, v, r, t, 0.3), fol_phase_gloss(x));
    outputs[o + 1u] = float4(one, hot);
    outputs[o + 2u] = float4(fol_fibre_body(n, l, v, r, t), fol_fibre_gloss(n, l, v, 0.3));
    outputs[o + 3u] = float4(fol_clump_one(w, p, x), fol_sun_seen(ts, tau, hot));
    outputs[o + 4u] = float4(fol_clump_fill(w, p), fol_crown_mu(n.z, 1.0 + ts));
    outputs[o + 5u] = float4(fol_fill_sun(w, tau, ts), m0);
    outputs[o + 6u] = float4(fol_sky(r, t, nf.z, tau, p), m);
    outputs[o + 7u] = float4(fol_canopy_sun(one, w, m0, m, hot) + fol_canopy_sky(r, t, m, erect, p), fol_shares_of(fol_shares(float3(p), float3(1.0 - p), float3(0.0))).y);
}

struct CostIn
{
    nointerpolation float4 a : A;
    nointerpolation float4 b : B;
    nointerpolation float4 c : C;
    nointerpolation float4 d : D;
    nointerpolation float4 e : E;
};

[shader("fragment")]
float4 cost_none(CostIn i) : SV_Target0 { return float4(i.a.xyz + i.b.xyz + i.c.xyz + i.d.xyz + i.e.xyz, 1.0); }

// a resolved leaf: sun, fill, sky
[shader("fragment")]
float4 cost_leaf(CostIn i) : SV_Target0
{
    float3 n = i.a.xyz, l = i.b.xyz, v = i.c.xyz, r = i.d.xyz, t = i.e.xyz;
    float vis = fol_sun_seen(i.a.w, i.b.w, fol_hot(0.7, 0.7, dot(l, v), i.c.w));
    return float4(vis * fol_leaf(n, l, v, r, t, 0.3) + (r + t) * fol_fill_sun(r + t, i.b.w, i.a.w) + fol_sky(r, t, n.z, i.b.w, 0.0), 1.0);
}

// a resolved needle in a shoot
[shader("fragment")]
float4 cost_needle(CostIn i) : SV_Target0
{
    float3 n = i.a.xyz, l = i.b.xyz, v = i.c.xyz, r = i.d.xyz, t = i.e.xyz, w = r + t;
    float3 k = fol_clump(w, 0.46);
    float vis = fol_sun_seen(i.a.w, i.b.w, fol_hot(0.7, 0.7, dot(l, v), i.c.w));
    float3 sun = vis * (i.d.w * (fol_fibre_body(n, l, v, r, t) + fol_fibre_gloss(n, l, v, 0.3)) + w * fol_clump_fill(w, 0.46));
    return float4(sun + w * k * fol_fill_sun(w * k, i.b.w, i.a.w) + fol_sky(r * k, t * k, 0.0, i.b.w, 0.46), 1.0);
}

// a crown or canopy of shoots with no needle resolved
[shader("fragment")]
float4 cost_canopy(CostIn i) : SV_Target0
{
    float3 n = i.a.xyz, l = i.b.xyz, v = i.c.xyz, r = i.d.xyz, t = i.e.xyz, w = r + t;
    float x = dot(l, v);
    float3 k = fol_clump(w, 0.46);
    float m0 = fol_crown_mu(dot(n, l), 2.4), m = fol_crown_mu(dot(n, v), 2.4);
    float3 one = fol_phase(r, t, x) * fol_clump_one(w, 0.46, x) + 0.54 * fol_phase_gloss(x);
    return float4(fol_canopy_sun(one, w * k, m0, m, fol_hot(m0, m, x, i.c.w)) + fol_canopy_sky(r * k, t * k, m, 0.0, 0.46), 1.0);
}
