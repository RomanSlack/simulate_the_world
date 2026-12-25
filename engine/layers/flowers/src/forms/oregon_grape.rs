//! Creeping Oregon grape (Mahonia repens, MARE11): low evergreen clumps on runners, under
//! conifers, maple, oak and aspen. Sources and the status of every number:
//! docs/research/species/rose-grape.md.
//!
//! One instance of the table is a clump: a few shoots on one runner. [`clump`] gives the shoots,
//! [`leaves`] their holly-like leaflets, [`red_q8`] which leaves are red in winter. What exists,
//! how many and which leaf is red come from integer hashing only.

use super::spec::*;

/// Ground one clump hides from above (m2), measured on the form by the test below.
pub const HIDDEN_M2: f32 = 0.080;
/// Ground cover under Douglas fir and white fir, Wasatch forest inventory plots.
pub const FIR_COVER: f32 = 0.0107;

pub const GREEN: [f32; 3] = [0.089, 0.125, 0.042];
/// Red to purple-brown winter leaf (estimate from photos: no spectrum found).
pub const RED: [f32; 3] = [0.085, 0.040, 0.032];

pub const MARE11: Species = Species {
    code: "MARE11",
    name: "creeping Oregon grape",
    // nearest existing shape: pinnate leaves from a creeping stem. `clump` is the real one.
    form: Form::Fern,
    stem_m: 0.17,
    stems: 5,
    leaves: 20,
    leaf_m: [0.16, 0.085],
    head_m: 0.05,
    parts: 25,
    density: 0.836,
    drift_share: 0.16,
    elev: [1300.0, 1450.0, 2650.0, 2950.0],
    habitat: [0.0, 0.32, 0.0, 0.10, 1.0, 0.0],
    bloom: [84.0, 100.0, 132.0, 152.0],
    rgbt: [[0.089, 0.125, 0.042, 1.0], [0.62, 0.42, 0.020, 0.45], [0.52, 0.36, 0.020, 0.2], [0.110, 0.080, 0.055, 0.0], [0.100, 0.130, 0.220, 0.0]],
};

pub const MARE11_EXTRA: Extra = Extra {
    leafy: [-2.0, -1.0, 400.0, 401.0], // evergreen: must stand outside its bloom too
    height_range_m: [0.08, 0.30],
    leaf_range_m: [0.08, 0.26],
    crown_r_m: 0.37,
    open_per_stem: 12,
    stands: &[
        ("Mixed Conifer", 0.134, 0.0107),
        ("Maple", 0.0664, 0.0053),
        ("Aspen", 0.0138, 0.0011),
        ("Gambel Oak", 0.0150, 0.0012),
        ("Mahogany", 0.0138, 0.0011),
        ("Spruce-Fir", 0.0038, 0.0003),
        ("Lodgepole", 0.0, 0.0),
    ],
};

fn f(x: u32) -> f32 {
    (x >> 8) as f32 / 16_777_216.0
}
fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shoot {
    /// Foot on the ground, clump frame (m).
    pub foot: [f32; 2],
    pub height_m: f32,
    pub leaves: u32,
    /// Carries a raceme (yellow in spring, blue berries from midsummer).
    pub flowering: bool,
    pub hash: [u32; 4],
}

/// The shoots of the clump at an address, along one runner.
pub fn clump(addr: [u32; 3], seed: u32) -> Vec<Shoot> {
    let h = pcg4d([addr[0], addr[1], addr[2], seed]);
    let n = 3 + h[0] % 6;
    let mut dir = f(h[1]) * std::f32::consts::TAU;
    let mut p = [0.0f32; 2];
    let mut out: Vec<Shoot> = (0..n)
        .map(|k| {
            let a = pcg4d([h[2], h[3], k, 0x4772_6170]);
            let foot = p;
            dir += (f(a[0]) - 0.5) * 2.0;
            let step = mix(0.07, 0.17, f(a[1]));
            p = [p[0] + step * dir.cos(), p[1] + step * dir.sin()];
            let b = pcg4d([a[2], a[3], k, 0x5368_6f6f]);
            Shoot { foot, height_m: mix(0.09, 0.25, 0.5 * (f(b[0]) + f(b[1]))), leaves: 3 + b[2] % 3, flowering: b[3] & 255 < 77, hash: a }
        })
        .collect();
    let c = [0, 1].map(|i| out.iter().map(|s| s.foot[i]).sum::<f32>() / n as f32);
    out.iter_mut().for_each(|s| s.foot = [s.foot[0] - c[0], s.foot[1] - c[1]]);
    out
}

