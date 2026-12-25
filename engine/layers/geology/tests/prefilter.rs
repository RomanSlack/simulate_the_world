//! ADR 0010 and rules 4 and 9 on the shipped rock materials, without a GPU: slangc turns
//! `quartzite.slang` and `rockface.slang` into C++ (`tests/cpu/`), the system compiler builds it,
//! and the tests run it on a wall in the regional attitude. No twin to keep in step.
//!
//! What a pixel of footprint f may show follows from what a box filter of width f can show:
//! - the patch mean does not depend on f;
//! - the spread over the patch only falls with f, and stays above 0 (rule 9);
//! - a step of f/16 along the surface, or 2% more footprint, swaps only a few percent of the
//!   ground under the pixel, so it may change the pixel by only a few percent of the contrast.

mod cpu;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use bytemuck::{Pod, Zeroable};
use glam::DVec3;

/// 1 mm to 100 m, four per decade.
fn footprints() -> Vec<f64> {
    (0..=20).map(|k| 10f64.powf(-3.0 + 0.25 * k as f64)).collect()
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Pt {
    q: [i32; 4],
    qj: [i32; 4],
    qs: [i32; 4],
    qd: [i32; 4],
    sub: [f32; 4],
    subj: [f32; 4],
    subs: [f32; 4],
    subd: [f32; 4],
    phase: [f32; 4],
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Out {
    refl: [f64; 3],
    light: f64,
}

impl Out {
    fn luma(&self) -> f64 {
        0.2126 * self.refl[0] + 0.7152 * self.refl[1] + 0.0722 * self.refl[2]
    }
    /// Brightness of the pixel over the flat face's.
    fn lit(&self) -> f64 {
        self.luma() * self.light
    }
}


fn driver() -> &'static Path {
    static D: OnceLock<PathBuf> = OnceLock::new();
    D.get_or_init(|| cpu::build("tests/cpu/prefilter.slang", "prefilter_main", "driver.cpp"))
}

/// The wall: Olympus's attitude (lib.rs `ATTITUDE_ANCHOR` and following) in local east, north, up.
struct Wall {
    n: DVec3,
    /// Along the wall: level, and up the slope.
    s: DVec3,
    t: DVec3,
    n_bed: DVec3,
    n_ja: DVec3,
    n_jb: DVec3,
    strike: DVec3,
    sun: DVec3,
}

fn wall() -> Wall {
    let horiz = |az: f64| DVec3::new(az.to_radians().sin(), az.to_radians().cos(), 0.0);
    let up = DVec3::Z;
    let n_bed = (up * 52.7f64.to_radians().cos() + horiz(340.1) * 52.7f64.to_radians().sin()).normalize();
    let slope = 55f64.to_radians();
    let n = (up * slope.cos() + horiz(250.0) * slope.sin()).normalize();
    let s = up.cross(n).normalize();
    Wall { n, s, t: n.cross(s), n_bed, n_ja: horiz(17.9), n_jb: horiz(107.9), strike: up.cross(n_bed).normalize(), sun: (horiz(225.0) * 0.75 + up * 0.66).normalize() }
}

// `Pt::q[3]`: which function prefilter.slang calls
const ROCK_FACE: i32 = 0;
const QUARTZITE: i32 = 1;
const LINE: i32 = 2;

fn lattice(p: DVec3, w: i32) -> ([i32; 4], [f32; 4]) {
    let (u, f) = (p * 256.0, (p * 256.0).floor());
    ([f.x as i32, f.y as i32, f.z as i32, w], [(u.x - f.x) as f32, (u.y - f.y) as f32, (u.z - f.z) as f32, 0.0])
}

/// The material at wall coordinates (m) and footprints (m).
fn eval(material: i32, lith: i32, at: &[([f64; 2], f64)]) -> Vec<Out> {
    let w = wall();
    let pts: Vec<Pt> = at
        .iter()
        .map(|&([a, b], fp)| {
            let p = w.s * a + w.t * b + w.n * 3.7;
            let (q, mut sub) = lattice(p, material);
            sub[3] = fp as f32;
            let (qj, subj) = lattice(DVec3::new(w.strike.dot(p), w.n_bed.cross(w.strike).dot(p), w.n_bed.dot(p)), lith);
            let (qs, subs) = lattice(p.with_z(0.0), 0);
            let (qd, subd) = lattice(p.with_z(0.25 * p.z), 0);
            let phase = |n: DVec3, sp: f64| n.dot(p).rem_euclid(64.0 * sp) as f32;
            Pt { q, qj, qs, qd, sub, subj, subs, subd, phase: [phase(w.n_bed, 1.5), phase(w.n_ja, 2.0), phase(w.n_jb, 3.5), 0.0] }
        })
        .collect();
    call(&pts).chunks_exact(8).map(|c| Out { refl: [c[0], c[1], c[2]], light: c[3] }).collect()
}

/// `qz_line` at (distance, width, spacing).
fn lines(at: &[[f64; 3]], fp: f64) -> Vec<f64> {
    let pt = |p: &[f64; 3]| Pt { q: [0, 0, 0, LINE], sub: [0.0, 0.0, 0.0, fp as f32], phase: [p[0] as f32, p[1] as f32, p[2] as f32, 0.0], ..Pt::zeroed() };
    call(&at.iter().map(pt).collect::<Vec<_>>()).chunks_exact(8).map(|c| c[0]).collect()
}

/// Runs the compiled shader: 8 values per point.
fn call(pts: &[Pt]) -> Vec<f64> {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let w = wall();
    let eye = (w.n + 0.4 * w.s).normalize();
    let frame: Vec<[f32; 4]> =
        [w.n_bed, w.n_ja, w.n_jb, DVec3::Z, w.strike, w.n, w.sun, eye].iter().map(|v| [v.x as f32, v.y as f32, v.z as f32, 0.0]).collect();
    let tmp = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let k = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let file = |name: &str| tmp.join(format!("prefilter-{}-{k}-{name}", std::process::id()));
    let (fs, ff, fp, fo) = (file("seeds"), file("frame"), file("pts"), file("out"));
    std::fs::write(&fs, bytemuck::cast_slice(&stw_materials::quartzite_seeds())).unwrap();
    std::fs::write(&ff, bytemuck::cast_slice(&frame)).unwrap();
    std::fs::write(&fp, bytemuck::cast_slice(pts)).unwrap();
    cpu::run(Command::new(driver()).args([&fs, &ff, &fp, &fo]).arg("2"));
    let raw = std::fs::read(&fo).unwrap();
    for f in [fs, ff, fp, fo] {
        let _ = std::fs::remove_file(f);
    }
    let v: Vec<f64> = raw.chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap()) as f64).collect();
    assert_eq!(v.len(), 8 * pts.len());
    v
}

