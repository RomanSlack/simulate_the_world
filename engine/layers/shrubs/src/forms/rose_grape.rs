//! Woods' rose (Rosa woodsii, ROWO) and creeping Oregon grape (Mahonia repens, MARE11) as crown
//! kinds. Sources and the status of every number: docs/research/species/rose-grape.md.
//! Oregon grape stands 10 to 25 cm high and is no crown of this layer: its form is
//! layers/flowers/src/forms/oregon_grape.rs, the constant here only carries its numbers.

#[path = "../kinds.rs"]
mod kinds;
use kinds::*;

pub const WOODS_ROSE: ShrubKind = ShrubKind {
    name: "Woods' rose",
    height_m: [0.5, 1.0, 1.6],
    width: 1.2,
    foot: 0.10,
    lobes: 9,
    lobe_r: 0.36,
    lobe_flat: 0.8,
    stems: 28,
    stem_r: 0.0035,
    spread: 0.45,
    crook: 0.15,
    bark: [0.130, 0.072, 0.055],
    leaf: Leaf::Pinnate,
    leaf_m: [0.075, 0.045],
    leaf_up: 0.2,
    lai: 2.0,
    refl: [0.063, 0.097, 0.031],
    trans: [0.097, 0.127, 0.004],
    days: [115.0, 145.0, 290.0, 305.0],
    autumn: [0.340, 0.165, 0.030],
    accent: [0.560, 0.180, 0.330],
    accent_share: 0.03,
    accent_days: [150.0, 195.0],
    clonal: true,
    share: [0.004, 0.002, 0.0, 0.0, 0.12, 0.005],
    elev_m: [1100.0, 1280.0, 2800.0, 3150.0],
    north: 0.2,
};

/// Second accent of the rose, hips: colour, share of the leafless crown seen, first and last day
/// (through the turn of the year).
pub const ROSE_HIPS: ([f32; 3], f32, [f32; 2]) = ([0.300, 0.028, 0.014], 0.02, [235.0, 450.0]);

pub const OREGON_GRAPE: ShrubKind = ShrubKind {
    name: "creeping Oregon grape",
    height_m: [0.10, 0.17, 0.25],
    width: 2.0,
    foot: 0.3,
    lobes: 5,
    lobe_r: 0.45,
    lobe_flat: 0.5,
    stems: 5,
    stem_r: 0.010,
    spread: 0.7,
    crook: 0.2,
    bark: [0.110, 0.080, 0.055],
    leaf: Leaf::Pinnate,
    leaf_m: [0.16, 0.085],
    leaf_up: 0.3,
    lai: 1.0,
    refl: [0.089, 0.125, 0.042],
    trans: [0.110, 0.142, 0.004],
    days: EVERGREEN,
    autumn: [0.085, 0.040, 0.032],
    accent: [0.620, 0.420, 0.020],
    accent_share: 0.03,
    accent_days: [95.0, 145.0],
    clonal: true,
    share: [0.0; COMMS],
    elev_m: [1300.0, 1450.0, 2650.0, 2950.0],
    north: 0.05,
};

/// Canes that leave the ground, per square metre of crown.
pub const CANES_PER_M2: f32 = 25.0;
/// Leaflets of a leaf: 5, 7 or 9, of 256 leaves.
pub const LEAFLETS_Q8: [(u32, u32); 3] = [(5, 77), (7, 154), (9, 25)];
/// Mean crown area (m2) of the crowns [`crown`] gives.
pub const CROWN_AREA_M2: f32 = 1.415;

/// pcg4d (Jarzynski and Olano 2020), as in procgen-core.
fn pcg4d(v: [u32; 4]) -> [u32; 4] {
    let mut v = v.map(|x| x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223));
    for k in 0..2 {
        v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[3]));
        v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
        v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
        v[3] = v[3].wrapping_add(v[1].wrapping_mul(v[2]));
        if k == 0 {
            v = v.map(|x| x ^ (x >> 16));
        }
    }
    v
}
fn f(x: u32) -> f32 {
    (x >> 8) as f32 / 16_777_216.0
}