/// One leaflet: centre, half length and half width as vectors (m), clump frame, z up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leaflet {
    pub centre: [f32; 3],
    pub along: [f32; 3],
    pub across: [f32; 3],
    /// Spine-tipped teeth on the whole edge.
    pub teeth: u32,
    /// Leaf's colour byte: red when under [`red_q8`].
    pub red_u8: u32,
}

/// Leaflets of a leaf: 3, 5 or 7, of 256 leaves.
pub const LEAFLETS_Q8: [(u32, u32); 3] = [(3, 26), (5, 141), (7, 89)];

/// All leaflets of leaf `k` of a shoot, base pair first, the end leaflet last.
pub fn leaf(s: &Shoot, k: u32) -> Vec<Leaflet> {
    let a = pcg4d([s.hash[0], s.hash[1], k, 0x4c65_6166]);
    let b = pcg4d([a[0], a[1], a[2], k]);
    let mut u = b[0] & 255;
    let mut n = 7;
    for (c, q) in LEAFLETS_Q8 {
        if u < q {
            n = c;
            break;
        }
        u -= q;
    }
    // leaves turn by the golden angle around the shoot and leave its upper half
    let az = f(s.hash[2]) * std::f32::consts::TAU + 2.399_963 * k as f32 + (f(a[0]) - 0.5) * 0.5;
    let el = mix(0.05, 0.60, f(a[1]));
    let z0 = s.height_m * mix(0.45, 0.72, (k as f32 + 0.5) / s.leaves as f32);
    let (ca, sa, ce, se) = (az.cos(), az.sin(), el.cos(), el.sin());
    let t = [ca * ce, sa * ce, se]; // along the leaf stalk
    let side = [-sa, ca, 0.0];
    let size = mix(0.030, 0.056, 0.5 * (f(a[2]) + f(a[3]))); // leaflet length
    let pairs = (n - 1) / 2;
    let stalk = mix(0.020, 0.045, f(b[1]));
    let gap = 0.72 * size;
    (0..n)
        .map(|i| {
            let c = pcg4d([a[3], b[2], i, k]);
            let end = i == n - 1;
            let pair = if end { pairs } else { i / 2 };
            let sgn = if i % 2 == 0 { 1.0 } else { -1.0 };
            let len = size * mix(0.88, 1.12, f(c[0])) * if end { 1.12 } else { 1.0 };
            let wid = len * mix(0.46, 0.62, f(c[1]));
            // side leaflets stand off at 60 to 80 degrees and fold up a little
            let (d, lift) = if end { (0.0, 0.0) } else { (sgn * mix(1.05, 1.40, f(c[2])), mix(-0.05, 0.35, f(c[3]))) };
            let mut l = [0, 1, 2].map(|q| t[q] * d.cos() + side[q] * d.sin());
            l[2] += lift;
            let m = (l[0] * l[0] + l[1] * l[1] + l[2] * l[2]).sqrt();
            let l = l.map(|x| x / m);
            // the blade faces up: across is level and square to `along`
            let g = l[0].hypot(l[1]).max(1e-4);
            let w = [-l[1] / g, l[0] / g, 0.0];
            let at = stalk + gap * pair as f32;
            let base = [s.foot[0] + t[0] * at, s.foot[1] + t[1] * at, z0 + t[2] * at];
            Leaflet {
                centre: [0, 1, 2].map(|q| base[q] + l[q] * len * 0.5),
                along: l.map(|x| x * len * 0.5),
                across: w.map(|x| x * wid * 0.5),
                teeth: 2 * (4 + c[2] % 7),
                red_u8: b[3] & 255,
            }
        })
        .collect()
}

/// Plants with coloured leaves by month, of 256 (Utah photo records, January first).
const COLOURED_Q8: [u32; 12] = [157, 141, 66, 32, 52, 33, 23, 47, 50, 65, 96, 103];

