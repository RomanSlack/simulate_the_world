//! What a pixel holding many plants returns (ADR 0118): mean colour, visible shadow, the
//! contrast that survives filtering, and the ragged skyline. One function for every layer that
//! draws vegetation too small to draw plant by plant. CPU twin of
//! `shaders/include/veg_aggregate.slang`.
//!
//! Model: spheroid crowns (radius `r`, half height `b`, centre `hc` above the ground) on a random
//! point process over a slope, as in Li and Strahler (1992) and Strahler and Jupp (1990). A
//! vertical scaling makes the crowns spheres. The ground terms are the closed forms the stand
//! already used. The crown terms are new: the stand took the average of a whole lit sphere, but
//! an oblique view of a dense stand only shows crown tops, which are lit. Here the visible disc of
//! one crown is integrated with 12 points, each weighted by the chance that no other crown hides
//! it from the eye, and from the sun. No constant of the direct term is fitted.
//! `tests/veg_aggregate.rs` checks all of it against brute-force ray tracing.

use glam::Vec3;
use std::f32::consts::PI;

/// Crown shape in metres: radius, half height, height of the centre above the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VegForm {
    pub r: f32,
    pub b: f32,
    pub hc: f32,
}

/// What the camera sees of one stand. Shares are of the pixel.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VegView {
    /// Visible ground, and the part of it in the sun.
    pub gv: f32,
    pub kg: f32,
    /// Sky visibility of the visible ground.
    pub dg: f32,
    /// Sunlit crown surface.
    pub crown_lit: f32,
    /// Crown direct term per unit normal irradiance: share times mean cosine.
    pub kc_dir: f32,
    /// The same on the far side of crowns, for transmitted sun.
    pub kc_tr: f32,
    /// Crown sky term, and the rest of the crowns' surroundings (other crowns and ground).
    pub kc_sky: f32,
    pub kc_fill: f32,
    /// Correlation area of the light and dark pattern, in the image plane at the plants (m2).
    pub area: f32,
}

impl VegView {
    /// Share of the pixel in shadow, on crowns and on the ground.
    pub fn shadow(&self) -> f32 {
        (1.0 - self.kg - self.crown_lit).clamp(0.0, 1.0)
    }
}

/// Crown centres (over pi, unit spheres) that block a ray leaving height `z` at zenith cosine `c`.
fn blockers(z: f32, c: f32, s: f32) -> f32 {
    let q = (1.0 - z * z).max(0.0).sqrt();
    let w = if z >= s { 2.0 * q } else if z <= -s { 2.0 / c } else { (1.0 + c * q - z * s) / c };
    0.5 * w * if z > 0.0 { q } else { 1.0 }
}

const GAUSS4: [(f32, f32); 4] = [(-0.861_136_3, 0.347_854_85), (-0.339_981_04, 0.652_145_15), (0.339_981_04, 0.652_145_15), (0.861_136_3, 0.347_854_85)];
const GAUSS3: [(f32, f32); 3] = [(-0.774_596_7, 0.555_555_6), (0.0, 0.888_888_9), (0.774_596_7, 0.555_555_6)];

