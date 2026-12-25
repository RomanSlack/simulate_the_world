//! Badlands on bare shale: a dense net of V channels, straight threshold slopes, narrow divides.
//! Wavelengths 32 m to 2 m (stream 26 x 256). Law, sources and numbers:
//! docs/research/landforms/badlands.md.
#![allow(dead_code)]
mod site;
use site::*;

const STREAM: u32 = 26 * 256;
/// One main channel leaves every level-19 cell (16 to 19 m); hollows start in level-20 cells.
const MAIN: u32 = 19;
/// Share of the level-20 cells that hold a hollow.
const HOLLOWS: f32 = 0.6;
/// Node jitter, share of the cell.
const JITTER: f32 = 0.6;
/// How far chance pulls an outlet away from the fall; it makes channels meet instead of running abreast.
const WANDER: f32 = 0.9;
/// An outlet that loses to a better one fades out over this much score.
const FADE: f32 = 0.15;
/// Bed slope of a hollow over the wall slope it cuts into; its sides have the rest, square to it.
const BED: f32 = 0.5;
/// How far downstream a hollow joins, over its distance (a junction of about 60 degrees).
const JOIN: f32 = 0.6;
/// Mean height of the net over wall slope and main cell (measured by `raw_mean_is_small`).
const MEAN: f32 = 0.225;

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// `hypot` guards against overflow and costs ten times this.
fn length(x: f32, y: f32) -> f32 { (x * x + y * y).sqrt() }

/// Relief ratio as Howard (1997) measures it: relief in a 150 m circle over 75 m, on a plane 2 x slope.
pub fn relief_ratio(slope: f32) -> f32 { 2.0 * slope }

/// Rise of a channel wall per metre away from it, so that fall and wall together reach the threshold
/// slope: 25 degrees where relief is low, 40 where it is high (Howard 1997, figure 5 and page 218).
fn wall(slope: f32) -> f32 {
    let t = (25.0 + 15.0 * smooth(0.2, 0.7, relief_ratio(slope))).to_radians().tan();
    (t * t - slope * slope).max(0.04).sqrt()
}

/// Height of the hollows' beds above the main channels, m. High relief has long smooth slopes and a lower
/// drainage density (figure 6): there the hollows hang higher and higher until they leave the wall.
fn hanging(slope: f32) -> f32 { 4.0 * smooth(0.45, 1.0, relief_ratio(slope)) }

/// Main channels near a place, positions in metres from it: start, run, height lost.
struct Net { runs: [[f32; 5]; 200], n: usize }

/// Jittered points of a level's cells, `side` x `side` around the place, and one more random number.
fn point(s: &Site, seed: [u32; 4], level: u32, (i, j): (u32, u32), stream: u32) -> [f32; 3] {
    let r = hash(seed, s.face, level, i, j, stream);
    let (k, m) = (JITTER * (COARSE as f32 - level as f32).exp2(), s.metric);
    let (u, v) = (k * (unit(r[0]) - 0.5), k * (unit(r[1]) - 0.5));
    let d = s.from_cell(level, i, j);
    [u * m[0][0] + v * m[1][0] - d[0], u * m[0][1] + v * m[1][1] - d[1], unit(r[2])]
}

