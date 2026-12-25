//! Tests that hold the lake mirror and the lake optics to what they promise: ADR 0099 (still
//! lakes mirror the generated terrain), ADR 0055 (sky over water) and the README's laws. Each
//! names its promise. The mirror runs on a synthetic ground whose answers are known in ECEF, so
//! they need no data and no GPU. Shader code is repeated here as f64 or f32 twins of
//! `shaders/lakes.slang`; `shader_reads_the_mirror_as_it_is_written` guards the shared numbers.

use std::f64::consts::{PI, TAU};

use glam::{DVec2, DVec3};
use rayon::prelude::*;
use stw_ocean::bio::{UpwellingSample, upwelling_rrs_rgb};
use stw_ocean::brdf::{fresnel, slope_pdf, slope_variance_total, smith_lambda};
use stw_planet_shape::{ecef_to_geodetic, geodetic_to_ecef, normal_from_geodetic};

use crate::mirror::{self, Anchor, COLS, Ground, Hit, MAX_EL, RANGE_M, ROWS, SHORE_CELL_M, SHORE_N};
use crate::pass::{VIS_RULE, body_wind, wind_vector};
use crate::waves::{Spectrum, WaveInput};
use crate::wind::{calm, fetch_factor, shelter};
use crate::{LakeBody, LevelGrid, Region, WaterKind};

const LAKE_BLANCHE: Anchor = Anchor { lat: 0.708_706, lon: -1.949_409, level: 2684.6 };
const ALBEDO: [f32; 3] = [0.30, 0.22, 0.12];

/// A lake (5 m deep disc of radius `lake_m` round `centre`) in flat ground 1 m above its level,
/// with Gaussian mountains: (foot point at height 0, height, standard deviation, m).
struct Hills {
    centre: DVec3,
    level: f64,
    lake_m: f64,
    peaks: Vec<(DVec3, f64, f64)>,
    /// Ring ridge at a distance that depends on the azimuth: crest height above the level.
    ring: Option<f64>,
}

fn foot(a: &Anchor, az: f64, d: f64) -> (f64, f64) {
    // Geodetic point under the tangent plane's point (d, az).
    let (lat, lon, _) = ecef_to_geodetic(from_enu(a, DVec3::new(d * az.sin(), d * az.cos(), 0.0)));
    (lat, lon)
}

fn axes(a: &Anchor) -> [DVec3; 3] {
    let up = normal_from_geodetic(a.lat, a.lon);
    let east = DVec3::new(-a.lon.sin(), a.lon.cos(), 0.0);
    [east, up.cross(east), up]
}

fn to_enu(a: &Anchor, p: DVec3) -> DVec3 {
    let d = p - geodetic_to_ecef(a.lat, a.lon, a.level);
    let [e, n, u] = axes(a);
    DVec3::new(d.dot(e), d.dot(n), d.dot(u))
}

fn from_enu(a: &Anchor, p: DVec3) -> DVec3 {
    let [e, n, u] = axes(a);
    geodetic_to_ecef(a.lat, a.lon, a.level) + p.x * e + p.y * n + p.z * u
}

fn ring_m(az: f64) -> f64 {
    45_000.0 + 5_000.0 * az.sin()
}

impl Hills {
    /// `peaks`: azimuth, distance, height, standard deviation.
    fn new(a: &Anchor, lake_m: f64, peaks: &[(f64, f64, f64, f64)]) -> Hills {
        let peaks = peaks.iter().map(|&(az, d, h, s)| {
            let (la, lo) = foot(a, az, d);
            (geodetic_to_ecef(la, lo, 0.0), h, s)
        });
        Hills { centre: geodetic_to_ecef(a.lat, a.lon, 0.0), level: a.level, lake_m, peaks: peaks.collect(), ring: None }
    }

    /// Height at (lat, lon) in radians.
    fn h(&self, lat: f64, lon: f64) -> f64 {
        let p = geodetic_to_ecef(lat, lon, 0.0);
        let r = p.distance(self.centre);
        let mut h = self.level + if r < self.lake_m { -5.0 } else { 1.0 };
        for (c, top, s) in &self.peaks {
            h += top * (-0.5 * p.distance_squared(*c) / (s * s)).exp();
        }
        if let Some(crest) = self.ring {
            let q = to_enu(&LAKE_BLANCHE, p);
            h += crest * (-0.5 * ((q.x.hypot(q.y) - ring_m(q.x.atan2(q.y))) / 1500.0).powi(2)).exp();
        }
        h
    }
}

impl Ground for Hills {
    fn height_at(&self, lat: f64, lon: f64, _: u8) -> (f64, DVec3) {
        let (la, lo) = (lat.to_radians(), lon.to_radians());
        let h = self.h(la, lo);
        let s = 1e-6; // about 6 m
        let p = |a: f64, b: f64| geodetic_to_ecef(la + a, lo + b, self.h(la + a, lo + b));
        (h, (p(0.0, s) - p(0.0, -s)).cross(p(s, 0.0) - p(-s, 0.0)).normalize())
    }
    fn albedo_at(&self, _: DVec3, _: u8) -> Option<([f32; 3], f32)> {
        Some((ALBEDO, 1.0))
    }
}

