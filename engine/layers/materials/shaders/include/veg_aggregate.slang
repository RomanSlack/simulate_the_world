// What a pixel holding many plants returns (ADR 0118). GPU twin of src/veg_aggregate.rs: method,
// sources and accuracy there; tests/veg_aggregate.rs checks both. No bindings, no `continue` or
// `break`. All names start with veg_ or Veg, so any pass can include it.

#ifndef VEG_AGGREGATE_SLANG
#define VEG_AGGREGATE_SLANG

static const float VEG_PI = 3.14159265;

// Shares of the pixel and light terms of one stand (field notes in the Rust twin).
struct VegView
{
    float gv;        // visible ground
    float kg;        // the part of it in the sun
    float dg;        // sky visibility of the visible ground
    float crown_lit; // sunlit crown surface
    float kc_dir;    // crowns, direct, per unit normal irradiance
    float kc_tr;     // crowns, sun coming through from the far side
    float kc_sky;    // crowns, sky
    float kc_fill;   // crowns, light from other crowns and ground
    float area;      // correlation area of the light and dark pattern (m2, image plane)
};

// Share of the pixel in shadow, on crowns and on the ground.
float veg_shadow(VegView w)
{
    return saturate(1.0 - w.kg - w.crown_lit);
}

float3 veg_squash(float3 d, float3 up, float k)
{
    return normalize(d + up * (dot(d, up) * (k - 1.0)));
}

// Crown centres (over pi, unit spheres) that block a ray leaving height z at zenith (c, s).
float veg_blockers(float z, float c, float s)
{
    float q = sqrt(max(1.0 - z * z, 0.0));
    float w = z >= s ? 2.0 * q : (z <= -s ? 2.0 / c : (1.0 + c * q - z * s) / c);
    return 0.5 * w * (z > 0.0 ? q : 1.0);
}