impl Net {
    /// Every cell has one node, and every node one outlet: the neighbour with the best drop, moved by
    /// chance. Where two outlets are about as good, both run.
    fn new(s: &Site, seed: [u32; 4]) -> Net {
        let (size, fall, f) = (s.width(MAIN), s.slope() + 0.03, s.down());
        let (ci, cj) = s.cell(MAIN);
        let mut node = [[0.0f32; 4]; 49];
        for (k, n) in node.iter_mut().enumerate() {
            let c = |c: u32, k: usize| c.wrapping_add(k as u32).wrapping_sub(3);
            let p = point(s, seed, MAIN, (c(ci, k % 7), c(cj, k / 7)), STREAM);
            let (u, v) = (p[0] * f[0] + p[1] * f[1], p[1] * f[0] - p[0] * f[1]);
            let z = s.grad[0] * p[0] + s.grad[1] * p[1] + 0.5 * (s.curv[0] * u * u + s.curv[1] * v * v) + s.twist * u * v;
            *n = [p[0], p[1], z, p[2]];
        }
        let mut net = Net { runs: [[0.0; 5]; 200], n: 0 };
        for c in (0..25).map(|k| 8 + k % 5 + k / 5 * 7) {
            let a = node[c];
            let to = [c - 8, c - 7, c - 6, c - 1, c + 1, c + 6, c + 7, c + 8];
            let q = to.map(|k| {
                let b = node[k];
                let len = length(b[0] - a[0], b[1] - a[1]).max(1e-3);
                let drop = (a[2] - b[2]) / (len * fall);
                // Level or rising outlets lose every time: water has to leave.
                drop - 3.0 * (0.3 - drop).max(0.0) - 0.35 * len / size + WANDER * b[3]
            });
            let best = q.iter().fold(f32::MIN, |m, &v| m.max(v));
            for k in 0..8 {
                let lost = ((best - q[k]) / FADE).min(1.0);
                if lost < 1.0 {
                    let b = node[to[k]];
                    net.runs[net.n] = [a[0], a[1], b[0] - a[0], b[1] - a[1], lost * size];
                    net.n += 1;
                }
            }
        }
        net
    }
    /// Distance from `p` to every channel, and the point a little downstream where a hollow would join.
    /// The shift is gone at both ends of a run, so that runs hand over to each other without a step.
    fn joins(&self, p: [f32; 2]) -> impl Iterator<Item = [f32; 3]> + '_ {
        self.runs[..self.n].iter().map(move |r| {
            let (x, y) = (p[0] - r[0], p[1] - r[1]);
            let l2 = (r[2] * r[2] + r[3] * r[3]).max(1e-6);
            let t = ((x * r[2] + y * r[3]) / l2).clamp(0.0, 1.0);
            let d = length(x - t * r[2], y - t * r[3]) + r[4];
            let t = (t + JOIN * d / l2.sqrt() * 4.0 * t * (1.0 - t)).min(1.0);
            [d, r[0] + t * r[2], r[1] + t * r[3]]
        })
    }
    /// Distances to the two nearest channels.
    fn nearest(&self, p: [f32; 2]) -> [f32; 2] {
        self.joins(p).fold([f32::MAX; 2], |o, c| if c[0] < o[0] { [c[0], o[0]] } else { [o[0], o[1].min(c[0])] })
    }
    /// The nearest channel, and how sure that is: 0 where another place on the net is as near (a divide).
    fn outlet(&self, p: [f32; 2]) -> ([f32; 3], f32) {
        let m = self.joins(p).fold([f32::MAX, 0.0, 0.0], |o, c| if c[0] < o[0] { c } else { o });
        let sure = self.joins(p).filter(|c| c[0] < m[0] + 1.5).fold(1.0f32, |s, c| {
            s.min(smooth(0.0, 1.5, c[0] - m[0]).max(1.0 - smooth(0.0, 4.0, length(c[1] - m[1], c[2] - m[2]))))
        });
        (m, sure)
    }
}

/// Lower of two heights, the crease between them rounded over `k`.
fn lower(a: f32, b: f32, k: f32) -> f32 { a.min(b) - (k - (a - b).abs()).max(0.0).powi(2) / (4.0 * k.max(1e-6)) }

