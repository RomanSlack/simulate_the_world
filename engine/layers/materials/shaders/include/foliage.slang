// Light in vegetation, from one leaf to a whole canopy. CPU twin and checks: src/foliage.rs;
// derivation, sources, measured error and call sites: docs/research/foliage-light.md. Functions only:
// include it after any bindings. No loops, no textures.
//
// Units are the forward shade: every function returns pi x radiance per unit of NORMAL sun
// irradiance (multiply by sun_w) or per unit of sky irradiance (multiply by sky_w).
//   x      dot(to the sun, to the eye): 1 at the hot spot
//   r, t   reflectance and transmittance of one leaf without gloss: the measured table's
//          reflectance less FOL_GLOSS, its transmittance as it is
//   w      r + t
//   tau    optical depth below the crown's surface, ts along the sun's ray, tv the eye's
//   p      recollision of a needle shoot (0.46 spruce, 0.35 fir), 0 for single leaves
// Resolved leaf:  sun_w * (vis * fol_leaf + w * fol_fill_sun) + sky_w * fol_sky
// Unresolved:     sun_w * fol_canopy_sun + sky_w * fol_canopy_sky
// The second is the first summed over depth, so a fade between them keeps the mean.

static const float FOL_GLOSS = 0.02;
static const float FOL_HOT_WIDTH = 0.15;
static const float FOL_CROWN_SOFT = 0.85;

// Schlick's Fresnel term for F0 0.04 (leaf wax, n 1.5).
float fol_schlick(float c)
{
    float m = saturate(1.0 - c);
    float m2 = m * m;
    return 0.04 + 0.96 * m2 * m2 * m;
}

// (sin a + (pi - a) cos a) / pi, a = acos(x): the odd half (x) and the even half (y); a Lambert
// body lit from x sends y + x, one lit through itself y - x.
float2 fol_arc(float x)
{
    float x2 = x * x;
    return float2(0.5 * x, 0.3186 + x2 * (0.1538 + 0.0257 * x2));
}

// Mean of a cluster of leaves, needles or blades at random orientation, without gloss.
float3 fol_phase(float3 r, float3 t, float x)
{
    float2 a = fol_arc(x);
    return (2.0 / 3.0) * (r * (a.y + a.x) + t * (a.y - a.x));
}

// Its gloss (colourless, add it): mirrors at random orientation scatter evenly but for Fresnel.
float fol_phase_gloss(float x)
{
    return 0.25 * fol_schlick(sqrt(max(0.5 + 0.5 * x, 0.0)));
}

// One resolved leaf. n: the side facing the eye; a: wax roughness (GGX alpha, 0.1 to 0.5).
float3 fol_leaf(float3 n, float3 l, float3 v, float3 r, float3 t, float a)
{
    float nl = dot(n, l), nv = max(dot(n, v), 1e-3);
    // what the wax lets through: 1 less the lobe's own albedo
    float3 body = (nl > 0.0 ? r : t) * (abs(nl) * (1.0 - 0.5 * (1.0 - a) * (fol_schlick(abs(nl)) - 0.04)));
    float hv = sqrt(max(0.5 + 0.5 * dot(l, v), 1e-6));
    float s = max(nl, 0.0);
    float nh = min((s + nv) / (2.0 * hv), 1.0);
    float a2 = a * a;
    float d = nh * nh * (a2 - 1.0) + 1.0;
    float vis = s * (nv * (1.0 - a) + a) + nv * (s * (1.0 - a) + a);
    return body + s * 0.5 * a2 * fol_schlick(hv) / (d * d * vis);
}

// cos of the azimuth between l and v about the axis, sines of the angles to the axis.
float3 fol_fibre_angles(float3 axis, float3 l, float3 v)
{
    float sl = dot(axis, l), sv = dot(axis, v);
    float cl = sqrt(max(1.0 - sl * sl, 1e-4)), cv = sqrt(max(1.0 - sv * sv, 1e-4));
    return float3(clamp((dot(l, v) - sl * sv) / (cl * cv), -1.0, 1.0), cl, cv);
}

// One needle, blade or stem thinner than a pixel: mean over its width, without gloss.
float3 fol_fibre_body(float3 axis, float3 l, float3 v, float3 r, float3 t)
{
    float3 g = fol_fibre_angles(axis, l, v);
    float2 a = fol_arc(g.x);
    return 0.785398 * g.y * (r * (a.y + a.x) + t * (a.y - a.x));
}

// Its gloss. beta: width along the axis in units of sin(tilt), about the leaf's GGX alpha.
float fol_fibre_gloss(float3 axis, float3 l, float3 v, float beta)
{
    float3 g = fol_fibre_angles(axis, l, v);
    float s = (dot(axis, l) + dot(axis, v)) / beta;
    float hv = sqrt(max(0.5 + 0.5 * dot(l, v), 0.0));
    return 0.3133 / beta * exp(-0.5 * s * s) * sqrt(max(0.5 + 0.5 * g.x, 0.0)) * fol_schlick(hv) * g.y / g.z;
}

// What scattering inside a shoot leaves of a needle's r or t; w: of the needle.
float3 fol_clump(float3 w, float p)
{
    return (1.0 - p) / (1.0 - p * w);
}

// First order of a shoot toward the eye, its own hot spot included: factor on fol_phase.
float3 fol_clump_one(float3 w, float p, float x)
{
    float d = sqrt(max(2.0 - 2.0 * x, 0.0));
    return fol_clump(w, p) + p * (0.171 / (0.16 + d) - 0.07 - 0.08 * w);
}

