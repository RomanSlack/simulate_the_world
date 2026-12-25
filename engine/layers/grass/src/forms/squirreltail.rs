//! Bottlebrush squirreltail (ELEL5), measured.
//! Numbers, sources and wiring: docs/research/species/squirreltail.md.
//!
//! `SQUIRRELTAIL` is the engine entry (the mean tuft). `tuft` gives one plant: its tallest stalk
//! follows the BLM plot heights, its foot and leaf count the garden plants. `heads` opens and
//! breaks the bristly heads through the year, `awn` places the bristles of one head. Everything
//! that is counted comes from integers.
use super::spec::*;

pub const SQUIRRELTAIL: Species = Species {
    code: "ELEL5",
    name: "bottlebrush squirreltail",
    green: [0.098, 0.128, 0.057],
    green_t: 0.08,
    cured: [0.33, 0.235, 0.112],
    cured_share: 0.30,
    head: [0.29, 0.19, 0.11],
    leaf_m: 0.12,
    culm_m: 0.224,
    width_m: 0.0022,
    base_r_m: 0.0375,
    lean: [0.15, 0.75],
    droop: 0.3,
    crown_r_m: 0.09,
    leaves: 67,
    culms: 12,
    involute: true,
    head_type: 3,
};

/// The head is the ripe one, awns spread.
pub const SQUIRRELTAIL_EXTRA: Extra = Extra {
    head_len_m: 0.088,
    head_width_m: 0.08,
    nod_rad: 0.0,
    awn_m: 0.055,
    spikelets: 20,
    pheno: [73.0, 130.0, 185.0, 185.0, 208.0],
    leaf_range_m: [0.05, 0.20],
    culm_range_m: [0.10, 0.64],
    stands: &[("sagebrush", 4.0, 0.0114)],
};

/// Spike without awns, m.
pub const SPIKE_M: f32 = 0.05;
pub const AWNS_PER_HEAD: u32 = 80;

/// Tallest stalk of a plant at 17 equal steps of probability, mm: 88 plots, June to August.
const TOP_MM: [u32; 17] = [110, 150, 163, 170, 181, 192, 210, 220, 230, 240, 253, 270, 292, 330, 370, 490, 600];
/// Foot radius, 0.1 mm: length x width 59.5 (SD 24) cm^2, normal, cut at 2.2 SD.
const FOOT: [u32; 17] = [129, 238, 282, 309, 329, 346, 360, 373, 386, 398, 410, 422, 435, 449, 467, 491, 530];
/// Leaves x 16: mean 67, SD 37.5, log-normal, cut at 2.2 SD. Large feet carry many leaves.
const LEAVES: [u32; 17] = [298, 421, 514, 589, 658, 725, 792, 862, 936, 1016, 1106, 1208, 1331, 1486, 1706, 2085, 2952];

/// Table value at a 16-bit rank, in integers.
fn at(t: &[u32; 17], rank: u32) -> u32 {
    let (i, f) = ((rank >> 12) as usize & 15, rank & 0xfff);
    t[i] + (((t[i + 1] - t[i]) * f) >> 12)
}

/// The engine draws the longest stalk at 1.17 times `culm_m`, nearly upright.
const TOP: f32 = 1.17 * 0.98;
const MEAN_TOP_M: f32 = SQUIRRELTAIL.culm_m * TOP;
const SALT: u32 = 0x454c_454c;

pub fn tuft(addr: [u32; 3], seed: u32) -> Tuft {
    let h = pcg4d([addr[0], addr[1], addr[2], seed ^ SALT]);
    let top = at(&TOP_MM, h[0] >> 16) as f32 * 1e-3;
    let rank = h[1] >> 16;
    let leaves = at(&LEAVES, rank);
    // Stalks follow the leaves, 0.4 to 1.6 times the mean between plants of one size (estimate).
    let share = 26214 + ((78643 * (h[2] >> 16) as u64) >> 16);
    let culms = ((leaves * SQUIRRELTAIL.culms) as u64 * share / (16 * SQUIRRELTAIL.leaves as u64) + 0x8000) >> 16;
    // Leaves vary half as much as stalks.
    let leaf_m = SQUIRRELTAIL.leaf_m * (0.5 + 0.5 * top / MEAN_TOP_M);
    let base_r_m = at(&FOOT, rank) as f32 * 1e-4;
    Tuft {
        leaves: leaves >> 4,
        culms: (culms as u32).max(1),
        leaf_m,
        culm_m: top / TOP,
        base_r_m,
        crown_r_m: base_r_m + (SQUIRRELTAIL.crown_r_m - SQUIRRELTAIL.base_r_m) * leaf_m / SQUIRRELTAIL.leaf_m,
    }
}

