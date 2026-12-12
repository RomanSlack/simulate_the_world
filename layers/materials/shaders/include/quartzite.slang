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
//   beds      1.5 m beds: per-bed tone, dark partings, and with the 12 m packages a staircase of
//             bedding-plane treads and joint-block risers (normals, qz_stairs)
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
static const float QZ_MJ_SHARE_B = 0.3238; // mean of their length masks, from the warp's derivatives (stw_materials test quartzite_derivative_masks)
static const float QZ_DMASK = 0.3834;     // x derivative per cell to the value's spread (stw_materials::QZ_DMASK)
static const float QZ_CRA = 8.0;          // open cracks and chutes: mean spacing along A (m, 4 x QZ_JA)
static const float QZ_CRB = 7.0;          // and along B (2 x QZ_JB)
static const float QZ_CR_W0 = 0.6;        // their opening, 0.6 to 2.4 m per crack (m)
static const float QZ_CR_W1 = 1.8;
static const float QZ_CR_DEPTH = 3.0;     // their depth over their opening
static const float QZ_BLK = 7.0;          // joint blocks between the cracks (m, nominal size)
static const float QZ_BLK_TILT = 0.3;     // their facet tilt, uniform +- (rad)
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
static const uint QZ_SLOT_JMASK_B = 3u;   // (9, JMASK + 16): unused since the B mask is JMASK_A's derivative (slot kept so the others keep their seeds)
static const uint QZ_SLOT_LICHEN = 4u;    // + (w - 6) / 2, w 6, 8, 10 (LICHEN)
static const uint QZ_SLOT_STREAK = 7u;    // + (w - 7) / 2, w 7, 9, 11 (STREAK)
static const uint QZ_SLOT_FADE = 10u;     // (12, FADE)
static const uint QZ_SLOT_RELIEF = 11u;   // + w - 3, w 3..8 (RELIEF; its value is also the grain tone)
static const uint QZ_SLOT_MJMASK = 17u;   // + 0, 1: (11, JMASK + 32), (11, JMASK + 48): unused since the masks are the warp's derivatives (slots kept)
static const uint QZ_SLOT_CRMASK = 19u;  // (13, JMASK + 64)
static const uint QZ_SEEDS = 20u;

// A/B term switches (QzIn.off): a set bit replaces the term by its mean
static const uint QZ_OFF_LICHEN = 1u;
static const uint QZ_OFF_VARNISH = 2u;
static const uint QZ_OFF_PKG = 4u;        // package tone and steps
static const uint QZ_OFF_BEDS = 8u;       // bed tone, steps and partings
static const uint QZ_OFF_CRACKS = 16u;
static const uint QZ_OFF_JOINTS = 32u;    // joints and major joints
static const uint QZ_OFF_GRAIN = 64u;     // grain tone and micro-relief
static const uint QZ_OFF_BLOCKS = 128u;   // joint-block facets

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
    float3 n_geo;       // the drawn surface's normal (ECEF, unit, facing the camera)
    float3 up;          // the vertical (ECEF, unit)
    float3 sun;         // sun direction (ECEF, unit)
    float sun_l;        // luminance of the sun and sky weights (the stairs' light compensation)
    float sky_l;
    float pkg_on;       // 1 near, 0 far: the 12 m package term's weight (provisional, see quartzite_eval)
    uint off;           // A/B switches, 0 in normal use: each set bit replaces a term by its mean (QZ_OFF_*)
    // Decoupled octaves (materials-0008): the smooth octaves whose cells span 16 to 32
    // footprints or more are evaluated at half resolution (quartzite_coarse) and arrive here
    // reconstructed from up to four coarse samples; each octave is then evaluated here only
    // for the share the samples did not take (qz_keep). cs_b all 0: everything is evaluated here.
    float4 cs_fp;       // the coarse samples' footprints (m)
    float4 cs_b;        // their reconstruction weights (sum 1, or all 0)
    float cs_lichen;    // the samples' share of the lichen sum, the streak sum, the fade noise
    float cs_streak;
    float cs_fade;
    float cs_grain;     // and of the grain tone
    float4 cs_warp;     // of the warp noise (value, gradient per finest unit)
    float3 cs_grad;     // of the relief gradient (per metre)
};

