use super::mineral_fork as stones;
use crate::formation::*;

// Wasatch Formation and Echo Canyon Conglomerate (red conglomerates behind the range): the two
// rows, and what a row cannot say: which stone sits where, and which bed is conglomerate.
// Numbers and sources: docs/research/rocks/conglomerate.md.
//
// The stones are those of the clast field in `mineral_fork` (class, lattice, cell, seed). That
// field is thinner than a conglomerate, so a size class is looked up in one to three layers (the
// field under other seeds), and a second hash of the stone's id drops the surplus and gives the
// kind. Whether there is a stone and its kind are integer comparisons. Beds are the field's lenses
// too, with kinds and scale of their own.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    TanQuartzite,
    /// Purple, pink and red, from the old quartzites.
    RedQuartzite,
    Sandstone,
    Carbonate,
    Gneiss,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Bed {
    Conglomerate,
    Sandstone,
    Mudstone,
}

/// Weathered colour per `Kind`.
pub const KIND_RGB: [[f32; 3]; 5] = [stones::KIND_RGB[0], [0.230, 0.160, 0.145], [0.322, 0.240, 0.152], stones::KIND_RGB[2], [0.250, 0.221, 0.188]];
/// How far a stone stands out of the matrix per metre of its long axis, and at most (m).
const PROUD: [f64; 5] = [0.15, 0.15, 0.08, 0.05, 0.03];
const PROUD_MAX: f64 = 0.12;

pub struct Unit {
    /// The conglomerate beds: ledges and cliffs. The far colour of all beds is `unit_rgb`.
    pub row: Formation,
    /// Share of a conglomerate bed per size class of the clast field, in percent.
    pub share_pc: [f64; stones::CLASSES],
    /// Layers of the clast field per class, and of 65,536 stones there the ones kept
    /// (test `kept_stones_make_the_share`).
    layers: [u32; stones::CLASSES],
    keep: [u32; stones::CLASSES],
    /// Of 256 stones: tan quartzite, red quartzite, sandstone, carbonate; the rest gneiss.
    kinds: [u32; 4],
    /// Of 256 beds: sandstone, mudstone; the rest conglomerate.
    beds: [u32; 2],
    /// Beds are 1 to 5 m over this thick, 3 m over this on average.
    bed_div: i64,
    /// Colour of the sandstone and the mudstone beds.
    fine_rgb: [[f32; 3]; 2],
}

const JOINTS: [Option<JointSet>; 2] = [
    Some(JointSet { spacing: range(1.5, 4.0, 10.0), dip_az: 198.0, dip: 85.0, open: range(0.002, 0.010, 0.05) }),
    Some(JointSet { spacing: range(2.0, 6.0, 15.0), dip_az: 108.0, dip: 85.0, open: range(0.002, 0.010, 0.05) }),
];

pub const WASATCH: Unit = Unit {
    row: Formation {
        name: "Wasatch Formation (conglomerate)",
        class: 2,
        beds: Some(range(0.95, 1.5, 2.06)),
        bed_dip: Some((5.0, 45.0)),
        joints: JOINTS,
        block: range(0.3, 0.8, 2.0),
        block_ratio: [0.8, 0.55],
        block_round: 0.5,
        fresh: [0.250, 0.140, 0.092],
        weathered: [0.250, 0.140, 0.092],
        stained: [0.306, 0.133, 0.085],
        share: Shares { fresh: 0.05, stained: 0.08, varnish: 0.0, lichen_dark: 0.08, lichen_green: 0.02 },
        clasts: Some(Clasts { cover: 0.55, size: range(0.0095, 0.052, 0.232), round: 0.7, rgb: [0.2621, 0.2093, 0.1602] }),
        rough: range(0.010, 0.025, 0.060),
    },
    share_pc: [0.1, 0.5, 2.5, 6.5, 11.0, 13.0, 10.0, 6.0, 3.5, 1.9],
    layers: [1, 1, 1, 2, 2, 3, 2, 2, 1, 1],
    keep: [21830, 21708, 40000, 41093, 54252, 45057, 59464, 44226, 56324, 35741],
    kinds: [84, 56, 56, 52],
    beds: [90, 51],
    bed_div: 2,
    fine_rgb: [[0.260, 0.175, 0.115], [0.215, 0.125, 0.072]],
};

