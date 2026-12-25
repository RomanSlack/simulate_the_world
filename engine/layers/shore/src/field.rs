//! The shore field. Nodes lie on the cube lattice (level 24, about 0.6 m, and level 22, about
//! 2.4 m for the far window); a page of [`PAGE`]^2 nodes is a pure function of its address.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use glam::DVec3;
use stw_planet_shape::cube::finest_to_normal;
use stw_planet_shape::ellipsoid::{WGS84, geodetic_from_normal, geodetic_to_ecef};

/// Nodes along a page side.
pub const PAGE: usize = 64;
/// Finest units (level 32) between nodes, per window.
pub const STEP: [u64; 2] = [1 << 8, 1 << 10];
/// Extra nodes around a page: every crossing within `REACH_M` of a node of the page is in it.
const APRON: usize = 24;
/// Distances saturate here (m), per window.
pub const REACH_M: [f64; 2] = [9.0, 36.0];
/// Rise of a creek bank per metre from the water line (its bed is not cut into the terrain).
const CREEK_BANK: f64 = 0.3;

/// Level now and at the year's high stand (ellipsoidal m).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lake {
    pub level: f64,
    pub high: f64,
}

/// Drawn ground height at (face, i, j) in finest units.
pub type GroundFn = Arc<dyn Fn(u8, u64, u64) -> f64 + Send + Sync>;
/// Lake over (lat, lon) degrees for ground at the given height; `None` where the renderer
/// draws no lake at any height near this one.
pub type LakeFn = Arc<dyn Fn(f64, f64, f64) -> Option<Lake> + Send + Sync>;
/// Signed distance (m) from an ECEF point to a creek's drawn edge, saturated at the given reach.
pub type CreekFn = Arc<dyn Fn(DVec3, f64) -> f32 + Send + Sync>;
/// Whether (lat, lon) degrees is bedrock.
pub type RockFn = Arc<dyn Fn(f64, f64) -> bool + Send + Sync>;

