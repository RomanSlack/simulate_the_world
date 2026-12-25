//! What each vegetation pass returned for the same stand on 2026-12-24, against `veg_aggregate`
//! and ray traced crowns. Luminance only. The ports below follow the shaders line by line:
//! `trees-conifer/stand/shaders/stand.slang` (stand_fractions, kfix, kv), `shrubs.slang`
//! (crown_shade_mean, k_ref, cs_v, gsun), `grass.slang` (canopy_main), `steppe.slang` (the means past
//! its drawn plants). Terrain itself is Lambert: 1 in every column of radiance.
//! Run: `cargo run --release -p stw-materials --example veg_compare`
#[path = "../tests/support/crowns.rs"]
mod crowns;

use glam::Vec3;
use std::f32::consts::PI;
use stw_materials::veg_aggregate::*;

const UP: Vec3 = Vec3::Z;
const PX: f32 = 0.000_674; // radians per pixel: 40 degrees over 1080 rows

fn dir(zenith: f32, azimuth: f32) -> Vec3 {
    let (z, a) = (zenith.to_radians(), azimuth.to_radians());
    Vec3::new(z.sin() * a.sin(), z.sin() * a.cos(), z.cos())
}

struct Look {
    v: Vec3,
    l: Vec3,
    n: Vec3,
    s: f32, // sun, per unit normal irradiance
    k: f32, // sky
}

/// Bounds of the gap ground over the page (GAP_RATIO, shrubs/src).
const GAP: (f32, f32) = (0.4, 1.8);

/// Radiance over (albedo x Lambert), and the visible shadow share.
type Seen = (f32, f32);

fn open(g: &Look) -> f32 {
    g.s * g.l.dot(g.n).max(0.0) + g.k * (0.6 + 0.4 * g.n.z)
}

/// Shares and light terms of the stand's own closed forms.
struct Sphere {
    gv: f32,
    kg: f32,
    dir: f32,
    sky: f32,
    dg: f32,
    fill: f32,
    tr: f32,
    mutual: f32,
}

fn sphere(c: f32, f: VegForm, v: Vec3, l: Vec3, n: Vec3) -> Sphere {
    let w = veg_view(c, f, v, l, n, UP); // gv and kg are the stand's closed forms, unchanged
    let s = f.r / f.b;
    let sc = |d: Vec3, k: f32| (d + UP * (d.z * (k - 1.0))).normalize();
    let sec = |d: Vec3| 1.0 / sc(d, s).dot(sc(n, 1.0 / s)).max(0.05);
    let (sv, sl) = (sec(v), sec(l));
    let la = -w.gv.max(1e-12).ln() / sv;
    let e = |x: f32| if x < 1e-4 { 1.0 - 0.5 * x } else { (1.0 - (-x).exp()) / x };
    let joint = if l.dot(n) > 0.0 { (-w.kg.max(1e-12).ln()).max(la * sv) } else { la * (sv + sl) };
    let mutual = (e(joint) / e(la * sv)).min(1.0);
    let xi = v.dot(l).clamp(-1.0, 1.0).acos();
    let ph = |x: f32| (x.sin() + (PI - x) * x.cos()) / PI;
    let sky = (1.0 - w.gv) * 0.55 * (-0.5 * la).exp();
    let k = (1.0 - w.gv) * mutual * 2.0 / 3.0;
    Sphere { gv: w.gv, kg: w.kg, dir: k * ph(xi), sky, dg: (-1.6 * la).exp(), fill: 1.0 - w.gv - sky, tr: k * ph(PI - xi), mutual }
}