/// First surface along `az`, `el` from ENU point `o` (a water point near the anchor): fine march
/// in ECEF with the exact height of the ground, independent of the panorama's plane formulas.
fn cast(g: &impl Ground, a: &Anchor, o: DVec3, az: f64, el: f64, far: f64) -> Option<DVec3> {
    let dir = DVec3::new(az.sin(), az.cos(), el.tan());
    let above = |d: f64| {
        let p = o + dir * d;
        let (la, lo, h) = ecef_to_geodetic(from_enu(a, p));
        let level = (10_007_543.0 / (d * 0.004).max(0.6)).log2().round().clamp(10.0, 21.0) as u8;
        (h - g.height_at(la.to_degrees(), lo.to_degrees(), level).0, p)
    };
    let mut d = 5.0;
    while d < far {
        if above(d).0 < 0.0 {
            let (mut lo, mut hi) = (d / 1.004, d);
            for _ in 0..20 {
                let m = 0.5 * (lo + hi);
                if above(m).0 < 0.0 { hi = m } else { lo = m }
            }
            return Some(above(hi).1);
        }
        d *= 1.004;
    }
    None
}

/// Skyline elevation (rad) along `az` from the anchor, by the same exact geometry.
fn skyline(g: &impl Ground, a: &Anchor, az: f64) -> f64 {
    let (mut best, mut d) = (0.0f64, 20.0);
    while d < RANGE_M {
        let (la, lo) = foot(a, az, d);
        let level = (10_007_543.0 / (d * 0.004f64).max(0.6)).log2().round().clamp(10.0, 21.0) as u8;
        let p = to_enu(a, geodetic_to_ecef(la, lo, g.height_at(la.to_degrees(), lo.to_degrees(), level).0));
        best = best.max(p.z.atan2(p.x.hypot(p.y)));
        d *= 1.002;
    }
    best
}

fn azimuth(col: f64) -> f64 {
    (col + 0.5) / COLS as f64 * TAU
}

fn top_row(col: &[Hit]) -> Option<usize> {
    col.iter().rposition(|h| h.d > 0.0)
}

fn row_el(r: f64) -> f64 {
    mirror::row_elevation((r + 0.5) / ROWS as f64)
}

/// ADR 0099, 2: the mirror holds the terrain at the right place. A point `d` m out along an
/// azimuth of the panorama is the same point of the round Earth the renderer draws, straight
/// lines of sight (the engine bends none over land): within a third of a pixel (0.25 mrad of
/// 0.73 at 1,920 px and 80 degrees) out to the range limit.
#[test]
fn the_mirror_looks_where_the_renderer_draws() {
    let a = LAKE_BLANCHE;
    let g = Hills::new(&a, 0.0, &[]);
    let mut worst = (0.0f64, 0.0f64);
    for k in 0..16 {
        let az = k as f64 * TAU / 16.0;
        for d in [300.0, 2_000.0, 6_000.0, 15_000.0, 30_000.0, 45_000.0] {
            let (e, n) = (d * az.sin(), d * az.cos());
            let (la, lo) = a.at(e, n);
            let (z, _) = a.height(&g, e, n, 14);
            let p = to_enu(&a, geodetic_to_ecef(la.to_radians(), lo.to_radians(), g.h(la.to_radians(), lo.to_radians())));
            let turn = (p.x.atan2(p.y) - az + PI).rem_euclid(TAU) - PI;
            let lift = z.atan2(d) - p.z.atan2(p.x.hypot(p.y));
            worst = (worst.0.max(turn.abs()), worst.1.max(lift.abs()));
        }
    }
    println!("sideways {:.3} mrad, up {:.3} mrad", worst.0 * 1e3, worst.1 * 1e3);
    assert!(worst.0 < 2.5e-4 && worst.1 < 2.5e-4, "sideways {} rad, up {} rad", worst.0, worst.1);
}

/// ADR 0099, 2 and "how we would know we were wrong": known peaks at 6 to 40 km stand in the
/// panorama at the azimuth and elevation they have in the drawn world, to half a texel sideways
/// and one row up.
#[test]
fn known_peaks_stand_at_their_angles() {
    let a = LAKE_BLANCHE;
    let peaks = [(0.5f64, 6_000.0, 1_200.0, 700.0), (2.4, 18_000.0, 1_500.0, 1_500.0), (3.9, 40_000.0, 2_600.0, 2_500.0), (5.5, 28_000.0, 1_800.0, 2_000.0)];
    let g = Hills::new(&a, 400.0, &peaks);
    for (az, d, _, s) in peaks {
        let mid = az / TAU * COLS as f64 - 0.5;
        let half = (1.2 * s / d / TAU * COLS as f64).ceil() as i64;
        let cols: Vec<(f64, f64)> = (-half..=half)
            .into_par_iter()
            .map(|i| {
                let c = mid.round() + i as f64;
                (c, top_row(&mirror::column(&g, &a, azimuth(c))).map_or(0.0, |r| row_el(r as f64 + 0.5)))
            })
            .collect();
        // Centre of the mountain's outline above the height it has at the window's ends.
        let floor = cols[0].1.max(cols[cols.len() - 1].1);
        let w: f64 = cols.iter().map(|c| (c.1 - floor).max(0.0)).sum();
        let centre = cols.iter().map(|c| c.0 * (c.1 - floor).max(0.0)).sum::<f64>() / w;
        assert!((centre - mid).abs() < 0.5, "peak at {d} m: column {centre:.2}, stands at {mid:.2}");
        let true_el = skyline(&g, &a, azimuth(mid.round()));
        let top = top_row(&mirror::column(&g, &a, azimuth(mid.round()))).unwrap();
        let off = mirror::elevation_row(true_el) - top as f64;
        println!("{d} m: {:.2} columns, skyline {:.2} deg, row {off:.2} (0 to 1 is exact)", centre - mid, true_el.to_degrees());
        assert!((-0.3..1.3).contains(&off), "peak at {d} m: skyline {true_el} rad is {off} rows over row {top}");
    }
}

