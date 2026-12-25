//! Light in vegetation, from one leaf to a whole canopy: the CPU twin of
//! `shaders/include/foliage.slang` (same names without `fol_`, same arithmetic).
//! Derivation, sources and measured error: `docs/research/foliage-light.md`.
//!
//! Units are the engine's forward shade: every function returns pi x radiance per unit of
//! *normal* sun irradiance (multiply by S) or per unit of sky irradiance (multiply by K).
//! `x` is always dot(direction to the sun, direction to the eye): 1 at the hot spot.
//! `r`, `t`: hemispheric reflectance and transmittance of one leaf without its gloss.

use std::f32::consts::PI;

pub type C = [f32; 3];

fn map2(a: C, b: C, f: impl Fn(f32, f32) -> f32) -> C {
    std::array::from_fn(|i| f(a[i], b[i]))
}
fn dot(a: C, b: C) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Schlick's Fresnel term for F0 0.04 (leaf wax, n 1.5).
pub fn schlick(c: f32) -> f32 {
    let m = (1.0 - c).clamp(0.0, 1.0);
    let m2 = m * m;
    0.04 + 0.96 * m2 * m2 * m
}

/// (sin a + (pi - a) cos a) / pi with a = acos(x): 1 facing, 0 opposite. The even part is a
/// series, so no acos; within 0.002.
pub fn lambert_arc(x: f32) -> f32 {
    let x2 = x * x;
    0.5 * x + 0.3186 + x2 * (0.1538 + 0.0257 * x2)
}

/// Mean pi x radiance of the leaves, needles or blades of a cluster too small to resolve, all
/// orientations equally likely. Any convex Lambert body seen at random orientation has this
/// phase function (the Lambert sphere's), so flat leaves and round needles share it.
pub fn phase(r: C, t: C, x: f32) -> C {
    let (a, b) = (lambert_arc(x), lambert_arc(-x));
    map2(r, t, |r, t| 2.0 / 3.0 * (r * a + t * b))
}

/// The wax gloss of the same cluster: mirrors at random orientation scatter evenly but for
/// Fresnel at the half angle. Add to [`phase`] (colourless).
pub fn phase_gloss(x: f32) -> f32 {
    0.25 * schlick((0.5 + 0.5 * x).max(0.0).sqrt())
}

/// One resolved leaf. `n` is the side facing the eye; `a` the wax roughness (GGX alpha).
pub fn leaf(n: C, l: C, v: C, r: C, t: C, a: f32) -> C {
    let (nl, nv) = (dot(n, l), dot(n, v).max(1e-3));
    // what the wax lets through: 1 less the lobe's own albedo, so a white leaf keeps 0.87 to 1.01
    let body = nl.abs() * (1.0 - 0.5 * (1.0 - a) * (schlick(nl.abs()) - 0.04));
    let mut o = if nl > 0.0 { r } else { t }.map(|c| c * body);
    if nl > 0.0 {
        let hv = (0.5 + 0.5 * dot(l, v)).max(1e-6).sqrt();
        let nh = ((nl + nv) / (2.0 * hv)).min(1.0);
        let a2 = a * a;
        let d = nh * nh * (a2 - 1.0) + 1.0;
        let vis = nl * (nv * (1.0 - a) + a) + nv * (nl * (1.0 - a) + a);
        let spec = nl * 0.5 * a2 * schlick(hv) / (d * d * vis);
        o = o.map(|c| c + spec);
    }
    o
}

/// One needle, blade or stem thinner than a pixel, `axis` its direction: mean over its
/// visible width, without gloss.
pub fn fibre_body(axis: C, l: C, v: C, r: C, t: C) -> C {
    let (cphi, cl, _) = fibre_angles(axis, l, v);
    let (a, b) = (lambert_arc(cphi), lambert_arc(-cphi));
    map2(r, t, |r, t| PI / 4.0 * cl * (r * a + t * b))
}

/// Its gloss: the surface lobe of Marschner et al. 2003, normalised as d'Eon et al. 2011.
/// `beta`: longitudinal width in units of sin(tilt), about the leaf's GGX alpha.
pub fn fibre_gloss(axis: C, l: C, v: C, beta: f32) -> f32 {
    let (cphi, cl, cv) = fibre_angles(axis, l, v);
    let s = (dot(axis, l) + dot(axis, v)) / beta;
    let hv = (0.5 + 0.5 * dot(l, v)).max(0.0).sqrt();
    0.3133 / beta * (-0.5 * s * s).exp() * (0.5 + 0.5 * cphi).max(0.0).sqrt() * schlick(hv) * cl / cv
}

