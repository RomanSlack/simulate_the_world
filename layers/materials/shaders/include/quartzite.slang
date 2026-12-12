// stw-materials: the quartzite rock material (ADR 0018 material function, geology-0001).
//
// A pure function of the planet-fixed point, the bedding and joint phases (planes of the
// regional attitude, supplied by the caller in f64-reduced form) and the pixel footprint,
// returning an albedo ratio and a relief gradient. Requires procgen.slang (gnoise3) and, from
// the includer, `OctaveSeed3 qz_seed(uint slot)`: the octave seeds of QZ_SEEDS, computed on
// the CPU (stw_materials::quartzite_seeds). Computing them here (noise3_octave_seed) crashed
// the L40S driver's compiler (595.112, 2026-12-12).
//
// What it draws (targets from the vv014 photo of the Mount Olympus quartzite):
//   packages  12 m bed packages: tone bands visible from kilometres away
//   beds      1.5 m beds: per-bed tone, rounded ledges (relief) and dark partings
//   joints    two sets across the beds (2.0 m and 3.5 m), dark cracks along half their length,
//             and every 14 to 16 m open fractures, 0.6 m dark lines along a third of theirs
//   lichen    grey crust over half the surface in 0.25 to 4 m patches, 4 times as long down
//             the vertical (it follows the seeps). geology's end member
//             is half grey foliose lichen and half iron-stained quartz (build_rock.py
//             LAB_CHROMA, USGS splib07b in Sentinel-2 bands), so the two ends are those
//             spectra over their mean and the patches keep the mean exactly
//   varnish   darker, warmer streaks down the vertical, 0.5 to 8 m across
//   grain     micro-relief from 3 cm to 1 m, its height as tone below 25 cm
//
// Prefiltering (ADR 0010): every term fades to its mean as its scale drops under 2 to 4
// footprints; lines use their box coverage of the footprint. Rule 4: every factor has a known
// mean and the ratio is divided by the product of the means (the factors come from
// independent streams), so the area mean of the ratio is 1 and geology's end member holds at
// every footprint.

static const float QZ_BED = 1.5;          // bed thickness (m)
static const float QZ_LEDGE = 0.12;       // ledge relief: height amplitude per bed thickness
static const float QZ_PART_W = 0.04;      // parting line width (m)
static const float QZ_PART_D = 0.55;      // parting line darkening
static const float QZ_BED_TONE = 0.10;    // per-bed tone (+-)
static const float QZ_PKG = 12.0;         // bed package thickness (m)
static const float QZ_PKG_TONE = 0.18;    // per-package tone (+-)
static const float QZ_JA = 2.0;           // joint spacing along strike (m)
static const float QZ_JB = 3.5;           // joint spacing down dip (m)
static const float QZ_JOINT_W = 0.03;     // crack width (m)
static const float QZ_JOINT_D = 0.65;     // crack darkening
static const float QZ_MJA = 16.0;         // major joints (open, shadowed fractures): spacing along A (m, 8 x QZ_JA)
static const float QZ_MJB = 14.0;         // and along B (4 x QZ_JB): both divide the 64-spacing phase period
static const float QZ_MJOINT_W = 0.6;     // their dark width (m)
static const float QZ_MJOINT_D = 0.7;     // their darkening
static const float QZ_MJ_SHARE = 0.321;   // mean of their length mask (stw_materials test quartzite_mask_means)
static const float QZ_STREAK_D = 0.75;    // varnish strength
static const float3 QZ_VARNISH = float3(0.70, 0.62, 0.52); // varnish over bare rock
// bare quartz and lichen over their 50/50 mean (splib07: Goethite0.02+Quartz_GDS240 and
// Lichen_Xanthoparmelia-1, Sentinel-2 bands; geology's end member is their mean)
static const float3 QZ_BARE = float3(1.483, 1.425, 1.338);
static const float3 QZ_LICHEN = float3(0.517, 0.575, 0.662);
static const float QZ_GRAIN = 0.06;       // tone of the 3 to 25 cm octaves (+-)
static const float QZ_RELIEF = 0.30;      // micro-relief slope rms per octave group