/// trees_conifer.stand past its drawn crowns. `pinned`: with the `kv` factor.
#[allow(clippy::too_many_arguments)]
fn stand(alb: f32, rho: f32, tau: f32, cover: f32, f: VegForm, g: &Look, l0: Vec3, pinned: bool) -> Seen {
    let terms = |p: &Sphere, s: f32, k: f32, l: Vec3, n: Vec3| {
        let fill = alb * (s * l.z.max(0.0) + k);
        let gr = p.kg * s * l.dot(n).max(0.0) + p.gv * p.dg * k * (0.6 + 0.4 * n.z) + p.gv * (1.0 - p.dg) * fill;
        (gr, rho * (p.dir * s + p.sky * k + p.fill * fill) + tau * p.tr * s)
    };
    let occ = cover.sqrt().max(cover / 0.9).min(1.0);
    let c_in = (cover / occ).min(0.9);
    let (q, c) = terms(&sphere(c_in, f, UP, l0, UP), 0.85 / l0.z, 0.15, l0, UP);
    let den = occ * q + 1.0 - occ;
    let rg = ((alb - occ * c) / den).clamp(0.01, 0.6);
    let kf = alb / (rg * den + occ * c);
    let p = sphere(veg_surface_cover(c_in, g.n.z), f, g.v, g.l, g.n);
    let (tg, tc) = terms(&p, g.s, g.k, g.l, g.n);
    let mean = occ * kf * (rg * tg + tc) + (1.0 - occ) * kf * rg * open(g);
    let kv = if pinned { (alb * open(g) / mean).clamp(0.25, 4.0) } else { 1.0 };
    let shadow = occ * (p.gv - p.kg + (1.0 - p.gv) * (1.0 - p.mutual * 0.5 * (1.0 + g.v.dot(g.l))));
    (mean * kv / (alb * open(g)), shadow)
}

/// shrubs.surface past its drawn crowns: canopy a_c, share s, patches of 0.92 cover, height h.
fn shrubs(alb: f32, a_c: f32, s: f32, h: f32, g: &Look) -> Seen {
    let c_in: f32 = 0.92;
    let occ = (s / c_in).min(1.0);
    let mean = |v: Vec3, n: Vec3, l: Vec3| {
        let e1 = v.cross(if v.z.abs() < 0.9 { Vec3::Z } else { Vec3::X }).normalize();
        let e2 = v.cross(e1);
        let (mut a, mut b, mut ws) = (0.0, 0.0, 0.0);
        for k in 0..7 {
            let t = k as f32 * PI / 3.0;
            let nc = if k == 6 { v } else { ((e1 * t.cos() + e2 * t.sin()) * 0.75 + v * (1.0f32 - 0.5625).sqrt()).normalize() };
            let w = (nc.dot(n) * 0.5 + 0.5).clamp(0.0, 1.0);
            let wk = 1.0 - c_in * (1.0 - w) * (1.0 - v.dot(n).clamp(0.0, 1.0));
            a += wk * nc.dot(l).max(0.0) * (1.0 - 0.8 * c_in * (1.0 - w));
            b += wk * (0.55 + 0.45 * nc.dot(n)) * (1.0 - 0.5 * c_in * (1.0 - w));
            ws += wk;
        }
        (a / ws, b / ws)
    };
    let cr = 0.9397f32;
    let gs = (1.0 - s).powf(1.0 / cr - 1.0);
    let k_ref = 0.85 * gs + 0.15 * (1.0 - 0.5 * s);
    let gap = alb * ((alb - s * a_c) / ((1.0 - s) * k_ref * alb)).clamp(GAP.0, GAP.1);
    let can = ((alb - (1.0 - s) * k_ref * gap) / s).clamp(0.7 * a_c, 1.6 * a_c);
    let sd = (g.l - g.n * g.l.dot(g.n)).normalize_or_zero();
    let m_ref = mean(g.n, g.n, g.n * cr + sd * (1.0 - cr * cr).sqrt());
    let m = mean(g.v, g.n, g.l);
    let ndl = g.l.dot(g.n).max(0.0);
    let sky = g.k * (0.6 + 0.4 * g.n.z);
    let cv = 1.0 - (1.0 - s).powf(1.0 / g.v.dot(g.n).max(0.2));
    // patch shadow: the point a shadow length toward the sun is canopy with the mean chance
    let long = h * (1.0 - ndl * ndl).max(0.0).sqrt() / ndl.max(0.1);
    let sun = (1.0 - s).powf(1.0 / ndl.max(0.15) - 1.0).min(if long > 1.0 { 1.0 - occ * c_in } else { 1.0 });
    let lc = can * (g.s * m.0 * cr / m_ref.0 + sky * m.1 / m_ref.1);
    let lg = gap * (g.s * ndl * sun + sky * (1.0 - 0.5 * s));
    // these statistics give the canopy no shaded side: only shadowed ground is dark
    ((cv * lc + (1.0 - cv) * lg) / (alb * open(g)), (1.0 - cv) * (1.0 - sun))
}

