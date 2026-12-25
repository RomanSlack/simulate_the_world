// Land colour on mountain slopes (ADR 0104): everything that is neither bare rock nor trees.
//
// 1. The albedo pages hold satellite band reflectances (red 645, green 555, blue 469 nm). Read as
//    linear Rec.709 they make vegetation emerald: the bands sample the green peak and the red trough
//    of chlorophyll, the eye integrates over them. bands_to_rgb (materials, ADR 0117) converts them,
//    here and nowhere else.
// 2. slope_cover: the 30 m colour becomes living ground: green forbs, curing grass, low brush and
//    bare soil, chosen by measured greenness, aspect, and noise averaged along the fall line, so
//    chutes, rills and scars run downhill. Its mean stays the measured colour.
// Planet-fixed: noise on the ECEF lattice (2^-8 m units), each octave gone before 2 px (ADR 0010).

#include "procgen.slang"
#include "bands.slang"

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

// Rounded tops with dark creases between them (one tap of |noise|): plants of about `2^(w - 8)` m
// seen from outside. Same scaling as fall_noise.
float4 crown_noise(float3 rel, int3 cu, float3 cs, uint w, float foot, out float keep)
{
    float4 s = fall_noise(rel, cu, cs, float3(0.0, 0.0, 0.0), w, 1, 0.0, foot, keep);
    float side = s.x < 0.0 ? -1.0 : 1.0;
    return float4(1.55 * (abs(s.x) - 0.80 * keep), 1.55 * side * s.yzw);
}

// 1 where the measured colour is as dark as forest and closed brush.
float cover_closed(float3 rho)
{
    return 1.0 - smoothstep(0.055, 0.090, dot(rho, float3(0.2126, 0.7152, 0.0722)));
}

// From this many metres per pixel closed cover is the measured colour itself: every octave it still
// shows (16 m and finer) is under two pixels.
static const float CLOSED_FLAT_M = 8.0;

