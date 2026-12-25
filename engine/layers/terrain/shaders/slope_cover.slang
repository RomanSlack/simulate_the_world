// Land colour on mountain slopes (ADR 0104): everything that is neither bare rock nor trees.
//
// 1. band_rgb: the albedo pages hold satellite band reflectances (red 650, green 555, blue 470 nm).
//    Read as linear Rec.709 they make vegetation emerald: the bands sample the narrow green peak
//    and the red trough of chlorophyll, the eye integrates over them. The matrix is the shrubs
//    lane's least squares over 12,205 NEON REDB canopy spectra (layers/shrubs/tools/band_to_rgb.py,
//    CIE 1931, D65). Smooth soil and rock spectra come out nearly unchanged (rows sum to about 1).
// 2. slope_cover: the 30 m colour becomes living ground: green forbs, curing grass, low brush and
//    bare soil, chosen by measured greenness, aspect, and noise averaged along the fall line, so
//    chutes, rills and scars run downhill. Its mean luminance stays the measured one.
// Planet-fixed: noise on the ECEF lattice (2^-8 m units), each octave gone before 2 px (ADR 0010).

#include "procgen.slang"

float3 band_rgb(float3 b)
{
    return max(float3(dot(b, float3(0.686, 0.504, -0.149)), dot(b, float3(0.020, 0.737, 0.227)), dot(b, float3(-0.257, -0.180, 1.527))),
               float3(0.004, 0.004, 0.003));
}

// 0 on the flats (valley-floor's ground), 1 on slopes steeper than about 14 degrees.
float slope_weight(float nu)
{
    return smoothstep(0.010, 0.030, 1.0 - nu);
}

LatticePoint3 slope_lattice(float3 rel, int3 cam_units, float3 cam_sub)
{
    float3 u = rel * 256.0 + cam_sub;
    float3 f = floor(u);
    LatticePoint3 q;
    q.p = cam_units + int3(f);
    q.sub = u - f;
    return q;
}

// Noise of wavelength 2^(w - 8) m averaged over `taps` points along the fall line, `step_m` apart:
// (value, gradient per wavelength), about unit SD, times its fade. keep: that fade.
float4 fall_noise(float3 rel, int3 cu, float3 cs, float3 down, uint w, int taps, float step_m, float foot, out float keep)
{
    float lam = exp2(float(w) - 8.0);
    keep = saturate((lam / foot - 2.0) * 0.5);
    float4 s = float4(0.0, 0.0, 0.0, 0.0);
    if (keep > 0.0)
    {
        OctaveSeed3 os;
        os.s = uint3(0x51c0e5u, 0x9d2c5680u, 0x7f4a7c15u) + w * uint3(0x9e3779b9u, 0x85ebca6bu, 0xc2b2ae35u);
        os.off = pcg3d(os.s);
        for (int k = 0; k < taps; k++)
            s += gnoise3(slope_lattice(rel + down * ((float(k) - 0.5 * float(taps - 1)) * step_m), cu, cs), w, os);
        s.yzw *= 256.0 * lam;
        s *= keep * 3.4 / sqrt(float(taps));
    }
    return s;
}