/// Days later per metre of height: 4 days per 400 feet (Hopkins).
const DAYS_PER_M: f32 = 4.0 / 121.9;

fn ramp(day: f32, elev_m: f32, from: f32, to: f32) -> f32 {
    ((day - (elev_m - 1400.0) * DAYS_PER_M - from) / (to - from)).clamp(0.0, 1.0)
}

/// (leaf height, stalk height, cured share of this year's leaves) as shares of the summer value.
pub fn season(day: f32, elev_m: f32) -> [f32; 3] {
    [
        ramp(day, elev_m, 73.0, 130.0),
        ramp(day, elev_m, 110.0, 145.0),
        ramp(day, elev_m, 162.5, 207.5),
    ]
}

/// Day at 1,400 m on which the heads of this plant are ripe: 22 June to 16 July.
pub fn ripe_day(addr: [u32; 3], seed: u32) -> u32 {
    173 + (((pcg4d([addr[0], addr[1], addr[2], seed ^ SALT])[3] >> 16) * 25) >> 16)
}

/// (angle of the awns to the stalk in rad, share of the heads still standing).
/// Closed heads open in the 5 days before `ripe`; they break from 7 days after
/// it and are gone after 35 (estimate).
pub fn heads(day: f32, elev_m: f32, ripe: u32) -> [f32; 2] {
    let r = ripe as f32;
    if season(day, elev_m)[1] == 0.0 {
        return [0.0, 0.0];
    }
    [
        0.14 + (0.82 - 0.14) * ramp(day, elev_m, r - 5.0, r),
        1.0 - ramp(day, elev_m, r + 7.0, r + 35.0),
    ]
}

/// Bristle `i` of a head: height of its foot on the spike (m), direction round the stalk (rad),
/// length (m). Ten nodes, two spikelets facing each other at each, four bristles a spikelet.
pub fn awn(addr: [u32; 3], seed: u32, head: u32, i: u32) -> [f32; 3] {
    let h = pcg4d([addr[0] ^ (head << 16), addr[1], addr[2] ^ (i << 16), seed ^ SALT ^ 0x6177_6e00]);
    let u = |k: usize| (h[k] >> 16) as f32 / 65536.0;
    let (node, side) = (i / 8, (i / 4) % 2);
    let turn = (node % 2) as f32 * std::f32::consts::FRAC_PI_2 + side as f32 * std::f32::consts::PI;
    [
        SPIKE_M * node as f32 / 9.0,
        turn + (u(0) - 0.5) * std::f32::consts::PI,
        SQUIRRELTAIL_EXTRA.awn_m * (0.75 + 0.5 * u(1)),
    ]
}

// The engine's blade: length share 0.38 to 1.22, width share 0.6 to 1.3, tapered (0.65 of the
// full strip). Leaning blades show 2/pi of their width from above.
const LEN: f32 = 0.80;
const WID: f32 = 0.95;
const TAPER: f32 = 0.65;
const WEATHERED: [f32; 3] = [0.195, 0.155, 0.112];
const LAST_YEARS_SHARE: f32 = 0.20;

/// Leaf area seen from straight above, m^2, for `n` leaves of length `leaf_m`.
fn leaf_shadow(n: f32, leaf_m: f32) -> f32 {
    let s = &SQUIRRELTAIL;
    let lean = 0.5 * (s.lean[0] + s.lean[1]) * (1.0 + 0.5 * s.droop);
    n * leaf_m * LEN * s.width_m * WID * TAPER * lean.sin() * std::f32::consts::FRAC_2_PI
}

fn mix(leaf_area: f32, stalk_area: f32) -> [f32; 3] {
    let s = &SQUIRRELTAIL;
    std::array::from_fn(|c| {
        let leaf = s.green[c] * (1.0 - s.cured_share) + s.cured[c] * s.cured_share;
        let leaf = leaf * (1.0 - LAST_YEARS_SHARE) + WEATHERED[c] * LAST_YEARS_SHARE;
        (leaf * leaf_area + s.head[c] * stalk_area) / (leaf_area + stalk_area)
    })
}

/// Mean colour of a tuft on 25 June, the engine's own area weights (`clump_reflectance`).
pub fn mean_reflectance() -> [f32; 3] {
    let s = &SQUIRRELTAIL;
    mix(s.leaves as f32 * s.leaf_m, s.culms as f32 * s.culm_m * 0.45 * 1.4)
}

/// Ground hidden by leaves from straight above, tufts placed at random.
pub fn cover(tufts_per_m2: f32) -> f32 {
    1.0 - (-tufts_per_m2 * leaf_shadow(SQUIRRELTAIL.leaves as f32, SQUIRRELTAIL.leaf_m)).exp()
}