/// The same statistics with their six terms from `veg_view` (the change proposed to shrubs).
fn shrubs_veg(alb: f32, a_c: f32, s: f32, f: VegForm, g: &Look) -> f32 {
    let cr = 0.9397f32;
    let sd = (g.l - g.n * g.l.dot(g.n)).normalize_or_zero();
    let w0 = veg_view(s, f, g.n, g.n * cr + sd * (1.0 - cr * cr).sqrt(), g.n, g.n);
    let w = veg_view(s, f, g.v, g.l, g.n, UP);
    let k_ref = 0.85 * w0.kg / w0.gv + 0.15 * w0.dg;
    let gap = alb * ((alb - s * a_c) / ((1.0 - s) * k_ref * alb)).clamp(GAP.0, GAP.1);
    let can = ((alb - (1.0 - s) * k_ref * gap) / s).clamp(0.7 * a_c, 1.6 * a_c);
    let (r, r0) = (1.0 / (1.0 - w.gv).max(1e-4), 1.0 / (1.0 - w0.gv));
    let (dir, dir0) = (w.kc_dir + 0.35 * w.kc_tr, w0.kc_dir + 0.35 * w0.kc_tr); // light through leaves
    let sky = g.k * (0.6 + 0.4 * g.n.z);
    let lc = can * (g.s * dir * r * cr / (dir0 * r0) + sky * w.kc_sky * r / (w0.kc_sky * r0));
    let lg = gap * (g.s * g.l.dot(g.n).max(0.0) * w.kg / w.gv.max(1e-6) + sky * w.dg);
    ((1.0 - w.gv) * lc + w.gv * lg) / (alb * open(g))
}

/// Two strata: sagebrush whose ground is bunchgrass over soil. Light on the lower stratum is the
/// share the upper one lets through. Page albedo 0.09.
fn steppe_veg(g: &Look, l0: Vec3) -> f32 {
    let (sage, tuft) = (VegForm { r: 0.45, b: 0.35, hc: 0.45 }, VegForm { r: 0.15, b: 0.17, hc: 0.18 });
    let c0 = l0.z;
    let radiance = |v: Vec3, l: Vec3, n: Vec3, s: f32, k: f32, soil: f32| {
        let (a, b) = (veg_view(0.16, sage, v, l, n, UP), veg_view(0.45, tuft, v, l, n, UP));
        let lt = VegLight { sun: Vec3::splat(s), sky: Vec3::splat(k) };
        let sunny = VegLight { sun: Vec3::splat(s * a.kg / a.gv.max(1e-9)), sky: Vec3::splat(k * a.dg) };
        let under = veg_pixel(&b, &veg_terms(&b, sunny, l, n, UP, Vec3::splat(0.09)), &VegMatter { ground: Vec3::splat(soil), crown: Vec3::splat(0.12), leaf: Vec3::splat(0.02) }).mean.x;
        let t = veg_terms(&a, lt, l, n, UP, Vec3::splat(0.09));
        a.gv * under + 0.08 * t.crown.x + 0.005 * t.through.x
    };
    // soil that returns the page at nadir and noon (the radiance is linear in it)
    let at = |soil: f32| radiance(UP, l0, UP, 0.85 / c0, 0.15, soil);
    let soil = (0.09 - at(0.0)) / (at(1.0) - at(0.0));
    radiance(g.v, g.l, g.n, g.s, g.k, soil) / (0.09 * open(g))
}

/// materials steppe.slang past its drawn plants: ratios over the page, lit at a normal that leans
/// to the viewer. `shr`, `grs`: shrub and tussock shares; straw, dry ground.
fn steppe(shr: f32, grs: f32, g: &Look) -> Seen {
    let y = |r: f32, gr: f32, b: f32| 0.2126 * r + 0.7152 * gr + 0.0722 * b;
    let (soil, straw, sage) = (y(1.22, 1.20, 1.22), y(1.30, 1.24, 1.02), y(0.70, 0.84, 0.92));
    let c = g.v.dot(g.n).max(0.004);
    let cot = (1.0 - c * c).max(0.0).sqrt() / c;
    let fs = 1.0 - (-shr * (0.35 + 0.45 * cot) * 0.50).exp();
    let ft = 1.0 - (-grs * (0.10 + 0.17 * cot) * 8.0).exp();
    let toward = (g.v - UP * g.v.z + UP * 2.2).normalize();
    let ratio = (soil * 0.8 + (straw * 0.98 - soil * 0.8) * ft) * (1.0 - fs) + sage * 1.02 * fs;
    let n = g.n.lerp(toward, 0.6 * ft).normalize();
    let n = n.lerp(toward, 0.7 * fs).normalize();
    (ratio * open(&Look { n, ..*g }) / open(g), 0.0) // the means hold no shaded share
}