// The coarse samples' sums (quartzite_coarse): value and gradient per metre (ECEF), the
// gradient for the Taylor step to the pixel; grad is the relief gradient, interpolated as is.
struct QzCoarse
{
    float4 lichen;
    float4 streak;
    float4 fade;
    float4 grain;
    float4 warp;
    float3 grad;
};

struct QzOut
{
    float3 n_macro;     // the stepped surface's normal (bed ledges and joint-block risers), before grad
    float stair_comp;   // the drawn plane's light over the staircase's area-mean light (multiply the albedo)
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

// Decoupled octaves: the coarse share of an octave of cell `cell` (m) at a sample of footprint
// fp: 0 under 16 footprints, 1 from 32 (the reconstruction's Taylor error is second order in
// sample spacing / cell, about 1% of the octave's amplitude at 32).
static const float QZ_CS_LO = 16.0;
static const float QZ_CS_HI = 32.0;
float qz_cs(float cell, float fp)
{
    return fp > 0.0 ? qz_smooth(QZ_CS_LO, QZ_CS_HI, cell / fp) : 0.0;
}

// The share of an octave left to the pixel: 1 minus the coarse samples' weighted shares.
float qz_keep(QzIn i, float cell)
{
    float4 c = float4(qz_cs(cell, i.cs_fp.x), qz_cs(cell, i.cs_fp.y), qz_cs(cell, i.cs_fp.z), qz_cs(cell, i.cs_fp.w));
    return saturate(1.0 - dot(i.cs_b, c));
}

// Coarse share of octave w at footprint fp: (c x value, c x gradient per metre); `drop` is the
// share of the vertical the domain removes (q 0, q_drip 0.75, q_streak 1).
float4 qz_cs_octave(LatticePoint3 q, uint w, uint slot, float fp, float drop, float3 up)
{
    float c = qz_cs(float(1u << w) / 256.0, fp);
    if (c <= 0.0)
        return float4(0.0, 0.0, 0.0, 0.0);
    float4 r = qz_noise(q, w, slot);
    float3 g = r.yzw - drop * dot(r.yzw, up) * up;
    return c * float4(r.x, 256.0 * g);
}

// Coverage of a line of width lw at distance d (m) from its centre, over a footprint fp:
// the box overlap; lines closer than the footprint merge into their mean lw / spacing.
// Octave w of slot's noise weighted by its footprint fade: (weight x value, weight).
float2 qz_octave(LatticePoint3 q, uint w, uint slot, float fp, float keep)
{
    float ww = qz_w(float(1u << w) / 256.0, fp);
    float k = ww * keep;
    return float2(k > 0.0 ? k * qz_noise(q, w, slot).x : 0.0, ww);
}

float qz_line(float d, float lw, float spacing, float fp)
{
    float lo = max(d - 0.5 * fp, -0.5 * lw);
    float hi = min(d + 0.5 * fp, 0.5 * lw);
    float c = saturate((hi - lo) / max(min(fp, spacing), 1e-5));
    c = min(c, 1.0);
    return lerp(lw / spacing, c, qz_smooth(1.0, 2.0, spacing / max(fp, 1e-5)));
}

// Bed-step relief as normals (lead 2026-12-12: rock reads as rock at 0.3 to 3 km through the
// shading of its steps). A face of slope theta drawn as a plane is a staircase of risers
// (joint faces, near vertical) and treads (bedding planes): with riser height r and tread
// a = r / tan(theta), the riser's share of the plane's length is sin^2(theta), and the
// area-weighted normal of riser and tread is the plane's, so the mean normal is kept.
// u: step phase (steps of 1 in u), e: phase per footprint (antialiasing), block: joint-block
// hash (riser azimuth and lean), lean: mean riser lean back from vertical (rad).
float3 qz_stairs(float3 n, float3 up, float3 tread, float u, float e, uint block, float lean)
{
    float c = dot(n, up);
    float3 hz = n - c * up;
    float hl = length(hz);
    if (hl < 1e-3 || c <= 0.0)
        return n;
    hz /= hl;
    float s2 = 1.0 - c * c; // riser share: sin^2(theta)
    float fr = u - floor(u);
    float din = fr < s2 ? min(fr, s2 - fr) : -min(fr - s2, 1.0 - fr);
    float rw = saturate(din / max(e, 1e-3) + 0.5);
    // joint blocks: risers turn +-25 deg about the vertical and lean back 0 to 2 lean
    float az = (float(block & 1023u) / 1023.0 - 0.5) * 0.87;
    float lb = lean * 2.0 * float((block >> 10u) & 255u) / 255.0;
    float3 side = cross(up, hz);
    float3 riser = normalize((hz * cos(az) + side * sin(az)) * cos(lb) + up * sin(lb));
    float3 t = dot(tread, up) < 0.0 ? -tread : tread;
    return normalize(lerp(t, riser, rw));
}

float qz_light(float3 n, QzIn i)
{
    return i.sun_l * max(dot(n, i.sun), 0.0) + i.sky_l * (0.6 + 0.4 * dot(n, i.up));
}

// Rule 4 for the stairs: the measured albedo is the plane's, so the staircase's area-mean light
// must equal the plane's. Returns light(plane) / (sin^2 light(riser) + cos^2 light(tread)),
// with the mean riser (no azimuth spread, mean lean).
float qz_stair_comp(float3 n, float3 tread, float lean, QzIn i)
{
    float c = dot(n, i.up);
    float3 hz = n - c * i.up;
    float hl = length(hz);
    if (hl < 1e-3 || c <= 0.0)
        return 1.0;
    hz /= hl;
    float s2 = 1.0 - c * c;
    float3 riser = normalize(hz * cos(lean) + i.up * sin(lean));
    float3 t = dot(tread, i.up) < 0.0 ? -tread : tread;
    float m = s2 * qz_light(riser, i) + (1.0 - s2) * qz_light(t, i);
    return clamp(qz_light(n, i) / max(m, 1e-4), 0.5, 2.0);
}

// Index k modulo n (euclidean). The bed and joint phases are reduced in f64 modulo 64 of
// their spacings at the camera (f32 precision), so the same point's phase moves by one period
// when the camera crosses a reduction boundary: every index hashed from a phase is taken
// modulo the cells per period, or its pattern would jump with the camera.
int qz_wrap(int k, int n)
{
    int r = k % n;
    return r < 0 ? r + n : r;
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

// Coverage of the open cracks along one joint phase u (in crack cells of spacing sp): one
// crack per cell, centre and width from the cell's hash; the nearest of three cells.
// hit = false: the coverage of a footprint fp by the cracks. hit = true (qz_niche): the share
// of the nearest crack's width inside a root zone of width fp (1 when the zone holds it).
float qz_cracks(float u, float sp, int period, uint salt, float fp, bool hit)
{
    float k = floor(u);
    float cov = 0.0;
    for (int dk = -1; dk <= 1; dk++)
    {
        uint h = qz_hash(qz_wrap(int(k) + dk, period), salt);
        float ctr = k + float(dk) + 0.15 + 0.7 * float(h & 0xffffu) / 65535.0;
        float wc = QZ_CR_W0 + QZ_CR_W1 * float(h >> 16u) / 65535.0;
        float d = abs(u - ctr) * sp;
        float c;
        if (hit)
            c = saturate((min(d + 0.5 * fp, 0.5 * wc) - max(d - 0.5 * fp, -0.5 * wc)) / min(fp, wc));
        else
            c = qz_line(d, wc, sp, fp);
        cov = max(cov, c);
    }
    return cov;
}

// Light inside an open crack (a slot QZ_CR_DEPTH times deeper than wide, walls on the joint
// plane nj) over the light of the surface around it, at the current sun: the sunlit share of
// the opening is 1 - depth x tan(sun angle across the slot), and the sky reaches the inside
// through its opening only. Returns the crack's darkening, 1 - that ratio.
float qz_crack_dark(float3 nj, QzIn i)
{
    float3 n = i.n_geo;
    float3 a = nj - dot(nj, n) * n;
    float la = length(a);
    a = la > 1e-4 ? a / la : a;
    float sn = max(dot(i.sun, n), 0.0);
    float sa = abs(dot(i.sun, a));
    float lit = sn > 1e-3 ? saturate(1.0 - QZ_CR_DEPTH * sa / sn) : 0.0;
    float sky = 1.0 / (1.0 + 2.0 * QZ_CR_DEPTH);
    float l0 = qz_light(n, i);
    float l1 = i.sun_l * sn * lit + i.sky_l * (0.6 + 0.4 * dot(n, i.up)) * sky;
    return l0 > 1e-6 ? saturate(1.0 - l1 / l0) : 0.0;
}

// Weight of a joint set's cracks: 1 where its trace on the surface (normal n) runs near the
// fall line, 0 where it runs across the face.
float qz_cr_steep(float3 nj, float3 n, float3 up)
{
    float3 t = cross(nj, n);
    float l = length(t);
    float slope = length(cross(n, up));                 // sin of the surface slope
    // |t . up| is sin(slope) x cos(angle to the fall line)
    float c = l > 1e-4 ? abs(dot(t, up)) / (l * max(slope, 1e-3)) : 0.0;
    return qz_smooth(0.8, 0.93, c) * qz_smooth(0.5, 0.8, slope);
}

// The open cracks of both joint sets at a point (shared by the material and geology's
// qz_niche, so the trees grow in the cracks the rock draws). q the planet-fixed lattice point,
// ja and jb the joint phases (m), warp the 8 m warp noise at q, n the surface normal, fp the
// footprint (m; with hit, the root zone, see qz_cracks). Returns (coverage along A, along B, weight of A, weight of B); the length
// mask (32 m cells, mean 0.5) is returned in mc, B taking its complement.
float4 qz_crack_terms(LatticePoint3 q, float ja, float jb, float3 n_ja, float3 n_jb, float3 n, float3 up, float warp, float fp, bool hit, out float mc)
{
    int3 blk = q.p >> 15;
    uint sblk = qz_hash(blk.x * 73856093 ^ blk.y * 19349663 ^ blk.z * 83492791, 0x1f2bu);
    float wmc = qz_w(64.0, fp);
    mc = wmc > 0.0 ? 0.5 + 0.5 * clamp(2.5 * qz_noise(q, 13u, QZ_SLOT_CRMASK).x, -1.0, 1.0) : 0.5;
    mc = lerp(0.5, mc, wmc);
    float sa = qz_cr_steep(n_ja, n, up);
    float sb = qz_cr_steep(n_jb, n, up);
    float ca = sa > 0.0 ? qz_cracks(ja / QZ_CRA + 0.08 * warp, QZ_CRA, 16, sblk ^ 0x4c3bu, fp, hit) : 0.0;
    float cb = sb > 0.0 ? qz_cracks(jb / QZ_CRB + 0.08 * warp, QZ_CRB, 32, sblk ^ 0x7a91u, fp, hit) : 0.0;
    return float4(ca, cb, sa, sb);
}

QzOut quartzite_eval(QzIn i)
{
    QzOut o;
    float fp = i.fp;
    float3 grad = float3(0.0, 0.0, 0.0);
    float sig2 = 0.0;

    // ---- beds: warped phase (thickness varies 0.6 to 2.4 m along and across)
    float kw = qz_keep(i, 8.0);
    float4 nw = (kw > 0.0 ? kw * qz_noise(i.q, 11u, QZ_SLOT_WARP) : float4(0.0, 0.0, 0.0, 0.0)) + i.cs_warp; // 8 m cells
    float warp = nw.x;
    float s = i.bed + 0.35 * QZ_BED * warp;
    float u = s / QZ_BED;
    float k = floor(u);
    float fu = u - k;
    float wb = (i.off & QZ_OFF_BEDS) != 0u ? 0.0 : qz_w(QZ_BED, fp);
    float tone = (float(qz_hash(qz_wrap(int(k), 64), 0x5157u) >> 8u) / 8388607.5 - 1.0) * QZ_BED_TONE;
    float kp = floor(s / QZ_PKG);
    float tp = (float(qz_hash(qz_wrap(int(kp), 8), 0x9a3du) >> 8u) / 8388607.5 - 1.0) * QZ_PKG_TONE;
    // The packages' angle on a face comes from the bed dip, which is still a guess (30 deg),
    // and from 2 km on they drew diagonal stripes across whole faces where the photo shows
    // joints and chutes. The caller fades them out with distance until the dip is measured.
    float wpk = (i.off & QZ_OFF_PKG) != 0u ? 0.0 : qz_w(QZ_PKG, fp) * i.pkg_on;
    float lum = (1.0 + wb * tone) * (1.0 + wpk * tp);
    // steps: 12 m packages (risers leaning back about 12 deg, blocks between the major
    // joints), the 1.5 m beds within them (blocks between the joints), each faded by footprint
    uint bpk = qz_hash(qz_wrap(int(floor(i.ja / QZ_MJA)), 8) * 7919 + qz_wrap(int(floor(i.jb / QZ_MJB)), 16), 0x6b1du) ^ qz_hash(qz_wrap(int(kp), 8), 0x11u);
    uint bbd = qz_hash(qz_wrap(int(floor(i.ja / QZ_JA)), 64) * 7919 + qz_wrap(int(floor(i.jb / QZ_JB)), 64), 0x2c7fu) ^ qz_hash(qz_wrap(int(k), 64), 0x23u);
    float3 n_pkg = i.n_geo;
    o.stair_comp = 1.0;
    if (wpk > 0.0)
    {
        n_pkg = normalize(lerp(i.n_geo, qz_stairs(i.n_geo, i.up, i.n_bed, s / QZ_PKG, fp / QZ_PKG, bpk, 0.1), wpk));
        o.stair_comp = lerp(1.0, qz_stair_comp(i.n_geo, i.n_bed, 0.1, i), wpk);
    }
    o.n_macro = n_pkg;
    if (wb > 0.0)
    {
        o.n_macro = normalize(lerp(n_pkg, qz_stairs(n_pkg, i.up, i.n_bed, u, fp / QZ_BED, bbd, 0.05), wb));
        o.stair_comp *= lerp(1.0, qz_stair_comp(n_pkg, i.n_bed, 0.05, i), wb);
    }
    // joint blocks: the face broken into blocks between the open cracks (8 m along A, 7 m along
    // B, 6 m along the bed normal), each a facet tilted up to QZ_BLK_TILT by its hash. This
    // does not depend on the provisional dip's look the way the packages did, and it carries
    // the 2 to 15 m shading the far faces lacked. The tilts are zero-mean; their slope
    // variance joins sigma2, whose shading compensation keeps the mean light.
    float sig2_blk = 0.0;
    float wbk = (i.off & QZ_OFF_BLOCKS) != 0u ? 0.0 : qz_w(QZ_BLK, fp);
    if (wbk > 0.0)
    {
        uint hb = qz_hash(qz_wrap(int(floor(i.ja / QZ_CRA)), 16) * 7919 + qz_wrap(int(floor(i.jb / QZ_CRB)), 32) * 104729 + qz_wrap(int(floor(i.bed / 6.0)), 16), 0x3b5du);
        float t1 = (float(hb & 0xffffu) / 32767.5 - 1.0) * QZ_BLK_TILT;
        float t2 = (float(hb >> 16u) / 32767.5 - 1.0) * QZ_BLK_TILT;
        float3 nm = o.n_macro;
        float3 bu = cross(nm, i.up);
        float lu = length(bu);
        bu = lu > 1e-4 ? bu / lu : float3(1.0, 0.0, 0.0);
        float3 bv = cross(nm, bu);
        o.n_macro = normalize(nm + wbk * (t1 * bu + t2 * bv));
        sig2 += wbk * wbk * 2.0 * QZ_BLK_TILT * QZ_BLK_TILT / 3.0;
        sig2_blk = sig2;
    }
    // parting lines at the bed boundaries
    float dpart = min(fu, 1.0 - fu) * QZ_BED;
    float cpart = qz_line(dpart, QZ_PART_W, QZ_BED, fp);
    float r_part = (i.off & QZ_OFF_BEDS) != 0u ? 1.0 : 1.0 - QZ_PART_D * cpart;
    float e_part = (i.off & QZ_OFF_BEDS) != 0u ? 1.0 : 1.0 - QZ_PART_D * QZ_PART_W / QZ_BED;

    // ---- joints: two sets, wiggly, present along half their length (mask mean 0.5)
    // (each term switched off by i.off skips its work, so the switches also measure cost)
    bool j_on = (i.off & QZ_OFF_JOINTS) == 0u;
    // noises whose weight is 0 at this footprint are skipped (the results are the same)
    float jw = j_on && fp < max(QZ_MJA, QZ_MJB) ? qz_noise(i.q, 10u, QZ_SLOT_WIGGLE).x : 0.0; // 4 m cells, wiggle
    float ua = i.ja / QZ_JA + 0.15 * jw;
    float ub = i.jb / QZ_JB + 0.15 * jw;
    float da = abs(ua - round(ua)) * QZ_JA;
    float db = abs(ub - round(ub)) * QZ_JB;
    float wm = qz_w(2.0, fp);                                       // mask scale 2 m
    // the B masks are the same noise call's x derivative, scaled to the value's spread
    // (uncorrelated with it: stw_materials test quartzite_derivative_masks), one call per pair
    float ma = 0.5, mb = 0.5;
    if (j_on && wm > 0.0)
    {
        float4 nj = qz_noise(i.q, 9u, QZ_SLOT_JMASK_A);
        ma = 0.5 + 0.5 * clamp(2.5 * nj.x, -1.0, 1.0);
        mb = 0.5 + 0.5 * clamp(2.5 * QZ_DMASK * 512.0 * nj.y, -1.0, 1.0);
    }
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
    float wmm = qz_w(8.0, fp);
    // their length masks are the y and z derivatives of the 8 m warp (same scale, uncorrelated
    // with it and each other: quartzite_derivative_masks), so they cost no noise call
    float mma = j_on ? saturate(0.17 + 2.0 * QZ_DMASK * 2048.0 * nw.y) : 0.0;
    float mmb = j_on ? saturate(0.17 + 2.0 * QZ_DMASK * 2048.0 * nw.z) : 0.0;
    mma = lerp(QZ_MJ_SHARE_B, mma, wmm);
    mmb = lerp(QZ_MJ_SHARE_B, mmb, wmm);
    float r_mj = (1.0 - QZ_MJOINT_D * mma * qz_line(dma, QZ_MJOINT_W, QZ_MJA, fp)) * (1.0 - QZ_MJOINT_D * mmb * qz_line(dmb, QZ_MJOINT_W, QZ_MJB, fp));
    float e_mj = (1.0 - QZ_MJOINT_D * QZ_MJ_SHARE_B * QZ_MJOINT_W / QZ_MJA) * (1.0 - QZ_MJOINT_D * QZ_MJ_SHARE_B * QZ_MJOINT_W / QZ_MJB);

    // ---- open cracks and chutes: the far structure (vv014 at 6 km shows near-vertical dark
    // lines 1 to 3 m wide, tens of metres apart, broken along their length). Both joint sets
    // carry them, each only where its trace on the drawn surface runs within about 30 deg of
    // the fall line (a set whose trace runs across the face would draw bedding-like stripes).
    // One crack per cell of the phase (8 m along A, 7 m along B), placed and sized by integer
    // hashes, wiggled by the 8 m warp, present along half its length (32 m mask cells, mean
    // 0.5; B takes the mask's complement). The phases repeat every 128 and 224 m (reduced in
    // f64 for f32 precision), so the hashes also take the planet-fixed 128 m block.
    float r_cr = 1.0;
    float e_cr = 1.0;
    if ((i.off & QZ_OFF_CRACKS) == 0u)
    {
        float mc;
        float4 ct = qz_crack_terms(i.q, i.ja, i.jb, i.n_ja, i.n_jb, i.n_geo, i.up, warp, fp, false, mc);
        float ca = ct.x, cb = ct.y, sa = ct.z, sb = ct.w;
        // darkness from the slot's shading at the current sun (shadowed openings read near black)
        float da_c = qz_crack_dark(i.n_ja, i);
        float db_c = qz_crack_dark(i.n_jb, i);
        r_cr = (1.0 - da_c * sa * mc * ca) * (1.0 - db_c * sb * (1.0 - mc) * cb);
        float wm_c = QZ_CR_W0 + 0.5 * QZ_CR_W1;
        e_cr = (1.0 - da_c * 0.5 * sa * wm_c / QZ_CRA) * (1.0 - db_c * 0.5 * sb * wm_c / QZ_CRB);
    }

    // ---- lichen: half the surface, patches 0.25 to 4 m (octaves w 6, 8, 10)
    // (explicit octaves: as loops over w = 6 + 2k these two terms took 17 ms on the L40S)
    bool l_on = (i.off & QZ_OFF_LICHEN) == 0u;
    float2 l6 = l_on ? qz_octave(i.q_drip, 6u, QZ_SLOT_LICHEN, fp, qz_keep(i, 0.25)) : float2(0.0, 0.0);
    float2 l8 = l_on ? qz_octave(i.q_drip, 8u, QZ_SLOT_LICHEN + 1u, fp, qz_keep(i, 1.0)) : float2(0.0, 0.0);
    float2 l10 = l_on ? qz_octave(i.q_drip, 10u, QZ_SLOT_LICHEN + 2u, fp, qz_keep(i, 4.0)) : float2(0.0, 0.0);
    // weight cell / 2: more on the larger patches. (lf_soft below reads l10 alone, without its
    // coarse share: its weight is 0 wherever the 4 m octave has one, since that needs fp < 0.25 m.)
    float vl = 0.125 * l6.x + 0.5 * l8.x + 2.0 * l10.x + i.cs_lichen;
    float al = 0.125 * l6.y + 0.5 * l8.y + 2.0 * l10.y;
    // Patch edges sharp where the patches are resolved (the transition a fixed share of the
    // resolved spread); where only the 4 m octave is, it shifts the lichen share softly
    // (0.5 +- about 0.3), so a far face is grey with streaks, not camouflage. Both are
    // symmetric about 0.5, so the mean is kept.
    float lf_sharp = al > 1e-4 ? saturate(0.5 + vl / (0.12 * al + 1e-4)) : 0.5;
    float lf_soft = saturate(0.5 + 0.6 * l10.x);
    float lf = lerp(lerp(0.5, lf_soft, saturate(l10.y)), lf_sharp, saturate(4.0 * l8.y * 0.5));
    float3 r_lichen = lerp(QZ_BARE, QZ_LICHEN, lf);

    // ---- varnish streaks down the vertical: across noise at 0.5 to 8 m (w 7, 9, 11), fading
    // in and out along their length over 8 to 16 m
    bool v_on = (i.off & QZ_OFF_VARNISH) == 0u;
    float2 s7 = v_on ? qz_octave(i.q_streak, 7u, QZ_SLOT_STREAK, fp, qz_keep(i, 0.5)) : float2(0.0, 0.0);
    float2 s9 = v_on ? qz_octave(i.q_streak, 9u, QZ_SLOT_STREAK + 1u, fp, qz_keep(i, 2.0)) : float2(0.0, 0.0);
    float2 s11 = v_on ? qz_octave(i.q_streak, 11u, QZ_SLOT_STREAK + 2u, fp, qz_keep(i, 8.0)) : float2(0.0, 0.0);
    float vs = s7.x + s9.x + s11.x + i.cs_streak;
    float as_ = s7.y + s9.y + s11.y;
    float st = as_ > 1e-4 ? saturate(0.5 + 2.5 * vs / as_) : 0.5;
    st = lerp(0.5, st, saturate(as_));
    float wfd = qz_w(16.0, fp);
    float kf = qz_keep(i, 16.0);
    float nf = (v_on && wfd > 0.0 && kf > 0.0 ? kf * qz_noise(i.q, 12u, QZ_SLOT_FADE).x : 0.0) + i.cs_fade;
    float fd = v_on && wfd > 0.0 ? 0.5 + 0.5 * clamp(2.0 * nf, -1.0, 1.0) : 0.5;
    fd = lerp(0.5, fd, wfd);
    float3 r_var = 1.0 - QZ_STREAK_D * st * fd * (1.0 - QZ_VARNISH);
    float3 e_var = 1.0 - QZ_STREAK_D * 0.25 * (1.0 - QZ_VARNISH);

    // ---- micro-relief 3 cm to 1 m (w 3..8); the same noise below 25 cm (w 3..6) is the grain
    // tone (bumps catch light and lose lichen: lighter)
    float g = 0.0;
    for (uint w = 3u; w <= 8u; w++)
    {
        float cell = float(1u << w) / 256.0;
        float ww = (i.off & QZ_OFF_GRAIN) != 0u ? 0.0 : qz_w(cell, fp);
        if (ww > 0.0)
        {
            float k = ww * qz_keep(i, cell);
            if (k > 0.0)
            {
                float4 r = qz_noise(i.q, w, QZ_SLOT_RELIEF + w - 3u);
                if (w <= 6u)
                    g += k * QZ_GRAIN * r.x;
                float hamp = 0.5 * QZ_RELIEF * cell;      // height amplitude (m)
                grad += (k * hamp * 256.0) * r.yzw;       // per unit -> per metre
            }
            sig2 += ww * ww * 0.25 * QZ_RELIEF * QZ_RELIEF;
        }
    }
    g += i.cs_grain;
    grad += i.cs_grad;
    lum += g;

    if ((i.off & QZ_OFF_LICHEN) != 0u) r_lichen = float3(1.0, 1.0, 1.0);
    if ((i.off & QZ_OFF_VARNISH) != 0u) r_var = e_var;
    if ((i.off & QZ_OFF_CRACKS) != 0u) r_cr = e_cr;
    if ((i.off & QZ_OFF_JOINTS) != 0u) { r_ja = e_ja; r_jb = e_jb; r_mj = e_mj; }
    if ((i.off & QZ_OFF_GRAIN) != 0u) { lum -= g; grad = float3(0.0, 0.0, 0.0); sig2 = sig2_blk; }
    float3 ratio = lum * r_part * r_ja * r_jb * r_mj * r_cr * r_lichen * r_var / (e_part * e_ja * e_jb * e_mj * e_cr * e_var);
    o.ratio = ratio;
    o.grad = grad;
    o.sigma2 = sig2;
    return o;
}

// Decoupled octaves (materials-0008): the coarse shares of the smooth octaves at a half-resolution
// sample (footprint i.fp), for quartzite_eval's pixels around it (QzIn.cs_*). Terms switched
// off by i.off give 0, as quartzite_eval's own octaves do.
QzCoarse quartzite_coarse(QzIn i)
{
    QzCoarse o;
    float fp = i.fp;
    float3 up = i.up;
    float4 z = float4(0.0, 0.0, 0.0, 0.0);
    o.warp = qz_cs_octave(i.q, 11u, QZ_SLOT_WARP, fp, 0.0, up);
    o.lichen = z;
    if ((i.off & QZ_OFF_LICHEN) == 0u)
        o.lichen = 0.125 * qz_cs_octave(i.q_drip, 6u, QZ_SLOT_LICHEN, fp, 0.75, up)
                 + 0.5 * qz_cs_octave(i.q_drip, 8u, QZ_SLOT_LICHEN + 1u, fp, 0.75, up)
                 + 2.0 * qz_cs_octave(i.q_drip, 10u, QZ_SLOT_LICHEN + 2u, fp, 0.75, up);
    o.streak = z;
    o.fade = z;
    if ((i.off & QZ_OFF_VARNISH) == 0u)
    {
        o.streak = qz_cs_octave(i.q_streak, 7u, QZ_SLOT_STREAK, fp, 1.0, up)
                 + qz_cs_octave(i.q_streak, 9u, QZ_SLOT_STREAK + 1u, fp, 1.0, up)
                 + qz_cs_octave(i.q_streak, 11u, QZ_SLOT_STREAK + 2u, fp, 1.0, up);
        o.fade = qz_cs_octave(i.q, 12u, QZ_SLOT_FADE, fp, 0.0, up);
    }
    o.grain = z;
    o.grad = float3(0.0, 0.0, 0.0);
    if ((i.off & QZ_OFF_GRAIN) == 0u)
    {
        for (uint w = 3u; w <= 8u; w++)
        {
            float4 r = qz_cs_octave(i.q, w, QZ_SLOT_RELIEF + w - 3u, fp, 0.0, up);
            if (w <= 6u)
                o.grain += QZ_GRAIN * r;
            // r.yzw is c x gradient per metre; the relief's height amplitude is 0.5 RELIEF cell
            o.grad += (0.5 * QZ_RELIEF * float(1u << w) / 256.0) * r.yzw;
        }
    }
    return o;
}