fn fibre_angles(axis: C, l: C, v: C) -> (f32, f32, f32) {
    let (sl, sv) = (dot(axis, l), dot(axis, v));
    let (cl, cv) = ((1.0 - sl * sl).max(1e-4).sqrt(), (1.0 - sv * sv).max(1e-4).sqrt());
    (((dot(l, v) - sl * sv) / (cl * cv)).clamp(-1.0, 1.0), cl, cv)
}

/// What scattering inside a clump (needle shoot, leaf tuft) leaves of an element's
/// reflectance or transmittance: photon recollision, `p` the chance to meet the clump again.
/// `w`: albedo r + t of the element.
pub fn clump(w: C, p: f32) -> C {
    w.map(|w| (1.0 - p) / (1.0 - p * w))
}

/// First order of a clump toward the eye: the factor on the element's own [`phase`], the
/// clump's hot spot included. At x = 1 nothing the eye sees lies in the clump's own shade.
/// The mean over all directions is [`clump`] and up to 8% more for dark needles (sunlight
/// lands on the outer ones, which lose less), under 0.1% more at w = 1.
pub fn clump_one(w: C, p: f32, x: f32) -> C {
    let d = (2.0 - 2.0 * x).max(0.0).sqrt();
    let b = p * (0.171 / (0.16 + d) - 0.07);
    map2(clump(w, p), w, |k, w| k + b - 0.08 * p * w)
}

/// Sunlight on a resolved needle that has already met its own shoot, per unit normal sun
/// irradiance reaching the shoot. Multiply by r + t of the needle.
pub fn clump_fill(w: C, p: f32) -> C {
    w.map(|w| 0.25 * (1.0 - p) * p * w / (1.0 - p * w))
}

/// Between leaves at random orientation (`a`, from [`phase`]) and upright ones (`b`, from
/// [`fibre_body`] about the vertical), `erect` as in [`mu_leaf`].
pub fn lean(a: C, b: C, erect: f32) -> C {
    map2(a, b, |a, b| a + (b - a) * erect * (2.0 - erect))
}

/// Direction cosine as leaves see it: 0.5 mu / G(mu). `erect` = 1 - 2 x mean |n.up|, 0:
/// leaves at random orientation (G 0.5); 1: upright blades (G = 2/pi sin).
pub fn mu_leaf(mu: f32, erect: f32) -> f32 {
    let g = 0.5 + erect * (std::f32::consts::FRAC_2_PI * (1.0 - mu * mu).max(0.0).sqrt() - 0.5);
    0.5 * mu.max(0.02) / g.max(0.05)
}

/// Correlation of the way in and the way out (the hot spot, SAIL's model of it: Verhoef
/// 1998 after Kuusk 1991): 1 at x = 1, falling over an angle set by `kappa` = leaf width x
/// leaf area density (no unit). `m0`, `m`: cosines to the sun and the eye.
pub fn hot(m0: f32, m: f32, x: f32, kappa: f32) -> f32 {
    // distance between the two rays per unit of depth
    let d = (1.0 / (m0 * m0) + 1.0 / (m * m) - 2.0 * x / (m0 * m)).max(0.0).sqrt();
    let k = HOT_WIDTH * kappa;
    k / (k + d * m0 * m / (m0 + m))
}
/// Mean overlap length of a random leaf's shadow with itself, 0.3 widths, x G 0.5.
pub const HOT_WIDTH: f32 = 0.15;

/// Sun reaching a leaf the eye sees, `ts` and `tv` optical depths to the sun and the eye
/// through leaves (not `exp(-ts)`: a gap the eye looks through is one the sun uses too).
pub fn sun_seen(ts: f32, tv: f32, hot: f32) -> f32 {
    (hot * (ts * tv).sqrt() - ts).min(0.0).exp()
}

