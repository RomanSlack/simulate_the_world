//! The litter field: how much of the ground each kind of litter hides, on planet-fixed cells of
//! 512 finest units (1.1 m), summed from the plants that stand there.
//!
//! All integer: the sum does not depend on the order of the plants, on the window or on the
//! machine, so [`crate::place`] may take yes or no decisions from it (AGENTS.md rule 3).
//!
//! Leaves fall in a plateau under the crown with an exponential tail (negative exponential:
//! Ferrari and Sugita 1996, Can. J. For. Res.; plateau and tail length assumed).

use std::sync::OnceLock;

use crate::shed::{Form, SHEDS, Shed, colour};

/// Texels per side and finest-unit shift of one texel; layers of the texture.
pub const N: usize = 512;
pub const SHIFT: u32 = 9;
pub const LAYERS: usize = 3;
/// The window moves in steps of this many texels.
pub const SNAP: i64 = 32;
/// Kernel table steps per squared crown radius, and its reach in crown radii.
const STEPS: u64 = 64;
const REACH: u64 = 3;
/// Litter hidden ground: 1 - exp(-DEPTH x leaf fall), so 80% under one crown, 96% under two.
/// FIA ground cover: litter and duff are 64 to 86% of the ground in conifer and maple stands.
const DEPTH: f64 = 1.6;

/// A plant that sheds. Finest-unit address and sizes in finest units (2.2 mm).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plant {
    pub i: u32,
    pub j: u32,
    pub crown_r: u32,
    pub stem_r: u32,
    /// Index into [`SHEDS`].
    pub shed: u8,
}

/// Window of the field. Texel (x, y) covers finest units from ((ci + x) << SHIFT, ...).
#[derive(Clone, Debug)]
pub struct Field {
    pub face: u8,
    pub ci: i64,
    pub cj: i64,
    /// Layer 0: ground hidden by needles, by leaves, by twigs, by either litter (x 255).
    /// Layer 1: needle colour (square root), needle length (1/4 mm steps).
    /// Layer 2: leaf colour (square root), form in the top 3 bits, length in 4 mm steps.
    pub texels: Vec<[u8; 4]>,
}

/// Fall density at squared distance t / STEPS crown radii, Q12.
fn kernel() -> &'static [u32] {
    static K: OnceLock<Vec<u32>> = OnceLock::new();
    K.get_or_init(|| {
        (0..STEPS * REACH * REACH)
            .map(|t| {
                let r = libm::sqrt((t as f64 + 0.5) / STEPS as f64);
                let end = 1.0 - (r / REACH as f64).powi(4);
                libm::rint(4096.0 * libm::exp(-(r - 0.7).max(0.0) / 0.45) * end) as u32
            })
            .collect()
    })
}

/// Colours stored where nothing of the kind lies: old needles, old leaves.
const EMPTY: [[f32; 3]; 2] = [[0.144, 0.095, 0.058], [0.227, 0.157, 0.096]];

/// Hidden share x 255 for a fall density in 1/64.
fn cover() -> &'static [u8] {
    static C: OnceLock<Vec<u8>> = OnceLock::new();
    C.get_or_init(|| (0..512).map(|q| libm::rint(255.0 * (1.0 - libm::exp(-DEPTH * q as f64 / 64.0))) as u8).collect())
}

fn root8(c: f32) -> u32 {
    libm::rintf(libm::sqrtf(c) * 255.0) as u32
}

/// Corner of the window for a camera at finest-unit address (i, j).
pub fn window_at(i: u32, j: u32) -> (i64, i64) {
    let snap = |x: u32| (x as i64 >> SHIFT).div_euclid(SNAP) * SNAP + SNAP / 2 - N as i64 / 2;
    (snap(i), snap(j))
}