#[derive(Clone)]
pub struct Sources {
    pub ground: GroundFn,
    pub lake: LakeFn,
    pub creek: Option<CreekFn>,
    pub rock: Option<RockFn>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    None,
    Lake,
    Creek,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Node {
    /// Water level that rules here, ellipsoidal m. Meaningless for `Kind::None`.
    pub level: f64,
    pub ground: f64,
    /// Signed distance to the water line (m), positive on land, saturated at `REACH_M`.
    pub sd: f32,
    pub kind: Kind,
    /// The bank is bare up to this height above the water.
    pub top: f32,
    /// 0 turf and silt, 1 stones and rock.
    pub stony: f32,
    /// Bedrock underfoot.
    pub rock: bool,
    /// Height of the drift line above the water.
    pub drift: f32,
}

impl Node {
    /// Height of the ground above the water.
    pub fn above(&self) -> f64 {
        if self.kind == Kind::None { f64::INFINITY } else { self.ground - self.level }
    }
    /// The bare, washed part of the bank: nothing roots here.
    pub fn bare(&self) -> bool {
        self.kind != Kind::None && self.above() < self.top as f64
    }
}

pub fn hash(a: u32, b: u32, s: u32) -> u32 {
    let mut h = a.wrapping_mul(0x8da6_b343) ^ b.wrapping_mul(0xd816_3841) ^ s.wrapping_add(0x9e37_79b9).wrapping_mul(0xcb1a_b31f);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846c_a68b);
    h ^ (h >> 16)
}
pub fn unit(h: u32) -> f64 {
    h as f64 / 4_294_967_296.0
}
pub fn ramp(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
/// Value noise in 0..1 with lattice 2^shift finest units.
fn noise(i: u64, j: u64, shift: u32, salt: u32) -> f64 {
    let f = |x: u64| {
        let t = (x & ((1 << shift) - 1)) as f64 / (1u64 << shift) as f64;
        t * t * (3.0 - 2.0 * t)
    };
    let (a, b) = ((i >> shift) as u32, (j >> shift) as u32);
    let v = |x: u32, y: u32| unit(hash(a.wrapping_add(x), b.wrapping_add(y), salt));
    let (x, y) = (f(i), f(j));
    (v(0, 0) * (1.0 - x) + v(1, 0) * x) * (1.0 - y) + (v(0, 1) * (1.0 - x) + v(1, 1) * x) * y
}

/// Page address: window, face, page indices.
pub type PageKey = (u8, u8, u32, u32);

pub struct ShoreField {
    src: Sources,
    pages: Mutex<HashMap<PageKey, Option<Arc<Vec<Node>>>>>,
}

impl ShoreField {
    pub fn new(src: Sources) -> Self {
        ShoreField { src, pages: Default::default() }
    }

    /// Nodes of a page (row j, column i), or `None` with no water within reach.
    pub fn page(&self, key: PageKey) -> Option<Arc<Vec<Node>>> {
        if let Some(p) = self.pages.lock().unwrap().get(&key) {
            return p.clone();
        }
        let p = self.build(key).map(Arc::new);
        let mut m = self.pages.lock().unwrap();
        if m.len() > 4096 {
            m.clear();
        }
        m.insert(key, p.clone());
        p
    }

    fn lat_lon(face: u8, i: u64, j: u64) -> (f64, f64) {
        let (la, lo) = geodetic_from_normal(finest_to_normal(face, i, j));
        (la.to_degrees(), lo.to_degrees())
    }

    fn build(&self, (win, face, pi, pj): PageKey) -> Option<Vec<Node>> {
        let step = STEP[win as usize];
        let reach = REACH_M[win as usize];
        let n = PAGE + 2 * APRON;
        let (i0, j0) = (pi as u64 * PAGE as u64 * step, pj as u64 * PAGE as u64 * step);
        // Clamped at the edges of a cube face.
        let node = |o: u64, x: usize| (o + x as u64 * step).saturating_sub(APRON as u64 * step).min(u32::MAX as u64);
        let at = |x: usize, y: usize| (node(i0, x), node(j0, y));
        // Most pages lie far from water: probe before evaluating any height.
        let mid = at(n / 2, n / 2);
        let (mla, mlo) = Self::lat_lon(face, mid.0, mid.1);
        let mh = (self.src.ground)(face, mid.0, mid.1);
        let near_creek = win == 0 && self.src.creek.as_ref().is_some_and(|c| {
            let p = geodetic_to_ecef(mla.to_radians(), mlo.to_radians(), mh);
            c(p, 70.0) < 45.0
        });
        let probes = 5;
        let near_lake = (0..probes * probes).any(|k| {
            let (i, j) = at((k % probes) * (n - 1) / (probes - 1), (k / probes) * (n - 1) / (probes - 1));
            let (la, lo) = Self::lat_lon(face, i, j);
            (self.src.lake)(la, lo, (self.src.ground)(face, i, j)).is_some()
        });
        if !near_creek && !near_lake {
            return None;
        }
        struct Raw {
            p: DVec3,
            ground: f64,
            lake: Option<Lake>,
        }
        let raw: Vec<Raw> = (0..n * n)
            .map(|k| {
                let (i, j) = at(k % n, k / n);
                let nn = finest_to_normal(face, i, j);
                let (la, lo) = geodetic_from_normal(nn);
                let ground = (self.src.ground)(face, i, j);
                Raw { p: WGS84.surface_from_normal(nn), ground, lake: if near_lake { (self.src.lake)(la.to_degrees(), lo.to_degrees(), ground) } else { None } }
            })
            .collect();
        // Where the water line crosses the lattice, linear between two nodes.
        let mut line = Vec::new();
        let h = |k: usize| raw[k].lake.map(|l| raw[k].ground - l.level);
        for y in 0..n {
            for x in 0..n {
                let k = y * n + x;
                let Some(a) = h(k) else { continue };
                for (go, m) in [(x + 1 < n, k + 1), (y + 1 < n, k + n)] {
                    if let Some(b) = go.then(|| h(m)).flatten()
                        && (a < 0.0) != (b < 0.0)
                    {
                        line.push(raw[k].p.lerp(raw[m].p, a / (a - b)));
                    }
                }
            }
        }
        if line.is_empty() && !near_creek {
            return None;
        }
        let mut any = false;
        let nodes = (0..PAGE * PAGE)
            .map(|k| {
                let (x, y) = (k % PAGE + APRON, k / PAGE + APRON);
                let m = y * n + x;
                let (i, j) = at(x, y);
                let r = &raw[m];
                let far = line.iter().map(|q| q.distance_squared(r.p)).fold(reach * reach, f64::min).sqrt();
                let slope = {
                    let d = |a: usize, b: usize| (raw[a].ground - raw[b].ground) / raw[a].p.distance(raw[b].p);
                    d(m + 1, m - 1).hypot(d(m + n, m - n))
                };
                let mut o = Node { level: r.ground, ground: r.ground, sd: reach as f32, kind: Kind::None, top: 0.0, stony: 0.0, rock: false, drift: 0.0 };
                let mut high = 0.0;
                if let Some(l) = r.lake {
                    o.kind = Kind::Lake;
                    o.level = l.level;
                    high = (l.high - l.level).max(0.0);
                    o.sd = if r.ground < l.level { -far } else { far } as f32;
                }
                if near_creek && let Some(c) = &self.src.creek {
                    let nn = finest_to_normal(face, i, j);
                    let s = c(WGS84.point_from_normal(nn, r.ground), reach);
                    if s < reach as f32 && (o.kind == Kind::None || s.abs() < o.sd.abs()) && o.sd > 0.0 {
                        o.kind = Kind::Creek;
                        o.sd = s;
                        o.level = r.ground - (CREEK_BANK * s as f64).max(-0.6);
                        high = 0.12;
                    }
                }
                if o.kind == Kind::None {
                    return o;
                }
                any = true;
                let wide = noise(i, j, 14, 0x51);
                let fine = noise(i, j, 11, 0x52);
                let (la, lo) = Self::lat_lon(face, i, j);
                o.rock = o.above() < 3.0 && self.src.rock.as_ref().is_some_and(|f| f(la, lo));
                let steep = ramp(0.10, 0.34, slope + 0.30 * (wide - 0.5));
                o.stony = if o.rock || o.kind == Kind::Creek { 1.0 } else { (0.15 + 0.85 * steep).max(ramp(0.52, 0.68, wide)) } as f32;
                // Turf holds almost to the water; waves keep a stony bank bare.
                let turf = 0.03 + 0.05 * fine;
                let bare = 0.16 + 0.26 * fine + 0.14 * wide;
                o.top = (high + turf + (bare - turf) * o.stony as f64) as f32;
                o.drift = (high + 0.10 + 0.05 * wide + 0.10 * o.stony as f64) as f32;
                o
            })
            .collect();
        any.then_some(nodes)
    }

    /// Whether a root at (lat, lon) degrees on ground `h` stands below the water: no trunk may.
    pub fn drowned(&self, lat: f64, lon: f64, h: f64) -> bool {
        (self.src.lake)(lat, lon, h).is_some_and(|l| h < l.level + 0.05)
    }

    /// The field at a finest-lattice point, bilinear in window 0.
    pub fn at(&self, face: u8, i: u64, j: u64) -> Option<Node> {
        let s = STEP[0];
        let (ci, cj) = (i / s, j / s);
        let (fx, fy) = ((i % s) as f64 / s as f64, (j % s) as f64 / s as f64);
        let get = |x: u64, y: u64| {
            let (a, b) = (ci + x, cj + y);
            let p = self.page((0, face, (a / PAGE as u64) as u32, (b / PAGE as u64) as u32))?;
            let o = p[(b % PAGE as u64) as usize * PAGE + (a % PAGE as u64) as usize];
            (o.kind != Kind::None).then_some(o)
        };
        let c = [get(0, 0)?, get(1, 0)?, get(0, 1)?, get(1, 1)?];
        let w = [(1.0 - fx) * (1.0 - fy), fx * (1.0 - fy), (1.0 - fx) * fy, fx * fy];
        let mix = |f: &dyn Fn(&Node) -> f64| (0..4).map(|k| w[k] * f(&c[k])).sum::<f64>();
        let near = c[(fx > 0.5) as usize + 2 * (fy > 0.5) as usize];
        Some(Node {
            level: mix(&|n| n.level),
            ground: mix(&|n| n.ground),
            sd: mix(&|n| n.sd as f64) as f32,
            top: mix(&|n| n.top as f64) as f32,
            stony: mix(&|n| n.stony as f64) as f32,
            drift: mix(&|n| n.drift as f64) as f32,
            ..near
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use stw_planet_shape::cube::normal_to_key;
    use stw_planet_shape::ellipsoid::normal_from_geodetic;

    pub const LAT: f64 = 40.605;
    pub const LON: f64 = -111.692;
    pub const LEVEL: f64 = 2_686.0;

    /// A round lake of 60 m radius in a bowl rising 1 in 8, with 0.4 m waves in the ground.
    pub fn bowl() -> ShoreField {
        let c = WGS84.surface_from_normal(normal_from_geodetic(LAT.to_radians(), LON.to_radians()));
        ShoreField::new(Sources {
            ground: Arc::new(move |f, i, j| {
                let d = WGS84.surface_from_normal(finest_to_normal(f, i, j)) - c;
                LEVEL + (d.length() - 60.0) / 8.0 + 0.2 * (d.x * 0.31).sin() * (d.z * 0.23).cos()
            }),
            lake: Arc::new(|_, _, _| Some(Lake { level: LEVEL, high: LEVEL + 0.2 })),
            creek: None,
            rock: None,
        })
    }
    pub fn centre() -> (u8, u64, u64) {
        let (k, _) = normal_to_key(normal_from_geodetic(LAT.to_radians(), LON.to_radians()), 32);
        (k.face, k.i as u64, k.j as u64)
    }

    /// Nodes on both sides of a page border continue each other: no step in height or distance.
    #[test]
    fn continuous_over_page_borders() {
        let f = bowl();
        let (face, i, j) = centre();
        let (pi, pj) = ((i / STEP[0] / 64) as u32, (j / STEP[0] / 64) as u32);
        let mut seen = 0;
        for d in -2i32..=1 {
            for e in -2i32..=1 {
                let key = |a: i32, b: i32| (0u8, face, pi.wrapping_add_signed(a), pj.wrapping_add_signed(b));
                let (Some(p), Some(q)) = (f.page(key(d, e)), f.page(key(d + 1, e))) else { continue };
                for y in 0..PAGE {
                    let (a, b, c) = (p[y * PAGE + 62], p[y * PAGE + 63], q[y * PAGE]);
                    // The distance has slope 1, so over a border it changes by a cell at most.
                    assert!((c.sd - b.sd).abs() < 0.8, "distance {} to {}", b.sd, c.sd);
                    assert!(((c.above() - b.above()) - (b.above() - a.above())).abs() < 0.02);
                    seen += (b.sd.abs() < 8.0) as u32;
                }
            }
        }
        assert!(seen > 20, "{seen}");
    }

    /// A page built alone equals the same page built after its neighbours.
    #[test]
    fn pages_do_not_depend_on_order() {
        let (a, b) = (bowl(), bowl());
        let (face, i, j) = centre();
        let (pi, pj) = ((i / STEP[0] / 64) as u32, (j / STEP[0] / 64) as u32);
        for k in 0..4 {
            b.page((0, face, pi + k, pj));
        }
        assert_eq!(a.page((0, face, pi + 1, pj)).as_deref(), b.page((0, face, pi + 1, pj)).as_deref());
    }

    #[test]
    fn no_trunk_below_the_water() {
        let f = bowl();
        assert!(f.drowned(LAT, LON, LEVEL - 0.01) && f.drowned(LAT, LON, LEVEL - 5.0));
        assert!(!f.drowned(LAT, LON, LEVEL + 0.1));
    }

    /// Distance 0 lies on the drawn line: within 2 cm of height there, and signs agree.
    #[test]
    fn zero_is_the_water_line() {
        let f = bowl();
        let (face, i, j) = centre();
        let mut n = 0;
        for k in 0..60_000u64 {
            let (a, b) = (i - 30_000 + (k * 7919) % 60_000, j - 30_000 + (k * 104_729) % 60_000);
            let Some(s) = f.at(face, a, b) else { continue };
            let h = (f.src.ground)(face, a, b) - LEVEL;
            if s.sd.abs() < 0.05 {
                n += 1;
                assert!(h.abs() < 0.02, "{h} m at distance {}", s.sd);
            }
            if h.abs() > 0.05 {
                assert_eq!(h > 0.0, s.sd > 0.0, "{h} {}", s.sd);
            }
        }
        assert!(n > 5, "{n}");
    }
}
