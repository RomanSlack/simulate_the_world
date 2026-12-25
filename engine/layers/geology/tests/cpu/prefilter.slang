// The rock materials as plain functions for tests/prefilter.rs, which compiles this file to C++
// and runs it without a GPU. It calls the shipped shader code (quartzite.slang, rockface.slang).

#include "procgen.slang"

struct Pt
{
    int4 q, qj, qs, qd;        // lattice points (2^-8 m): the point, block frame, streaks, drips; q.w which function, qj.w lithology
    float4 sub, subj, subs, subd; // their fractions; sub.w footprint (m)
    float4 phase;              // bed, joint A, joint B (m)
};

StructuredBuffer<uint4> qz_seeds;
StructuredBuffer<Pt> pts;
StructuredBuffer<float4> frame; // n_bed, n_ja, n_jb, up, strike, surface normal, sun, eye
RWStructuredBuffer<float4> res; // 2 per point: (reflectance ratio rgb, light over the flat face's), (normal, sun share)

OctaveSeed3 qz_seed(uint slot)
{
    OctaveSeed3 o;
    o.s = qz_seeds[2u * slot].xyz;
    o.off = qz_seeds[2u * slot + 1u].xyz;
    return o;
}

#include "quartzite.slang"
#include "rockface.slang"

LatticePoint3 lp(int4 p, float4 sub)
{
    LatticePoint3 q;
    q.p = p.xyz;
    q.sub = sub.xyz;
    return q;
}

[shader("compute")]
[numthreads(1, 1, 1)]
void prefilter_main(uint3 id : SV_DispatchThreadID)
{
    Pt a = pts[id.x];
    if (a.q.w == 2) // qz_line: distance, width and spacing of the lines
    {
        res[2u * id.x] = float4(qz_line(a.phase.x, a.phase.y, a.phase.z, a.sub.w), 0.0, 0.0, 0.0);
        res[2u * id.x + 1u] = 0.0;
        return;
    }
    QzIn i = (QzIn)0;
    i.q = lp(a.q, a.sub);
    i.q_streak = lp(a.qs, a.subs);
    i.q_drip = lp(a.qd, a.subd);
    i.bed = a.phase.x;
    i.ja = a.phase.y;
    i.jb = a.phase.z;
    i.n_bed = frame[0].xyz;
    i.n_ja = frame[1].xyz;
    i.n_jb = frame[2].xyz;
    i.up = frame[3].xyz;
    i.n_geo = frame[5].xyz;
    i.sun = frame[6].xyz;
    i.p = -1000.0 * frame[7].xyz;
    i.fp = a.sub.w;
    i.sun_l = 1.0;
    i.sky_l = 0.2;
    i.pkg_on = 1.0;
    float3 refl, n;
    float sun = 1.0;
    if (a.q.w == 0)
    {
        float3x3 N = float3x3(frame[4].xyz, cross(frame[0].xyz, frame[4].xyz), frame[0].xyz);
        RfOut r = rock_face(i, lp(a.qj, a.subj), N, uint(a.qj.w), false, 0.0);
        refl = r.refl;
        n = r.n;
        sun = r.sun;
    }
    else
    {
        QzOut o = quartzite_eval(i);
        float3 nb = o.n_macro;
        n = normalize(nb - (o.grad - dot(o.grad, nb) * nb));
        refl = o.ratio;
    }
    // light as the resolve weighs it: direct sun through the shadow share, and the sky
    float3 ng = i.n_geo;
    float lit = i.sun_l * sun * max(dot(n, i.sun), 0.0) + i.sky_l * (0.6 + 0.4 * dot(n, i.up));
    float flat = i.sun_l * max(dot(ng, i.sun), 0.0) + i.sky_l * (0.6 + 0.4 * dot(ng, i.up));
    res[2u * id.x] = float4(refl, lit / flat);
    res[2u * id.x + 1u] = float4(n, sun);
}
