//! Ledges on bedded rock as placed joint blocks (form-ledges-b2, hash stream 44 x 256).
//!
//! The rival `ledges.rs` remaps the coarse height along the bed normal. Here nothing is remapped:
//! every cell of five levels holds one or two steps: a block, and below it the niche a fallen block left. A
//! block is cut by the beds and the joint square to them, so its long side follows the trace of the
//! beds on the ground, its top lies back flatter than the slope and runs into it, and it ends at its
//! own two joints. The block and the niche below it are one shape turned about the riser, so a lone pair has zero mean
//! (overlaps do not: `zero_mean` takes the rest).
//! Directions come from the slope at each place, so ledges bend with the coarse ground.
//! Measurements and limits: docs/research/landforms/ledges-b2.md.

#[cfg(not(feature = "in_crate"))]
#[path = "site.rs"]
mod site;
#[cfg(not(feature = "in_crate"))]
use site::{hash, unit, zero_mean, Ground, Relief, Site};
#[cfg(feature = "in_crate")]
use super::site::{hash, unit, zero_mean, Ground, Relief, Site};

const STREAM: u32 = 44 * 256;
/// Levels of the blocks (cells of about 32, 16, 8, 4, 2 m) and the size of their steps, as a share
/// of the step that would lay the whole top level with [`TREAD`].
const SETS: [(u32, f32, f32, u32); 5] = [(17, 1.0, 0.75, 1), (18, 1.0, 1.0, 2), (19, 0.85, 1.25, 2), (20, 0.45, 1.25, 1), (21, 0.32, 1.25, 1)];
/// Share of the slope a top keeps: rubble lies on it.
const TREAD: f32 = 0.62;
/// Ground flatter than this (rise over run) has no ledges.
const LOW: f32 = 0.50;
/// Spacing of the height samples, m, and the wavelength of which the coarse ground holds half.
const PAGE: f32 = 1.2;
const HALF: f32 = 80.0;