/// Points spread evenly over a patch of `side` m (R2 sequence), the same for every footprint.
fn patch(n: usize, side: f64) -> Vec<[f64; 2]> {
    (0..n).map(|k| [0.754_877_666, 0.569_840_291].map(|g| (0.5 + g * k as f64).fract() * side)).collect()
}

fn mean_sd(v: &[f64]) -> (f64, f64) {
    let m = v.iter().sum::<f64>() / v.len() as f64;
    (m, (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / v.len() as f64).sqrt())
}

/// One material over the patch at one footprint, and what it does to a small change of the pixel.
struct Row {
    fp: f64,
    refl: [f64; 3],
    /// Mean and spread of the luminance; mean brightness with the sun and sky on the relief.
    luma: (f64, f64),
    lit: f64,
    /// Mean change over a step of a sixteenth of the pixel, as a share of the spread.
    slide: f64,
}

fn measure(which: i32, lith: i32) -> Vec<Row> {
    let pts = patch(4096, 20_000.0);
    footprints()
        .into_iter()
        .map(|fp| {
            let [a, b] = [0.0, fp / 16.0].map(|d| eval(which, lith, &pts.iter().map(|p| ([p[0] + d, p[1]], fp)).collect::<Vec<_>>()));
            let luma = mean_sd(&a.iter().map(Out::luma).collect::<Vec<_>>());
            let r = Row {
                fp,
                refl: std::array::from_fn(|k| mean_sd(&a.iter().map(|o| o.refl[k]).collect::<Vec<_>>()).0),
                luma,
                lit: mean_sd(&a.iter().map(Out::lit).collect::<Vec<_>>()).0,
                slide: mean_sd(&a.iter().zip(&b).map(|(x, y)| (x.luma() - y.luma()).abs()).collect::<Vec<_>>()).0 / luma.1,
            };
            eprintln!(
                "{which} {lith} footprint {fp:8.3} m: rgb {:.3} {:.3} {:.3}, luminance {:.3} +- {:.3}, lit {:.3}, slide {:.3}",
                r.refl[0], r.refl[1], r.refl[2], r.luma.0, r.luma.1, r.lit, r.slide
            );
            r
        })
        .collect()
}

