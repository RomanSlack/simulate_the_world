//! Ballistic sheets thrown from steep breaks of the surveyed channel.
//! Use the local receiving plane at resolved impacts and the reach
//! slope where the terrain profile cannot resolve a ledge.

use glam::DVec3;

use crate::Rivers;

const G: f64 = 9.80665;
pub const SHEET_VERTICES: u32 = (1 + 12 * 16) * 6;

pub const FAR_VERTICES: u32 = SHEET_VERTICES + 48 * 6; // wet receiver, sheet and mist
pub const VERTICES: u32 = FAR_VERTICES + (192 + 128) * 6; // fragments and splash

// Keep the historical near fade as a lower bound. A cliff seen
// through a long lens can still span many pixels beyond 180 m.
fn visibility(distance: f64, px_angle: f64, span: f64) -> f32 {
    let end = (span / px_angle).max(180.);
    let start = (end * 0.25).max(95.);
    let t = ((distance - start) / (end - start)).clamp(0., 1.);
    (1. - t * t * (3. - 2. * t)) as f32
}

pub type Instance = [[f32; 4]; 12];

pub struct Fall {
    pub lip: DVec3,
    instance: Instance,
}

impl Fall {
    /// Cache the largest exposed stone per quarter of the jet at the toe.
    /// Centres are relative to the lip to preserve centimetre precision.
    pub fn contacts(&mut self, stones: &[(DVec3, f32)]) {
        let data = &mut self.instance;
        data[4..8].fill([0.; 4]);
        let axis = |a: [f32; 4]| glam::Vec4::from_array(a).truncate().as_dvec3();
        let down = axis(data[1]);
        let up = axis(data[2]);
        let side = up.cross(down);
        let toe = down * f64::from(data[1][3]) - up * f64::from(data[2][3]);
        let width = f64::from(data[0][3]);
        for &(center, radius) in stones {
            let offset = center - self.lip;
            let d = offset - toe;
            let across = d.dot(side);
            let r = 0.71 * radius;
            if across.abs() > width + f64::from(r)
                || (d - side * across).length_squared() > (0.65 + f64::from(r)).powi(2)
                || d.dot(up) < -f64::from(r)
            {
                continue;
            }
            let slot = 4 + ((2. + 2. * across / width) as usize).min(3);
            if r > data[slot][3] {
                data[slot] = offset.as_vec3().extend(r).to_array();
            }
        }
    }

    pub fn visible(&self, offset: DVec3, px_angle: f64, planes: &[glam::DVec4; 4]) -> Option<Instance> {
        let span = self.instance[2][3].min(2. * self.instance[0][3]);
        let distance = offset.length();
        let fade = visibility(distance, px_angle, f64::from(span));
        if fade <= 0. {
            return None;
        }
        // Beyond spray range only the ribbon and wet receiver remain.
        // Bound the entire throw, fall, lateral spread and splash margin.
        if distance >= 180. {
            let extent = self.instance[0][3] + self.instance[1][3] + self.instance[2][3];
            let radius = 2. * f64::from(extent) + 6.;
            if planes.iter().any(|p| p.dot(offset.extend(1.)) < -radius) {
                return None;
            }
        }
        let mut data = self.instance;
        data[0][..3].copy_from_slice(&offset.as_vec3().to_array());
        data[3][2] *= fade;
        Some(data)
    }
}

// Unit discharge q = u d. Estimate a critical-depth brink speed plus
// partial kinetic head retained at the preceding step. Retention and
// the brink/critical depth ratio are approximations, not surveyed.
fn flight(run: f64, drop: f64, q: f64, approach_drop: f64) -> (f64, f64, f64) {
    let brink = (G * q).cbrt() / 0.71;
    let speed = (brink * brink + 2.0 * G * approach_drop * 0.32).sqrt();
    let grade = drop / run;
    let throw = run.min(2.0 * speed * speed * grade / G);
    let time = throw / speed;
    (throw, throw * grade, time)
}

// Per segment, carry a decaying bubble concentration from the prior
// impact. Reset at breaks in chainage. A second source can enter on the
// same segment, located at the ballistic landing, not the surveyed toe.
fn propagate(segments: &[crate::SegmentGpu], sources: &mut [[f32; 4]]) {
    let mut tail = 0.;
    let mut end = 0.;
    for (s, source) in segments.iter().zip(sources) {
        let start = s.d[0];
        if start == 0. || (start - end).abs() > 0.05 {
            tail = 0.;
        }
        let length = (s.a[2] - s.a[0]).hypot(s.a[3] - s.a[1]);
        end = start + length;
        let scale = (1.6 * s.c[0] + 0.5 * s.b[2]).clamp(0.35, 6.);
        source[0] = tail;
        source[1] = 1. / scale;
        let old = tail * (-length / scale).exp();
        let new = source[3] * (-(end - source[2]).max(0.) / scale).exp();
        tail = old + (1. - old) * new;
        if tail < 0.001 {
            tail = 0.;
        }
    }
}