// Every number below is typed from the sources in squirreltail.md, not from the constants above.
#[cfg(test)]
mod tests {
    use super::*;

    fn stand() -> Vec<Tuft> {
        (0..8000).map(|i| tuft([i % 97, i / 97, 5], 7)).collect()
    }
    fn mean(v: &[Tuft], f: impl Fn(&Tuft) -> f32) -> f32 {
        v.iter().map(&f).sum::<f32>() / v.len() as f32
    }
    fn sd(v: &[Tuft], f: impl Fn(&Tuft) -> f32) -> f32 {
        let m = mean(v, &f);
        mean(v, |t| (f(t) - m).powi(2)).sqrt()
    }
    fn rank(v: &[Tuft], p: f32, f: impl Fn(&Tuft) -> f32) -> f32 {
        let mut x: Vec<f32> = v.iter().map(f).collect();
        x.sort_by(f32::total_cmp);
        x[(p * x.len() as f32) as usize]
    }
    fn within(what: &str, x: f32, lo: f32, hi: f32) {
        assert!((lo..=hi).contains(&x), "{what}: {x} outside {lo}..{hi}");
    }
    /// Within 7 % of a source value.
    fn near(what: &str, x: f32, source: f32) {
        within(what, x, source * 0.93, source * 1.07);
    }
    fn top(t: &Tuft) -> f32 {
        t.culm_m * 1.17 * 0.98
    }

    #[test]
    fn same_address_same_tuft() {
        for i in 0..1000 {
            assert_eq!(tuft([i, 3, 9], 1), tuft([i, 3, 9], 1));
            assert_eq!(awn([i, 3, 9], 1, 2, i % 80), awn([i, 3, 9], 1, 2, i % 80));
        }
        assert_ne!(tuft([1, 3, 9], 1), tuft([1, 3, 9], 2));
    }

    #[test]
    fn heights_are_the_plot_heights() {
        // AIM, June to August, 88 plots: p10 16, p50 23, p90 45, mean 25.8, tallest 60 cm.
        let v = stand();
        near("p10", rank(&v, 0.1, top), 0.16);
        near("p50", rank(&v, 0.5, top), 0.23);
        within("p90", rank(&v, 0.9, top), 0.37, 0.46);
        near("mean", mean(&v, top), 0.258);
        within("tallest", rank(&v, 0.9999, top), 0.55, 0.64);
        near("entry", SQUIRRELTAIL.culm_m * 1.17 * 0.98, 0.258);
    }

    #[test]
    fn foot_and_leaves_are_the_garden_plants() {
        // Length x width 59.7 (SD 22.3) and 59.2 (SD 26.0) cm^2; leaves 65.4 (35.9), 68.8 (39.0).
        let v = stand();
        let lw = |t: &Tuft| (2.0 * t.base_r_m * 100.0).powi(2);
        near("length x width", mean(&v, lw), 59.5);
        within("its SD", sd(&v, lw), 20.0, 26.0);
        near("entry foot", (2.0 * SQUIRRELTAIL.base_r_m * 100.0).powi(2), 59.5);
        near("leaves", mean(&v, |t| t.leaves as f32), 67.1);
        within("their SD", sd(&v, |t| t.leaves as f32), 32.0, 41.0);
        near("entry leaves", SQUIRRELTAIL.leaves as f32, 67.1);
        // Blades 5 to 20 cm long, 1 to 6 mm wide.
        within("shortest", rank(&v, 0.0, |t| t.leaf_m), 0.05, 0.09);
        within("p99", rank(&v, 0.99, |t| t.leaf_m), 0.15, 0.205);
        within("width", SQUIRRELTAIL.width_m, 0.0016, 0.0035);
    }

    #[test]
    fn head_is_a_brush() {
        // Spike 2.5 to 7.6 cm, awns 3.8 to 7.6 cm (Utah), ripe head 5 to 15 cm wide, joints 2 to 10 mm.
        let (mut long, mut n) = (0.0, 0.0);
        let (mut feet, mut sides) = (std::collections::BTreeSet::new(), [0u32; 4]);
        for p in 0..1000 {
            for i in 0..AWNS_PER_HEAD {
                let a = awn([p, 1, 2], 7, 0, i);
                within("awn", a[2], 0.038, 0.076);
                within("foot", a[0], 0.0, 0.076);
                feet.insert((a[0] * 1e6) as u32);
                sides[(a[1].rem_euclid(std::f32::consts::TAU) / std::f32::consts::FRAC_PI_2) as usize % 4] += 1;
                long += a[2];
                n += 1.0;
            }
        }
        near("mean awn", long / n, 0.055);
        assert_eq!(feet.len(), 10, "nodes");
        assert!(sides.iter().all(|&s| (17_000..23_000).contains(&s)), "all round: {sides:?}");
        let feet: Vec<f32> = feet.iter().map(|&x| x as f32 * 1e-6).collect();
        within("spike", feet[9] - feet[0], 0.025, 0.076);
        within("joint", feet[1] - feet[0], 0.002, 0.010);
        let open = heads(300.0, 1400.0, 185)[0];
        near("ripe width", 2.0 * long / n * open.sin(), 0.08);
        near("entry width", SQUIRRELTAIL_EXTRA.head_width_m, 0.08);
        near("entry length", SQUIRRELTAIL_EXTRA.head_len_m, 0.05 + 0.055 * open.cos());
        within("closed width", 2.0 * long / n * heads(150.0, 1400.0, 185)[0].sin(), 0.0, 0.03);
    }