// cover: crown cover per unit of sloped surface (veg_surface_cover). form: crown radius, half
// height, height of the centre (m). v to the camera, l to the sun, n ground normal, up vertical.
VegView veg_view(float cover, float3 form, float3 v, float3 l, float3 n, float3 up)
{
    VegView o;
    float nl = dot(l, n);
    o.gv = 1.0;
    o.kg = nl > 0.0 ? 1.0 : 0.0;
    o.dg = 1.0;
    o.crown_lit = 0.0;
    o.kc_dir = 0.0;
    o.kc_tr = 0.0;
    o.kc_sky = 0.0;
    o.kc_fill = 0.0;
    o.area = form.x * form.x;
    if (cover > 1e-4)
    {
        float s = form.x / form.y;
        float3 v2 = veg_squash(v, up, s), l2 = veg_squash(l, up, s), n2 = veg_squash(n, up, 1.0 / s);
        float la = -log(1.0 - min(cover, 0.999)) * max(dot(n2, up), 0.05) / max(dot(n, up), 0.2);
        float cl0 = dot(l2, n2);
        float cv = max(dot(v2, n2), 0.03), cl = max(cl0, 0.03);
        float sv = sqrt(max(1.0 - cv * cv, 0.0)), sl = sqrt(max(1.0 - cl * cl, 0.0));
        bool sunny = cl0 > 0.0 && nl > 0.0;
        // ground
        float tau = la / cv;
        o.gv = exp(-tau);
        float shift = length((v2 - n2 * cv) / cv - (l2 - n2 * cl0) / cl);
        float secs = 1.0 / cv + 1.0 / cl;
        float tts = dot(cross(v2, l2), n2) / (cv * cl);
        float ct = min(form.z / form.y * max(dot(n2, up), 0.05) * sqrt(shift * shift + tts * tts) / secs, 1.0);
        float t = acos(ct);
        float ov = (t - sin(t) * ct) * secs / VEG_PI;
        o.kg = sunny ? min(exp(-la * (secs - ov)), o.gv) : 0.0;
        float dg = 0.0;
        const float3 mu3 = float3(0.8873, 0.5, 0.1127), wm3 = float3(0.493, 0.444, 0.063);
        for (int i = 0; i < 3; i++)
        {
            float c = mu3[i] * s / sqrt(mu3[i] * mu3[i] * s * s + 1.0 - mu3[i] * mu3[i]);
            dg += wm3[i] * exp(-la / c);
        }
        o.dg = pow(max(dg, 1e-20), 0.95 - 0.3 * saturate((s - 0.33) / 0.42));
        // crowns: 4 x 3 points over the disc of one crown as the eye sees it
        float3 e1 = sv > 1e-3 ? normalize(n2 - v2 * dot(v2, n2)) : normalize(cross(n2, abs(n2.x) < 0.9 ? float3(1.0, 0.0, 0.0) : float3(0.0, 1.0, 0.0)));
        float3 e2 = cross(v2, e1);
        float span = min(pow(5.0 / max(tau, 1e-3), 2.0 / 3.0), 2.0);
        float cd = 0.5 * s / sqrt(0.25 * s * s + 0.75);
        float sd = sqrt(1.0 - cd * cd);
        // The face is symmetric across: a point's height, and all that hangs on it, is the same at +w and
        // -w, so the 12 points need 8 evaluations (per row: the middle one, halved, and the outer pair).
        const float4 gu = float4(-0.8611363, -0.33998104, 0.33998104, 0.8611363);
        const float4 wu = float4(0.34785485, 0.65214515, 0.65214515, 0.34785485);
        float seen = 0.0, dir = 0.0, tr = 0.0, lit = 0.0, sky = 0.0;
        for (int k = 0; k < 8; k++)
        {
            float u = 1.0 - span * 0.5 * (1.0 - gu[k / 2]);
            float hw = sqrt(max(1.0 - u * u, 0.0));
            float w = hw * ((k & 1) == 0 ? 0.0 : 0.7745967);
            float3 m = e1 * u + v2 * sqrt(max(1.0 - u * u - w * w, 0.0));
            float3 mw = e2 * w;
            float z = clamp(dot(m, n2), -1.0, 1.0);
            float av = veg_blockers(z, cv, sv), al = veg_blockers(z, cl, sl);
            float disc = max(1.0 - z * z, 0.0);
            float common = min(min(disc, av), al);
            float x = min(0.25 * shift * (1.0 - z), 1.0);
            float share = 1.0 - (2.0 / VEG_PI) * (asin(x) + x * sqrt(max(1.0 - x * x, 0.0)));
            float pv = exp(-la * av) * wu[k / 2] * ((k & 1) == 0 ? 0.4444444 : 0.5555556) * hw;
            float pj = pv * exp(-la * max(al - common - (min(av, al) - common) * share, 0.0));
            float3 na = veg_squash(m + mw, up, s), nb = veg_squash(m - mw, up, s);
            float2 c = float2(dot(na, l), dot(nb, l));
            seen += 2.0 * pv;
            if (sunny)
            {
                dir += pj * (max(c.x, 0.0) + max(c.y, 0.0));
                tr += pj * (max(-c.x, 0.0) + max(-c.y, 0.0));
                lit += pj * ((c.x > 0.0 ? 1.0 : 0.0) + (c.y > 0.0 ? 1.0 : 0.0));
            }
            sky += pv * 0.5 * (2.0 + dot(na, n) + dot(nb, n)) * exp(-la * max(veg_blockers(z, cd, sd) - disc, 0.0));
        }
        float q = (1.0 - o.gv) / max(seen, 1e-12);
        o.kc_dir = dir * q;
        o.kc_tr = tr * q;
        o.crown_lit = lit * q;
        o.kc_sky = sky * q;
        o.kc_fill = 1.0 - o.gv - o.kc_sky;
        float vz = saturate(dot(v, up));
        float tall = sqrt(vz * vz + (1.0 - vz * vz) / (s * s));
        o.area = form.x * form.x * VEG_PI * 1.05 * sqrt(tall) / (1.0 + 2.0 * tau);
    }
    return o;
}