/// grass.slang canopy_main on drained flats, past the blades: tufts with a fixed height shade.
fn grass(alb: f32, g: &Look) -> Seen {
    let (dens, r, h, fill, leaf, ground, lean, t) = (23.0f32, 0.148f32, 0.29f32, 0.5f32, 0.205f32 * 1.17, 0.185f32, 0.70f32, 0.085f32);
    let mu = g.v.dot(g.n).max(0.02);
    let tan = (1.0 - mu * mu).max(0.0).sqrt() / mu;
    let cq = 1.0 - (-dens * (PI * r * r + 2.0 * r * h * tan) * fill).exp();
    let hv = 0.45 + 0.30 * (tan / 4.0).min(1.0);
    let st = |a: f32, b: f32, x: f32| {
        let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let (vs, vk) = (0.38 + 0.62 * st(0.0, 0.62, hv), 0.32 + 0.68 * st(0.0, 0.78, hv));
    let (mut m, mut ws) = (0.0, 0.0);
    for k in 0..16 {
        let p = (k as f32 + 0.5) * PI / 8.0;
        let d = Vec3::new(p.cos(), p.sin(), 0.0);
        let tg = g.n * lean.cos() + d * lean.sin();
        let mut nn = tg.cross(UP.cross(d).normalize()).normalize();
        let w = nn.dot(g.v).abs();
        if nn.dot(g.v) < 0.0 {
            nn = -nn;
        }
        let nl = nn.dot(g.l);
        let face = st(0.0, 0.28, w);
        let direct = (0.5 * leaf * (1.0 + t) * (1.0 - face) + face * if nl > 0.0 { leaf } else { leaf * t }) * nl.abs();
        let nu = nn.z * face;
        m += w * (g.s * vs * direct + g.k * vk * (leaf * (0.6 + 0.4 * nu) + leaf * t * 0.3 * (1.0 - nu)));
        ws += w;
    }
    let lg = ground * (g.s * g.l.dot(g.n).max(0.0) * 0.80 + g.k * (0.6 + 0.4 * g.n.z) * 0.86);
    ((cq * m / ws + (1.0 - cq) * lg) / (alb * open(g)), (1.0 - cq) * 0.20 + cq * (1.0 - vs))
}

fn traced(f: VegForm, cover: f32, g: &Look, alb: f32, m: &VegMatter) -> Seen {
    let d = |v: Vec3| [v.x as f64, v.y as f64, v.z as f64];
    let s = crowns::stat(&crowns::trace(f.r as f64, f.b as f64, f.hc as f64, cover as f64, d(g.v), d(g.l), d(g.n), d(UP), 160, 160, f.r as f64 / 2.0, 3, 0.0));
    let w = VegView { gv: s.gv as f32, kg: s.kg as f32, dg: s.dg as f32, crown_lit: s.crown_lit as f32, kc_dir: s.kc_dir as f32, kc_tr: s.kc_tr as f32, kc_sky: s.kc_sky as f32, kc_fill: (1.0 - s.gv - s.kc_sky) as f32, area: 0.0 };
    let t = veg_terms(&w, VegLight { sun: Vec3::splat(g.s), sky: Vec3::splat(g.k) }, g.l, g.n, UP, Vec3::splat(alb));
    (veg_pixel(&w, &t, m).mean.x / (alb * open(g)), w.shadow())
}

fn main() {
    let c0 = 17.3f32.to_radians().cos();
    let l0 = Vec3::new((1.0 - c0 * c0).sqrt(), 0.0, c0);
    // cover, then luminance: page albedo (optics' whole canopies), crown reflectance and
    // transmittance, then slope in degrees
    let kinds = [
        ("spruce and fir", VegForm { r: 2.0, b: 6.0, hc: 10.0 }, 0.60f32, 0.026f32, 0.034f32, 0.010f32, 30.0f32),
        ("oak thicket", VegForm { r: 1.4, b: 1.5, hc: 1.8 }, 0.60, 0.050, 0.055, 0.020, 25.0),
        ("sagebrush", VegForm { r: 0.45, b: 0.35, hc: 0.45 }, 0.16, 0.085, 0.080, 0.005, 0.0),
        ("bunchgrass", VegForm { r: 0.15, b: 0.17, hc: 0.18 }, 0.55, 0.080, 0.120, 0.020, 0.0),
    ];
    println!("radiance / (albedo x Lambert), Lambert terrain = 1: stand, stand without kv, shrubs, grass, steppe, veg_aggregate, ray traced");
    println!("visible shadow: stand, shrubs, grass, veg_aggregate, ray traced; last: shadow already in the page");
    for (name, f, cover, alb, rho, tau, slope) in kinds {
        for (sun, z, az) in [("page: nadir, noon", 17.3f32, 90.0f32), ("behind (vv001)", 51.0, 200.0), ("side (vv009, owner)", 26.0, 260.0), ("in front", 45.0, 340.0)] {
            // the slope faces the viewer below it; the flats are seen 4 degrees above grazing
            let n = dir(slope, 180.0);
            let v = if slope > 0.0 { dir(98.0, 180.0) } else { dir(86.0, 180.0) };
            let page = sun.starts_with("page");
            let g = if page { Look { v: UP, l: l0, n: UP, s: 0.85 / c0, k: 0.15 } } else { Look { v, l: dir(z, az), n, s: 1.0, k: 0.16 } };
            let n = g.n;
            let lt = VegLight { sun: Vec3::splat(g.s), sky: Vec3::splat(g.k) };
            let at_ref = veg_view(cover, f, UP, l0, UP, UP);
            let raw = VegMatter { ground: Vec3::ZERO, crown: Vec3::splat(rho), leaf: Vec3::splat(tau) };
            let m = veg_unshadow(Vec3::splat(alb), raw, &at_ref, c0, 1.0, 0.01, 0.6);
            let w = veg_view(veg_surface_cover(cover, n.z), f, g.v, g.l, n, UP);
            let p = veg_pixel(&w, &veg_terms(&w, lt, g.l, n, UP, Vec3::splat(alb)), &m);
            let tr = traced(f, cover, &g, alb, &m);
            let a = stand(alb, rho, tau, cover, f, &g, l0, true);
            let b = stand(alb, rho, tau, cover, f, &g, l0, false);
            // shrubs takes the reflectance of the whole canopy from above, not of a crown's surface
            let rt = veg_terms(&at_ref, veg_ref_light(c0), l0, UP, UP, Vec3::splat(alb));
            let a_c = (rho * rt.crown.x + tau * rt.through.x) / (1.0 - at_ref.gv);
            let h = shrubs(alb, a_c, cover.min(0.9), 2.0 * f.b, &g);
            let gr = grass(alb, &g);
            let st = steppe(0.30, 0.65, &g);
            let h2 = shrubs_veg(alb, a_c, cover.min(0.9), f, &g);
            println!("{name:15} sun {sun:20} view {:.0} | {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} | {:.2} {:.2} {:.2} {:.2} {:.2} | {:.2} | shrubs with veg_view {h2:.2}, two strata steppe {:.2}", g.v.dot(n).acos().to_degrees(), a.0, b.0, h.0, gr.0, st.0, p.mean.x / (alb * open(&g)), tr.0, a.1, h.1, gr.1, w.shadow(), tr.1, at_ref.shadow(), steppe_veg(&g, l0));
            if az == 260.0 {
                let sd0 = (p.lit.x - p.shade.x) * (p.share * (1.0 - p.share)).sqrt() / p.mean.x;
                let row: Vec<String> = [50.0f32, 200.0, 1000.0, 5000.0].iter().map(|d| format!("{d:.0} m {:.2} m/px {:.2}", d * PX, sd0 * veg_keep(w.area, d * PX))).collect();
                println!("    ground {:.3} crown {:.3}, lit / shade {:.1}, pattern area {:.3} m2; contrast left: {}", m.ground.x, m.crown.x, p.lit.x / p.shade.x, w.area, row.join(", "));
            }
        }
    }
}