/// Height and radius (m) of the crown at an address.
pub fn crown(addr: [u32; 3], seed: u32) -> (f32, f32) {
    let h = pcg4d([addr[0], addr[1], addr[2], seed]);
    let [lo, mid, hi] = WOODS_ROSE.height_m;
    // 10%, mean and 90% of the table on a line through the shares 0.1, 0.5 and 0.9
    let u = 0.02 + 0.96 * f(h[0]);
    let height = if u < 0.5 { mid + (mid - lo) * (u - 0.5) / 0.4 } else { mid + (hi - mid) * (u - 0.5) / 0.4 };
    (height, 0.5 * height * WOODS_ROSE.width * (0.75 + 0.5 * f(h[1])))
}

/// One cane: straight and steep below, arching out above. Crown frame, metres, z up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cane {
    pub root: [f32; 2],
    pub bend: [f32; 3],
    pub tip: [f32; 3],
    pub base_radius_m: f32,
    /// First-year canes are redder, bare of side shoots, and stand up.
    pub first_year: bool,
}

/// Canes in a crown: integer square decimetres of ground times the density, plus hashed noise.
pub fn cane_count(addr: [u32; 3], seed: u32, crown_area_dm2: u32) -> u32 {
    let h = pcg4d([addr[0], addr[1], addr[2], seed ^ 0x526f_7365]);
    // 0.75 to 1.25 of the mean, in 1/1024
    (crown_area_dm2 * CANES_PER_M2 as u32 * (768 + h[0] % 513) / 102_400).max(3)
}

/// Cane `k` of the crown at an address.
pub fn cane(addr: [u32; 3], seed: u32, k: u32) -> Cane {
    let (h, r) = crown(addr, seed);
    let a = pcg4d([addr[0] ^ (k << 16), addr[1], addr[2] ^ k, seed ^ 0x4361_6e65]);
    let b = pcg4d([a[0], a[1], k, seed]);
    let first_year = b[3] & 255 < 64;
    let az = f(a[0]) * std::f32::consts::TAU;
    let rr = r * WOODS_ROSE.spread * f(a[1]).sqrt();
    let root = [rr * az.cos(), rr * az.sin()];
    // tips fill the crown: outward canes end lower
    let q = f(a[2]).sqrt() * if first_year { 0.5 } else { 1.0 };
    let az = az + (f(a[3]) - 0.5) * 1.4;
    let top = h * (1.0 - 0.45 * q * q) * (0.82 + 0.18 * f(b[0]));
    let tip = [r * q * az.cos(), r * q * az.sin(), top];
    // the arch: at 60% of the length the cane has gone a third of the way out and 3/4 up
    let bend = [root[0] + (tip[0] - root[0]) * 0.34, root[1] + (tip[1] - root[1]) * 0.34, 0.74 * top];
    Cane { root, bend, tip, base_radius_m: WOODS_ROSE.stem_r * h * (0.7 + 0.6 * f(b[1])), first_year }
}

/// Leaflets of leaf `k`.
pub fn leaflets(leaf_hash: u32) -> u32 {
    let mut u = leaf_hash & 255;
    for (n, q) in LEAFLETS_Q8 {
        if u < q {
            return n;
        }
        u -= q;
    }
    LEAFLETS_Q8[2].0
}

/// Leaves that have turned, of 256, by day of year. A leaf is turned when the low byte of its
/// hash lies under this, so the far mean is the same number.
pub fn turned_q8(day: u32) -> u32 {
    let (a, b) = (260, 320); // half at day 290
    (day.clamp(a, b) - a) * 256 / (b - a)
}

#[cfg(test)]
mod tests {
    use super::*;
    const N: u32 = 4000;