impl Field {
    pub fn build(face: u8, (ci, cj): (i64, i64), plants: &[Plant], doy: u32) -> Field {
        #[derive(Clone, Copy, Default)]
        struct Acc {
            fall: [u32; 2],
            twig: u32,
            rgb: [[u32; 3]; 2],
            len: [u32; 2],
            /// Most fall from one plant, to name the leaf shape.
            top: (u32, u8),
        }
        let kinds: Vec<([u32; 3], u32)> = SHEDS
            .iter()
            .map(|s| {
                let twig = libm::rintf(255.0 * crate::loads::LOADS[s.load].twig_cover().min(0.25)) as u32;
                (colour(s, doy).map(root8), twig)
            })
            .collect();
        let (k, sat) = (kernel(), cover());
        let mut acc = vec![Acc::default(); N * N];
        let half = 1i64 << (SHIFT - 1);
        for p in plants {
            let r = p.crown_r.max(1 << SHIFT >> 1) as u64;
            let reach = (REACH * r) as i64;
            let span = |c: u32, o: i64| {
                let lo = ((c as i64 - reach) >> SHIFT) - o;
                let hi = ((c as i64 + reach) >> SHIFT) - o;
                lo.clamp(0, N as i64)..(hi + 1).clamp(0, N as i64)
            };
            let s: &Shed = &SHEDS[p.shed as usize];
            let g = (s.form != Form::Needle) as usize;
            let (rgb, twig) = kinds[p.shed as usize];
            for y in span(p.j, cj) {
                for x in span(p.i, ci) {
                    let dx = ((ci + x) << SHIFT) + half - p.i as i64;
                    let dy = ((cj + y) << SHIFT) + half - p.j as i64;
                    let t = (dx * dx + dy * dy) as u64 * STEPS / (r * r);
                    let Some(&w) = k.get(t as usize) else { continue };
                    let a = &mut acc[y as usize * N + x as usize];
                    a.fall[g] += w;
                    a.twig += w * twig;
                    for (sum, c) in a.rgb[g].iter_mut().zip(rgb) {
                        *sum += w * c;
                    }
                    a.len[g] += w * (s.len_mm as u32).min(124);
                    if g == 1 {
                        a.top = a.top.max((w, p.shed));
                    }
                }
            }
        }
        let mut texels = vec![[0u8; 4]; LAYERS * N * N];
        for (n, a) in acc.iter().enumerate() {
            let sum = a.fall[0] + a.fall[1];
            if sum == 0 {
                // no cover, but a plausible colour: the shader blends between texels
                for g in 0..2 {
                    let c = EMPTY[g].map(|v| root8(v) as u8);
                    texels[(g + 1) * N * N + n] = [c[0], c[1], c[2], [100, (Form::Round as u8) << 5 | 12][g]];
                }
                continue;
            }
            let all = sat[(sum >> 6).min(511) as usize] as u32;
            let part = |g: usize| (all * a.fall[g] + sum / 2) / sum;
            let mean = |v: u32, w: u32| if w == 0 { 0 } else { (v + w / 2) / w };
            texels[n] = [part(0) as u8, part(1) as u8, (mean(a.twig, sum) * all / 255) as u8, all as u8];
            for g in 0..2 {
                let none = a.fall[g] == 0;
                let c: [u8; 3] = std::array::from_fn(|c| if none { root8(EMPTY[g][c]) } else { mean(a.rgb[g][c], a.fall[g]) } as u8);
                let len = if none { 25 + 23 * g as u32 } else { mean(a.len[g], a.fall[g]) };
                let w = if g == 0 { (len * 4).min(255) } else { (SHEDS[a.top.1 as usize].form as u32) << 5 | (len / 4).min(31) };
                texels[(g + 1) * N * N + n] = [c[0], c[1], c[2], w as u8];
            }
        }
        Field { face, ci, cj, texels }
    }

    /// Hidden share of the ground (x 255) in the texel of a finest-unit address; 0 outside.
    pub fn closure(&self, i: i64, j: i64) -> u8 {
        self.texel(0, i, j)[3]
    }