// A/B only (STW_SHRUBS_COST bit 4).
VegView veg_view_old(float cover, float3 form, float3 v, float3 l, float3 n, float3 up)
{
    VegView o;
    float nl = dot(l, n);
    o.gv = 1.0;
    o.kg = nl > 0.0 ? 1.0 : 0.0;
    o.dg = 1.0;
    o.crown_lit = 0.0;
    o.kc_dir = 0.0;
    o.kc_tr = 0.0;
    o.kc_sky = 0.0;
    o.kc_fill = 0.0;
    o.area = form.x * form.x;
    if (cover > 1e-4)
    {
        float s = form.x / form.y;
        float3 v2 = veg_squash(v, up, s), l2 = veg_squash(l, up, s), n2 = veg_squash(n, up, 1.0 / s);
        float la = -log(1.0 - min(cover, 0.999)) * max(dot(n2, up), 0.05) / max(dot(n, up), 0.2);
        float cl0 = dot(l2, n2);
        float cv = max(dot(v2, n2), 0.03), cl = max(cl0, 0.03);
        float sv = sqrt(max(1.0 - cv * cv, 0.0)), sl = sqrt(max(1.0 - cl * cl, 0.0));
        bool sunny = cl0 > 0.0 && nl > 0.0;
        // ground
        float tau = la / cv;
        o.gv = exp(-tau);
        float shift = length((v2 - n2 * cv) / cv - (l2 - n2 * cl0) / cl);
        float secs = 1.0 / cv + 1.0 / cl;
        float tts = dot(cross(v2, l2), n2) / (cv * cl);
        float ct = min(form.z / form.y * max(dot(n2, up), 0.05) * sqrt(shift * shift + tts * tts) / secs, 1.0);
        float t = acos(ct);
        float ov = (t - sin(t) * ct) * secs / VEG_PI;
        o.kg = sunny ? min(exp(-la * (secs - ov)), o.gv) : 0.0;
        float dg = 0.0;
        const float3 mu3 = float3(0.8873, 0.5, 0.1127), wm3 = float3(0.493, 0.444, 0.063);
        for (int i = 0; i < 3; i++)
        {
            float c = mu3[i] * s / sqrt(mu3[i] * mu3[i] * s * s + 1.0 - mu3[i] * mu3[i]);
            dg += wm3[i] * exp(-la / c);
        }
        o.dg = pow(max(dg, 1e-20), 0.95 - 0.3 * saturate((s - 0.33) / 0.42));
        // crowns: 4 x 3 points over the disc of one crown as the eye sees it
        float3 e1 = sv > 1e-3 ? normalize(n2 - v2 * dot(v2, n2)) : normalize(cross(n2, abs(n2.x) < 0.9 ? float3(1.0, 0.0, 0.0) : float3(0.0, 1.0, 0.0)));
        float3 e2 = cross(v2, e1);
        float span = min(pow(5.0 / max(tau, 1e-3), 2.0 / 3.0), 2.0);
        float cd = 0.5 * s / sqrt(0.25 * s * s + 0.75);
        float sd = sqrt(1.0 - cd * cd);
        const float4 gu = float4(-0.8611363, -0.33998104, 0.33998104, 0.8611363);
        const float4 wu = float4(0.34785485, 0.65214515, 0.65214515, 0.34785485);
        const float3 gw = float3(-0.7745967, 0.0, 0.7745967);
        const float3 ww = float3(0.5555556, 0.8888889, 0.5555556);
        float seen = 0.0, dir = 0.0, tr = 0.0, lit = 0.0, sky = 0.0;
        for (int k = 0; k < 12; k++)
        {
            float u = 1.0 - span * 0.5 * (1.0 - gu[k / 3]);
            float hw = sqrt(max(1.0 - u * u, 0.0));
            float w = hw * gw[k % 3];
            float3 m = e1 * u + e2 * w + v2 * sqrt(max(1.0 - u * u - w * w, 0.0));
            float z = clamp(dot(m, n2), -1.0, 1.0);
            float av = veg_blockers(z, cv, sv), al = veg_blockers(z, cl, sl);
            float disc = max(1.0 - z * z, 0.0);
            float common = min(min(disc, av), al);
            float x = min(0.25 * shift * (1.0 - z), 1.0);
            float share = 1.0 - (2.0 / VEG_PI) * (asin(x) + x * sqrt(max(1.0 - x * x, 0.0)));
            float pv = exp(-la * av) * wu[k / 3] * ww[k % 3] * hw;
            float pj = pv * exp(-la * max(al - common - (min(av, al) - common) * share, 0.0));
            float3 nr = veg_squash(m, up, s);
            float c = dot(nr, l);
            seen += pv;
            if (sunny)
            {
                dir += pj * max(c, 0.0);
                tr += pj * max(-c, 0.0);
                lit += c > 0.0 ? pj : 0.0;
            }
            sky += pv * 0.5 * (1.0 + dot(nr, n)) * exp(-la * max(veg_blockers(z, cd, sd) - disc, 0.0));
        }
        float q = (1.0 - o.gv) / max(seen, 1e-12);
        o.kc_dir = dir * q;
        o.kc_tr = tr * q;
        o.crown_lit = lit * q;
        o.kc_sky = sky * q;
        o.kc_fill = 1.0 - o.gv - o.kc_sky;
        float vz = saturate(dot(v, up));
        float tall = sqrt(vz * vz + (1.0 - vz * vz) / (s * s));
        o.area = form.x * form.x * VEG_PI * 1.05 * sqrt(tall) / (1.0 + 2.0 * tau);
    }
    return o;
}