// At the brink, critical flow per unit width is proportional to
// head above the local sill to the 3/2 power (USBR WMM, eq. 2-38).
// Solve for one head across the section in units of the head that
// would carry q over a level rectangular sill. Run once at load.
fn shares(q: f64, bed: [f64; 8]) -> [f32; 8] {
    let head = 1.5 * (q * q / G).cbrt();
    // Limit the draw of an incised bank. A raised central pair
    // must not set the reference for its own obstruction.
    let center = 0.5 * (bed[3] + bed[4]).min(bed[2] + bed[5]);
    let sill: [f64; 8] = std::array::from_fn(|k| {
        let x = (k as f64 - 3.5) / 4.;
        0.65 * x * x + ((bed[k] - center) / head).max(-1.)
    });
    let mut lo = sill.into_iter().fold(f64::INFINITY, f64::min);
    // Four head units over the lowest lane alone carry 4^(3/2) = 8.
    let mut hi = lo + 4.;
    let mut flow = [0.; 8];
    for _ in 0..14 {
        let mid = 0.5 * (lo + hi);
        flow = sill.map(|z| {
            let h = (mid - z).max(0.);
            h * h.sqrt()
        });
        if flow.iter().sum::<f64>() < 8. {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let mean = flow.iter().sum::<f64>() / 8.;
    flow.map(|lane| (lane / mean) as f32)
}

// Solve the first crossing of a horizontal launch with the sampled
// rock or receiving water. Stop at the first ledge, even above the toe.
fn crossing(run: f64, speed: f64, surface_drop: impl Fn(f64) -> f64) -> Option<(f64, f64, f64)> {
    let gap = |x: f64| surface_drop(x) - 0.5 * G * (x / speed).powi(2);
    let mut lo = 0.;
    for step in 1..=16 {
        let mut hi = run * f64::from(step) / 16.;
        if gap(hi) <= 1e-6 {
            for _ in 0..7 {
                let mid = (lo + hi) * 0.5;
                if gap(mid) > 0. { lo = mid; } else { hi = mid; }
            }
            let time = hi / speed;
            return Some((hi, 0.5 * G * time * time, time));
        }
        lo = hi;
    }
    None
}

// Fraction of the flight before a rising bank intercepts the water.
// Only adjust the terminal quarter. A blocked upper channel belongs
// to brink selection, not to the splash at the foot of the fall.
fn bank_hit(clearance: impl Fn(f64) -> f64) -> f32 {
    if clearance(1.) >= 0. || clearance(0.75) <= 0. {
        return 1.;
    }
    let (mut lo, mut hi) = (0.75, 1.);
    for _ in 0..6 {
        let mid = (lo + hi) * 0.5;
        if clearance(mid) > 0. { lo = mid; } else { hi = mid; }
    }
    lo as f32
}

// Project the terminal velocity onto the receiver normal. A capped
// throw can start with downward speed to still reach the given height.
fn impact_speed(throw: f64, height: f64, time: f64, grade: f64) -> f64 {
    ((height - grade * throw) / time + 0.5 * G * time).max(0.) / grade.hypot(1.)
}

pub fn build(rivers: &Rivers, ground: Option<&dyn Fn(f64, f64) -> f64>) -> (Vec<Fall>, Vec<[f32; 4]>) {
    let mut sources = vec![[0.; 4]; rivers.segments.len()];
    let (anchor, east, north) = rivers.plane_frame();
    let vertical = east.cross(north);
    let mut falls = Vec::new();
    for (i, s) in rivers.segments.iter().enumerate() {
        let [x, y, u, v] = s.a.map(f64::from);
        let run = (u - x).hypot(v - y);
        let drop = (s.b[0] - s.b[1]) as f64;
        if drop < 0.8 || run <= 0.01 || drop < 0.55 * run {
            continue;
        }
        let mut lip = anchor + east * x + north * y + vertical * s.b[0] as f64;
        for _ in 0..2 {
            lip += vertical * (s.b[0] as f64 - stw_planet_shape::ecef_to_geodetic(lip).2);
        }
        let (lat, lon, _) = stw_planet_shape::ecef_to_geodetic(lip);
        let up = stw_planet_shape::normal_from_geodetic(lat, lon);
        let direction = east * (u - x) + north * (v - y);
        let down = (direction - up * direction.dot(up)).normalize();
        let q = f64::from(s.b[3] * s.c[0]);
        if q <= 0.0 {
            continue;
        }
        let approach = if i > 0 && s.d[0] > 0.0 {
            let p = &rivers.segments[i - 1];
            (p.b[0] - p.b[1]).clamp(0.0, 3.0) as f64
        } else {
            0.0
        };
        let (mut throw, mut height, mut time) = flight(run, drop, q, approach);
        let mut grade = drop / run;
        if drop >= 4. && let Some(sample) = ground {
            let terrain = |x: f64| {
                let (lat, lon, _) = stw_planet_shape::ecef_to_geodetic(lip + down * x);
                sample(lat.to_degrees(), lon.to_degrees())
            };
            let bed = terrain(0.);
            let start = bed + f64::from(s.b[3]);
            // The visible channel follows the resolved bed. A coarse
            // endpoint above it otherwise suspends the entire fan in air.
            let bottom = terrain(run);
            let pool = f64::from(s.b[1]).clamp(bottom, bottom + f64::from(s.b[3]));
            let relief = start - pool;
            // Require an actual steep headwall. Coarse channels can also
            // cross a hillside far above or below the surveyed endpoints.
            if relief > 3. && relief > 0.65 * run && (bed - f64::from(s.b[0])).abs() < 4. {
                let cliff = bed - terrain(0.25 * run) > 0.40 * relief;
                let head = (terrain(-1.) - bed).clamp(0., 3.).max(approach);
                let speed = ((G * q).cbrt().powi(2) / 0.71_f64.powi(2) + 0.64 * G * head)
                    .sqrt().min(run * (0.5 * G / relief).sqrt());
                if let Some(hit) = crossing(run, speed, |x| start - pool.max(terrain(x)))
                    && (hit.1 > height || (!cliff && hit.1 > 0.5 * height))
                {
                    (throw, height, time) = hit;
                    // Average across the landing footprint. Do not tilt
                    // a level pool just because its upstream bank is steep.
                    grade = if terrain(throw) <= pool + 0.05 {
                        0.
                    } else {
                        let r = f64::from(s.b[2]).clamp(0.35, 1.);
                        (terrain(throw - r).max(pool) - terrain(throw + r).max(pool)) / (2. * r)
                    };
                    lip += up * (start - f64::from(s.b[0]));
                }
            }
        }
        if height < 0.25 {
            continue;
        }
        let strength = ((drop / run - 0.55) * 2.0).min(1.0);
        let normal_speed = impact_speed(throw, height, time, grade);
        let energy = q * normal_speed * normal_speed;
        sources[i][2] = s.d[0] + throw as f32;
        sources[i][3] = (strength * energy / (energy + 0.12)) as f32;
        let lanes = if let Some(sample) = ground {
            let side = up.cross(down);
            shares(q, std::array::from_fn(|k| {
                let offset = (k as f64 - 3.5) * f64::from(s.b[2]) / 4.;
                let (lat, lon, _) = stw_planet_shape::ecef_to_geodetic(lip + side * offset);
                sample(lat.to_degrees(), lon.to_degrees())
            }))
        } else {
            [1.; 8]
        };
        let mut bank = [1.; 4];
        if height >= 4. && let Some(sample) = ground {
            let side = up.cross(down);
            let start = stw_planet_shape::ecef_to_geodetic(lip).2;
            for (hit, lane) in bank.iter_mut().zip([-1., -0.5, 0.5, 1.]) {
                *hit = bank_hit(|f| {
                    let y = lane * f64::from(s.b[2]) * (0.91 + 0.14 * f);
                    let pos = lip + down * (throw * f) + side * y;
                    let (lat, lon, _) = stw_planet_shape::ecef_to_geodetic(pos);
                    let drop = f * (height - 0.5 * G * time * time * (1. - f));
                    start - drop - sample(lat.to_degrees(), lon.to_degrees())
                });
            }
        }
        falls.push(Fall {
            lip,
            instance: [
                [0.0, 0.0, 0.0, s.b[2]],
                down.as_vec3().extend(throw as f32).to_array(),
                up.as_vec3().extend(height as f32).to_array(),
                [time as f32, q as f32, strength as f32, (i & 65535) as f32],
                [0.; 4], [0.; 4], [0.; 4], [0.; 4],
                [lanes[0], lanes[1], lanes[2], lanes[3]],
                [lanes[4], lanes[5], lanes[6], lanes[7]],
                (down - up * grade).normalize().as_vec3().extend(normal_speed as f32).to_array(),
                bank,
            ],
        });
    }
    propagate(&rivers.segments, &mut sources);
    (falls, sources)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bank_advances_splash_only_for_a_terminal_intersection() {
        assert_eq!(bank_hit(|f| 1. - f * f), 1.);
        assert_eq!(bank_hit(|_| -1.), 1.);
        let hit = bank_hit(|f| 0.81 - f * f);
        assert!((0.896..=0.9).contains(&hit));
    }

    #[test]
    fn receiver_speed_matches_pool_ramp_and_grazing_contact() {
        let h = 2. * G;
        assert!((impact_speed(8., h, 2., 0.) - 2. * G).abs() < 1e-6);
        let ramp = G * 8. / h.hypot(8.);
        assert!((impact_speed(8., h, 2., h / 8.) - ramp).abs() < 1e-6);
        assert_eq!(impact_speed(8., h, 2., 6.), 0.);
    }

    #[test]
    fn cliff_survives_zoom_and_fades_by_projected_span() {
        assert_eq!(visibility(180., 0.001, 6.), 1.);
        assert_eq!(visibility(800., 0.0002, 6.), 1.);
        assert_eq!(visibility(6000., 0.001, 6.), 0.);
        assert_eq!(visibility(180., 0.002, 0.25), 0.);
        assert!((0.0..1.).contains(&visibility(3000., 0.001, 6.)));
    }

    #[test]
    fn central_outcrop_splits_shallow_flow_and_submerges_at_high_water() {
        let bed = [0., 0., 0., 0.6, 0.6, 0., 0., 0.];
        let low = shares(0.2, bed);
        let high = shares(1., bed);
        assert_eq!(low[3], 0.);
        assert!(low[2] > high[2]);
        assert!(high[3] > shares(0.5, bed)[3]);
        for q in [low, high, shares(0.2, [0.; 8])] {
            assert!(q.iter().eq(q.iter().rev()));
            assert!((q.iter().sum::<f32>() - 8.).abs() < 1e-5);
        }
        let slope = std::array::from_fn(|k| k as f64 * 0.01);
        let tilted = shares(0.2, slope);
        assert!(tilted[3] > tilted[4] && tilted[4] > 1.);
        assert!((tilted.iter().sum::<f32>() - 8.).abs() < 1e-5);
    }

    #[test]
    fn raised_brink_redirects_discharge_without_losing_it() {
        let bed = [0., 0.4, 0., 0., 0., 0., 0., 0.];
        for discharge in [0.05, 0.25, 1.] {
            let q = shares(discharge, bed);
            assert!(q[1] < q[6]);
            assert!((q.iter().sum::<f32>() - 8.).abs() < 1e-5);
        }
        assert!(shares(1., bed)[1] > shares(0.05, bed)[1]);
    }

    #[test]
    fn cliff_lands_on_the_first_ledge_or_pool() {
        for level in [8., 22.] {
            let (x, h, t) = crossing(12., 4., |x| (6. * x).min(level)).unwrap();
            assert!((h - level).abs() < 0.05);
            assert!((x - 4. * t).abs() < 1e-6);
        }
    }

    #[test]
    fn entrained_air_decays_downstream_and_resets_between_chains() {
        use bytemuck::Zeroable;
        let mut segments = [crate::SegmentGpu::zeroed(); 4];
        for (s, start) in segments.iter_mut().zip([0., 1., 2., 0.]) {
            s.d[0] = start;
            s.a[2] = 1.;
            s.c[0] = 1.;
        }
        let mut sources = [[0.; 4]; 4];
        sources[0] = [0., 0., 1., 0.8];
        propagate(&segments, &mut sources);
        assert_eq!(sources[1][0], 0.8);
        assert!((0.1..0.8).contains(&sources[2][0]));
        assert_eq!(sources[3][0], 0.);
    }

    #[test]
    fn rock_contacts_follow_the_toe_and_reset() {
        let mut f = Fall { lip: DVec3::X * 6_378_137., instance: [[0.; 4]; 12] };
        f.instance[0][3] = 1.;
        f.instance[1] = [0., 1., 0., 3.];
        f.instance[2] = [1., 0., 0., 5.];
        let toe = f.lip + DVec3::new(-5., 3., 0.);
        f.contacts(&[(toe, 0.4), (toe, 0.2), (toe - DVec3::X, 0.6), (toe + DVec3::Z * 4., 1.)]);
        assert_eq!(f.instance[6], [-5., 3., 0., 0.71 * 0.4]);
        assert_eq!(f.instance[7], [0.; 4]);
        f.contacts(&[]);
        assert_eq!(f.instance[6], [0.; 4]);
    }

    #[test]
    fn jet_intersects_slope_with_nonnegative_initial_descent() {
        for (run, drop, q, approach) in [
            (5.0, 7.45, 0.21, 2.4),
            (3.2, 2.38, 0.21, 0.0),
            (1.9, 8.0, 0.43, 1.8),
        ] {
            let (throw, height, time) = flight(run, drop, q, approach);
            assert!(throw > 0.0 && throw <= run);
            assert!((height / throw - drop / run).abs() < 1e-6);
            assert!(height + 1e-6 >= 0.5 * G * time * time);
        }
    }
}