/// Shares and light terms of a stand. `cover`: crown cover per unit of sloped surface (map-view
/// cover through [`veg_surface_cover`]). `v` to the camera, `l` to the sun, `n` ground normal.
pub fn veg_view(cover: f32, f: VegForm, v: Vec3, l: Vec3, n: Vec3, up: Vec3) -> VegView {
    let nl = l.dot(n);
    if cover <= 1e-4 {
        return VegView { gv: 1.0, kg: if nl > 0.0 { 1.0 } else { 0.0 }, dg: 1.0, area: f.r * f.r, ..VegView::default() };
    }
    let s = f.r / f.b;
    let sc = |d: Vec3, k: f32| (d + up * (d.dot(up) * (k - 1.0))).normalize();
    let (v2, l2, n2) = (sc(v, s), sc(l, s), sc(n, 1.0 / s));
    let la = -(1.0 - cover.min(0.999)).ln() * n2.dot(up).max(0.05) / n.dot(up).max(0.2);
    let cv = v2.dot(n2).max(0.03);
    let cl = l2.dot(n2).max(0.03);
    let (sv, sl) = ((1.0 - cv * cv).max(0.0).sqrt(), (1.0 - cl * cl).max(0.0).sqrt());
    let sunny = l2.dot(n2) > 0.0 && nl > 0.0;
    // Ground: sun and view shadows of a crown with their overlap (Wanner, Li and Strahler 1995).
    let tau = la / cv;
    let gv = (-tau).exp();
    let shift = ((v2 - n2 * cv) / cv - (l2 - n2 * l2.dot(n2)) / cl).length(); // of the shadows, per unit height
    let (secs, tts) = (1.0 / cv + 1.0 / cl, v2.cross(l2).dot(n2) / (cv * cl));
    let h_r = f.hc / f.b * n2.dot(up).max(0.05);
    let ct = (h_r * (shift * shift + tts * tts).sqrt() / secs).min(1.0);
    let t = ct.acos();
    let o = (t - t.sin() * ct) * secs / PI;
    let kg = if sunny { (-la * (secs - o)).exp().min(gv) } else { 0.0 };
    // Sky over the visible ground: gaps at three zeniths, raised because a visible point already
    // has one open direction (exponent fitted to the ray traced reference).
    let mut dg = 0.0;
    for (mu, w) in [(0.8873f32, 0.493), (0.5, 0.444), (0.1127, 0.063)] {
        let c = mu * s / (mu * mu * s * s + 1.0 - mu * mu).sqrt();
        dg += w * (-la / c).exp();
    }
    let dg = dg.powf(0.95 - 0.3 * ((s - 0.33) / 0.42).clamp(0.0, 1.0));
    // Crowns: the disc of one crown as the eye sees it, u up its face and w across.
    let e1 = if sv > 1e-3 { (n2 - v2 * v2.dot(n2)).normalize() } else { n2.cross(if n2.x.abs() < 0.9 { Vec3::X } else { Vec3::Y }).normalize() };
    let e2 = v2.cross(e1);
    let span = (5.0 / tau.max(1e-3)).powf(2.0 / 3.0).min(2.0); // the part of the disc a dense stand shows
    let cd = 0.5 * s / (0.25 * s * s + 0.75).sqrt(); // 60 degrees from the zenith, for the sky
    let sd = (1.0 - cd * cd).sqrt();
    let (mut seen, mut dir, mut tr, mut lit, mut sky) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
    for (gu, wu) in GAUSS4 {
        let u = 1.0 - span * 0.5 * (1.0 - gu);
        let hw = (1.0 - u * u).max(0.0).sqrt();
        for (gw, ww) in GAUSS3 {
            let w = hw * gw;
            let m = e1 * u + e2 * w + v2 * (1.0 - u * u - w * w).max(0.0).sqrt();
            let z = m.dot(n2).clamp(-1.0, 1.0);
            let (av, al) = (blockers(z, cv, sv), blockers(z, cl, sl));
            let disc = (1.0 - z * z).max(0.0);
            let common = disc.min(av).min(al);
            let x = (0.25 * shift * (1.0 - z)).min(1.0);
            let share = 1.0 - (2.0 / PI) * (x.asin() + x * (1.0 - x * x).sqrt());
            let pv = (-la * av).exp() * wu * ww * hw;
            let pj = pv * (-la * (al - common - (av.min(al) - common) * share).max(0.0)).exp();
            let nr = sc(m, s);
            let c = nr.dot(l);
            seen += pv;
            if sunny {
                if c > 0.0 {
                    dir += pj * c;
                    lit += pj;
                } else {
                    tr -= pj * c;
                }
            }
            sky += pv * 0.5 * (1.0 + nr.dot(n)) * (-la * (blockers(z, cd, sd) - disc).max(0.0)).exp();
        }
    }
    let k = (1.0 - gv) / seen.max(1e-12);
    let kc_sky = sky * k;
    let vz = v.dot(up).clamp(0.0, 1.0);
    let tall = (vz * vz + (f.b / f.r).powi(2) * (1.0 - vz * vz)).sqrt();
    VegView { gv, kg, dg, crown_lit: lit * k, kc_dir: dir * k, kc_tr: tr * k, kc_sky, kc_fill: 1.0 - gv - kc_sky, area: veg_area(f.r, tall, tau) }
}