// Cover per unit of sloped surface from map-view cover.
float veg_surface_cover(float cover, float cos_slope)
{
    return 1.0 - pow(1.0 - min(cover, 0.999), max(cos_slope, 0.2));
}

// Terrain's own shading of a white surface. sun: per unit normal irradiance, visibility included.
float3 veg_open_light(float3 sun, float3 sky, float3 l, float3 n, float3 up)
{
    return sun * max(dot(l, n), 0.0) + sky * (0.6 + 0.4 * dot(n, up));
}

// Light on the parts of a stand: times the ground's reflectance, the crowns' reflectance and the
// crowns' transmittance. *_sun: the direct part alone.
struct VegTerms
{
    float3 ground;
    float3 crown;
    float3 through;
    float3 ground_sun;
    float3 crown_sun;
};

// alb: the stand's mean reflectance, for the light its parts throw on each other.
VegTerms veg_terms(VegView w, float3 sun, float3 sky, float3 l, float3 n, float3 up, float3 alb)
{
    VegTerms t;
    float3 fill = alb * (sun * max(dot(l, up), 0.0) + sky);
    t.ground_sun = sun * (w.kg * max(dot(l, n), 0.0));
    t.crown_sun = sun * w.kc_dir;
    t.ground = t.ground_sun + (sky * ((0.6 + 0.4 * dot(n, up)) * w.dg) + fill * (1.0 - w.dg)) * w.gv;
    t.crown = t.crown_sun + sky * w.kc_sky + fill * w.kc_fill;
    t.through = sun * w.kc_tr;
    return t;
}

struct VegMatter
{
    float3 ground; // ground reflectance
    float3 crown;  // crown reflectance
    float3 leaf;   // crown transmittance
};