/// The same on the real mountains (skipped without terrain data): from Lake Blanche the mirrored
/// skyline follows the drawn one all the way round, one row (0.2 degrees at 25 up) for nine
/// azimuths of ten.
#[test]
fn the_blanche_skyline_is_the_drawn_one() {
    let Ok(t) = stw_terrain::Terrain::open_default() else { return };
    let a = Anchor { lat: 40.6058f64.to_radians(), lon: (-111.6929f64).to_radians(), level: 2684.6 };
    if !(2600.0..2690.0).contains(&t.height_at(40.6058, -111.6929, 20).0) {
        return; // no fine terrain here
    }
    let mut off: Vec<f64> = (0..72)
        .into_par_iter()
        .map(|k| {
            let c = (k * COLS / 72) as f64;
            let top = top_row(&mirror::column(&t, &a, azimuth(c))).map_or(-0.5, |r| r as f64);
            mirror::elevation_row(skyline(&t, &a, azimuth(c))) - top - 0.5
        })
        .collect();
    off.sort_by(|p, q| p.abs().total_cmp(&q.abs()));
    println!("rows off: median {:.2}, p90 {:.2}, worst {:.2}", off[36], off[64], off[71]);
    assert!(off[64].abs() < 1.5, "p90 {} rows", off[64]);
}

/// All columns as the texels the shader samples: (cover, cover / distance) by [row][column].
fn texels(g: &impl Ground, a: &Anchor) -> Vec<Vec<Hit>> {
    (0..COLS).into_par_iter().map(|x| mirror::column(g, a, azimuth(x as f64))).collect()
}

fn uv(d: DVec3) -> DVec2 {
    let el = d.z.atan2(d.x.hypot(d.y).max(1e-4));
    DVec2::new((d.x.atan2(d.y) / TAU).rem_euclid(1.0), (el / MAX_EL).clamp(0.0, 1.0).sqrt())
}

/// Bilinear (cover, cover / distance) with clamped edges, as `lake_mirror.SampleLevel(lin, ..)`.
fn sample(t: &[Vec<Hit>], at: DVec2) -> (f64, f64) {
    let x = (at.x * COLS as f64 - 0.5).clamp(0.0, COLS as f64 - 1.0);
    let y = (at.y * ROWS as f64 - 0.5).clamp(0.0, ROWS as f64 - 1.0);
    let get = |i: f64, j: f64| {
        let d = t[(i as usize).min(COLS - 1)][(j as usize).min(ROWS - 1)].d;
        if d > 0.0 { DVec2::new(1.0, 1.0 / d) } else { DVec2::ZERO }
    };
    let row = |j: f64| get(x.floor(), j).lerp(get(x.floor() + 1.0, j), x.fract());
    let v = row(y.floor()).lerp(row(y.floor() + 1.0), y.fract());
    (v.x, v.y)
}

fn hit_at(t: &[Vec<Hit>], at: DVec2) -> (f64, DVec3) {
    let (cover, inv) = sample(t, at);
    let az = at.x * TAU;
    (cover, DVec3::new(az.sin(), az.cos(), (MAX_EL * at.y * at.y).tan()) * (cover / inv.max(1e-6)))
}

/// Twin of the parallax loop in `mirror_land`: `o` the water point from the anchor (its height
/// left out, as there), `r` the mirrored ray.
fn mirror_lookup(t: &[Vec<Hit>], o: DVec3, r: DVec3) -> (f64, DVec3) {
    let o = DVec3::new(o.x, o.y, 0.0);
    let mut at = uv(r);
    let mut look = at;
    for _ in 0..4 {
        let (cover, hit) = hit_at(t, look);
        if cover > 0.02 {
            at = uv(o + r * (hit - o).dot(r).max(2.0));
            look = at;
        } else {
            look.y *= 0.4;
        }
    }
    hit_at(t, at)
}