/// Correlation area of the pattern (m2). Fitted to box-filtered ray traced stands.
fn veg_area(r: f32, tall: f32, tau: f32) -> f32 {
    r * r * PI * 1.05 * tall.sqrt() / (1.0 + 2.0 * tau)
}

/// Cover per unit of sloped surface from map-view cover: the same crowns on more ground.
pub fn veg_surface_cover(cover: f32, cos_slope: f32) -> f32 {
    1.0 - (1.0 - cover.min(0.999)).powf(cos_slope.max(0.2))
}

/// Light in terrain's shade units: `sun` per unit normal irradiance (visibility included), `sky`.
#[derive(Clone, Copy, Debug)]
pub struct VegLight {
    pub sun: Vec3,
    pub sky: Vec3,
}

/// The light a measured albedo page was reduced to: horizontal irradiance 1, clear noon sky.
pub fn veg_ref_light(cos_sun: f32) -> VegLight {
    VegLight { sun: Vec3::splat(0.85 / cos_sun), sky: Vec3::splat(0.15) }
}

/// Terrain's own shading of a white surface.
pub fn veg_open_light(lt: VegLight, l: Vec3, n: Vec3, up: Vec3) -> Vec3 {
    lt.sun * l.dot(n).max(0.0) + lt.sky * (0.6 + 0.4 * n.dot(up))
}

/// Light on the parts of a stand. Multiply `ground` by the ground's reflectance, `crown` by the
/// crowns' reflectance and `through` by their transmittance. `*_sun`: the sunlit parts alone.
#[derive(Clone, Copy, Debug, Default)]
pub struct VegTerms {
    pub ground: Vec3,
    pub crown: Vec3,
    pub through: Vec3,
    pub ground_sun: Vec3,
    pub crown_sun: Vec3,
}

/// `alb`: the stand's own mean reflectance, for the light its parts throw on each other.
pub fn veg_terms(w: &VegView, lt: VegLight, l: Vec3, n: Vec3, up: Vec3, alb: Vec3) -> VegTerms {
    let fill = alb * (lt.sun * l.dot(up).max(0.0) + lt.sky);
    let sky = lt.sky * (0.6 + 0.4 * n.dot(up));
    let ground_sun = lt.sun * (w.kg * l.dot(n).max(0.0));
    let crown_sun = lt.sun * w.kc_dir;
    VegTerms {
        ground: ground_sun + (sky * w.dg + fill * (1.0 - w.dg)) * w.gv,
        crown: crown_sun + lt.sky * w.kc_sky + fill * w.kc_fill,
        through: lt.sun * w.kc_tr,
        ground_sun,
        crown_sun,
    }
}

/// Reflectances that give back a measured albedo: `ground`, `crown`, `leaf` (transmittance).
#[derive(Clone, Copy, Debug)]
pub struct VegMatter {
    pub ground: Vec3,
    pub crown: Vec3,
    pub leaf: Vec3,
}

/// Takes the shadow out of a satellite albedo once. The page holds crowns, ground **and their
/// noon shadows** seen from straight above; `at_ref` is the stand at that geometry
/// ([`veg_view`] with v = up, l = noon sun, level ground) and `occ` its share of the pixel.
/// Bounds on the ground keep it soil or litter; what they cut goes to ground and crowns alike, so
/// the mean is exact.
pub fn veg_unshadow(alb: Vec3, m: VegMatter, at_ref: &VegView, cos_sun: f32, occ: f32, lo: f32, hi: f32) -> VegMatter {
    let up = Vec3::Z;
    let l = Vec3::new((1.0 - cos_sun * cos_sun).max(0.0).sqrt(), 0.0, cos_sun);
    let t = veg_terms(at_ref, veg_ref_light(cos_sun), l, up, up, alb);
    let crowns = (m.crown * t.crown + m.leaf * t.through) * occ;
    let den = t.ground * occ + Vec3::splat(1.0 - occ);
    let g = ((alb - crowns) / den.max(Vec3::splat(1e-6))).clamp(Vec3::splat(lo), Vec3::splat(hi));
    let k = alb / (g * den + crowns).max(Vec3::splat(1e-9));
    VegMatter { ground: g * k, crown: m.crown * k, leaf: m.leaf * k }
}