    pub fn texel(&self, layer: usize, i: i64, j: i64) -> [u8; 4] {
        let (x, y) = ((i >> SHIFT) - self.ci, (j >> SHIFT) - self.cj);
        if x < 0 || y < 0 || x >= N as i64 || y >= N as i64 { [0; 4] } else { self.texels[layer * N * N + y as usize * N + x as usize] }
    }

    /// Mean hidden share over 18 m around an address: how much of a stand this is. The dead wood
    /// of a gap comes from the trees that used to fill it, so logs follow this, not [`Self::closure`].
    pub fn stand(&self, i: i64, j: i64) -> u32 {
        // blocks of 4 texels, planet-fixed
        let (bi, bj) = (i >> (SHIFT + 2) << 2, j >> (SHIFT + 2) << 2);
        let mut sum = 0u32;
        for y in 0..4 {
            for x in 0..4 {
                let at = |b: i64, k: i64| ((b + k * 4 - 6 + 1) << SHIFT) + 1;
                sum += self.closure(at(bi, x), at(bj, y)) as u32;
            }
        }
        sum / 16
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shed::shed_of;
    use stw_procgen_core::pcg4d;

    fn stand(n: u32) -> Vec<Plant> {
        let (fir, aspen) = (shed_of("ABLA").unwrap(), shed_of("POTR5").unwrap());
        (0..n)
            .map(|k| {
                let h = pcg4d([k, 5, 6, 7]);
                Plant { i: 1_000_000 + h[0] % 200_000, j: 2_000_000 + h[1] % 200_000, crown_r: 600 + h[2] % 700, stem_r: 60, shed: if h[3] & 1 == 0 { fir } else { aspen } }
            })
            .collect()
    }

    #[test]
    fn order_and_window_do_not_matter() {
        let mut p = stand(900);
        let at = window_at(1_100_000, 2_100_000);
        let a = Field::build(2, at, &p, 200);
        p.reverse();
        assert_eq!(a.texels, Field::build(2, at, &p, 200).texels);
        let b = Field::build(2, (at.0 + SNAP, at.1 - SNAP), &p, 200);
        let mut seen = 0;
        for j in (1_950_000..2_250_000i64).step_by(3_001) {
            for i in (950_000..1_250_000i64).step_by(3_001) {
                let inside = |f: &Field| {
                    let (x, y) = ((i >> SHIFT) - f.ci, (j >> SHIFT) - f.cj);
                    (0..N as i64).contains(&x) && (0..N as i64).contains(&y)
                };
                if inside(&a) && inside(&b) {
                    for l in 0..LAYERS {
                        assert_eq!(a.texel(l, i, j), b.texel(l, i, j));
                    }
                    seen += 1;
                }
            }
        }
        assert!(seen > 4000);
    }

    #[test]
    fn litter_lies_under_the_plant_that_dropped_it() {
        let aspen = Plant { i: 1_100_000, j: 2_100_000, crown_r: 900, stem_r: 50, shed: shed_of("POTR5").unwrap() };
        let spruce = Plant { i: 1_120_000, shed: shed_of("PIEN").unwrap(), ..aspen };
        let f = Field::build(0, window_at(1_110_000, 2_100_000), &[aspen, spruce], 200);
        let under = |p: &Plant, d: i64| f.texel(0, p.i as i64 + d, p.j as i64);
        let (a, s) = (under(&aspen, 0), under(&spruce, 0));
        assert!(a[1] > 190 && a[0] == 0 && s[0] > 190 && s[1] == 0, "{a:?} {s:?}");
        // thins outward, gone beyond three crown radii
        assert!(under(&aspen, -1200)[1] < a[1] && under(&aspen, -1200)[1] > 20 && under(&aspen, -3300) == [0; 4]);
        assert_eq!(f.texel(2, aspen.i as i64, aspen.j as i64)[3] >> 5, Form::Round as u8);
        assert!(a[2] > 0 && a[2] < 40, "twigs hide a few per cent: {a:?}");
    }
}