// rho: the measured colour (bands_to_rgb of the page). n: shading normal, up: ellipsoid up, sun: to the
// sun, foot: metres per pixel along the ground's worse axis.
// dr: drainage window texel (log2 area / 16, relief 0.5 + m / 80, downhill east and north), neutral
// where there is no window.
// skip: leave out what cannot change the result (STW_SLOPE_SKIP=0 evaluates all of it, for timing).
float3 slope_cover(float3 rho, float4 dr, float3 rel, int3 cu, float3 cs, float3 n, float3 up, float3 sun, float foot, bool skip)
{
    float nu = dot(n, up);
    float3 east = normalize(cross(float3(0.0, 0.0, 1.0), up));
    float3 north = cross(up, east);
    // The fall line of the 100 m surface where the window has it: the same at every level of
    // detail, so streaks neither turn nor pop as the mesh refines.
    float3 fall = lerp((n - up * nu) / max(sqrt(saturate(1.0 - nu * nu)), 0.02), east * dr.z + north * dr.w, saturate(1.5 * length(dr.zw)));
    float3 down = normalize(fall - n * dot(fall, n) + n * 1e-5);
    float sn = sqrt(saturate(1.0 - nu * nu));

    // Closed cover (forest and brush measure dark, open grass and soil bright): no soil and no dry
    // grass shows. The far stand reads its trees from this pixel's colour, a bright streak is a hole.
    // What only moves moisture and stone is not evaluated there.
    float closed = cover_closed(rho);
    bool open = closed < 1.0 || !skip;

    float kp, kc = 0.0, kr, kb, kt;
    float4 patch = float4(0.0, 0.0, 0.0, 0.0), chute = float4(0.0, 0.0, 0.0, 0.0);
    if (open)
    {
        patch = fall_noise(rel, cu, cs, down, 16u, 1, 0.0, foot, kp);       // 256 m: stands of one cover
        chute = fall_noise(rel, cu, cs, down, 14u, 3, 64.0, foot, kc);      // 64 m wide avalanche chutes
    }
    float4 rill = fall_noise(rel, cu, cs, down, 12u, 2, 14.0, foot, kr);    // 16 m rills and brush stringers
    float4 clump = crown_noise(rel, cu, cs, 10u, foot, kb);                 // brush crowns of 2 to 3 m
    float4 tuft = crown_noise(rel, cu, cs, 9u, foot, kt);                   // tussocks and forbs of about 1 m

    // Stone chutes: thin lines down the fall line, the zero set of 128 m noise averaged over 360 m.
    float rib = clamp((dr.y - 0.5) * 80.0 / 14.0, -1.0, 1.0);
    float kl = 0.0;
    float4 vein = float4(0.0, 0.0, 0.0, 0.0);
    float stony = smoothstep(0.42, 0.60, sn) * smoothstep(-0.2, 0.9, patch.x + 0.5 * rib);
    if (stony > 0.0 && open)
        vein = fall_noise(rel, cu, cs, down, 15u, 3, 128.0, foot, kl);

    // Moisture: measured greenness, less on south and west faces, more in the wet lines.
    float3 band = rgb_to_bands(rho);
    float green = (band.g - band.r) / max(band.g + band.r, 1e-3);
    float aspect = dot(n, -0.80 * north - 0.60 * east) / max(sn, 0.2) * smoothstep(0.1, 0.45, sn);
    float line_ = 0.55 * chute.x + 0.45 * rill.x;
    float m0 = 0.64 + 1.5 * (green - 0.06) - 0.16 * aspect;
    // Water: valleys gather it (area in cells of 19 m, 4 to 256 cells: swale to creek), ribs shed it.
    float area = dr.x * 16.0;
    float wet = smoothstep(3.0, 7.5, area + 0.7 * rill.x);
    float moist = m0 + 0.16 * wet - 0.13 * rib + 0.10 * patch.x + 0.13 * line_ + 0.05 * tuft.x;

    // Threshold widths take the unresolved octaves' spread, so far pixels keep the mean cover.
    float lost = sqrt(0.08 + 0.35 * (1.0 - kc) + 0.35 * (1.0 - kr) + 0.5 * (1.0 - kb));
    float cured = 1.0 - smoothstep(0.30 - 0.16 * lost, 0.62 + 0.16 * lost, moist);
    float bz = 0.62 * clump.x + 0.45 * rill.x + 0.30 * chute.x + 0.22 * tuft.x + 3.2 * (moist - 0.66) + 0.45;
    float brush = smoothstep(-0.55 * lost, 0.35 + 0.75 * lost, bz - 0.15);
    float sz = -0.60 * rill.x - 0.35 * chute.x + 0.45 * tuft.x + 0.30 * clump.x + 2.6 * (0.36 - moist) + 0.8 * (sn - 0.62);
    float soil = smoothstep(0.15 - 0.4 * lost, 1.0 + 0.8 * lost, sz);
    cured *= 1.0 - closed;
    soil *= 1.0 - closed;
    brush = lerp(brush, 1.0, closed);

    float3 forb = float3(0.080, 0.100, 0.036);
    float3 straw = float3(0.240, 0.182, 0.092);
    float3 shrub = float3(0.042, 0.053, 0.020);
    float3 earth = float3(0.170, 0.127, 0.084);
    float3 c = lerp(forb, straw, cured);
    c *= 1.0 + 0.16 * tuft.x + 0.07 * clump.x;
    c = lerp(c, earth * (1.0 + 0.14 * tuft.x), soil);
    c = lerp(c, shrub * (1.0 + 0.26 * clump.x + 0.12 * tuft.x), brush);
    // The chutes: grey broken stone 3 to 9 m wide, no plants, ragged by the 4 m and 1 m octaves;
    // where a pixel is wider than the chute it takes its share.
    float half_w = 0.045 + 0.035 * chute.x + 0.030 * clump.x;
    float soft = 0.03 + foot / 90.0;
    float3 vg = vein.yzw - n * dot(vein.yzw, n);
    stony *= 1.0 - smoothstep(0.20, 0.45, abs(dot(vg, down)) / max(length(vg), 1e-4)); // it runs down, not across
    float stone = kl * stony * (1.0 - closed) * saturate((half_w + soft - abs(vein.x)) / (2.0 * soft)) * min(1.0, 0.09 / soft);
    c = lerp(c, float3(0.150, 0.133, 0.108) * (1.0 + 0.30 * tuft.x), stone);
    brush *= 1.0 - stone;
    // Relief of the plants: clumps and tussocks have a lit and a shaded side.
    float3 g = clump.yzw * (0.25 + 0.75 * brush) * 0.07 + tuft.yzw * 0.10 + rill.yzw * 0.05;
    c *= clamp(1.0 - dot(g - n * dot(g, n), sun), 0.45, 1.6);

    // The pattern is a ratio to the model's own mean, so the ground averages to the measured colour,
    // hue included: what the coarser levels show. That mean, given the moisture of the 100 m
    // surroundings, is a fit to the noise model above (layers/terrain/tools/slope_cover_mean.py).
    float m1 = m0 + 0.16 * smoothstep(3.0, 7.5, area) - 0.13 * rib + 0.10 * patch.x;
    float br0 = lerp(1.0 / (1.0 + exp(-4.955 * (m1 - 0.639))), 1.0, closed);
    float so0 = (1.0 - closed) * 0.997 / (1.0 + exp(-3.526 * (0.126 - m1) - 1.315 * (sn - 0.62)));
    float cu0 = (1.0 - closed) / (1.0 + exp(-11.336 * (0.485 - m1)));
    float3 mean = lerp(lerp(lerp(forb, straw, cu0), earth, so0), shrub, br0);
    // It fades to that mean as pixels outgrow the plants and streaks.
    float amp = 1.0 - 0.85 * smoothstep(0.9, 3.0, foot);
    c = rho * lerp(float3(1.0, 1.0, 1.0), clamp(c / mean, 0.35, 2.4), amp);
    return c;
}