    #[test]
    fn dates() {
        // Ripe from 22 June (173, Reno garden) to 16 July (197, wild seed in NE Nevada).
        let r: Vec<u32> = (0..8000).map(|i| ripe_day([i % 97, i / 97, 5], 7)).collect();
        assert_eq!((*r.iter().min().unwrap(), *r.iter().max().unwrap()), (173, 197));
        near("middle", r.iter().sum::<u32>() as f32 / 8000.0 - 173.0, 12.0);
        let mean_of = |day: f32, elev: f32, k: usize| r.iter().map(|&x| heads(day, elev, x)[k]).sum::<f32>() / 8000.0;
        let opened = |day: f32, elev: f32| r.iter().filter(|&&x| heads(day, elev, x)[0] > 0.8).count() as f32 / 8000.0;
        // 25 June: heads out, few open. 20 July: all open, some broken. 1 September: gone.
        within("open 25 June", opened(176.0, 1400.0), 0.08, 0.25);
        assert_eq!((opened(172.0, 1400.0), opened(201.0, 1400.0)), (0.0, 1.0));
        within("standing 20 July", mean_of(201.0, 1400.0, 1), 0.55, 0.80);
        assert_eq!((mean_of(176.0, 1400.0, 1), mean_of(244.0, 1400.0, 1)), (1.0, 0.0));
        // Wild plants of 1,585 to 1,710 m gave ripe seed on 25 July (206): there all are open.
        assert_eq!(opened(206.0, 1650.0), 1.0);
        // 4 days later per 122 m.
        near("delay", (0..400).map(|d| season(d as f32, 1400.0)[2] - season(d as f32, 2010.0)[2]).sum(), 20.0);
        // Heads out after 1 May and before the end of May; no stalk in March.
        assert!(season(105.0, 1400.0)[1] == 0.0 && season(121.0, 1400.0)[1] < 0.5 && season(151.0, 1400.0)[1] == 1.0);
        assert_eq!(heads(90.0, 1400.0, 185)[1], 0.0);
        near("cured 25 June", season(176.0, 1400.0)[2], SQUIRRELTAIL.cured_share);
        within("cured 20 July", season(201.0, 1400.0)[2], 0.7, 0.95);
        assert_eq!((season(150.0, 1400.0)[2], season(212.0, 1400.0)[2]), (0.0, 1.0));
    }

    #[test]
    fn far_mean_equals_near_mean() {
        let v = stand();
        let s = &SQUIRRELTAIL;
        let one = mean(&v, |t| leaf_shadow(t.leaves as f32, t.leaf_m));
        within("shadow", one / leaf_shadow(s.leaves as f32, s.leaf_m), 0.97, 1.03);
        within("crown", mean(&v, |t| t.crown_r_m) / s.crown_r_m, 0.97, 1.03);
        within("culms", mean(&v, |t| t.culms as f32) / s.culms as f32, 0.94, 1.06);
        let near = mix(mean(&v, |t| t.leaves as f32 * t.leaf_m), mean(&v, |t| t.culms as f32 * t.culm_m * 0.63));
        for c in 0..3 {
            within("colour", near[c] / mean_reflectance()[c], 0.97, 1.03);
        }
        println!("one tuft hides {:.1} cm2, colour {:?}", one * 1e4, mean_reflectance());
    }

    #[test]
    fn colour_and_cover_are_measured_ones() {
        // Between measured green fescue (0.085, 0.107, 0.046) and clean cured grass (0.295, 0.201, 0.100).
        let m = mean_reflectance();
        for (x, lo, hi) in [(m[0], 0.085, 0.295), (m[1], 0.107, 0.201), (m[2], 0.046, 0.100)] {
            within("colour", x, lo, hi);
        }
        // AIM: 1.1 % over the native sagebrush plots, all months.
        within("cover", cover(SQUIRRELTAIL_EXTRA.stands[0].1), 0.0095, 0.0135);
    }
}