/// ADR 0099, 2: "a water pixel corrects for its own position with four parallax steps". For
/// water up to 2.5 km from the anchor, on the curved lake: a ray one degree under the skyline of
/// that water point meets land and a ray one degree over it meets sky (nearer the mountain its
/// peak stands higher than the anchor ever sees it), and the surface returned lies in the ray's
/// direction, nine rays of ten within 5 mrad (1.6 columns), where the uncorrected lookup misses by
/// ten times that.
#[test]
fn parallax_finds_the_same_mountain_from_every_water_point() {
    let a = LAKE_BLANCHE;
    let peaks = [(0.5f64, 6_000.0, 1_200.0, 900.0), (2.4, 9_000.0, 1_500.0, 1_500.0), (3.9, 20_000.0, 2_600.0, 2_500.0), (5.5, 7_000.0, 900.0, 1_000.0)];
    let g = Hills::new(&a, 3_000.0, &peaks);
    let t = texels(&g, &a);
    let (mut err, mut plain, mut lost, mut false_land, mut rays) = (Vec::new(), Vec::new(), 0, 0, 0);
    for (e, n) in [(0.0, 0.0), (120.0, -60.0), (-400.0, 300.0), (900.0, 1_100.0), (-1_800.0, -1_700.0)] {
        // On the water: the lake's surface falls away from the anchor's tangent plane.
        let o = DVec3::new(e, n, -(e * e + n * n) / (2.0 * 6_371_000.0));
        for (az, d, _, s) in peaks {
            for side in [-0.6, 0.0, 0.6] {
                let aim = DVec3::new(d * az.sin() + side * s * az.cos(), d * az.cos() - side * s * az.sin(), 0.0) - o;
                let raz = aim.x.atan2(aim.y);
                let (mut lo, mut hi) = (0.0, 0.6);
                for _ in 0..10 {
                    let m = 0.5 * (lo + hi);
                    if cast(&g, &a, o, raz, m, 40_000.0).is_some() { lo = m } else { hi = m }
                }
                let ray = |el: f64| DVec3::new(raz.sin(), raz.cos(), el.tan()).normalize();
                rays += 1;
                false_land += usize::from(mirror_lookup(&t, o, ray(lo + 0.0175)).0 > 0.5);
                for el in [0.3 * lo, 0.6 * lo, lo - 0.0175] {
                    let p = cast(&g, &a, o, raz, el, 40_000.0).unwrap();
                    let (cover, hit) = mirror_lookup(&t, o, ray(el));
                    if cover < 0.5 {
                        lost += 1;
                        continue;
                    }
                    err.push((hit - o).angle_between(p - o));
                    plain.push((hit_at(&t, uv(ray(el))).1 - o).angle_between(p - o));
                }
            }
        }
    }
    err.sort_by(f64::total_cmp);
    plain.sort_by(f64::total_cmp);
    let q = |v: &[f64], p: f64| v[((v.len() - 1) as f64 * p) as usize] * 1e3;
    println!("{} land rays: median {:.2}, p90 {:.2}, worst {:.2} mrad; without parallax p90 {:.1}; lost {lost}, false land {false_land} of {rays}", 3 * rays, q(&err, 0.5), q(&err, 0.9), q(&err, 1.0), q(&plain, 0.9));
    // The four steps still lose a few rays just under the skyline, far from the anchor.
    assert!(lost <= 5 && false_land == 0, "{lost} land rays show sky, {false_land} sky rays show land");
    assert!(q(&err, 0.9) < 5.0, "p90 {} mrad", q(&err, 0.9));
    assert!(q(&plain, 0.9) > 10.0 * q(&err, 0.9));
}

fn unhalf(h: u16) -> f64 {
    let (e, m) = (i32::from((h >> 10) & 31), f64::from(h & 0x3ff));
    let v = if e == 0 { m * 2f64.powi(-24) } else { (1.0 + m / 1024.0) * 2f64.powi(e - 15) };
    if h & 0x8000 != 0 { -v } else { v }
}

/// ADR 0099, 2: the panorama "stores albedo, inverse distance, normal, sun visibility and cover,
/// not light", and a rebuild repeats bit for bit. Moving the sun may change only its visibility:
/// open under a high sun, and shut on the lake side of a mountain with the sun low behind it.
#[test]
fn the_panorama_stores_the_surface_not_the_light() {
    let a = LAKE_BLANCHE;
    let g = Hills::new(&a, 400.0, &[(0.9, 6_000.0, 1_500.0, 900.0)]);
    let low = DVec3::new(0.9f64.sin(), 0.9f64.cos(), 0.12).normalize().to_array();
    let (noon, dusk) = (mirror::build(&g, &a, [0.0, 0.0, 1.0]), mirror::build(&g, &a, low));
    assert!(noon == mirror::build(&g, &a, [0.0, 0.0, 1.0]), "the same input gave another panorama");
    let half = COLS * ROWS * 4;
    assert!(noon[..half] == dusk[..half], "albedo or distance follow the sun");
    let x = (0.9 / TAU * COLS as f64 - 0.5).round() as usize;
    let col = mirror::column(&g, &a, azimuth(x as f64));
    let y = top_row(&col).unwrap() / 2;
    let o = (y * COLS + x) * 4;
    for c in 0..3 {
        assert!((unhalf(noon[o + c]) / f64::from(ALBEDO[c]) - 1.0).abs() < 2e-3);
    }
    assert!((unhalf(noon[o + 3]) * col[y].d - 1.0).abs() < 2e-3, "distance");
    let at = |m: &[u16], c: usize| unhalf(m[half + o + c]);
    let (la, lo) = foot(&a, azimuth(x as f64), col[y].d);
    let n = g.height_at(la.to_degrees(), lo.to_degrees(), 0).1;
    let [e, north, _] = axes(&a);
    assert!((at(&noon, 0) - n.dot(e)).abs() < 0.02 && (at(&noon, 1) - n.dot(north)).abs() < 0.02, "normal");
    assert!(at(&noon, 2) > 0.99 && at(&dusk, 2) < 0.01, "sun visibility {} high, {} behind", at(&noon, 2), at(&dusk, 2));
    assert_eq!(at(&noon, 3), 1.0);
}