/// A pixel of the stand: its mean, and the mean of its sunlit and shaded parts.
#[derive(Clone, Copy, Debug, Default)]
pub struct VegPixel {
    pub mean: Vec3,
    pub lit: Vec3,
    pub shade: Vec3,
    /// Share of the pixel that is sunlit.
    pub share: f32,
}

pub fn veg_pixel(w: &VegView, t: &VegTerms, m: &VegMatter) -> VegPixel {
    let mean = m.ground * t.ground + m.crown * t.crown + m.leaf * t.through;
    let share = (1.0 - w.shadow()).clamp(0.0, 1.0);
    let sun = m.ground * t.ground_sun + m.crown * t.crown_sun;
    // Both parts get the light that is not direct sun; only the lit part gets the sun.
    let shade = mean - sun;
    VegPixel { mean, lit: if share > 1e-3 { shade + sun / share } else { mean }, shade, share }
}

/// Standard deviation left after averaging over a square pixel of side `foot` metres, as a share
/// of the unfiltered one.
pub fn veg_keep(area: f32, foot: f32) -> f32 {
    (area / (area + foot * foot)).sqrt()
}

/// Amplitude (standard deviation) of a noise octave of wavelength `lam`, so that octaves summed
/// from any wavelength up to infinity hold exactly what [`veg_keep`] says survives half of it.
pub fn veg_octave(area: f32, lam: f32) -> f32 {
    let k = |f: f32| area / (area + f * f);
    (k(0.5 * lam) - k(lam)).max(0.0).sqrt()
}

/// Sunlit share of one pixel: `share` moved by unit noise `z` holding `keep` of the pattern's
/// standard deviation. The mean over z is `share` exactly (probit identity), so texture never
/// changes the far colour.
pub fn veg_lit_share(share: f32, keep: f32, z: f32) -> f32 {
    let q = (0.5 * PI * (keep * keep).min(0.98)).sin();
    let s = (q / (1.0 - q)).sqrt();
    let a = (2.0 * share - 1.0).clamp(-0.9999, 0.9999).atanh() / 0.851;
    0.5 + 0.5 * (0.851 * (a * (1.0 + s * s).sqrt() + s * z)).tanh()
}

/// Share of the sky hidden by crowns at height `z` metres above a ridge of curvature radius
/// `bend` (m) seen edge on. Average over a pixel's height for its alpha.
pub fn veg_skyline(cover: f32, f: VegForm, z: f32, bend: f32) -> f32 {
    let lam = -(1.0 - cover.min(0.999)).ln() / (PI * f.r * f.r);
    // A sight line at height z over the crest meets the crowns' height range twice, on each side.
    let mut blocked = 0.0;
    let lo = z.max(f.hc - f.b).max(0.0);
    let top = f.hc + f.b;
    if lo >= top {
        return 0.0;
    }
    let (s0, s1) = ((2.0 * bend * (lo - z)).sqrt(), (2.0 * bend * (top - z)).sqrt());
    for (g, w) in GAUSS4 {
        let s = s0 + (s1 - s0) * 0.5 * (1.0 + g);
        let h = (z + s * s / (2.0 * bend) - f.hc) / f.b;
        blocked += 0.5 * w * 2.0 * f.r * (1.0 - h * h).max(0.0).sqrt();
    }
    1.0 - (-lam * 2.0 * (s1 - s0) * blocked).exp()
}