    #[test]
    fn crowns_keep_to_the_table() {
        let mut hs: Vec<f32> = (0..N).map(|i| crown([i, 7, 9], 1).0).collect();
        hs.sort_by(f32::total_cmp);
        let q = |p: f32| hs[(p * N as f32) as usize];
        let t = WOODS_ROSE.height_m;
        for (p, v) in [(0.1, t[0]), (0.9, t[2])] {
            assert!((q(p) / v - 1.0).abs() < 0.06, "{p}: {} vs {v}", q(p));
        }
        let mean = hs.iter().sum::<f32>() / N as f32;
        assert!((mean / t[1] - 1.0).abs() < 0.05, "mean height {mean}");
        assert!(hs[0] > 0.2 && hs[N as usize - 1] < 2.0);
        let area = (0..N).map(|i| crown([i, 7, 9], 1).1.powi(2) * std::f32::consts::PI).sum::<f32>() / N as f32;
        assert!((area / CROWN_AREA_M2 - 1.0).abs() < 0.03, "crown area {area}");
    }

    #[test]
    fn canes_fill_a_fountain() {
        let (mut n, mut area, mut young) = (0, 0.0, 0);
        for i in 0..1500 {
            let ad = [i, 3, 4];
            let (h, r) = crown(ad, 2);
            let dm2 = (r * r * std::f32::consts::PI * 100.0) as u32;
            let c = cane_count(ad, 2, dm2);
            n += c;
            area += dm2 as f32 / 100.0;
            for k in 0..c {
                let s = cane(ad, 2, k);
                young += s.first_year as u32;
                assert_eq!(s, cane(ad, 2, k));
                assert!(s.tip[2] <= h && s.tip[2] > 0.4 * h, "tip {} of {h}", s.tip[2]);
                assert!(s.tip[0].hypot(s.tip[1]) <= r * 1.001 && s.root[0].hypot(s.root[1]) <= 0.46 * r);
                let mm = 2000.0 * s.base_radius_m;
                assert!((0.5..=18.0).contains(&mm), "cane {mm} mm");
            }
        }
        let d = n as f32 / area;
        assert!((d / CANES_PER_M2 - 1.0).abs() < 0.03, "{d} canes per m2");
        let y = young as f32 / n as f32;
        assert!((y - 0.25).abs() < 0.02, "{y}");
        // the constant the renderer reads says the same
        let per_crown = CANES_PER_M2 * std::f32::consts::PI * (0.5 * WOODS_ROSE.width * WOODS_ROSE.height_m[1]).powi(2);
        assert!((per_crown / WOODS_ROSE.stems as f32 - 1.0).abs() < 0.03, "{per_crown}");
    }

    #[test]
    fn leaves_have_five_to_nine_leaflets_and_turn_on_time() {
        let mut sum = 0;
        for i in 0..N {
            let n = leaflets(pcg4d([i, 1, 2, 3])[0]);
            assert!(n == 5 || n == 7 || n == 9);
            sum += n;
        }
        let m = sum as f32 / N as f32;
        let t = LEAFLETS_Q8.iter().map(|(n, q)| n * q).sum::<u32>() as f32 / 256.0;
        assert_eq!(LEAFLETS_Q8.iter().map(|x| x.1).sum::<u32>(), 256);
        assert!((m / t - 1.0).abs() < 0.03, "{m} vs {t}");
        assert_eq!(turned_q8(WOODS_ROSE.days[2] as u32), 128);
        assert_eq!((turned_q8(200), turned_q8(340)), (0, 256));
        for d in [270, 290, 310] {
            let near = (0..N).filter(|&i| pcg4d([i, 5, 6, 7])[1] & 255 < turned_q8(d)).count() as f32 / N as f32;
            assert!((near - turned_q8(d) as f32 / 256.0).abs() < 0.03, "day {d}: {near}");
        }
    }

    #[test]
    fn oregon_grape_is_no_crown() {
        assert!(OREGON_GRAPE.height_m[2] < 0.5 && OREGON_GRAPE.share.iter().all(|&s| s == 0.0));
        assert!(OREGON_GRAPE.days == EVERGREEN);
    }
}