/// ADR 0099, 3: "each hands over with a fade", here panorama to sky at the range limit. A range
/// that crosses the limit slowly (45 km +- 5 km round the horizon) may not end in a step: its
/// share of the mirrored light (cover, thinned by 60 km air as in `mirror_land`) changes less
/// than 3% from one column to the next, and is all there well inside, all gone outside.
#[test]
fn the_mirror_fades_to_sky_at_its_range() {
    let a = LAKE_BLANCHE;
    let mut g = Hills::new(&a, 400.0, &[]);
    g.ring = Some(1_800.0);
    let m = mirror::build(&g, &a, [0.0, 0.0, 1.0]);
    let row = mirror::elevation_row(0.012).round() as usize;
    let share: Vec<f64> = (0..COLS)
        .map(|x| {
            let o = (row * COLS + x) * 4;
            let (cover, inv) = (unhalf(m[COLS * ROWS * 4 + o + 3]), unhalf(m[o + 3]));
            if cover == 0.0 { 0.0 } else { cover * (-cover / inv / 60_000.0).exp() }
        })
        .collect();
    let step = (0..COLS).map(|x| (share[x] - share[(x + 1) % COLS]).abs()).fold(0.0, f64::max);
    let (near, far) = (share[3 * COLS / 4], share[COLS / 4]);
    println!("largest step {step:.3}, at 40 km {near:.3}, at 50 km {far:.3}");
    assert!(near > 0.05 && far == 0.0, "{near} at 40 km, {far} at 50 km");
    assert!(step < 0.03, "the mirrored range ends in a step of {step}");
}

/// ADR 0099, 4: shore map of 512 x 512 cells of 1.25 m, row 0 south, column 0 west, distances to
/// the drawn shoreline within 2% and a cell, 0 on land.
#[test]
fn the_shore_map_is_the_drawn_shoreline() {
    assert_eq!((SHORE_N, SHORE_CELL_M, COLS, ROWS, MAX_EL), (512, 1.25, 2048, 384, 1.25));
    // A lake of 190 m radius whose centre lies 70 m east and 110 m south of the anchor.
    let a = LAKE_BLANCHE;
    let (lat, lon, _) = ecef_to_geodetic(from_enu(&a, DVec3::new(70.0, -110.0, 0.0)));
    let g = Hills::new(&Anchor { lat, lon, ..a }, 190.0, &[]);
    let d = mirror::shore(&g, &a);
    for j in (0..SHORE_N).step_by(7) {
        for i in (0..SHORE_N).step_by(7) {
            let m = |k: usize| (k as f64 + 0.5 - SHORE_N as f64 / 2.0) * SHORE_CELL_M;
            let want = (190.0 - (m(i) - 70.0).hypot(m(j) + 110.0)).max(0.0);
            // The lake's south end lies outside the window: near that edge the map cannot know it.
            if m(j) < -200.0 && want > 0.0 {
                continue;
            }
            let got = f64::from(d[j * SHORE_N + i]);
            assert!((got - want).abs() < 0.02 * want + 1.5 * SHORE_CELL_M, "cell {i}, {j}: {got} m, shore at {want} m");
        }
    }
}

/// The numbers `lakes.slang` repeats from `mirror.rs`: a change on one side alone would show
/// every mountain at a wrong elevation.
#[test]
fn shader_reads_the_mirror_as_it_is_written() {
    let src = include_str!("../shaders/lakes.slang");
    for want in [format!("sqrt(saturate(el / {MAX_EL}))"), format!("tan({MAX_EL} * look.y * look.y)"), "atan2(d.x, d.y) / 6.2831853".into(), "/ 60000.0)".into(), "for (int j = 0; j < 4; ++j)".into(), "look.y *= .4;".into()] {
        assert!(src.contains(&want), "lakes.slang no longer has `{want}`: update it, mirror.rs and the twins here together");
    }
}

fn lake(level_m: f64, grid: Option<LevelGrid>, name: &str, iop_set: &str) -> LakeBody {
    LakeBody {
        id: 1,
        kind: WaterKind::FreshLake,
        name: name.into(),
        level_m,
        grid,
        monthly_anomaly_m: std::array::from_fn(|m| 0.1 * m as f64),
        salinity_g_per_l: 0.0,
        n_water: 1.333,
        iop_set: iop_set.into(),
        max_depth_m: 10.0,
        bed_slope: 0.15,
        provenance: String::new(),
    }
}

/// ADR 0099, 2: "one point on the water ahead of the camera". The point is water of the body it
/// names, at that body's own surface there (the Great Salt Lake's level varies by 2 m over the
/// lake, and the shore map and the panorama both start from it), ahead of the camera, the same
/// for the same pose, and no lake ahead gives none.
#[test]
fn the_mirror_starts_from_the_water_ahead() {
    let a = LAKE_BLANCHE;
    let (lat, lon) = (a.lat.to_degrees(), a.lon.to_degrees());
    let mean = a.level - 1.5;
    let grid = LevelGrid { north: lat + 0.2, west: lon - 0.2, step_deg: 0.4, rows: 2, cols: 2, h: vec![mean + 1.5; 4] };
    let (rows, cols) = (400usize, 400usize);
    let r = Region {
        north: lat + 0.1,
        west: lon - 0.1,
        step_deg: 0.2 / rows as f64,
        rows,
        cols,
        month: 6,
        body: vec![1; rows * cols],
        coverage: vec![],
        shore_unit_m: 10.0,
        shore: vec![],
        fetch: Default::default(),
        fetch_rows: 0,
        fetch_cols: 0,
        bodies: vec![lake(mean, Some(grid), "Tilted Lake", "gsl_open")],
    };
    let g = Hills::new(&a, 1_000.0, &[]);
    let [_, north, up] = axes(&a);
    // On the bank 150 m south of the water, looking north and down.
    let eye = from_enu(&a, DVec3::new(0.0, -1_150.0, 3.0));
    let fwd = north - 0.1 * up;
    for month in [1, 6] {
        let p = mirror::anchor_ahead(&r, month, &g, eye, fwd).expect("water ahead");
        let (pl, pn) = (p.lat.to_degrees(), p.lon.to_degrees());
        assert!((p.level - r.bodies[0].surface_h(pl, pn, month)).abs() < 1e-9, "month {month}: mirror at {}, water at {}", p.level, r.bodies[0].surface_h(pl, pn, month));
        assert!(g.h(p.lat, p.lon) < p.level);
        let q = to_enu(&a, geodetic_to_ecef(p.lat, p.lon, p.level));
        assert!(q.y > -1_010.0 && q.x.abs() < 60.0, "{q}");
        assert_eq!(Some(p), mirror::anchor_ahead(&r, month, &g, eye, fwd));
        // 5 cm aside: a planet-fixed grid, so (here) the same point and no rebuild.
        assert_eq!(Some(p), mirror::anchor_ahead(&r, month, &g, eye + 0.05 * north, fwd));
    }
    assert_eq!(mirror::anchor_ahead(&r, 6, &g, eye, -north), None);
}