pub const ECHO_CANYON: Unit = Unit {
    row: Formation {
        name: "Echo Canyon Conglomerate",
        class: 2,
        beds: Some(range(1.9, 3.0, 4.12)),
        bed_dip: None,
        joints: JOINTS,
        block: range(0.4, 1.2, 3.5),
        block_ratio: [0.8, 0.55],
        block_round: 0.4,
        fresh: [0.270, 0.165, 0.110],
        weathered: [0.270, 0.165, 0.110],
        stained: [0.306, 0.133, 0.085],
        share: Shares { fresh: 0.05, stained: 0.08, varnish: 0.03, lichen_dark: 0.06, lichen_green: 0.01 },
        clasts: Some(Clasts { cover: 0.60, size: range(0.0135, 0.098, 0.450), round: 0.4, rgb: [0.2830, 0.2285, 0.1654] }),
        rough: range(0.015, 0.040, 0.090),
    },
    share_pc: [0.6, 2.5, 7.0, 12.0, 13.0, 10.0, 7.0, 4.0, 2.5, 1.4],
    layers: [3, 2, 2, 3, 3, 2, 2, 2, 1, 1],
    keep: [43759, 54996, 58696, 56345, 50947, 62874, 49855, 34395, 46037, 29783],
    kinds: [74, 3, 110, 69],
    beds: [20, 6],
    bed_div: 1,
    fine_rgb: [[0.300, 0.215, 0.145], [0.215, 0.125, 0.072]],
};

/// stw_procgen_core::noise::pcg3d, word for word.
fn pcg3d(v: [u32; 3]) -> [u32; 3] {
    let mut v = v.map(|x| x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223));
    v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[2]));
    v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
    v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
    v = v.map(|x| x ^ (x >> 16));
    v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[2]));
    v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
    v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
    v
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stone {
    pub class: usize,
    pub kind: Kind,
    pub clast: stones::Clast,
    /// 0 at the centre, 1 on the surface.
    pub depth: f64,
}

impl Unit {
    /// The stone at a point of a conglomerate bed (ECEF, 2^-12 m), among the `classes` largest.
    /// Larger stones win; stones may touch.
    pub fn at(&self, p: [i64; 3], seed: u32, classes: usize) -> Option<Stone> {
        for k in 0..classes.min(stones::CLASSES) {
            let edge = stones::cell_units(k);
            for i in 0..2 * self.layers[k] {
                let q = p.map(|x| x + (i & 1) as i64 * (edge / 2));
                let seed = seed ^ (i >> 1).wrapping_mul(0x9e37_79b9);
                let Some(clast) = stones::clast(k, i & 1, q.map(|x| x.div_euclid(edge) as i32), seed) else { continue };
                let h = pcg3d([clast.id, seed, 0x434f_4e47]);
                if h[0] >> 16 >= self.keep[k] {
                    continue;
                }
                let depth = stones::depth(&clast, q.map(|x| (x.rem_euclid(edge) as f64 + 0.5) * stones::UNIT));
                if depth < 1.0 {
                    return Some(Stone { class: k, kind: self.kind(h[1] >> 24), clast, depth });
                }
            }
        }
        None
    }

    fn kind(&self, mut pick: u32) -> Kind {
        for (w, k) in self.kinds.into_iter().zip([Kind::TanQuartzite, Kind::RedQuartzite, Kind::Sandstone, Kind::Carbonate]) {
            if pick < w {
                return k;
            }
            pick -= w;
        }
        Kind::Gneiss
    }

    /// The bed at height `h` across the bedding (2^-12 m) in lens patch `patch` (`stones::LENS`
    /// along strike and dip): its number, kind, and the share of its thickness below the point.
    pub fn bed(&self, h: i64, patch: [i32; 2], seed: u32) -> (i32, Bed, f64) {
        let (j, _, t) = stones::bed(h * self.bed_div, patch, seed);
        let pick = pcg3d([patch[0] as u32 ^ seed, patch[1] as u32, j as u32 ^ 0x434f_4245])[0] >> 24;
        let [s, m] = self.beds;
        let bed = if pick < s {
            Bed::Sandstone
        } else if pick < s + m {
            Bed::Mudstone
        } else {
            Bed::Conglomerate
        };
        (j, bed, t)
    }