// Takes the noon shadow out of a satellite albedo once: the ground and crown reflectances that
// give `alb` back at the page's own geometry. at_ref: veg_view(cover on level ground, form, up,
// noon sun, up, up); cos_sun: of that sun; occ: share of the pixel the stand covers.
VegMatter veg_unshadow(float3 alb, VegMatter m, VegView at_ref, float cos_sun, float occ, float lo, float hi)
{
    float3 up = float3(0.0, 0.0, 1.0);
    float3 l = float3(sqrt(max(1.0 - cos_sun * cos_sun, 0.0)), 0.0, cos_sun);
    float3 one = float3(1.0, 1.0, 1.0);
    VegTerms t = veg_terms(at_ref, one * (0.85 / cos_sun), one * 0.15, l, up, up, alb);
    float3 crowns = (m.crown * t.crown + m.leaf * t.through) * occ;
    float3 den = t.ground * occ + one * (1.0 - occ);
    float3 g = clamp((alb - crowns) / max(den, one * 1e-6), one * lo, one * hi);
    float3 k = alb / max(g * den + crowns, one * 1e-9);
    VegMatter r;
    r.ground = g * k;
    r.crown = m.crown * k;
    r.leaf = m.leaf * k;
    return r;
}

struct VegPixel
{
    float3 mean;
    float3 lit;   // mean of the sunlit part
    float3 shade; // mean of the shaded part
    float share;  // sunlit share
};

VegPixel veg_pixel(VegView w, VegTerms t, VegMatter m)
{
    VegPixel p;
    p.mean = m.ground * t.ground + m.crown * t.crown + m.leaf * t.through;
    p.share = 1.0 - veg_shadow(w);
    float3 sun = m.ground * t.ground_sun + m.crown * t.crown_sun;
    p.shade = p.mean - sun;
    p.lit = p.share > 1e-3 ? p.shade + sun / p.share : p.mean;
    return p;
}

// Standard deviation left after averaging over a pixel of side `foot` metres (share of all of it).
float veg_keep(float area, float foot)
{
    return sqrt(area / (area + foot * foot));
}

// Standard deviation of a noise octave of wavelength lam: octaves from any wavelength up to
// infinity add up to veg_keep(area, half that wavelength).
float veg_octave(float area, float lam)
{
    return sqrt(max(area / (area + 0.25 * lam * lam) - area / (area + lam * lam), 0.0));
}

// Sunlit share of one pixel from unit noise z holding `keep` of the pattern's contrast. The mean
// over z is `share` exactly, so texture never shifts the far colour.
float veg_lit_share(float share, float keep, float z)
{
    float q = sin(0.5 * VEG_PI * min(keep * keep, 0.98));
    float s = sqrt(q / (1.0 - q));
    float a = atanh(clamp(2.0 * share - 1.0, -0.9999, 0.9999)) / 0.851;
    return 0.5 + 0.5 * tanh(0.851 * (a * sqrt(1.0 + s * s) + s * z));
}

// Share of the sky hidden by crowns z metres above a ridge of curvature radius bend (m), edge on.
float veg_skyline(float cover, float3 form, float z, float bend)
{
    float lam = -log(1.0 - min(cover, 0.999)) / (VEG_PI * form.x * form.x);
    float lo = max(max(z, form.z - form.y), 0.0), top = form.z + form.y;
    float s0 = sqrt(max(2.0 * bend * (lo - z), 0.0)), s1 = sqrt(max(2.0 * bend * (top - z), 0.0));
    const float4 gu = float4(-0.8611363, -0.33998104, 0.33998104, 0.8611363);
    const float4 wu = float4(0.34785485, 0.65214515, 0.65214515, 0.34785485);
    float blocked = 0.0;
    for (int i = 0; i < 4; i++)
    {
        float s = s0 + (s1 - s0) * 0.5 * (1.0 + gu[i]);
        float h = (z + s * s / (2.0 * bend) - form.z) / form.y;
        blocked += wu[i] * form.x * sqrt(max(1.0 - h * h, 0.0));
    }
    return lo >= top ? 0.0 : 1.0 - exp(-lam * 2.0 * (s1 - s0) * blocked);
}

#endif