// ------------------------------------------------------------------ light at the surface

/// Fresnel's equations for unpolarised light as in any optics book (Snell, then the mean of the
/// two polarisations), for every body's refractive index at 0 to 90 degrees.
#[test]
fn reflectance_is_fresnels_from_0_to_90_degrees() {
    for n in [1.333f64, 1.337, 1.3395, 1.361] {
        let mut last = 0.0;
        for i in 0..=900 {
            let t = (f64::from(i) * 0.1).to_radians();
            let (c, ct) = (t.cos().max(0.0), (1.0 - (t.sin() / n).powi(2)).sqrt());
            let (rs, rp) = ((c - n * ct) / (c + n * ct), (n * c - ct) / (n * c + ct));
            let want = 0.5 * (rs * rs + rp * rp);
            let got = f64::from(fresnel(c as f32, n as f32));
            assert!((got - want).abs() < 2e-6 + 1e-5 * want, "n {n}, {t} rad: {got}, Fresnel {want}");
            assert!(got >= last - 1e-6 && got <= 1.0, "n {n}, {t} rad");
            last = got;
        }
        // Brewster's angle: only the s part is left, ((n^2 - 1) / (n^2 + 1))^2 / 2.
        let b = f64::from(fresnel(n.atan().cos() as f32, n as f32));
        assert!((b - 0.5 * ((n * n - 1.0) / (n * n + 1.0)).powi(2)).abs() < 1e-6);
        assert!((f64::from(fresnel(1.0, n as f32)) - ((n - 1.0) / (n + 1.0)).powi(2)).abs() < 1e-6);
        assert!((fresnel(0.0, n as f32) - 1.0).abs() < 1e-6);
    }
}

fn norm_cdf(x: f32) -> f32 {
    let z = x.abs() * std::f32::consts::FRAC_1_SQRT_2;
    let t = 1.0 / (1.0 + 0.327_591_1 * z);
    let e = 1.0 - ((((1.061_405_4 * t - 1.453_152) * t + 1.421_413_7) * t - 0.284_496_74) * t + 0.254_829_6) * t * (-z * z).exp();
    0.5 + 0.5 * if x < 0.0 { -e } else { e }
}

/// f32 twin of the sky-reflection quadrature in `fs_lakes` (slope variance `s`, no explicit
/// waves), before its clamp to 1: the share of a uniform sky that the water returns.
fn sky_share(v: [f32; 3], s: [f32; 3], n_w: f32) -> f32 {
    let kh = v[0].hypot(v[1]);
    let dv = if kh > 1e-6 { [v[0] / kh, v[1] / kh] } else { [1.0, 0.0] };
    let dp = [-dv[1], dv[0]];
    let w = [s[2].cos(), s[2].sin()];
    let dot2 = |a: [f32; 2], b: [f32; 2]| a[0] * b[0] + a[1] * b[1];
    let (a1, a2, b1, b2) = (dot2(dv, w), dot2(dv, [-w[1], w[0]]), dot2(dp, w), dot2(dp, [-w[1], w[0]]));
    let vu = (s[0] * a1 * a1 + s[1] * a2 * a2).max(1e-12);
    let cov = s[0] * a1 * b1 + s[1] * a2 * b2;
    let (su, beta) = (vu.sqrt(), cov / vu);
    let sc = (s[0] * b1 * b1 + s[1] * b2 * b2 - cov * beta).max(0.0).sqrt();
    let a = kh / v[2] * su;
    let zs = 0.75 / a.max(1e-6);
    let e_r = 0.25 + 0.75 * norm_cdf(zs) + a * 0.398_942_3 * (-0.5 * (zs * zs).min(80.0)).exp();
    let tq = (zs.clamp(-6.0, 10.0) + 6.0) * 2.0;
    let iq = (tq as usize).min(31);
    let mix = |p: usize, k: usize| VIS_RULE[2 * iq + p][k] + (VIS_RULE[2 * iq + 2 + p][k] - VIS_RULE[2 * iq + p][k]) * (tq - iq as f32);
    let mut f = 0.0;
    for j in 0..7 {
        let (z, wl) = if j < 4 { (mix(0, j), mix(1, j) * (e_r - 0.25)) } else { [(-1.732_050_8, 0.25 / 6.0), (0.0, 0.25 * 2.0 / 3.0), (1.732_050_8, 0.25 / 6.0)][j - 4] };
        for side in [-1.0f32, 1.0] {
            let u = z * su;
            let sl = [u * dv[0] + (beta * u + side * sc) * dp[0], u * dv[1] + (beta * u + side * sc) * dp[1]];
            let len = (sl[0] * sl[0] + sl[1] * sl[1] + 1.0).sqrt();
            let c = (v[2] - v[0] * sl[0] - v[1] * sl[1]) / len;
            f += fresnel(c.max(0.0), n_w) * wl * 0.5;
        }
    }
    f / e_r.max(1e-6)
}