// Sunlight on a resolved needle that already met its own shoot, per unit normal irradiance
// reaching the shoot (multiply by w of the needle).
float3 fol_clump_fill(float3 w, float p)
{
    return 0.25 * (1.0 - p) * p * w / (1.0 - p * w);
}

// Between random (a: fol_phase) and upright leaves (b: fol_fibre_body about the vertical).
// erect = 1 - 2 x mean |n.up|: 0 random, 1 upright.
float3 fol_lean(float3 a, float3 b, float erect)
{
    return lerp(a, b, erect * (2.0 - erect));
}

// Cosine to the vertical as leaves see it, 0.5 mu / G(mu).
float fol_mu(float mu, float erect)
{
    float g = 0.5 + erect * (0.63662 * sqrt(max(1.0 - mu * mu, 0.0)) - 0.5);
    return 0.5 * max(mu, 0.02) / max(g, 0.05);
}

// Cosine to the sun, or to the eye, on the face of a round crown of optical radius deep: the
// face is a depth, not a sheet, so light grazes over the terminator.
float fol_crown_mu(float ml, float deep)
{
    float s = FOL_CROWN_SOFT / deep;
    return 0.5 * (ml + sqrt(ml * ml + 4.0 * s * s));
}

// Hot spot: how far the way in and the way out share their gaps, 1 at x = 1. kappa = leaf (or
// shoot) width x leaf area density. m0, m: cosines to the sun and the eye.
float fol_hot(float m0, float m, float x, float kappa)
{
    float d = sqrt(max(1.0 / (m0 * m0) + 1.0 / (m * m) - 2.0 * x / (m0 * m), 0.0));
    float k = FOL_HOT_WIDTH * kappa;
    return k / (k + d * m0 * m / (m0 + m));
}

// Sun reaching a leaf the eye sees, in place of exp(-ts).
float fol_sun_seen(float ts, float tv, float hot)
{
    return exp(min(hot * sqrt(ts * tv) - ts, 0.0));
}

// Sunlight on a leaf at depth tau that already met other leaves (multiply by w).
float3 fol_fill_sun(float3 w, float tau, float ts)
{
    float m0 = clamp(tau / max(ts, 1e-4), 0.05, 1.0);
    float3 g = sqrt(max(1.0 - w, 0.0));
    float3 a = 2.0 * g;
    float3 deep = exp(-a * tau);
    float3 d = 1.0 / m0 - a;
    bool3 same = abs(d) < 0.02; // both rays fade alike: the limit, tau deep
    float3 one = select(same, tau * deep, (deep - exp(-ts)) / select(same, float3(1.0, 1.0, 1.0), d));
    return m0 / (1.0 + a * m0) * (0.5 * (1.0 - g) * deep + w * one);
}

// Sky light on both faces of a leaf at depth tau, every order included. nu: up component of
// the normal of the side seen.
float3 fol_sky(float3 r, float3 t, float nu, float tau, float p)
{
    float3 g = sqrt(max(1.0 - r - t, 0.0));
    float path = 2.0 * tau / (1.0 + 0.15 * tau);
    return (1.0 + 0.4 * p) * exp(-g * path) / (1.0 + 1.15 * g) * (r + t + g * nu * (r - t));
}

// A closed canopy or crown face, no leaf resolved. one: fol_phase + fol_phase_gloss,
// or fol_lean of it, or fol_phase x fol_clump_one + gloss x (1 - p) for shoots. w: r + t (x
// fol_clump for shoots). m0, m through fol_mu or fol_crown_mu.
float3 fol_canopy_sun(float3 one, float3 w, float m0, float m, float hot)
{
    float3 g = sqrt(max(1.0 - w, 0.0));
    float3 hh = (1.0 + 2.0 * m0) * (1.0 + 2.0 * m) / ((1.0 + 2.0 * m0 * g) * (1.0 + 2.0 * m * g));
    return one * (m0 / (m0 + m - hot * sqrt(m0 * m))) + w * (hh - 1.0) * (0.25 * m0 / (m0 + m));
}

// The same canopy under the sky.
float3 fol_canopy_sky(float3 r, float3 t, float m, float erect, float p)
{
    float3 w = r + t;
    float3 g = sqrt(max(1.0 - w, 0.0));
    float nu = 0.667 * m * (1.0 - erect);
    return (w + g * nu * (r - t + p * w)) / ((1.0 + 1.15 * g) * (1.0 + 2.0 * g * m));
}

// Alpha of a plant's shade (trees_broadleaf.surface): how much of it is sunlight that came
// straight, and sunlight by way of other leaves or the ground. A blocker takes the first; only a
// shadow over the whole neighbourhood (cloud, mountain) takes the second. Two 5 bit shares in
// [4, 8), exact in a half float; plain writers keep 1 + the straight share.
float fol_shares(float3 straight, float3 bounced, float3 sky)
{
    const float3 y = float3(0.25, 0.6, 0.15);
    float all = max(dot(straight + bounced + sky, y), 1e-8);
    return 4.0 + (32.0 * floor(31.0 * saturate(dot(straight, y) / all) + 0.5) + floor(31.0 * saturate(dot(bounced, y) / all) + 0.5)) / 256.0;
}

// The two shares (x straight, y bounced) of an alpha of 4 or more.
float2 fol_shares_of(float a)
{
    float q = floor((a - 4.0) * 256.0 + 0.5);
    float s = floor(q / 32.0);
    return float2(s, q - 32.0 * s) / 31.0;
}