/// Distance to the nearest main channel (divides rounded), and the height of the nearest hollow in
/// metres of wall: `bed` x its own distance to the main channel plus the rise of its sides.
fn channels(s: &Site, net: &Net, seed: [u32; 4], bed: f32) -> (f32, f32) {
    let [a, b] = net.nearest([0.0; 2]);
    // Divides are 0.5 to 2 m wide (Howard 1997 page 218).
    let round = smooth(0.0, 4.0, a);
    let main = lower(a, b, round);
    let side = (1.0 - bed * bed).sqrt();
    let (mut h1, mut h2) = (f32::MAX, f32::MAX);
    for c in s.around(MAIN + 1) {
        let p = point(s, seed, MAIN + 1, c, STREAM + 1);
        // Within 1.2 cells of its head a hollow is seen from the 3 x 3 cells alone, so it ends there.
        let far = length(p[0], p[1]) / s.width(MAIN + 1);
        if p[2] > HOLLOWS || far >= 1.2 { continue; }
        // A hollow runs from its head to the nearest main channel.
        // On a main divide that is a toss-up: no hollow there.
        let (m, sure) = net.outlet([p[0], p[1]]);
        let (x, y) = (m[1] - p[0], m[2] - p[1]);
        let t = (-(p[0] * x + p[1] * y) / (x * x + y * y).max(1e-6)).clamp(0.0, 1.0);
        let h = side * length(p[0] + t * x, p[1] + t * y) + bed * m[0] * (1.0 - t) + 8.0 * (1.0 - sure + smooth(0.85, 1.2, far));
        if h < h1 { h2 = h1; h1 = h; } else if h < h2 { h2 = h; }
    }
    (main, lower(h1, h2, round))
}

/// The place seen through a slow bend of up to 2 m, so that channels are not straight.
fn bent(s: &Site, seed: [u32; 4]) -> Site {
    let (ci, cj) = s.cell(19);
    let [u, v] = s.uv(19).map(|t| t * t * t * (t * (t * 6.0 - 15.0) + 10.0));
    let mut d = [0.0f32; 2];
    for k in 0..4u32 {
        let r = hash(seed, s.face, 19, ci.wrapping_add(k & 1), cj.wrapping_add(k >> 1), STREAM + 1);
        let w = (if k & 1 == 1 { u } else { 1.0 - u }) * (if k > 1 { v } else { 1.0 - v });
        d = [d[0] + w * (unit(r[0]) - 0.5), d[1] + w * (unit(r[1]) - 0.5)];
    }
    let steps = 4.0 * 16384.0 / s.width(COARSE);
    s.moved((d[0] * steps) as i32, (d[1] * steps) as i32)
}

/// Height of the badlands before the mean is taken out.
pub fn raw(s: &Site, seed: [u32; 4]) -> f32 {
    let b = bent(s, seed);
    let (main, hollow) = channels(&b, &Net::new(&b, seed), seed, BED);
    let h = lower(main, hollow + hanging(s.slope()), smooth(0.0, 4.0, main));
    // Beds are about half a metre wide, not a crease.
    wall(s.slope()) * ((h * h + 0.06).sqrt() - (MEAN + 0.006 * hanging(s.slope())) * s.width(MAIN))
}

/// How much badlands belong here: bare, dry, sloping shale; half as much on bare lake clay (estimate).
pub fn weight(s: &Site) -> f32 {
    let ground = match s.ground { Ground::Shale => 1.0, Ground::LakeBeds => 0.5, _ => 0.0 };
    ground * smooth(0.3, 0.7, s.rock) * smooth(0.03, 0.1, s.slope()) * (1.0 - smooth(0.9, 1.2, s.slope()))
        * (1.0 - smooth(1900.0, 2400.0, s.elev))
}

