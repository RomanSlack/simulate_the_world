// geology qz_niche (ADR 0029), part 2 of 2 (see rock_niche_frame.slang for the include order).
// The chance that a crown's root zone at a point of quartzite rock hits a niche: an open
// crack or chute of the joint sets, the same cracks the quartzite material draws
// (qz_crack_terms is shared). Version 1 has cracks only; ledges follow the measured bed dip.
// The CPU twin is stw_geology::niche (f64); existence decisions within 1 km come from it.
// No entry points: included by consumers, not compiled on its own.

#include "quartzite.slang"

static const float QZ_NICHE_ROOT = 3.5;  // root zone (m): a 3.5 m box, wider than any crack
static const float QZ_NICHE_MEAN = 0.4;  // floor of the mean: niche / mean is at most 2.5
// mean of a set's hit share over its period, over root / spacing (every crack's share
// integrates to the root width; jittered neighbours change it a little): measured per set by
// stw-geology's test niche_mean_holds
static const float QZ_NICHE_HIT_A = 0.994;
static const float QZ_NICHE_HIT_B = 1.010;

// (niche, mean, niche / mean) at camera-relative p_rel (m) on a surface of normal n (ECEF).
// niche = b + (1 - b) x hit (the share of the nearest crack inside the root zone, B's
// weighted by the mask's complement, the larger of the two sets); mean is the expectation of niche over positions on a
// surface of this orientation, at least QZ_NICHE_MEAN (b is chosen so), so the ratio a
// rejection test multiplies by keeps the count exact and is at most 1 / QZ_NICHE_MEAN.
float3 qz_niche(NicheFrame f, float3 p_rel, float3 n)
{
    LatticePoint3 q;
    float3 u = f.cam_sub.xyz + p_rel * 256.0;
    float3 fl = floor(u);
    q.p = f.cam_q.xyz + int3(fl);
    q.sub = u - fl;
    float ja = f.n_ja.w + dot(f.n_ja.xyz, p_rel);
    float jb = f.n_jb.w + dot(f.n_jb.xyz, p_rel);
    float warp = qz_noise(q, 11u, QZ_SLOT_WARP).x;
    float mc;
    float4 ct = qz_crack_terms(q, ja, jb, f.n_ja.xyz, f.n_jb.xyz, n, f.up.xyz, warp, QZ_NICHE_ROOT, true, mc);
    float cov = max(ct.z * mc * ct.x, ct.w * (1.0 - mc) * ct.y);
    float ea = ct.z * 0.5 * QZ_NICHE_HIT_A * QZ_NICHE_ROOT / QZ_CRA;
    float eb = ct.w * 0.5 * QZ_NICHE_HIT_B * QZ_NICHE_ROOT / QZ_CRB;
    float e = min(ea + eb, 1.0); // the masks of A and B are complements: rarely both
    float m = max(QZ_NICHE_MEAN, e);
    float b = (m - e) / (1.0 - e);
    float niche = b + (1.0 - b) * cov;
    return float3(niche, m, niche / m);
}