/// Light on a leaf at optical depth `tau` below the crown's surface that has already met
/// other leaves, per unit normal sun irradiance. Multiply by r + t. `ts`: optical depth
/// along the sun's ray. `w`: leaf albedo r + t.
pub fn fill_sun(w: C, tau: f32, ts: f32) -> C {
    let m0 = (tau / ts.max(1e-4)).clamp(0.05, 1.0);
    let direct = (-ts).exp();
    w.map(|w| {
        let g = (1.0 - w).max(0.0).sqrt();
        let a = 2.0 * g;
        let deep = (-a * tau).exp();
        let d = 1.0 / m0 - a;
        // both rays fade alike: the limit, tau deep
        let one = if d.abs() < 0.02 { tau * deep } else { (deep - direct) / d };
        let e = 1.0 / (1.0 + a * m0);
        e * m0 * (0.5 * (1.0 - g) * deep + w * one)
    })
}

/// Sky light on both faces of a leaf at optical depth `tau`, every order of scattering
/// included, per unit sky irradiance. `nu`: up component of the seen side's normal. `p`:
/// recollision of the needle's shoot (0 for single leaves).
pub fn sky(r: C, t: C, nu: f32, tau: f32, p: f32) -> C {
    let path = 2.0 * tau / (1.0 + 0.15 * tau);
    let near = 1.0 + 0.4 * p;
    map2(r, t, |r, t| {
        let g = (1.0 - r - t).max(0.0).sqrt();
        near * (-g * path).exp() / (1.0 + 1.15 * g) * (r * (1.0 + g * nu) + t * (1.0 - g * nu))
    })
}

/// Hapke's H for isotropic scattering, g = sqrt(1 - w).
fn h(m: f32, g: f32) -> f32 {
    (1.0 + 2.0 * m) / (1.0 + 2.0 * m * g)
}

/// A closed canopy under the sun, no leaf resolved: the sum over depth of `sun_seen` x
/// `one` + w x `fill_sun`. `one`: [`phase`] + [`phase_gloss`], or [`fibre`] about the
/// vertical for upright blades ([`lean`] between them), or `phase` x [`clump_one`] for needle
/// shoots. `w`: r + t (x [`clump`]). `m0`, `m`: cosines through [`mu_leaf`].
pub fn canopy_sun(one: C, w: C, m0: f32, m: f32, hot: f32) -> C {
    let single = m0 / (m0 + m - hot * (m0 * m).sqrt());
    let many = 0.25 * m0 / (m0 + m);
    map2(one, w, |one, w| {
        let g = (1.0 - w).max(0.0).sqrt();
        one * single + w * many * (h(m0, g) * h(m, g) - 1.0)
    })
}

/// The same canopy under the sky, per unit sky irradiance: the sum over depth of [`sky`].
/// `p`: recollision of the clumps, 0 for single leaves (a clump shows the eye the side the
/// eye's part of the sky lights).
pub fn canopy_sky(r: C, t: C, m: f32, erect: f32, p: f32) -> C {
    let nu = 0.667 * m * (1.0 - erect);
    map2(r, t, |r, t| {
        let g = (1.0 - r - t).max(0.0).sqrt();
        (r + t + g * nu * (r - t + p * (r + t))) / ((1.0 + 1.15 * g) * (1.0 + 2.0 * g * m))
    })
}

/// Cosine to the sun, or to the eye, on the face of a round crown of optical radius `deep`,
/// for [`canopy_sun`]: the face is a depth, not a sheet, so light grazes over the terminator.
pub fn crown_mu(ml: f32, deep: f32) -> f32 {
    let s = CROWN_SOFT / deep;
    0.5 * (ml + (ml * ml + 4.0 * s * s).sqrt())
}
pub const CROWN_SOFT: f32 = 0.85;

/// Alpha of a plant's shade: the luminance shares of straight (`s`) and bounced (`b`) sunlight as
/// two 5 bit numbers in [4, 8), exact in a half float (`fol_shares` takes the colours).
pub fn shares(s: f32, b: f32) -> f32 {
    let q = |x: f32| (31.0 * x.clamp(0.0, 1.0) + 0.5).floor();
    4.0 + (32.0 * q(s) + q(b)) / 256.0
}

/// The two shares of an alpha of 4 or more.
pub fn shares_of(a: f32) -> [f32; 2] {
    let q = ((a - 4.0) * 256.0 + 0.5).floor();
    let s = (q / 32.0).floor();
    [s / 31.0, (q - 32.0 * s) / 31.0]
}