// rho: the measured colour (band_rgb of the page). n: shading normal, up: ellipsoid up, sun: to the
// sun, h: height (m), foot: metres per pixel along the ground's worse axis.
float3 slope_cover(float3 rho, float3 band, float3 rel, int3 cu, float3 cs, float3 n, float3 up, float3 sun, float h, float foot)
{
    float nu = dot(n, up);
    float w = slope_weight(nu);
    if (w <= 0.0)
        return rho;
    float3 down = -normalize(up - n * nu + n * 1e-5);
    float3 east = normalize(cross(float3(0.0, 0.0, 1.0), up));
    float3 north = cross(up, east);
    float sn = sqrt(saturate(1.0 - nu * nu));

    float kp, kc, kr, kb, kt;
    float4 patch = fall_noise(rel, cu, cs, down, 16u, 1, 0.0, foot, kp);    // 256 m: stands of one cover
    float4 chute = fall_noise(rel, cu, cs, down, 14u, 5, 44.0, foot, kc);   // 64 m wide avalanche chutes
    float4 rill = fall_noise(rel, cu, cs, down, 12u, 5, 11.0, foot, kr);    // 16 m rills and brush stringers
    float4 clump = fall_noise(rel, cu, cs, down, 10u, 2, 2.5, foot, kb);    // 4 m brush clumps
    float4 tuft = fall_noise(rel, cu, cs, down, 8u, 1, 0.0, foot, kt);      // 1 m tussocks and forbs

    // Moisture: measured greenness, less on south and west faces, more in the wet lines.
    float green = (band.g - band.r) / max(band.g + band.r, 1e-3);
    float aspect = dot(n, -0.80 * north - 0.60 * east) / max(sn, 0.2) * smoothstep(0.1, 0.45, sn);
    float line_ = 0.55 * chute.x + 0.45 * rill.x;
    float moist = 0.50 + 1.7 * (green - 0.10) - 0.20 * aspect + 0.10 * patch.x + 0.13 * line_ + 0.05 * tuft.x;

    // Threshold widths take the unresolved octaves' spread, so far pixels keep the mean cover.
    float lost = sqrt(0.08 + 0.35 * (1.0 - kc) + 0.35 * (1.0 - kr) + 0.5 * (1.0 - kb));
    float cured = 1.0 - smoothstep(0.30 - 0.16 * lost, 0.62 + 0.16 * lost, moist);
    float bz = 0.62 * clump.x + 0.45 * rill.x + 0.30 * chute.x + 0.22 * tuft.x + 3.2 * (moist - 0.62);
    float brush = smoothstep(-0.55 * lost, 0.35 + 0.75 * lost, bz - 0.15);
    float sz = -0.60 * rill.x - 0.35 * chute.x + 0.45 * tuft.x + 0.30 * clump.x + 2.6 * (0.36 - moist) + 1.1 * (sn - 0.55);
    float soil = smoothstep(0.15 - 0.4 * lost, 1.0 + 0.8 * lost, sz);

    float3 forb = float3(0.088, 0.104, 0.036);
    float3 straw = float3(0.225, 0.190, 0.095);
    float3 shrub = float3(0.042, 0.053, 0.020);
    float3 earth = float3(0.205, 0.160, 0.108);
    float3 c = lerp(forb, straw, cured);
    c *= 1.0 + 0.16 * tuft.x + 0.07 * clump.x;
    c = lerp(c, earth * (1.0 + 0.14 * tuft.x), soil);
    c = lerp(c, shrub * (1.0 + 0.10 * tuft.x), brush);
    // Relief of the plants: clumps and tussocks have a lit and a shaded side.
    float3 g = clump.yzw * (0.25 + 0.75 * brush) * 0.16 + tuft.yzw * 0.10 + rill.yzw * 0.05;
    c *= clamp(1.0 - dot(g - n * dot(g, n), sun), 0.45, 1.6);

    // The measured luminance holds the mean: scale by it over the model's own mean cover.
    float3 Yw = float3(0.2126, 0.7152, 0.0722);
    float m0 = 0.50 + 1.7 * (green - 0.10) - 0.20 * aspect;
    float cu0 = 1.0 - smoothstep(0.22, 0.70, m0);
    float so0 = 0.45 * smoothstep(-0.4, 1.4, 2.6 * (0.36 - m0) + 1.1 * (sn - 0.55));
    float br0 = smoothstep(-0.9, 1.2, 3.2 * (m0 - 0.62) - 0.15);
    float mean = dot(lerp(lerp(lerp(forb, straw, cu0), earth, so0), shrub, br0), Yw);
    c *= clamp(pow(dot(rho, Yw) / mean, 0.75), 0.55, 1.7);
    return lerp(rho, c, w);
}