/// f32 twin of `glint_shifted` without explicit waves.
fn glint(n_w: f32, s: [f32; 3], l: [f32; 3], v: [f32; 3]) -> f32 {
    if l[2] <= 0.0 || v[2] <= 0.0 {
        return 0.0;
    }
    let h: [f32; 3] = std::array::from_fn(|i| l[i] + v[i]);
    let len = (h[0] * h[0] + h[1] * h[1] + h[2] * h[2]).sqrt();
    let h = h.map(|x| x / len);
    let p = slope_pdf(-h[0] / h[2], -h[1] / h[2], s);
    let f = fresnel(l[0] * h[0] + l[1] * h[1] + l[2] * h[2], n_w);
    let g = 1.0 / (1.0 + smith_lambda(l, s) + smith_lambda(v, s));
    let c2 = h[2] * h[2];
    f * p * g / (4.0 * l[2] * v[2] * c2 * c2)
}

fn dir(el: f64, az: f64) -> [f32; 3] {
    [(el.cos() * az.cos()) as f32, (el.cos() * az.sin()) as f32, (el.sin() as f32).max(1e-4)]
}

/// Slope variances (along, across the wind) the lakes pass can hand the optics: the shader's
/// floor (still water) to a storm.
const SLOPES: [[f32; 3]; 4] = [[2e-4, 2e-4, 0.0], [1e-3, 3e-3, 0.7], [0.012, 0.011, 2.0], [0.047, 0.032, -1.1]];

/// Still water and storms give finite, non-negative light at every angle, down to a view and a
/// sun that graze the surface (the shader's own floor on the view cosine is 1e-4).
#[test]
fn grazing_light_is_finite() {
    for s in SLOPES {
        for i in 0..60 {
            let el = 1e-5 * (0.5 * PI / 1e-5).powf(f64::from(i) / 59.0);
            for k in 0..12 {
                let v = dir(el, TAU * f64::from(k) / 12.0);
                let f = sky_share(v, s, 1.333);
                assert!(f.is_finite() && f >= 0.0, "sky {f} at {el} rad, slopes {s:?}");
                for sun in [1e-6, 1e-4, 0.01, 0.3, 1.5] {
                    for az in [0.0, 1.0, PI] {
                        let l = [(f64::cos(sun) * f64::cos(az)) as f32, (f64::cos(sun) * f64::sin(az)) as f32, f64::sin(sun) as f32];
                        let g = glint(1.333, s, l, v) * l[2];
                        assert!(g.is_finite() && g >= 0.0, "glint {g}: sun {sun}, view {el} rad, slopes {s:?}");
                    }
                }
            }
        }
    }
}

/// The returned share of a uniform sky is Fresnel's own on still water, and over waves the mean
/// over the visible facets (a fine sum of what the 14-point rule stands for).
#[test]
fn sky_reflection_is_the_facets_fresnel_mean() {
    for deg in [90.0f64, 60.0, 40.0, 25.0, 15.0] {
        let v = dir(deg.to_radians(), 0.4);
        let flat = fresnel(v[2], 1.333);
        let still = sky_share(v, SLOPES[0], 1.333);
        assert!((still / flat - 1.0).abs() < 0.03, "{deg} deg up, still: {still}, flat water {flat}");
        for s in &SLOPES[1..] {
            let (mut sum, mut w) = (0.0f64, 0.0f64);
            for i in -60..=60 {
                for j in -60..=60 {
                    let (a, b) = (f64::from(i) * 0.08, f64::from(j) * 0.08);
                    let (x, y) = (a * f64::from(s[0]).sqrt(), b * f64::from(s[1]).sqrt());
                    let (c, sn) = (f64::from(s[2]).cos(), f64::from(s[2]).sin());
                    let (zx, zy) = (x * c - y * sn, x * sn + y * c);
                    let seen = f64::from(v[2]) - zx * f64::from(v[0]) - zy * f64::from(v[1]);
                    let area = seen.max(0.25 * f64::from(v[2])) * (-0.5 * (a * a + b * b)).exp();
                    sum += area * f64::from(fresnel((seen.max(0.0) / (1.0 + zx * zx + zy * zy).sqrt()) as f32, 1.333));
                    w += area;
                }
            }
            let (got, want) = (f64::from(sky_share(v, *s, 1.333)), sum / w);
            assert!((got - want).abs() < 0.03 * want + 1e-3, "{deg} deg up, slopes {s:?}: {got}, facets {want}");
        }
    }
}