// noise streams and octave slots: (w, stream) of slot k is QZ_SEEDS[k]
static const uint QZ_S_WARP = 1u;
static const uint QZ_S_LICHEN = 2u;
static const uint QZ_S_STREAK = 3u;
static const uint QZ_S_FADE = 4u;
static const uint QZ_S_JMASK = 5u;
static const uint QZ_S_RELIEF = 7u;
static const uint QZ_SLOT_WARP = 0u;      // (11, WARP)
static const uint QZ_SLOT_WIGGLE = 1u;    // (10, WARP + 8)
static const uint QZ_SLOT_JMASK_A = 2u;   // (9, JMASK)
static const uint QZ_SLOT_JMASK_B = 3u;   // (9, JMASK + 16)
static const uint QZ_SLOT_LICHEN = 4u;    // + (w - 6) / 2, w 6, 8, 10 (LICHEN)
static const uint QZ_SLOT_STREAK = 7u;    // + (w - 7) / 2, w 7, 9, 11 (STREAK)
static const uint QZ_SLOT_FADE = 10u;     // (12, FADE)
static const uint QZ_SLOT_RELIEF = 11u;   // + w - 3, w 3..8 (RELIEF; its value is also the grain tone)
static const uint QZ_SLOT_MJMASK = 17u;   // + 0, 1: (11, JMASK + 32), (11, JMASK + 48)
static const uint QZ_SEEDS = 19u;

struct QzIn
{
    LatticePoint3 q;    // the point, planet-fixed (units of 2^-8 m)
    LatticePoint3 q_streak; // the point projected along the vertical at the anchor (streaks)
    LatticePoint3 q_drip;   // the point with its vertical component (from the anchor) scaled by 1/4 (lichen)
    float bed;          // bedding phase (m along the bed normal, integrated by geology)
    float ja;           // joint phases (m along the joint normals)
    float jb;
    float3 n_bed;       // bed normal (ECEF, unit)
    float3 n_ja;        // joint normals (ECEF, unit)
    float3 n_jb;
    float fp;           // pixel footprint on the surface (m)
};

struct QzOut
{
    float3 ratio;       // albedo ratio, area mean 1
    float3 grad;        // relief gradient (height per metre), ECEF axes (caller projects it)
    float sigma2;       // resolved relief slope variance (shading compensation)
};

float qz_smooth(float a, float b, float x)
{
    float t = saturate((x - a) / (b - a));
    return t * t * (3.0 - 2.0 * t);
}

// weight of a feature of scale s (m) at footprint fp: 1 above 4 footprints, 0 under 2
float qz_w(float s, float fp)
{
    return qz_smooth(2.0, 4.0, s / max(fp, 1e-5));
}

float4 qz_noise(LatticePoint3 q, uint w, uint slot)
{
    return gnoise3(q, w, qz_seed(slot));
}

// Coverage of a line of width lw at distance d (m) from its centre, over a footprint fp:
// the box overlap; lines closer than the footprint merge into their mean lw / spacing.
// Octave w of slot's noise weighted by its footprint fade: (weight x value, weight).
float2 qz_octave(LatticePoint3 q, uint w, uint slot, float fp)
{
    float ww = qz_w(float(1u << w) / 256.0, fp);
    return float2(ww > 0.0 ? ww * qz_noise(q, w, slot).x : 0.0, ww);
}

float qz_line(float d, float lw, float spacing, float fp)
{
    float lo = max(d - 0.5 * fp, -0.5 * lw);
    float hi = min(d + 0.5 * fp, 0.5 * lw);
    float c = saturate((hi - lo) / max(min(fp, spacing), 1e-5));
    c = min(c, 1.0);
    return lerp(lw / spacing, c, qz_smooth(1.0, 2.0, spacing / max(fp, 1e-5)));
}

uint qz_hash(int k, uint salt)
{
    uint h = uint(k) * 0x9e3779b1u ^ salt * 0x85ebca77u;
    h ^= h >> 16u;
    h *= 0x7feb352du;
    h ^= h >> 15u;
    h *= 0x846ca68bu;
    h ^= h >> 16u;
    return h;
}