    /// Mean colour of the stones.
    pub fn stone_rgb(&self) -> [f64; 3] {
        let [a, b, c, d] = self.kinds;
        let w = [a, b, c, d, 256 - a - b - c - d];
        std::array::from_fn(|i| (0..5).map(|j| w[j] as f64 / 256.0 * KIND_RGB[j][i] as f64).sum())
    }

    /// Mean colour between the stones of the `classes` largest: matrix and all smaller stones.
    /// `ground_rgb(0)` is the far colour of a conglomerate bed (without lichen, stain, shadow).
    pub fn ground_rgb(&self, classes: usize) -> [f64; 3] {
        let share = |r: std::ops::Range<usize>| self.share_pc[r].iter().sum::<f64>() / 100.0;
        let (large, small, s) = (share(0..classes), share(classes..stones::CLASSES), self.stone_rgb());
        std::array::from_fn(|i| (small * s[i] + (1.0 - large - small) * self.row.weathered[i] as f64) / (1.0 - large))
    }

    /// Far colour of the whole formation: conglomerate, sandstone and mudstone beds.
    pub fn unit_rgb(&self) -> [f64; 3] {
        let [s, m] = self.beds.map(|x| x as f64 / 256.0);
        let c = self.ground_rgb(0);
        std::array::from_fn(|i| (1.0 - s - m) * c[i] + s * self.fine_rgb[0][i] as f64 + m * self.fine_rgb[1][i] as f64)
    }

    /// Colour of the bare weathered rock at a point in `bed` for a footprint (m) below the bed's
    /// thickness; above it use `unit_rgb`, which is the mean of this.
    pub fn colour(&self, p: [i64; 3], bed: Bed, seed: u32, fp: f64) -> [f64; 3] {
        let n = stones::drawn(fp);
        match bed {
            Bed::Sandstone => self.fine_rgb[0].map(|x| x as f64),
            Bed::Mudstone => self.fine_rgb[1].map(|x| x as f64),
            Bed::Conglomerate => match self.at(p, seed, n) {
                Some(s) => KIND_RGB[s.kind as usize].map(|x| x as f64),
                None => self.ground_rgb(n),
            },
        }
    }
}