/// Reflected plus transmitted light never exceeds what arrives. Reflection: the sky share stays
/// at or under 1 without its clamp. Then the pass's sum f L + (1 - f) Rrs E under a uniform sky
/// (E = pi L) stays under L, for every water, any depth and the brightest bed the shader allows
/// (0.65), in every direction.
#[test]
fn water_never_returns_more_light_than_arrives() {
    let mut most = (0.0f32, 0.0f32);
    for set in ["gsl_open", "gsl_delta_brackish", "utah_lake_turbid_today", "utah_lake_clear_natural", "alpine_tarn"] {
        let (rrs_deep, k) = crate::band_optics(set).unwrap();
        let water = UpwellingSample { rrs_deep, k };
        for s in SLOPES {
            for deg in [0.05f64, 0.5, 2.0, 5.0, 10.0, 20.0, 45.0, 90.0] {
                let v = dir(deg.to_radians(), 0.4);
                let f = sky_share(v, s, 1.333);
                most.0 = most.0.max(f);
                assert!(f <= 1.0 + 1e-3, "{deg} deg up, slopes {s:?}: sky share {f}");
                let cv = (1.0 - (1.0 - v[2] * v[2]) / (1.333f32 * 1.333)).max(0.0).sqrt();
                for depth in [0.01, 0.1, 0.5, 2.0, 30.0, f32::INFINITY] {
                    for cs in [0.66f32, 0.8, 1.0] {
                        for rrs in upwelling_rrs_rgb(&water, depth, [0.65; 3], cs, cv.max(0.05)) {
                            let out = f.min(1.0) + (1.0 - f.min(1.0)) * rrs * std::f32::consts::PI;
                            most.1 = most.1.max(rrs * std::f32::consts::PI);
                            assert!(rrs >= 0.0 && out <= 1.0, "{set}, {depth} m deep, {deg} deg up: {out} of the light, Rrs {rrs}");
                        }
                    }
                }
            }
        }
    }
    println!("largest sky share {:.4}, largest pi Rrs {:.3}", most.0, most.1);
}

// ------------------------------------------------------------------ wind and waves

/// README, "Fetch-limited slope variance": the lake's mean square slope is Cox and Munk's (1954)
/// for the wind on the water (clean surface, both parts together 0.003 + 0.00512 W, +- 0.004 as
/// published) times the fetch factor and the ripple threshold of ADR 0099, 5, and it never falls
/// when the wind rises.
#[test]
fn slope_variance_follows_the_wind_law() {
    for w in 1..=14 {
        let w = f64::from(w);
        let s = slope_variance_total([w as f32, 0.0], 0.0);
        assert!((f64::from(s[0] + s[1]) - (0.003 + 5.12e-3 * w)).abs() < 1e-3, "{w} m/s");
    }
    for x in [50.0f32, 1_000.0, 50_000.0] {
        let mut last = 0.0;
        for i in 1..=60 {
            let w = 0.2 * f64::from(i);
            let row = body_wind([0.6 * w, 0.8 * w], &[x; crate::FETCH_DIRS]);
            assert!((f64::from(row[0].hypot(row[1])) - w).abs() < 1e-5);
            let want = fetch_factor(w, f64::from(x)) * calm(w);
            assert!((f64::from(row[3]) / want - 1.0).abs() < 1e-6 && row[3] <= 1.0);
            let s = slope_variance_total([row[0], row[1]], row[2]);
            // The shader's floor: rms tilt 0.8 degrees, glass to the eye.
            let mss = f64::from((s[0] * row[3]).max(2e-4) + (s[1] * row[3]).max(2e-4));
            assert!(mss >= last * 0.995, "{w} m/s over {x} m: {mss} after {last}");
            last = mss;
        }
    }
}

/// ADR 0099, 5: tarns get less than the cell's wind and open lakes all of it; waves die below a
/// threshold wind, without a step, and a calm tarn is a mirror (rms slope under 1 degree).
#[test]
fn tarns_are_sheltered_and_ripples_need_wind() {
    let (tarn, open) = (lake(2684.6, None, "Lake Blanche", "alpine_tarn"), lake(1265.0, None, "Great Salt Lake", "gsl_open"));
    for hour in [3.0, 12.0, 18.0, 21.5] {
        let speed = |b: &LakeBody| wind_vector(b, hour).map(|x| x * x).iter().sum::<f64>().sqrt();
        let cell = |key: &str| crate::wind::june_wind(key, hour).0;
        assert!((speed(&tarn) / cell("tarns") - shelter("tarns")).abs() < 1e-9 && shelter("tarns") < 0.6);
        assert!((speed(&open) / cell("gsl") - 1.0).abs() < 1e-9);
    }
    assert!(calm(0.0) < 0.05 && calm(0.6) < 0.05 && calm(3.0) == 1.0);
    for i in 0..400 {
        let u = f64::from(i) * 0.01;
        assert!((0.0..0.02).contains(&(calm(u + 0.01) - calm(u))), "step at {u} m/s");
    }
    let s = slope_variance_total([0.5, 0.0], 0.0);
    let rms = (f64::from(s[0].max(s[1])) * calm(0.5)).sqrt();
    assert!(rms < 1f64.to_radians(), "calm lake tilts {rms} rad");
}

/// README, slope budget: the fitted wave spectrum carries exactly the law's slope variance along
/// and across the wind (1.5% is the metric's own target), so waves drawn and waves left to the
/// BRDF add up to it.
#[test]
fn drawn_and_unresolved_waves_share_one_slope_budget() {
    for (u, x) in [(4.0, 1e4), (6.0, 1e4), (10.0, 5e4)] {
        let mut s = Spectrum::fit(WaveInput { u10: u, wind_dir: 0.3, fetch_m: x, depth_m: f64::INFINITY, body: 0 });
        let cm = slope_variance_total([u as f32, 0.0], 0.0);
        let total = [f64::from(cm[0]), f64::from(cm[1])].map(|v| v * fetch_factor(u, x));
        assert!(s.set_budget(total), "{u} m/s over {x} m: budget not met");
        let (up, cross) = s.mss_band(1e-4, 1e5);
        assert!((up / total[0] - 1.0).abs() < 0.015 && (cross / total[1] - 1.0).abs() < 0.015, "{u} m/s: {up}, {cross} for {total:?}");
    }
}
