//! Landslides and slumps, 32 m down to 2 m (ADR 0350, proposed). Research, sources and lidar numbers:
//! `docs/research/landforms/landslides.md`.
//!
//! Three sizes of one body: large slides (level-14 cells, 300 to 800 m long), small slides (level 16)
//! and soil slumps (level 18, 18 to 45 m long). A body is an ellipse along one of eight hashed directions. It
//! shows only where the ground really falls that way and where its hashed rank is under the place's
//! susceptibility, so bodies are rare without a float deciding that one exists. Inside, from the top: an arcuate head
//! scarp, back-tilted blocks parallel to it, hummocks, cross ridges bowed downhill, side levees, a
//! steep toe front. Age softens all of it.
//!
//! The large shape (hollow above, bulge below) is NOT drawn: it is longer than a level-18 cell.
#![allow(clippy::approx_constant, clippy::inconsistent_digit_grouping, clippy::manual_is_multiple_of, clippy::manual_range_contains, clippy::needless_range_loop, clippy::precedence, clippy::too_many_arguments, clippy::type_complexity, clippy::unnecessary_cast)]
#![allow(dead_code)]
use super::site;
use site::{Ground, Relief, Site, hash, unit, zero_mean};

const STREAM: u32 = 12 * 256;
/// Where bodies lie does not follow the layer seed, because `weight` is not told the seed.
const PLACE: [u32; 4] = [0x6c61_6e64, 0x736c_6964, 0x6573, 12];
/// Cell level, and the share of the susceptible ranks that hold a body.
const SIZES: [(u32, f32); 3] = [(14, 1.0), (16, 0.35), (18, 1.0)];
const DIRS: [[f32; 2]; 8] = {
    const D: f32 = std::f32::consts::FRAC_1_SQRT_2;
    [[1.0, 0.0], [D, D], [0.0, 1.0], [-D, D], [-1.0, 0.0], [-D, -D], [0.0, -1.0], [D, -D]]
};
/// Height of the hummock octaves, m, for cells of 51 and 26 (the first), 13, 6.4 and 3.2 m on the test plane, before age.
const HUMMOCKS: [f32; 4] = [8.5, 0.8, 0.22, 0.13];