/// Leaves that are red, of 256: day of year and open sky over the plant (0 deep shade, 256 open).
pub fn red_q8(day: u32, open_q8: u32) -> u32 {
    let x = (day % 365) * 12 * 256 / 365 + 128; // months, 1/256, from the middle of the month before
    let (m, t) = ((x >> 8) as usize, x & 255);
    let plants = (COLOURED_Q8[(m + 11) % 12] * (256 - t) + COLOURED_Q8[m % 12] * t) >> 8;
    (plants * (64 + open_q8 * 3 / 4)) >> 8
}

/// Mean colour of the leaves seen from above.
pub fn mean_reflectance_on(day: u32, open_q8: u32) -> [f32; 3] {
    let r = red_q8(day, open_q8) as f32 / 256.0;
    [0, 1, 2].map(|c| mix(GREEN[c], RED[c], r))
}
/// The same in late June in half shade.
pub fn mean_reflectance() -> [f32; 3] {
    mean_reflectance_on(176, 128)
}
/// Ground hidden from straight above at a density of clumps.
pub fn cover(clumps_per_m2: f32) -> f32 {
    1.0 - (-clumps_per_m2 * HIDDEN_M2).exp()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Highest leaflet over every point of a square tile that repeats, seen from above.
    struct Map {
        n: usize,
        px: f32,
        top: Vec<(f32, u32)>,
    }
    impl Map {
        fn new(size_m: f32, px: f32) -> Self {
            let n = (size_m / px) as usize;
            Map { n, px, top: vec![(-1.0, 999); n * n] }
        }
        fn add(&mut self, l: &Leaflet, at: [f32; 2]) {
            let (a, b) = (l.along, l.across);
            let det = a[0] * b[1] - a[1] * b[0];
            if det.abs() < 1e-9 {
                return;
            }
            let c = [l.centre[0] + at[0], l.centre[1] + at[1]];
            let r = [0, 1].map(|i| a[i].hypot(b[i]));
            let i0 = [0, 1].map(|i| ((c[i] - r[i]) / self.px).floor() as i64);
            let i1 = [0, 1].map(|i| ((c[i] + r[i]) / self.px).ceil() as i64);
            for y in i0[1]..=i1[1] {
                for x in i0[0]..=i1[0] {
                    let d = [(x as f32 + 0.5) * self.px - c[0], (y as f32 + 0.5) * self.px - c[1]];
                    let (u, v) = ((d[0] * b[1] - d[1] * b[0]) / det, (a[0] * d[1] - a[1] * d[0]) / det);
                    if u * u + v * v <= 1.0 {
                        let z = l.centre[2] + u * a[2] + v * b[2];
                        let n = self.n as i64;
                        let t = &mut self.top[(y.rem_euclid(n) * n + x.rem_euclid(n)) as usize];
                        if z > t.0 {
                            *t = (z, l.red_u8);
                        }
                    }
                }
            }
        }
        fn hidden(&self) -> usize {
            self.top.iter().filter(|t| t.1 != 999).count()
        }
    }

    fn all(i: u32) -> Vec<Leaflet> {
        clump([i, 11, 12], 5).iter().flat_map(|s| (0..s.leaves).flat_map(|k| leaf(s, k)).collect::<Vec<_>>()).collect()
    }

    #[test]
    fn shoots_and_leaves_keep_to_the_table() {
        let (mut shoots, mut nl, mut hs, mut reach) = (0, 0, 0.0, 0.0);
        let mut counts = [0u32; 10];
        for i in 0..2000 {
            let c = clump([i, 11, 12], 5);
            assert_eq!(c, clump([i, 11, 12], 5));
            assert!((3..=8).contains(&c.len()));
            shoots += c.len();
            reach += all(i).iter().map(|l| l.centre[0].hypot(l.centre[1])).fold(0.0, f32::max);
            for w in c.windows(2) {
                let d = (w[0].foot[0] - w[1].foot[0]).hypot(w[0].foot[1] - w[1].foot[1]);
                assert!((0.069..0.171).contains(&d), "shoot spacing {d}");
            }
            for s in &c {
                nl += s.leaves;
                let mut top = 0.0f32;
                for k in 0..s.leaves {
                    let l = leaf(s, k);
                    counts[l.len()] += 1;
                    for x in &l {
                        let len = 2.0 * x.along.iter().map(|v| v * v).sum::<f32>().sqrt();
                        let wid = 2.0 * x.across.iter().map(|v| v * v).sum::<f32>().sqrt();
                        assert!((0.02..=0.075).contains(&len), "leaflet {len}");
                        assert!((0.01..=0.045).contains(&wid), "leaflet width {wid}");
                        assert!((6..=24).contains(&x.teeth));
                        top = top.max(x.centre[2] + x.along[2].abs());
                    }
                }
                assert!((0.04..0.36).contains(&top), "top {top}");
                hs += top;
            }
        }
        assert!(counts.iter().enumerate().all(|(n, &c)| c == 0 || [3, 5, 7].contains(&n)));
        let h = hs / shoots as f32;
        println!("mean height {h:.3}, reach {:.3}, shoots {:.2}, leaves per shoot {:.2}", reach / 2000.0, shoots as f32 / 2000.0, nl as f32 / shoots as f32);
        assert!((h / MARE11.stem_m - 1.0).abs() < 0.10, "height {h}");
        assert!((reach / 2000.0 / MARE11_EXTRA.crown_r_m - 1.0).abs() < 0.10, "reach {}", reach / 2000.0);
        let leaves = nl as f32 / 2000.0;
        assert!((leaves / (MARE11.leaves as f32 * 5.5 / 5.0) - 1.0).abs() < 0.03, "leaves {leaves}");
    }

    #[test]
    fn far_cover_and_colour_equal_the_form() {
        let one = (0..1200)
            .map(|i| {
                let mut m = Map::new(1.6, 0.004);
                all(i).iter().for_each(|l| m.add(l, [0.8, 0.8]));
                m.hidden() as f32 * 0.004 * 0.004
            })
            .sum::<f32>()
            / 1200.0;
        println!("one clump hides {one:.4} m2");
        assert!((one / HIDDEN_M2 - 1.0).abs() < 0.03, "one clump hides {one}");
        // a stand at drift density and a dense patch, seen as pixels, against the closed forms
        for (dens, day, open) in [(MARE11.density, 176, 128), (6.0, 15, 256)] {
            let (size, tiles) = (10.0, 4u32);
            let (mut hit, mut red, mut all_px) = (0, 0, 0);
            for t in 0..tiles {
                let mut m = Map::new(size, 0.008);
                for i in 0..(dens * size * size) as u32 {
                    let p = pcg4d([i, t, 77, 78]);
                    all(i + t * 10_000).iter().for_each(|l| m.add(l, [f(p[0]) * size, f(p[1]) * size]));
                }
                hit += m.hidden();
                red += m.top.iter().filter(|x| x.1 < red_q8(day, open)).count();
                all_px += m.top.len();
            }
            let (near, far) = (hit as f32 / all_px as f32, cover(dens));
            println!("density {dens}: near {near:.4}, far {far:.4}, red {:.3}", red as f32 / hit as f32);
            assert!((near / far - 1.0).abs() < 0.04, "cover {near} vs {far}");
            let r = red as f32 / hit as f32;
            let far_c = mean_reflectance_on(day, open);
            for c in 0..3 {
                let n = mix(GREEN[c], RED[c], r);
                assert!((n / far_c[c] - 1.0).abs() < 0.03, "colour {c}: {n} vs {}", far_c[c]);
            }
        }
    }

    #[test]
    fn stands_match_the_plots() {
        // density x drift share x hidden ground is the plot cover under fir
        let c = MARE11.density * MARE11.drift_share * HIDDEN_M2;
        assert!((c / FIR_COVER - 1.0).abs() < 0.03, "{c}");
        // inside a drift: 6.3 to 7.5% where it was recorded
        let d = cover(MARE11.density);
        assert!((0.055..0.080).contains(&d), "{d}");
        for (name, n, c) in MARE11_EXTRA.stands {
            assert!((cover(*n) - c).abs() < 0.0003, "{name}: {} vs {c}", cover(*n));
        }
    }

    #[test]
    fn red_in_winter_and_in_the_open() {
        assert!(red_q8(15, 256) > 140 && red_q8(196, 256) < 40);
        for d in 0..365 {
            assert!(red_q8(d, 0) <= red_q8(d, 256));
            assert!(red_q8(d, 256).abs_diff(red_q8((d + 1) % 365, 256)) <= 4, "day {d}");
        }
    }
}