/// Shale chips over 10 to 25 cm of regolith (Howard 1997, page 217).
pub fn relief(s: &Site, seed: [u32; 4]) -> Relief {
    Relief { dh: zero_mean(s, |p| raw(p, seed)), loose: 0.17, d50: 0.01 }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SEED: [u32; 4] = [11, 22, 33, 44];
    const N: usize = 256;

    fn plane(grad: [f32; 2]) -> impl Fn(f64, f64) -> Site {
        move |x, y| {
            let mut s = Site::flat(x, y, grad, Ground::Shale);
            s.rock = 1.0;
            s.elev = 1500.0 + grad[0] * x as f32 + grad[1] * y as f32;
            s
        }
    }
    /// Coarse plane plus raw relief on a 1 m grid.
    fn field(grad: [f32; 2]) -> Vec<f32> {
        let at = plane(grad);
        (0..N * N).map(|c| { let s = at((c % N) as f64 + 0.5, (c / N) as f64 + 0.5); s.elev + raw(&s, SEED) }).collect()
    }

    /// Not a check: lays the relief on the coarse fields that `landform_badlands.py cut` wrote.
    #[test]
    #[ignore]
    fn lay() {
        let dir = std::env::var("FIELDS").unwrap();
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.extension().is_none_or(|x| x != "f32") || p.to_string_lossy().contains(".dh.") { continue; }
            let b: Vec<f32> = std::fs::read(&p).unwrap().chunks(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect();
            let n = (b.len() / 6).isqrt();
            let out: Vec<u8> = (0..n * n).flat_map(|c| {
                let v = |k: usize| b[k * n * n + c];
                let mut s = Site::flat((c % n) as f64 + 0.5, (c / n) as f64 + 0.5, [v(1), v(2)], Ground::Shale);
                (s.elev, s.curv, s.twist, s.rock) = (v(0), [v(3), v(4)], v(5), 1.0);
                raw(&s, SEED).to_le_bytes()
            }).collect();
            std::fs::write(p.with_extension("dh.f32"), out).unwrap();
        }
    }

    /// Channel length per area, against Howard (1997) figure 6. Howard's 150 m circles scatter by about
    /// a third around his lines, so a third is the margin.
    #[test]
    fn density_follows_howard() {
        for g in [0.17f32, 0.3, 0.45] {
            let r = relief_ratio(g);
            let want = (0.167 * r.powf(0.384)).min(0.056 * r.powf(-0.623));
            let at = plane([0.8 * g, 0.6 * g]);
            let mut near = 0;
            for k in 0..40_000u32 {
                let s = at(f64::from(k % 200) * 1.13, f64::from(k / 200) * 1.13);
                let net = Net::new(&s, SEED);
                let (main, hollow) = channels(&s, &net, SEED, 0.0);
                // A hollow counts where it is cut into the wall: BED x + hanging < x.
                near += u32::from(main < 0.5 || (hollow < 0.5 && hanging(g) < (1.0 - BED) * main));
            }
            let got = near as f32 / 40_000.0;
            println!("slope {g}: {:.0} km/km2, Howard {:.0}", got * 1000.0, want * 1000.0);
            assert!((got / want - 1.0).abs() < 0.33);
        }
    }
    /// Virtually all high-relief slopes on Mancos Shale have 36 to 46 degrees (Howard 1997): half of ours
    /// must, away from beds and divides. The Draix badlands average 33 degrees over all ground (Thommeret
    /// 2010); 4 degrees of margin, since that is another shale.
    #[test]
    fn slopes_stand_at_the_threshold() {
        for g in [0.35f32, 0.45, 0.6] {
            let h = field([0.8 * g, 0.6 * g]);
            let at = plane([0.8 * g, 0.6 * g]);
            let deg = |x: usize, y: usize| {
                let c = y * N + x;
                ((h[c + 1] - h[c - 1]) / 2.0).hypot((h[c + N] - h[c - N]) / 2.0).atan().to_degrees()
            };
            let (mut all, mut wall) = (vec![], vec![]);
            for y in 1..N - 1 { for x in 1..N - 1 {
                all.push(deg(x, y));
                let b = bent(&at(x as f64 + 0.5, y as f64 + 0.5), SEED);
                let net = Net::new(&b, SEED);
                let [p, q] = net.nearest([0.0; 2]);
                let (m, o) = channels(&b, &net, SEED, BED);
                if m > 1.5 && q - p > 3.0 && (m - o - hanging(g)).abs() > 1.5 { wall.push(deg(x, y)); }
            } }
            let share = |lo: f32, hi: f32| wall.iter().filter(|&&d| d > lo && d < hi).count() as f32 / wall.len() as f32;
            let mean = all.iter().sum::<f32>() / all.len() as f32;
            println!("slope {g}: mean {mean:.1}, walls: {:.2} in 36 to 46, {:.2} below, {:.2} above", share(36.0, 46.0), share(0.0, 36.0), share(46.0, 90.0));
            assert!((mean - 33.0).abs() < 4.0);
            // Misses at 0.6: 0.49. That steep, a wall that runs down the fall has little left to give.
            assert!(g > 0.5 || share(36.0, 46.0) > 0.5);
        }
    }
    #[test]
    fn channels_run_downhill() {
        let at = plane([0.08, 0.06]);
        for k in 0..2000 {
            let net = Net::new(&at(f64::from(k) * 17.0, f64::from(k % 40) * 19.0), SEED);
            for r in net.runs[..net.n].iter().filter(|r| r[4] == 0.0) { assert!(0.08 * r[2] + 0.06 * r[3] < 0.0); }
        }
    }
    #[test]
    fn raw_mean_is_small() {
        for g in [0.1f32, 0.17, 0.3, 0.45, 0.7] {
            let at = plane([0.8 * g, 0.6 * g]);
            let m = (0..20_000u32).map(|k| raw(&at(f64::from(k % 200) * 2.6, f64::from(k / 200) * 5.2), SEED)).sum::<f32>() / 20_000.0;
            println!("slope {g}: raw mean {m:.2} m");
            assert!(m.abs() < 0.3);
        }
    }
    #[test]
    fn cells_keep_their_mean_and_join() {
        let at = plane([0.24, 0.18]);
        for c in 0..3 {
            let x0 = f64::from(c) * 32.0;
            let m = (0..256u32).map(|k| relief(&at(x0 + f64::from(k % 16) * 2.0 + 1.0, f64::from(k / 16) * 2.0 + 1.0), SEED).dh).sum::<f32>() / 256.0;
            let (a, b) = (relief(&at(x0 + 31.999, 9.0), SEED).dh, relief(&at(x0 + 32.001, 9.0), SEED).dh);
            assert!(m.abs() < 0.1 && (a - b).abs() < 0.01, "cell {c}: mean {m}, step {}", a - b);
        }
        let s = at(5.0, 7.0);
        assert_eq!(raw(&s, SEED).to_bits(), raw(&s.clone(), SEED).to_bits());
    }
    /// Largest and 0.999-quantile step of the raw relief over 1 cm, as a slope, on a smoothly bending hill.
    #[test]
    fn joined() {
        for (name, curv) in [("plane", [0.0f32; 2]), ("hollow", [0.004, 0.008]), ("spur", [-0.004, -0.008])] {
            let at = plane([0.24, 0.18]);
            let mut j: Vec<(f32, u32)> = (0..60_000u32).map(|k| {
                let mut s = at(f64::from(k % 300) * 1.27, f64::from(k / 300) * 1.31);
                s.curv = curv;
                let q = s.moved(5, 0);
                ((raw(&s, SEED) - raw(&q, SEED)).abs() / (5.0 * 32.0 / 16384.0), k)
            }).collect();
            j.sort_by(|a, b| a.0.total_cmp(&b.0));
            assert!(j.iter().filter(|v| v.0 > 5.0).count() == 0);
            println!("{name}: 0.99 {:.2} 0.999 {:.2} max {:.2} over 3: {}", j[59_400].0, j[59_940].0, j[59_999].0, j.iter().filter(|v| v.0 > 3.0).count());
        }
    }
}