fn step(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Share of a wave the finest height page at the place does not hold (band-30-10, `held.rs`).
fn lacks(wave: f32, half: f32) -> f32 {
    let r = wave / half;
    1.0 / (1.0 + r * r * r * r).sqrt()
}

/// Share of ranks that slide here, 0 to 1. Slope: the measured share of mapped slides per slope class.
fn prone(s: &Site, small: bool) -> f32 {
    let g = s.slope();
    // Colluvium is what the map calls most soil slopes: 0.25 gives the 3 to 4% measured there.
    let ground = match s.ground {
        Ground::Shale => 1.0,
        Ground::LakeBeds => 0.45,
        Ground::Till => 0.35,
        Ground::Colluvium => 0.25,
        Ground::Limestone => 0.08,
        Ground::Quartzite | Ground::Granite => 0.04,
        Ground::Alluvium | Ground::Playa | Ground::Sand => 0.0,
    };
    let p = ground * (1.0 - step(0.1, 0.4, s.rock));
    if small {
        // Slumps want soil steep enough to fail and water: hollows and the foot of slopes.
        let wet = (step(0.001, 0.008, s.curv[1]) + 1.0 - step(4.0, 20.0, s.above_channel)).min(1.0);
        p * wet * step(0.18, 0.32, g) * (1.0 - step(0.6, 0.85, g))
    } else {
        p * step(0.05, 0.18, g) * (1.0 - step(0.53, 0.9, g))
    }
}

struct Body {
    /// Metres down the body and across it, from its middle.
    x: f32,
    y: f32,
    /// Half length and half width, m.
    a: f32,
    b: f32,
    /// How much of the body shows here, 0 to 1.
    show: f32,
    /// Height of its relief against a fresh slide, and width of its breaks in slope, m.
    fresh: f32,
    soft: f32,
}

fn bodies(s: &Site, mut each: impl FnMut(Body)) {
    let down = s.down();
    if down == [0.0; 2] { return; }
    let m = s.metric;
    for (k, (level, share)) in SIZES.into_iter().enumerate() {
        let p = prone(s, k == 2) * share;
        if p <= 0.0 { continue; }
        let cell = s.width(level);
        for (ci, cj) in s.around(level) {
            let w = hash(PLACE, s.face, level, ci, cj, STREAM);
            let dir = DIRS[(w[1] & 7) as usize];
            let along = dir[0] * down[0] + dir[1] * down[1];
            let show = step(0.0, 0.1, p - unit(w[0])) * step(0.5, 0.85, along);
            if show <= 0.0 { continue; }
            let v = hash(PLACE, s.face, level, ci, cj, STREAM + 1);
            let c = s.from_cell(level, ci, cj);
            // Middle anywhere in the cell. Reach is 1.42 half lengths, so 0.7 cells stays in the 3 x 3.
            let (u, t) = (unit(v[0]) - 0.5, unit(v[1]) - 0.5);
            let f = (1u32 << (18 - level)) as f32;
            let d = [c[0] - (u * m[0][0] + t * m[1][0]) * f, c[1] - (u * m[0][1] + t * m[1][1]) * f];
            let a = cell * (0.28 + 0.42 * unit(v[2]) * unit(v[2]));
            let b = a / (1.24 + 1.6 * unit(v[3]));
            let (x, y) = (d[0] * dir[0] + d[1] * dir[1], d[1] * dir[0] - d[0] * dir[1]);
            if (x / a).powi(2) + (y / b).powi(2) > 2.0 { continue; }
            let age = unit(w[2]);
            each(Body { x, y, a, b, show, fresh: 1.05 - 0.65 * age, soft: 1.2 + 4.0 * age * age });
        }
    }
}

/// One octave of gradient noise, about -1 to 1. Its grid is turned by the 3-4-5 triangle in whole
/// numbers, so no octave lines up with the cells, the pages or the next octave. `bend` shifts the place
/// by parts of a cell: straight creases along the grid's diagonals were plain to see without it.
fn noise(s: &Site, seed: [u32; 4], shift: u32, turn: bool, bend: [f32; 2]) -> f32 {
    let (i, j) = (i64::from(s.i), i64::from(s.j));
    let (p, q) = if turn { (3 * i + 4 * j, 3 * j - 4 * i + (4 << 32)) } else { (4 * i + 3 * j, 4 * j - 3 * i + (4 << 32)) };
    let one = 1i64 << shift;
    let (p, q) = (p + 0x35_1c67 + (bend[0] * one as f32) as i64, q + 0x1a_b923 + (bend[1] * one as f32) as i64);
    let (ci, cj) = ((p >> shift) as u32, (q >> shift) as u32);
    let (u, v) = ((p & (one - 1)) as f32 / one as f32, (q & (one - 1)) as f32 / one as f32);
    let at = |a: u32, b: u32| {
        let w = hash(seed, s.face, shift, ci + a, cj + b, STREAM + 2);
        (unit(w[0]) * 2.0 - 1.0) * (u - a as f32) + (unit(w[1]) * 2.0 - 1.0) * (v - b as f32)
    };
    let f = |t: f32| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let (fu, fv) = (f(u), f(v));
    let (lo, hi) = (at(0, 0) + (at(1, 0) - at(0, 0)) * fu, at(0, 1) + (at(1, 1) - at(0, 1)) * fu);
    2.0 * (lo + (hi - lo) * fv)
}

/// A step of height 1 at `d = 0`, `w` wide, whose far sides return to zero within about 2 `reach`.
fn riser(d: f32, w: f32, reach: f32) -> f32 {
    0.5 * d / (d * d + w * w).sqrt() * (-(d / reach).powi(2)).exp()
}

/// Back-tilted tread and short riser: climbs over 0.7 of a period, falls over 0.3. -0.5 to 0.5.
fn block(t: f32) -> f32 {
    let t = t - t.floor();
    if t < 0.7 { step(0.0, 0.7, t) - 0.5 } else { 0.5 - step(0.7, 1.0, t) }
}

fn raw_at(s: &Site, seed: [u32; 4], half: f32) -> f32 {
    // Octaves of 51, 26, 13, 6.4 and 3.2 m cells, shared by every body that reaches here.
    let mut n: Option<[f32; 5]> = None;
    let mut h = 0.0;
    bodies(s, |c| {
        let [far, n @ ..] = *n.get_or_insert_with(|| {
            // Each octave is bent by the one above it.
            let mut up = noise(s, seed, 18, false, [0.0; 2]);
            std::array::from_fn(|k| {
                up = noise(s, seed, 17 - k as u32, k % 2 == 0, [0.55 * up, -0.4 * up]);
                up
            })
        });
        let small = c.a < 28.0;
        // The noise bends the whole body, so its outline, blocks and ridges are lobed together.
        let bend = if small { [1.2 * n[2], 2.0 * n[1]] } else { [13.0 * far + 2.0 * n[1], 6.0 * n[0] - 9.0 * far] };
        let (x, y) = (c.x + bend[0].clamp(-0.12 * c.a, 0.12 * c.a), c.y + bend[1].clamp(-0.12 * c.a, 0.12 * c.a));
        let r = ((x / c.a).powi(2) + (y / c.b).powi(2)).sqrt();
        let inside = 1.0 - step(0.84, 0.98, r);
        let head = step(0.15, -0.55, x / c.a);
        let toe = step(0.1, 0.6, x / c.a);
        // Metres outward from the edge: along the body at head and toe, across it at the sides.
        let edge = (r - 0.92) * (c.a + (c.b - c.a) * (1.0 - head) * (1.0 - toe));
        let high = 0.26 * c.a.sqrt();
        let reach = (0.4 * c.a).min(13.0);
        let soft = c.soft.min(0.12 * c.a);
        let own = lacks(2.0 * reach, half);

        // Head scarp: ground outside stands above ground inside. Toe front: the other way round.
        let mut z = high * own * (head * riser(edge, soft, reach) - 0.55 * toe * riser(edge + 0.02 * c.a, 1.6 * soft, reach));
        // Side levees.
        let side = (1.0 - head) * (1.0 - step(0.5, 0.9, x / c.a));
        let wide = (0.05 * c.b).clamp(1.2, 5.0) + 0.5 * soft;
        z += 0.3 * high * side * lacks(4.0 * wide, half) * (-((edge + wide) / wide).powi(2)).exp();
        // Blocks behind the scarp, their edges parallel to it, broken along their length.
        let gap = (0.14 * c.a).clamp(6.0, 27.0);
        let blocks = head * step(0.35, 0.65, r) * inside * (0.55 + 1.6 * n[0]).clamp(0.0, 1.2);
        z += blocks * 0.085 * gap * lacks(gap, half) * block((0.92 - r) * c.a / gap + 0.7 * far);
        // Cross ridges near the toe, bowed downhill.
        let gap = (0.09 * c.a).clamp(5.0, 19.0);
        let ridges = toe * inside * step(0.4, 0.7, r) * (0.4 + 1.8 * n[1]).clamp(0.0, 1.2);
        z += ridges * 0.045 * gap * lacks(gap, half) * (std::f32::consts::TAU * (r * c.a / gap + 0.8 * far)).cos();
        // Hummocks: rounded tops, sharper hollows between them when fresh.
        if small {
            z += inside * (0.10 * n[2] + 0.09 * n[3]);
        } else {
            // Creases stay between the large ones; the small ones come in patches, as in the lidar.
            let e = 0.015 + 0.02 * c.soft;
            let round = |v: f32| (v * v + e * e).sqrt() - 0.24;
            let patch = 0.3 + 0.9 * step(-0.15, 0.3, far);
            z += inside * (HUMMOCKS[0] * (lacks(76.0, half) * (0.8 * far + 0.7 * round(far)) + 0.45 * lacks(38.0, half) * (0.8 * n[0] + 0.7 * round(n[0])))
                + patch * (HUMMOCKS[1] * lacks(19.0, half) * (0.8 * n[1] + 0.7 * round(n[1]))
                    + HUMMOCKS[2] * lacks(9.6, half) * n[2])
                + HUMMOCKS[3] * lacks(4.8, half) * n[3]);
        }
        h += c.show * c.fresh * z * (1.0 - step(1.1, 1.33, r));
    });
    h
}

/// Height before the cell mean is taken out, m. Zero outside the bodies.
pub fn raw(s: &Site, seed: [u32; 4]) -> f32 { raw_at(s, seed, 80.0) }

/// 1 inside a body, 0 away from it. Already holds the rarity: other landforms should give way by 1 - weight.
pub fn weight(s: &Site) -> f32 {
    let mut w = 0.0;
    bodies(s, |c| {
        let r = ((c.x / c.a).powi(2) + (c.y / c.b).powi(2)).sqrt();
        w += c.show * (1.0 - step(0.95, 1.3, r));
    });
    step(0.0, 0.5, w)
}

pub fn relief(s: &Site, seed: [u32; 4]) -> Relief {
    Relief { dh: zero_mean(s, |p| raw(p, seed)), ..Default::default() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use site::stats;
    const SEED: [u32; 4] = [11, 22, 33, 44];

    fn place(x: f64, y: f64, dir: [f32; 2], slope: f32, ground: Ground) -> Site {
        Site::flat(x, y, [-dir[0] * slope, -dir[1] * slope], ground)
    }
    /// Large slides on shale near the origin: middle, direction, half length and width, fresh.
    fn slides(count: usize) -> Vec<([f64; 2], [f32; 2], f32, f32, f32)> {
        let mut out = vec![];
        for k in 0.. {
            let (x, y) = (f64::from(k % 40) * 512.0 + 256.0, f64::from(k / 40) * 512.0 + 256.0);
            for dir in DIRS {
                bodies(&place(x, y, dir, 0.4, Ground::Shale), |c| {
                    let m = [x - f64::from(c.x * dir[0] - c.y * dir[1]), y - f64::from(c.x * dir[1] + c.y * dir[0])];
                    let own = (m[0] / 512.0).floor() * 512.0 + 256.0 == x && (m[1] / 512.0).floor() * 512.0 + 256.0 == y;
                    if own && c.b > 105.0 && c.a > 140.0 && c.show > 0.99 { out.push((m, dir, c.a, c.b, c.fresh)); }
                });
            }
            if out.len() >= count { return out; }
        }
        out
    }
    fn grid(m: [f64; 2], n: usize, dx: f64, dir: [f32; 2], slope: f32, f: impl Fn(&Site) -> f32) -> Vec<f32> {
        (0..n * n).map(|k| {
            let at = |c: usize| (c as f64 + 0.5 - n as f64 / 2.0) * dx;
            f(&place(m[0] + at(k % n), m[1] + at(k / n), dir, slope, Ground::Shale))
        }).collect()
    }
    /// What is left of 320 x 320 m after its 32 m means, joined by Catmull-Rom, are taken off: 192 x 192.
    /// The lidar numbers below went through the same steps (`landslides.md`).
    fn residual(h: &[f32]) -> Vec<f32> {
        let mut c = [[0f32; 10]; 10];
        for y in 0..320 { for x in 0..320 { c[y / 32][x / 32] += h[y * 320 + x] / 1024.0; } }
        let w = |t: usize| {
            let u = (t % 32) as f32 / 32.0 + 1.0 / 64.0;
            let (i, f) = if u < 0.5 { (t / 32 - 1, u + 0.5) } else { (t / 32, u - 0.5) };
            let (g, k) = (f * f, f * f * f);
            (i - 1, [0.5 * (2.0 * g - f - k), 0.5 * (2.0 - 5.0 * g + 3.0 * k), 0.5 * (f + 4.0 * g - 3.0 * k), 0.5 * (k - g)])
        };
        let mut r = Vec::with_capacity(192 * 192);
        for y in 64..256 { for x in 64..256 {
            let ((i, a), (j, b)) = (w(x), w(y));
            let mut z = h[y * 320 + x];
            for q in 0..4 { for p in 0..4 { z -= c[j + q][i + p] * a[p] * b[q]; } }
            r.push(z);
        } }
        r
    }
    /// Octave relief (2 to 32 m blocks, m), then slope quantiles (degrees), of what the coarse surface lacks.
    fn numbers(h: &[f32]) -> [f32; 11] {
        let r = residual(h);
        let (o, s) = (stats::octaves(&r, 192), stats::slopes(&r, 192, 1.0));
        std::array::from_fn(|k| if k < 5 { o[k] } else { s[k - 5] })
    }

    /// Lidar inside mapped slides, 320 m windows, all in `test` squares (UTM 12 N east, north):
    /// 438800 4428470 (0.5 m), 446100 4498300, 446300 4498600, 432920 4509240 (1 m).
    const LIDAR: [[f32; 11]; 4] = [
        [0.065, 0.111, 0.189, 0.307, 0.532, 2.0, 3.3, 5.3, 7.7, 10.4, 16.4],
        [0.113, 0.209, 0.368, 0.616, 0.990, 3.2, 5.5, 9.0, 13.5, 19.5, 29.4],
        [0.113, 0.215, 0.400, 0.705, 1.189, 3.1, 5.4, 8.8, 13.2, 19.3, 31.3],
        [0.058, 0.100, 0.167, 0.267, 0.420, 1.8, 3.0, 4.9, 7.1, 9.5, 14.4],
    ];
    fn mean(v: &[[f32; 11]]) -> [f32; 11] {
        std::array::from_fn(|k| (v.iter().map(|r| r[k].ln()).sum::<f32>() / v.len() as f32).exp())
    }

    /// Margin, set before the first run: a factor of 1.4. One measured slide differs from the next by
    /// a factor of 1.25 to 1.6 (one standard deviation), so closer agreement would mean nothing.
    #[test]
    fn as_rough_as_lidar_slides() {
        let all: Vec<_> = slides(12).iter().map(|&(m, dir, ..)| numbers(&grid(m, 320, 1.0, dir, 0.4, |s| raw(s, SEED)))).collect();
        let (g, l) = (mean(&all), mean(&LIDAR));
        println!("made  {g:.3?}\nlidar {l:.3?}\nratio {:.2?}", std::array::from_fn::<f32, 11, _>(|k| g[k] / l[k]));
        for k in 0..11 { assert!((1.0 / 1.4..1.4).contains(&(g[k] / l[k])), "number {k}: {} for {}", g[k], l[k]); }
    }

    /// Share of ground in a body against the mapped share per slope class (1 m tiles, 160,000 cells).
    #[test]
    fn as_rare_as_the_inventory() {
        let share = |slope: f32, ground: Ground| {
            let (mut n, mut w) = (0.0, 0.0);
            for k in 0..40_000u32 {
                let r = pcg(k);
                w += weight(&place(f64::from(r[0] >> 12) / 8.0, f64::from(r[1] >> 12) / 8.0, DIRS[(r[2] & 7) as usize], slope, ground));
                n += 1.0;
            }
            w / n
        };
        for (deg, lidar) in [(1.5f32, 0.008), (13.5, 0.034), (20.0, 0.042), (28.0, 0.028), (37.5, 0.014), (45.0, 0.006)] {
            let g = share(deg.to_radians().tan(), Ground::Colluvium);
            println!("{deg} degrees: made {g:.4}, mapped {lidar}");
            assert!((g - lidar).abs() < 0.015);
        }
        let shale = share(0.36, Ground::Shale);
        println!("shale at 20 degrees {shale:.3}");
        assert!(shale > 0.08 && shale < 0.25);
        assert_eq!(share(0.36, Ground::Sand), 0.0);
    }
    fn pcg(k: u32) -> [u32; 4] { site::pcg4d([k, 7, 9, 1]) }

    /// Walks across cell edges of every size: no jump, no wall, same bits twice.
    #[test]
    fn continuous_and_repeatable() {
        let mut most = 0f32;
        for (k, (m, dir, a, ..)) in slides(5).into_iter().enumerate() {
            let turn = k as f64 * 0.7;
            let at = |t: f64| place(m[0] + t * turn.cos(), m[1] + t * turn.sin(), dir, 0.4, Ground::Shale);
            let far = f64::from(a) * 1.6;
            let (mut t, mut old) = (-far, raw(&at(-far), SEED));
            while t < far {
                t += 0.1;
                let s = at(t);
                let h = raw(&s, SEED);
                assert_eq!(h.to_bits(), raw(&s, SEED).to_bits());
                most = most.max((h - old).abs() / 0.1);
                old = h;
            }
        }
        println!("steepest {most:.2}");
        assert!(most < 2.0);
    }

    #[test]
    fn keeps_the_cell_mean() {
        let mut worst = 0f32;
        for (m, dir, ..) in slides(4) {
            let c = m.map(|v| (v / 32.0).floor() * 32.0 + 16.0);
            let h = grid(c, 32, 1.0, dir, 0.4, |s| relief(s, SEED).dh);
            worst = worst.max((h.iter().sum::<f32>() / 1024.0).abs());
        }
        println!("worst mean {worst:.3} m");
        assert!(worst < 0.03);
    }

    /// Inside the lidar (1 m pages, half = 3 m) the survey has the real slide: next to nothing is added.
    #[test]
    fn quiet_where_the_page_has_it() {
        let (m, dir, ..) = slides(1)[0];
        let rms = |half: f32| { let h = residual(&grid(m, 320, 1.0, dir, 0.4, |s| raw_at(s, SEED, half)));
            (h.iter().map(|v| v * v).sum::<f32>() / h.len() as f32).sqrt() };
        println!("rms {:.3} m outside the lidar, {:.3} m inside", rms(80.0), rms(3.0));
        assert!(rms(3.0) < 0.15 * rms(80.0));
    }

    /// `LANDSLIDES_OUT=dir`: writes raw f32 grids (320 x 320, 1 m, one per direction) for a hillshade, and times a call.
    #[test]
    fn pictures() {
        let Ok(dir) = std::env::var("LANDSLIDES_OUT") else { return };
        let v = slides(60);
        for (k, d) in DIRS.into_iter().enumerate() {
            // The freshest of the first few that fall this way.
            let &(m, _, a, b, fresh) = v.iter().filter(|b| b.1 == d).max_by(|a, b| a.4.total_cmp(&b.4)).unwrap();
            let t = std::time::Instant::now();
            let h = grid(m, 320, 1.0, d, 0.36, |s| raw(s, SEED));
            println!("picture {k}: half length {a:.0} width {b:.0} fresh {fresh:.2}, {:.0} ns a call", t.elapsed().as_nanos() as f64 / 102_400.0);
            std::fs::write(format!("{dir}/gen{k}.f32"), h.iter().flat_map(|z| z.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
        }
        let t = std::time::Instant::now();
        let mut sum = 0.0;
        for k in 0..160_000 { sum += raw(&place(f64::from(k % 400), f64::from(k / 400), DIRS[1], 0.36, Ground::Sand), SEED); }
        println!("{:.0} ns a call where nothing can slide ({sum})", t.elapsed().as_nanos() as f64 / 160_000.0);
        // Open ground with all three sizes, 700 m, 2 m apart, on hollowed colluvium.
        let h: Vec<u8> = (0..160_000).flat_map(|q| {
            let (x, y) = (f64::from(q % 400) * 0.4 , f64::from(q / 400) * 0.4);
            let s = Site { curv: [0.0, 0.01], ..place(9000.0 + x, 4000.0 + y, DIRS[6], 0.4, Ground::Shale) };
            (raw(&s, SEED) + 0.4 * y as f32).to_le_bytes()
        }).collect();
        std::fs::write(format!("{dir}/open.f32"), h).unwrap();
    }
}