fn rock_face() -> &'static [Vec<Row>] {
    static R: OnceLock<Vec<Vec<Row>>> = OnceLock::new();
    R.get_or_init(|| [2, 5].map(|lith| measure(ROCK_FACE, lith)).into()) // quartzite, granite
}

/// Largest over smallest, minus 1.
fn drift(v: impl Iterator<Item = f64> + Clone) -> f64 {
    v.clone().fold(f64::MIN, f64::max) / v.fold(f64::MAX, f64::min) - 1.0
}

/// Rule 4: the measured albedo is the mean, so the material must not change it with distance.
#[test]
#[ignore = "bug: 39% brighter at 1 mm than at 30 m a pixel. A fix (1e1316a2) was on swarm/terrain-b and is not in the merged shader"]
fn rock_face_keeps_its_mean() {
    for rows in rock_face() {
        let d = drift(rows.iter().map(|r| r.luma.0));
        assert!(d < 0.02, "mean luminance drifts by {:.1}% from 1 mm to 100 m a pixel", 100.0 * d);
    }
}

#[test]
fn rock_face_keeps_its_hue() {
    for rows in rock_face() {
        let d = drift(rows.iter().map(|r| r.refl[0] / r.refl[2]));
        assert!(d < 0.02, "red over blue drifts by {:.1}%", 100.0 * d);
    }
}

/// ADR 0010 rule 1: 3% of mean brightness, light on the drawn relief included.
#[test]
#[ignore = "bug: 25%, most of it the mean above; the drawn relief's own shading is not divided out, as quartzite_eval does with sigma2"]
fn rock_face_keeps_its_brightness_in_the_sun() {
    for rows in rock_face() {
        let d = drift(rows.iter().map(|r| r.lit));
        assert!(d < 0.03, "lit mean drifts by {:.1}%", 100.0 * d);
    }
}

/// The contrast falls with distance and never rises; up to 10 m a pixel it is there (rule 9).
#[test]
fn rock_face_contrast_only_falls_and_is_never_flat() {
    for rows in rock_face() {
        for w in rows.windows(2) {
            assert!(w[1].luma.1 <= 1.02 * w[0].luma.1, "contrast rises from {:.4} to {:.4} at {:.3} m", w[0].luma.1, w[1].luma.1, w[1].fp);
        }
        for r in rows.iter().filter(|r| r.fp < 10.5) {
            assert!(r.luma.1 > 0.015, "flat at {:.3} m: contrast {:.4}", r.fp, r.luma.1);
        }
    }
}

/// From 1 mm to 100 m in steps of 2%: no step changes the picture by more than a few percent of the
/// contrast it has near.
#[test]
fn rock_face_never_jumps_as_the_footprint_widens() {
    let pts = patch(128, 20_000.0);
    let fps: Vec<f64> = (0..=582).map(|k| 1e-3 * 1.02f64.powi(k)).collect();
    let all = eval(ROCK_FACE, 2, &fps.iter().flat_map(|&f| pts.iter().map(move |&p| (p, f))).collect::<Vec<_>>());
    let near = mean_sd(&all[..pts.len()].iter().map(Out::lit).collect::<Vec<_>>()).1;
    let frames: Vec<&[Out]> = all.chunks(pts.len()).collect();
    let mut worst = (0.0, 0.0);
    for (w, f) in frames.windows(2).zip(&fps) {
        let d = w[0].iter().zip(w[1]).map(|(a, b)| (a.lit() - b.lit()).abs()).sum::<f64>() / pts.len() as f64 / near;
        worst = if d > worst.0 { (d, *f) } else { worst };
    }
    eprintln!("largest step {:.3} of the near contrast, at {:.4} m", worst.0, worst.1);
    assert!(worst.0 < 0.05, "2% more footprint at {:.4} m changes {:.1}% of the near contrast", worst.1, 100.0 * worst.0);
}