QzOut quartzite_eval(QzIn i)
{
    QzOut o;
    float fp = i.fp;
    float3 grad = float3(0.0, 0.0, 0.0);
    float sig2 = 0.0;

    // ---- beds: warped phase (thickness varies 0.6 to 2.4 m along and across)
    float warp = qz_noise(i.q, 11u, QZ_SLOT_WARP).x;           // 8 m cells
    float s = i.bed + 0.35 * QZ_BED * warp;
    float u = s / QZ_BED;
    float k = floor(u);
    float fu = u - k;
    float wb = qz_w(QZ_BED, fp);
    float tone = (float(qz_hash(int(k), 0x5157u) >> 8u) / 8388607.5 - 1.0) * QZ_BED_TONE;
    float kp = floor(s / QZ_PKG);
    float tp = (float(qz_hash(int(kp), 0x9a3du) >> 8u) / 8388607.5 - 1.0) * QZ_PKG_TONE;
    float lum = (1.0 + wb * tone) * (1.0 + qz_w(QZ_PKG, fp) * tp);
    // ledge: h = A T 4 u (1 - u), dh/ds = A (4 - 8 u), along the bed normal
    float dh = QZ_LEDGE * (4.0 - 8.0 * fu) * wb;
    grad += dh * i.n_bed;
    sig2 += wb * wb * QZ_LEDGE * QZ_LEDGE * 16.0 / 3.0; // mean of (4 - 8u)^2 is 16 / 3
    // parting lines at the bed boundaries
    float dpart = min(fu, 1.0 - fu) * QZ_BED;
    float cpart = qz_line(dpart, QZ_PART_W, QZ_BED, fp);
    float r_part = 1.0 - QZ_PART_D * cpart;
    float e_part = 1.0 - QZ_PART_D * QZ_PART_W / QZ_BED;

    // ---- joints: two sets, wiggly, present along half their length (mask mean 0.5)
    float jw = qz_noise(i.q, 10u, QZ_SLOT_WIGGLE).x;            // 4 m cells, wiggle
    float ua = i.ja / QZ_JA + 0.15 * jw;
    float ub = i.jb / QZ_JB + 0.15 * jw;
    float da = abs(ua - round(ua)) * QZ_JA;
    float db = abs(ub - round(ub)) * QZ_JB;
    float ma = 0.5 + 0.5 * clamp(2.5 * qz_noise(i.q, 9u, QZ_SLOT_JMASK_A).x, -1.0, 1.0);
    float mb = 0.5 + 0.5 * clamp(2.5 * qz_noise(i.q, 9u, QZ_SLOT_JMASK_B).x, -1.0, 1.0);
    float wm = qz_w(2.0, fp);                                       // mask scale 2 m
    ma = lerp(0.5, ma, wm);
    mb = lerp(0.5, mb, wm);
    float r_ja = 1.0 - QZ_JOINT_D * ma * qz_line(da, QZ_JOINT_W, QZ_JA, fp);
    float r_jb = 1.0 - QZ_JOINT_D * mb * qz_line(db, QZ_JOINT_W, QZ_JB, fp);
    float e_ja = 1.0 - QZ_JOINT_D * 0.5 * QZ_JOINT_W / QZ_JA;
    float e_jb = 1.0 - QZ_JOINT_D * 0.5 * QZ_JOINT_W / QZ_JB;
    // major joints: open fractures every 14 to 16 m, dark lines down the faces from kilometres
    // away, present along a third of their length
    float uma = i.ja / QZ_MJA + 0.05 * jw;
    float umb = i.jb / QZ_MJB + 0.05 * jw;
    float dma = abs(uma - round(uma)) * QZ_MJA;
    float dmb = abs(umb - round(umb)) * QZ_MJB;
    float mma = saturate(0.5 + 2.0 * qz_noise(i.q, 11u, QZ_SLOT_MJMASK).x - 0.33);
    float mmb = saturate(0.5 + 2.0 * qz_noise(i.q, 11u, QZ_SLOT_MJMASK + 1u).x - 0.33);
    float wmm = qz_w(8.0, fp);
    mma = lerp(QZ_MJ_SHARE, mma, wmm);
    mmb = lerp(QZ_MJ_SHARE, mmb, wmm);
    float r_mj = (1.0 - QZ_MJOINT_D * mma * qz_line(dma, QZ_MJOINT_W, QZ_MJA, fp)) * (1.0 - QZ_MJOINT_D * mmb * qz_line(dmb, QZ_MJOINT_W, QZ_MJB, fp));
    float e_mj = (1.0 - QZ_MJOINT_D * QZ_MJ_SHARE * QZ_MJOINT_W / QZ_MJA) * (1.0 - QZ_MJOINT_D * QZ_MJ_SHARE * QZ_MJOINT_W / QZ_MJB);

    // ---- lichen: half the surface, patches 0.25 to 4 m (octaves w 6, 8, 10)
    // (explicit octaves: as loops over w = 6 + 2k these two terms took 17 ms on the L40S)
    float2 l6 = qz_octave(i.q_drip, 6u, QZ_SLOT_LICHEN, fp);
    float2 l8 = qz_octave(i.q_drip, 8u, QZ_SLOT_LICHEN + 1u, fp);
    float2 l10 = qz_octave(i.q_drip, 10u, QZ_SLOT_LICHEN + 2u, fp);
    float vl = 0.125 * l6.x + 0.5 * l8.x + 2.0 * l10.x; // weight cell / 2: more on the larger patches
    float al = 0.125 * l6.y + 0.5 * l8.y + 2.0 * l10.y;
    // Patch edges sharp where the patches are resolved (the transition a fixed share of the
    // resolved spread); where only the 4 m octave is, it shifts the lichen share softly
    // (0.5 +- about 0.3), so a far face is grey with streaks, not camouflage. Both are
    // symmetric about 0.5, so the mean is kept.
    float lf_sharp = al > 1e-4 ? saturate(0.5 + vl / (0.12 * al + 1e-4)) : 0.5;
    float lf_soft = saturate(0.5 + 1.5 * l10.x);
    float lf = lerp(lerp(0.5, lf_soft, saturate(l10.y)), lf_sharp, saturate(4.0 * l8.y * 0.5));
    float3 r_lichen = lerp(QZ_BARE, QZ_LICHEN, lf);

    // ---- varnish streaks down the vertical: across noise at 0.5 to 8 m (w 7, 9, 11), fading
    // in and out along their length over 8 to 16 m
    float2 s7 = qz_octave(i.q_streak, 7u, QZ_SLOT_STREAK, fp);
    float2 s9 = qz_octave(i.q_streak, 9u, QZ_SLOT_STREAK + 1u, fp);
    float2 s11 = qz_octave(i.q_streak, 11u, QZ_SLOT_STREAK + 2u, fp);
    float vs = s7.x + s9.x + s11.x;
    float as_ = s7.y + s9.y + s11.y;
    float st = as_ > 1e-4 ? saturate(0.5 + 2.5 * vs / as_) : 0.5;
    st = lerp(0.5, st, saturate(as_));
    float fd = 0.5 + 0.5 * clamp(2.0 * qz_noise(i.q, 12u, QZ_SLOT_FADE).x, -1.0, 1.0);
    fd = lerp(0.5, fd, qz_w(16.0, fp));
    float3 r_var = 1.0 - QZ_STREAK_D * st * fd * (1.0 - QZ_VARNISH);
    float3 e_var = 1.0 - QZ_STREAK_D * 0.25 * (1.0 - QZ_VARNISH);

    // ---- micro-relief 3 cm to 1 m (w 3..8); the same noise below 25 cm (w 3..6) is the grain
    // tone (bumps catch light and lose lichen: lighter)
    float g = 0.0;
    for (uint w = 3u; w <= 8u; w++)
    {
        float cell = float(1u << w) / 256.0;
        float ww = qz_w(cell, fp);
        if (ww > 0.0)
        {
            float4 r = qz_noise(i.q, w, QZ_SLOT_RELIEF + w - 3u);
            if (w <= 6u)
                g += ww * QZ_GRAIN * r.x;
            float hamp = 0.5 * QZ_RELIEF * cell;          // height amplitude (m)
            grad += (ww * hamp * 256.0) * r.yzw;          // per unit -> per metre
            sig2 += ww * ww * 0.25 * QZ_RELIEF * QZ_RELIEF;
        }
    }
    lum += g;

    float3 ratio = lum * r_part * r_ja * r_jb * r_mj * r_lichen * r_var / (e_part * e_ja * e_jb * e_mj * e_var);
    o.ratio = ratio;
    o.grad = grad;
    o.sigma2 = sig2;
    return o;
}