/// Height of a stone's face over the matrix (m).
pub fn relief(s: &Stone) -> f64 {
    (PROUD[s.kind as usize] * s.clast.long).min(PROUD_MAX) * (1.0 - s.depth * s.depth).max(0.0).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEED: u32 = 0x5157;
    const UNITS: [&Unit; 2] = [&WASATCH, &ECHO_CANYON];
    /// Point `n` of a random set in a box of 2 km near the head of Parleys Canyon (ECEF, 2^-12 m).
    fn point(n: u32) -> [i64; 3] {
        let (a, b) = (pcg3d([n, 1, 7]), pcg3d([n, 2, 7]));
        let base = [-1_785_000i64, -4_493_000, 4_146_000];
        std::array::from_fn(|i| base[i] * 4096 + ((a[i] as i64) << 8 | (b[i] >> 24) as i64) % (2000 * 4096))
    }
    fn close(what: &str, x: f64, y: f64, tol: f64) {
        assert!((x / y - 1.0).abs() < tol, "{what}: {x} against {y}");
    }

    #[test]
    fn kept_stones_make_the_share() {
        // the clast field's fill per lattice, from its own shares and its halo of 1.08
        let (halo, mut free) = (1.08f64.powi(3), 1.0);
        let fill = stones::SHARE_PC.map(|s| {
            let v = (1.0 - (1.0 - halo * s / 100.0 / free).sqrt()) / halo;
            free *= (1.0 - halo * v).powi(2);
            v
        });
        for u in UNITS {
            let mut free = 1.0;
            let (mut layers, mut keep) = ([0; 10], [0; 10]);
            for k in 0..stones::CLASSES {
                let left: f64 = 1.0 - u.share_pc[k] / 100.0 / free;
                free *= left;
                let need = |n: u32| 1.0 - left.powf(0.5 / n as f64);
                layers[k] = (1..9).find(|&n| need(n) <= fill[k]).unwrap();
                keep[k] = (need(layers[k]) / fill[k] * 65536.0).round() as u32;
            }
            assert_eq!((layers, keep), (u.layers, u.keep), "{}", u.row.name);
        }
    }

    #[test]
    fn rows_hold_the_table() {
        for (u, cover, size, dip) in [(&WASATCH, 0.55, [0.0095, 0.052, 0.232], Some(5.0)), (&ECHO_CANYON, 0.60, [0.0135, 0.098, 0.450], None)] {
            u.row.check().unwrap();
            let c = u.row.clasts.unwrap();
            close("cover", c.cover as f64, cover, 0.001);
            close("shares", u.share_pc.iter().sum::<f64>(), 100.0 * cover, 0.001);
            assert_eq!(u.row.bed_dip.map(|d| d.0), dip);
            for (row, table) in [c.size.lo, c.size.mid, c.size.hi].into_iter().zip(size) {
                close("size", row as f64, table, 0.001);
            }
            for i in 0..3 {
                close("clast colour", c.rgb[i] as f64, u.stone_rgb()[i], 0.002);
            }
            // red ground, paler and greyer stones: what makes it read as conglomerate
            let (m, s) = (u.row.weathered, u.stone_rgb());
            assert!(m[0] / m[1] > 1.5 && s[0] / s[1] < 1.3 && s[1] > 1.3 * m[1] as f64, "{m:?} {s:?}");
        }
    }

    #[test]
    fn point_count_holds_the_table() {
        // stones %, then of the stones: quartzite, sandstone, carbonate, gneiss
        for (u, all, kinds, size) in
            [(&WASATCH, 55.0, [55.0, 22.0, 20.0, 3.0], [0.0095, 0.052, 0.232]), (&ECHO_CANYON, 60.0, [30.0, 43.0, 27.0, 0.0], [0.0135, 0.098, 0.450])]
        {
            let n = 700_000u32;
            let (mut class, mut kind, mut long) = ([0u32; 10], [0u32; 5], Vec::new());
            for i in 0..n {
                let s = u.at(point(i), SEED, 10);
                if i < 2000 {
                    assert_eq!(s, u.at(point(i), SEED, 10));
                }
                if let Some(s) = s {
                    class[s.class] += 1;
                    kind[s.kind as usize] += 1;
                    long.push(s.clast.long);
                }
            }
            let hit = long.len() as f64;
            let pc = class.map(|c| 100.0 * c as f64 / n as f64);
            let k = kind.map(|c| 100.0 * c as f64 / hit);
            long.sort_by(f64::total_cmp);
            let q = [0.1, 0.5, 0.9].map(|p| long[(p * hit) as usize]);
            let under46 = long.partition_point(|&x| x < 0.46) as f64 / hit;
            println!("{}: {:.2} % {pc:.2?}\n kinds {k:.1?} sizes {q:.4?} largest {:.2} under 46 cm {under46:.3}", u.row.name, 100.0 * hit / n as f64, long[long.len() - 1]);
            close("stones", 100.0 * hit / n as f64, all, 0.03);
            for i in 0..10 {
                close(&format!("class {i}"), pc[i], u.share_pc[i], if i == 0 { 0.25 } else { 0.05 });
            }
            for (got, want) in [k[0] + k[1], k[2], k[3], k[4]].into_iter().zip(kinds) {
                assert!((got - want).abs() < 1.5, "kinds {k:?}");
            }
            for (got, want) in q.into_iter().zip(size) {
                close("size", got, want, 0.06);
            }
            assert!(under46 > 0.85 && long[long.len() - 1] > 1.2);
        }
    }

    #[test]
    fn beds_hold_the_table() {
        for (u, share, lo, mean, hi) in [(&WASATCH, [45.0, 35.0, 20.0], 0.5, 1.5, 2.5), (&ECHO_CANYON, [90.0, 8.0, 2.0], 1.0, 3.0, 5.0)] {
            // thickness along one line, shares over many patches
            let (mut last, mut start, mut thick) = (i32::MIN, 0, Vec::new());
            for h in (0..9000 * 4096i64).step_by(64) {
                let (j, b, t) = u.bed(h, [3, -5], SEED);
                assert!((0.0..1.0).contains(&t) && b == u.bed(h, [3, -5], SEED).1);
                if j != last {
                    thick.push((h - start) as f64 / 4096.0);
                    (last, start) = (j, h);
                }
            }
            let thick = &mut thick[2..];
            thick.sort_by(f64::total_cmp);
            let m = thick.iter().sum::<f64>() / thick.len() as f64;
            let p = |x: f64| thick[(x * thick.len() as f64) as usize];
            let mut count = [0u32; 3];
            for i in 0..200_000u32 {
                let h = pcg3d([i, 5, 11]);
                count[u.bed(h[0] as i64 >> 6, [h[1] as i32 >> 8, h[2] as i32 >> 8], SEED).1 as usize] += 1;
            }
            let pc = count.map(|c| c as f64 / 2000.0);
            println!("{}: {pc:.1?} %, {} beds {:.2} to {:.2} m, p10 50 90 {:.2} {:.2} {:.2}", u.row.name, thick.len(), thick[0], thick[thick.len() - 1], p(0.1), p(0.5), p(0.9));
            assert!(thick.len() > 1000 && thick[0] > 0.95 * lo && thick[thick.len() - 1] < 1.03 * hi);
            close("mean thickness", m, mean, 0.02);
            let b = u.row.beds.unwrap();
            for (row, got) in [(b.lo, p(0.1)), (b.mid, p(0.5)), (b.hi, p(0.9))] {
                close("row beds", row as f64, got, 0.05);
            }
            for (got, want) in pc.into_iter().zip(share) {
                assert!((got - want).abs() < 1.0, "{pc:?}");
            }
        }
    }

    #[test]
    fn far_mean_is_near_mean() {
        for u in UNITS {
            let far = u.unit_rgb();
            for fp in [0.001, 0.02, 0.1, 0.5] {
                let n = 400_000u32;
                let mut s = [0.0; 3];
                for i in 0..n {
                    let h = pcg3d([i, 5, 11]);
                    let bed = u.bed(h[0] as i64 >> 6, [h[1] as i32 >> 8, h[2] as i32 >> 8], SEED).1;
                    let c = u.colour(point(i), bed, SEED, fp);
                    (0..3).for_each(|k| s[k] += c[k] / n as f64);
                }
                (0..3).for_each(|k| close("mean colour", s[k], far[k], 0.01));
            }
            println!("{}: bed {:.3?} unit {far:.3?} row {:.3?}", u.row.name, u.ground_rgb(0), u.row.mean_rgb());
        }
    }

    #[test]
    fn wasatch_colour_fits_the_satellite() {
        // June albedo fitted to rock share, 1: 0.159 / 0.120 / 0.063 against 0.147 / 0.112 / 0.063 for
        // the quartzite of the range, whose row is 0.241 / 0.198 / 0.138. Red carries over; the hue of
        // the cells is part plant, so it is the lower bound, and bare Ankareh red mudstone the upper.
        let c = WASATCH.unit_rgb();
        close("red", c[0], 0.241 * 0.159 / 0.147, 0.06);
        assert!((0.159 / 0.120..0.215 / 0.125).contains(&(c[0] / c[1])), "{c:?}");
        let e = ECHO_CANYON.unit_rgb();
        assert!((1.32..1.5).contains(&(e[0] / e[1])) && e[1] > c[1], "Echo Canyon is paler: {e:?} {c:?}");
    }

    #[test]
    fn stones_make_the_roughness() {
        for u in UNITS {
            let n = 400_000u32;
            let (mut s, mut q) = (0.0, 0.0);
            for i in 0..n {
                // stones that a 1 m square can hold
                let z = u.at(point(i), SEED, 10).filter(|s| s.class >= 2).map_or(0.0, |s| relief(&s));
                s += z / n as f64;
                q += z * z / n as f64;
            }
            let rms = (q - s * s).sqrt();
            println!("{}: relief of stones, rms {rms:.4} m", u.row.name);
            assert!(rms < u.row.rough.mid as f64 && rms > 0.2 * u.row.rough.lo as f64);
        }
    }
}