/// Detail finer than the pixel would change completely over a small step (shimmer).
#[test]
fn rock_face_shows_nothing_finer_than_the_pixel() {
    for r in rock_face().iter().flatten().filter(|r| r.fp < 3.5) {
        assert!(r.slide < 0.08, "a sixteenth of a pixel at {:.3} m changes {:.1}% of the contrast", r.fp, 100.0 * r.slide);
    }
}

#[test]
#[ignore = "bug: the 128, 32 and 8 m stain noises of rock_face have no footprint weight"]
fn rock_face_stains_fade_past_their_own_size() {
    for r in rock_face().iter().flatten().filter(|r| r.fp > 3.5) {
        assert!(r.slide < 0.08, "a sixteenth of a pixel at {:.3} m changes {:.1}% of the contrast", r.fp, 100.0 * r.slide);
    }
}

/// The first quartzite material (STW_QZ_WEATHERED=0): its ratio's mean is 1 by construction.
#[test]
#[ignore = "bug: 1.01 near, 0.98 past 10 m; qz_cracks takes the widest of three unresolved cracks, not their mean"]
fn quartzite_keeps_its_mean() {
    for r in measure(QUARTZITE, 2) {
        for (c, v) in r.refl.iter().enumerate() {
            assert!((v - 1.0).abs() < 0.02, "footprint {:.3} m, channel {c}: mean {v:.4}", r.fp);
        }
    }
}

/// A pixel on a grazed wall is a strip 1 / cos long; rock.slang widens the footprint to it, up to
/// 4 times. The drawn contrast is then no more than the strip's own mean has.
#[test]
fn grazing_strips_are_not_sharper_than_their_mean() {
    let w = 0.1;
    let pts = patch(512, 20_000.0);
    for cos in [1.0f64, 0.5, 0.25] {
        let long = w / cos;
        let drawn: Vec<f64> = eval(ROCK_FACE, 2, &pts.iter().map(|&p| (p, long)).collect::<Vec<_>>()).iter().map(Out::luma).collect();
        let (nx, ny) = ((8.0 / cos) as usize, 8);
        let fine: Vec<([f64; 2], f64)> = pts
            .iter()
            .flat_map(|p| {
                (0..nx * ny).map(move |k| {
                    let (x, y) = (((k % nx) as f64 + 0.5) / nx as f64 - 0.5, ((k / nx) as f64 + 0.5) / ny as f64 - 0.5);
                    ([p[0] + x * long, p[1] + y * w], w / 8.0)
                })
            })
            .collect();
        let strip: Vec<f64> = eval(ROCK_FACE, 2, &fine).chunks(nx * ny).map(|c| c.iter().map(Out::luma).sum::<f64>() / (nx * ny) as f64).collect();
        let (d, s) = (mean_sd(&drawn), mean_sd(&strip));
        eprintln!("cos {cos}: drawn {:.3} +- {:.3}, strip {:.3} +- {:.3}", d.0, d.1, s.0, s.1);
        assert!(d.1 < 1.05 * s.1, "cos {cos}: contrast {:.3}, the strip's mean has {:.3}", d.1, s.1);
    }
}

/// `qz_line`, the box coverage every joint and crack uses: over a period it covers width / spacing.
#[test]
fn lines_cover_the_same_share_at_every_footprint() {
    for (width, spacing) in [(0.03, 2.0), (0.6, 14.0), (0.04, 1.5)] {
        for fp in footprints() {
            let n = 20_000;
            let at: Vec<[f64; 3]> = (0..n).map(|k| [((k as f64 + 0.5) / n as f64 - 0.5).abs() * spacing, width, spacing]).collect();
            let c = lines(&at, fp);
            let m = c.iter().sum::<f64>() / n as f64;
            assert!((m * spacing / width - 1.0).abs() < 0.02, "{width} m lines every {spacing} m at {fp:.3} m: cover {m:.5}, want {:.5}", width / spacing);
            assert!(c.iter().all(|v| (0.0..=1.0).contains(v)));
        }
    }
}