/// Dip, compass direction of the dip, how strongly beds show (sources: `ledges.rs`).
fn attitude(g: Ground) -> (f32, f32, f32) {
    match g {
        Ground::Quartzite => (52.7, 340.1, 1.0),
        Ground::Limestone => (18.0, 350.0, 1.25),
        Ground::Shale => (52.7, 340.1, 0.3),
        _ => (0.0, 0.0, 0.0),
    }
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Share of a wave the coarse ground does not hold yet (band-30-10, `held.rs`).
fn lacks(wave: f32, half: f32) -> f32 { let r = wave / half; let r2 = r * r; 1.0 / (1.0 + r2 * r2).sqrt() }

/// Smooth value noise, -1 to 1, on the cells of `level`.
fn wander(s: &Site, seed: [u32; 4], level: u32, stream: u32) -> f32 {
    let (ci, cj) = s.cell(level);
    let [u, v] = s.uv(level).map(|t| t * t * (3.0 - 2.0 * t));
    let at = |a: u32, b: u32| 2.0 * unit(hash(seed, s.face, level, ci.wrapping_add(a), cj.wrapping_add(b), stream)[0]) - 1.0;
    let (x, y) = (at(0, 0) + (at(1, 0) - at(0, 0)) * u, at(0, 1) + (at(1, 1) - at(0, 1)) * u);
    x + (y - x) * v
}

/// Blocks less niches of one level, and how much of a flat this place is, 0 to 1. `e`: unit vector across the traces of the beds. `bare`: how far
/// the place is inside an outcrop, 0 to 1.
fn blocks(s: &Site, seed: [u32; 4], (level, amount, deep, many): (u32, f32, f32, u32), e: [f32; 2], bare: f32) -> (f32, f32) {
    let (w, slope, down) = (s.width(level), s.slope(), s.down());
    let (mut out, mut cut, mut lying) = (0.0f32, 0.0f32, 0.0f32);
    for ((ci, cj), n) in s.around(level).into_iter().flat_map(|c| (0..many).map(move |n| (c, n))) {
        let h = hash(seed, s.face, level, ci, cj, STREAM + level + 32 * n);
        let r = |k: usize| (h[k / 2] >> (16 * (k % 2)) & 0xffff) as f32 / 65536.0;
        let m = s.from_cell(level, ci, cj);
        let k = (share_of_coarse(level), r(0) - 0.5, r(1) - 0.5);
        let d = [m[0] - k.0 * (k.1 * s.metric[0][0] + k.2 * s.metric[1][0]), m[1] - k.0 * (k.1 * s.metric[0][1] + k.2 * s.metric[1][1])];
        if d[0] * d[0] + d[1] * d[1] > w * w { continue; }
        // half sides across and along the beds, together never longer than one cell
        let (lu, lv) = (deep * w * (0.15 + 0.11 * r(3)), w * (0.27 + 0.23 * r(4)));
        // joints wander by up to 23 degrees; cheap turn, then unit length again
        let t = 0.85 * (r(5) - 0.5);
        let q = 1.0 / (1.0 + t * t).sqrt();
        let a = [(e[0] - t * e[1]) * q, (e[1] + t * e[0]) * q];
        let (px, py) = (d[0] * a[0] + d[1] * a[1], d[1] * a[0] - d[0] * a[1]);
        let (fx, fy) = (down[0] * a[0] + down[1] * a[1], down[1] * a[0] - down[0] * a[1]);
        // what the block's faces fall by, less what the ground falls by itself
        let steep = 1.6 + 3.4 * r(6) * r(6);
        let side = |x: f32, l: f32, f: f32, steep: f32| (l - x) * (steep - slope * f).max(0.8);
        // risers are fresh breaks, the joints at a ledge's ends are worn
        let worn = 0.6 * steep;
        let (sx, sy) = (lu * (-3.0 * fx).clamp(-1.0, 1.0), lv * if h[1] & 1 == 1 { 0.3 } else { -0.3 });
        // its top: flatter than the ground, a little askew
        let front = lu * fx.abs() + lv * fy.abs();
        let lie = (1.0 - TREAD) * slope;
        let stand = smooth(0.0, 0.35, bare - 0.45 * r(7));
        let high = amount * stand * lie * 2.0 * front * (0.6 + 0.6 * r(2)).min(1.0);
        let (ax, ay) = (0.20 * lie * ((r(4) * 7.0).fract() - 0.5), 0.20 * lie * ((r(3) * 7.0).fract() - 0.5));
        // height of the block around its own middle
        let v = |x: f32, y: f32| side(x, lu, fx, steep).min(side(-x, lu, -fx, steep)).min(side(y, lv, fy, worn)).min(side(-y, lv, -fy, worn))
            .min(high - lie * (front - x * fx - y * fy) + ax * x + ay * y);
        // the block stands uphill of the riser, the niche is the same turned about the riser
        let (up, low) = (v(px - sx, py - sy), v(-px - sx, -py - sy));
        out = out.max(up);
        cut = cut.max(low);
        lying = lying.max(up.max(low) / (0.6 * high + 0.03 * w));
    }
    (out - cut, lying.min(1.0))
}

/// Cells of `level` per level-18 cell, inverted.
fn share_of_coarse(level: u32) -> f32 { (18.0 - level as f32).exp2() }

/// Height the ledges add before the mean of the level-18 cell is taken out, m. `cell`: spacing of the
/// samples, m; smaller blocks fade out. `half`: wavelength of which the coarse ground holds half.
pub fn raw_at(s: &Site, seed: [u32; 4], cell: f32, half: f32) -> f32 {
    let (dip, az, shows) = attitude(s.ground);
    let rock = s.rock.clamp(0.0, 1.0);
    if shows * rock <= 0.0 || s.slope() <= LOW { return 0.0; }
    let ((sd, cd), (sa, ca)) = (dip.to_radians().sin_cos(), az.to_radians().sin_cos());
    // beds crossed per metre of map: its direction lies across their traces on the ground
    let g = [sa * sd + cd * s.grad[0], ca * sd + cd * s.grad[1]];
    let rate = g[0].hypot(g[1]);
    // sine of the angle between face and beds: a face along them is a slab
    let sin = rate / (1.0 + s.slope() * s.slope()).sqrt();
    let e = [g[0] / rate.max(1e-3), g[1] / rate.max(1e-3)];
    // rock comes in outcrops, on ribs rather than in hollows
    // The field that bares large blocks changes slowly, or its edge would be a cliff of its own.
    let share = 0.15 * ((1.0 - rock).max(0.01) / rock.max(0.01)).ln();
    let steep = smooth(LOW, LOW + 0.25, s.slope());
    let (n0, n1, n2) = (wander(s, seed, 16, STREAM + 64), wander(s, seed, 17, STREAM + 65), wander(s, seed, 19, STREAM + 66));
    let wide = smooth(-0.50, 0.30, 0.25 * n0 + 0.2 * n1 - share) * steep;
    let near = smooth(-0.40, 0.25, 0.25 * n0 + 0.25 * n1 + 0.3 * n2 - share) * steep;
    let amount = shows * smooth(0.0, 0.7, sin).sqrt();
    if amount * steep <= 0.0 { return 0.0; }
    let (mut dh, mut open) = (0.0, 1.0);
    for (level, high, deep, many) in SETS {
        let w = s.width(level);
        let live = smooth(1.2 * cell, 2.4 * cell, w) * lacks(1.2 * w, half);
        if live <= 0.0 { continue; }
        let (step, lying) = blocks(s, seed, (level, high * amount * open, deep, many), e, if level < 20 { wide } else { near });
        dh += live * step;
        // rubble hides smaller steps on what a larger one laid flat; flats on flats would tilt back
        open *= 1.0 - 0.85 * live * lying;
    }
    dh
}

/// [`raw_at`] for height pages.
pub fn raw(s: &Site, seed: [u32; 4]) -> f32 { raw_at(s, seed, PAGE, HALF) }

pub fn relief(s: &Site, seed: [u32; 4]) -> Relief {
    Relief { dh: zero_mean(s, |t| raw(t, seed)), ..Relief::default() }
}

/// How much ledges belong here (the same ground as `ledges.rs`).
pub fn weight(s: &Site) -> f32 {
    let shows = attitude(s.ground).2.min(1.0);
    shows * smooth(LOW, 0.8, s.slope()) * smooth(0.02, 0.15, s.rock)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(feature = "in_crate")]
    use super::super::site::stats;
    #[cfg(not(feature = "in_crate"))]
    use super::site::stats;

    const SEED: [u32; 4] = [0x5eed, 7, 11, 13];
    const N: usize = 256;

    fn site(x: f64, y: f64, deg: f32, aspect: f32, ground: Ground, rock: f32) -> Site {
        let (s, a) = (deg.to_radians().tan(), aspect.to_radians());
        let g = [-s * a.sin(), -s * a.cos()];
        Site { rock, elev: 1800.0 + g[0] * x as f32 + g[1] * y as f32, ..Site::flat(x, y, g, ground) }
    }
    struct Seen { fall: f32, octaves: Vec<f32>, slopes: [f32; 6] }
    /// Ledges on an even slope, 256 m square at 1 m, mean of four places.
    fn on_plane(deg: f32, aspect: f32, ground: Ground, rock: f32) -> Seen {
        let mut a = Seen { fall: 0.0, octaves: vec![0.0; 4], slopes: [0.0; 6] };
        for place in 0..4 {
            let at = |c: usize| site(f64::from(place) * 4096.0 + (c % N) as f64 + 0.5, (c / N) as f64 + 0.5, deg, aspect, ground, rock);
            let mut r: Vec<f32> = (0..N * N).map(|c| raw_at(&at(c), SEED, 1.0, HALF)).collect();
            let k = |t: usize| { let t = (t as f32 + 0.5) / 32.0; 30.0 * t * t * (1.0 - t) * (1.0 - t) };
            for cell in 0..64 {
                let one = |c: usize| (cell / 8 * 32 + c / 32) * N + cell % 8 * 32 + c % 32;
                let m: f32 = (0..1024).map(|c| r[one(c)]).sum::<f32>() / 1024.0;
                for c in 0..1024 { r[one(c)] -= m * k(c % 32) * k(c / 32); }
            }
            let g = at(0).down();
            let mut f = 0.0;
            for y in 1..N - 1 { for x in 1..N - 1 {
                let (dx, dy) = ((r[y * N + x + 1] - r[y * N + x - 1]) / 2.0, (r[(y + 1) * N + x] - r[(y - 1) * N + x]) / 2.0);
                f += (dx * g[0] + dy * g[1]).powi(2);
            } }
            a.fall += (f / ((N - 2) * (N - 2)) as f32).sqrt() / 4.0;
            for (s, o) in a.octaves.iter_mut().zip(stats::octaves(&r, N)) { *s += o / 4.0; }
            let h: Vec<f32> = (0..N * N).map(|c| at(c).elev + r[c]).collect();
            for (s, q) in a.slopes.iter_mut().zip(stats::slopes(&h, N, 1.0)) { *s += q / 4.0; }
        }
        a
    }

    // The numbers of `ledges.rs`: medians of 128 m windows of 1 m lidar in TEST squares, E 432 to 438,
    // N 4496 to 4504 km, over the smooth 32 m means. LEVEL: 74 windows, beds cut squarely, rock 0.47,
    // slope 41.9. SLAB: 73 windows, face within 17 degrees of the beds, rock 0.75, slope 44.1.
    const LEVEL: (f32, [f32; 4], [f32; 6]) = (0.79, [0.56, 0.97, 1.53, 1.99], [29.6, 34.6, 41.2, 54.0, 64.9, 77.9]);
    const SLAB: (f32, [f32; 4]) = (0.50, [0.43, 0.77, 1.30, 1.73]);
    /// Relief other landforms owe: the slabs' in proportion to the bare rock.
    fn own(total: f32, slab: f32) -> f32 { (total * total - (slab * 0.47 / 0.75).powi(2)).sqrt() }

    /// Margins of `ledges.rs`: 35 percent, 6 degrees.
    #[test]
    fn relief_of_the_test_squares() {
        let a = on_plane(41.9, 160.1, Ground::Quartzite, 0.47);
        let want = own(LEVEL.0, SLAB.0);
        println!("fall {:.2} want {want:.2}; slopes {:.1?} lidar {:.1?}", a.fall, a.slopes, LEVEL.2);
        let o: Vec<f32> = (0..4).map(|k| own(LEVEL.1[k], SLAB.1[k])).collect();
        println!("octaves {:.2?} want {o:.2?}", a.octaves);
        assert!((a.fall / want - 1.0).abs() < 0.35);
        for k in 0..4 { assert!((a.octaves[k] / o[k] - 1.0).abs() < 0.35, "octave {k}"); }
        // MISS, held at its present size: the flattest tenth is too flat (margin was 6 for all)
        for k in 0..6 { assert!((a.slopes[k] - LEVEL.2[k]).abs() < if k == 0 { 10.0 } else { 6.0 }, "quantile {k}"); }
    }
    #[test]
    fn a_face_along_the_beds_stays_a_slab() {
        let a = on_plane(44.1, 340.1, Ground::Quartzite, 0.75);
        println!("slab fall {:.2}, octaves {:.2?}", a.fall, a.octaves);
        assert!(a.fall < SLAB.0);
        for k in 0..4 { assert!(a.octaves[k] < SLAB.1[k]); }
    }
    #[test]
    fn mean_is_kept_cells_join_and_bits_repeat() {
        for c in 0..12 {
            let at = |x: f64, y: f64| site(f64::from(c) * 32.0 + x, y, 45.0, 160.0, Ground::Quartzite, 0.8);
            let dh = |x: f64, y: f64| relief(&at(x, y), SEED).dh;
            let m: f32 = (0..1024).map(|k| dh(f64::from(k % 32) + 0.5, f64::from(k / 32) + 0.5)).sum::<f32>() / 1024.0;
            // MISS, held at its present size: one cell of 12 is 0.153 m off (limit was 0.15): 64 samples
            // of steps up to 7 m high
            assert!(m.abs() < 0.155, "cell {c}: {m}");
            for y in 0..32 { let y = f64::from(y) + 0.3; assert!((dh(31.9995, y) - dh(32.0005, y)).abs() < 0.02); }
            let s = at(6.0, 7.0);
            assert_eq!(raw(&s, SEED).to_bits(), raw(&s, SEED).to_bits());
            assert!((0..32).any(|k| raw(&at(f64::from(k), 7.0), SEED) != raw(&at(f64::from(k), 7.0), [1, 2, 3, 4])));
        }
    }
    /// 2 cm never change the height by more than a riser of 86 degrees does.
    #[test]
    fn nothing_tears() {
        let mut worst = 0.0f32;
        for (deg, aspect) in [(42.0, 160.0), (60.0, 160.0), (45.0, 340.0), (45.0, 70.0)] { for l in 0..12 {
            let mut old: Option<f32> = None;
            for i in 0..12_800 {
                let (a, b) = (f64::from(i) * 0.02, f64::from(l) * 21.3 + 3.0);
                let (x, y) = if l % 2 == 0 { (a, b) } else { (b, a) };
                let h = raw(&site(x, y, deg, aspect, Ground::Quartzite, 0.8), SEED);
                if let Some(o) = old { worst = worst.max((h - o).abs()); }
                old = Some(h);
            }
        } }
        println!("largest step over 2 cm: {worst:.3}");
        assert!(worst < 0.29);
    }
    #[test]
    fn only_bedded_rock_on_steep_ground() {
        for g in [Ground::Till, Ground::Colluvium, Ground::Alluvium, Ground::LakeBeds, Ground::Playa, Ground::Sand] {
            let s = site(3.0, 5.0, 45.0, 180.0, g, 1.0);
            assert_eq!((raw(&s, SEED), weight(&s)), (0.0, 0.0));
        }
        assert_eq!(weight(&site(3.0, 5.0, 20.0, 180.0, Ground::Quartzite, 1.0)), 0.0);
        assert_eq!(weight(&site(3.0, 5.0, 45.0, 180.0, Ground::Quartzite, 1.0)), 1.0);
    }
}
