//! What floats within some metres of the eye and lights up against a low sun (ADR 0302):
//! cottonwood seed fluff in June. A mote is one point of a lattice carried by the air, so its
//! place depends on an integer address and the world clock alone. `apps/stw/shaders/motes.slang`
//! draws the same lattice. Grass pollen is here to show, by number, why it is not drawn.
use glam::{DVec3, IVec3};
use std::f64::consts::{PI, TAU};

/// A kind of mote: the area it blocks (m^2), how strongly it scatters forward
/// (Henyey-Greenstein asymmetry), its single-scattering albedo and its fall in still air (m/s).
/// ESTIMATES, not measurements: see docs/research/air/air-dust.md.
#[derive(Clone, Copy, Debug)]
pub struct Kind {
    pub area_m2: f64,
    pub asymmetry: f64,
    pub albedo: f64,
    pub fall_m_s: f64,
}

/// A seed's tuft of clear hairs: 8 mm across, a tenth of it covered.
pub const FLUFF: Kind = Kind { area_m2: 5e-6, asymmetry: 0.75, albedo: 0.98, fall_m_s: 0.2 };
/// A 35 micrometre grass pollen grain; the fall is Stokes' law for the density of water.
pub const GRASS_POLLEN: Kind = Kind { area_m2: 9.6e-10, asymmetry: 0.8, albedo: 0.95, fall_m_s: 0.037 };

/// Edge of a lattice cell (m), cells per side around the eye, and where motes have faded out (m).
pub const CELL_M: f64 = 4.;
pub const SIDE: i32 = 16;
pub const REACH_M: f64 = 28.;

impl Kind {
    /// Light scattered per unit irradiance (m^2/sr) at the angle whose cosine is `mu`; 1 is
    /// straight on from the sun to the eye.
    pub fn scatter(self, mu: f64) -> f64 {
        let g = self.asymmetry;
        let k = 1. + g * g - 2. * g * mu;
        self.area_m2 * self.albedo * (1. - g * g) / (4. * PI * k * k.sqrt())
    }

    /// Distance (m) at which a mote still adds `contrast` to one pixel, for sun irradiance and
    /// background luminance in the same photometric units.
    pub fn visible_m(self, mu: f64, sun: f64, background: f64, pixel_sr: f64, contrast: f64) -> f64 {
        (sun * self.scatter(mu) / (pixel_sr * background * contrast)).sqrt()
    }
}

/// Tufts per m^3 of air close to a seeding cottonwood in the middle of the season (estimate).
pub const PEAK_PER_M3: f64 = 0.015;

/// Tufts per m^3 on a day of the year (1 to 366). `trees` is 1 beside seeding cottonwoods and 0
/// away from them; wet fluff does not fly.
pub fn fluff_per_m3(day: f64, trees: f64, wetness: f64) -> f64 {
    let smooth = |a: f64, b: f64| {
        let t = ((day - a) / (b - a)).clamp(0., 1.);
        t * t * (3. - 2. * t)
    };
    // From the last days of May, full in the middle of June, over by the middle of July.
    PEAK_PER_M3 * smooth(148., 163.) * (1. - smooth(172., 195.)) * trees.clamp(0., 1.) * (1. - 4. * wetness).clamp(0., 1.)
}

pub fn hash(mut n: u32) -> u32 {
    n ^= n >> 16;
    n = n.wrapping_mul(0x7feb_352d);
    n ^= n >> 15;
    n = n.wrapping_mul(0x846c_a68b);
    n ^ (n >> 16)
}

/// Integer key of a lattice cell. Addresses wrap at 32 bits.
pub fn key(c: IVec3) -> u32 {
    hash(hash(hash(c.x as u32 ^ 0x0302_f1ff).wrapping_add(c.y as u32)).wrapping_add(c.z as u32))
}

/// A cell holds a mote when its key is below this.
pub fn threshold(per_m3: f64) -> u32 {
    (per_m3 * CELL_M.powi(3)).clamp(0., 1.).mul_add(u32::MAX as f64, 0.) as u32
}

/// The lattice seen from `eye` (ECEF, m): address of its first cell and that cell's corner
/// relative to the eye. `carried` is how far the air, and the fall through it, has moved the
/// lattice since the clock's zero, along fixed Earth axes.
pub fn lattice(eye: DVec3, carried: DVec3) -> (IVec3, DVec3) {
    let p = (eye - carried) / CELL_M;
    let first = p.floor() - DVec3::splat(f64::from(SIDE / 2));
    let wrap = |v: f64| v.rem_euclid(4_294_967_296.) as u32 as i32;
    (IVec3::new(wrap(first.x), wrap(first.y), wrap(first.z)), (first - p) * CELL_M)
}

/// Axes that carry the lattice: east, north and up at the Wasatch Front. They must not follow
/// the eye, or every step would turn a billion metres of travel into another pattern.
pub fn axes() -> [DVec3; 3] {
    let (lat, lon) = (40.7f64.to_radians(), -111.8f64.to_radians());
    let east = DVec3::new(-lon.sin(), lon.cos(), 0.);
    let up = DVec3::new(lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin());
    [east, up.cross(east), up]
}

fn unit(k: u32, n: u32) -> f64 {
    f64::from(hash(k.wrapping_add(n)) >> 8) / 16_777_216.
}

/// Place of the mote of a cell relative to the eye at `time_s`, if it has one.
pub fn mote(first: IVec3, corner: DVec3, i: IVec3, limit: u32, time_s: f64) -> Option<DVec3> {
    let k = key(IVec3::new(first.x.wrapping_add(i.x), first.y.wrapping_add(i.y), first.z.wrapping_add(i.z)));
    if k >= limit {
        return None;
    }
    let at = corner + (i.as_dvec3() + DVec3::new(unit(k, 1), unit(k, 2), unit(k, 3))) * CELL_M;
    Some(at + wander(k, time_s))
}

/// Slow swinging about the mean drift, within 0.3 m; whole turns in the 4,096 s clock.
fn wander(k: u32, time_s: f64) -> DVec3 {
    let t = TAU * time_s.rem_euclid(4096.) / 4096.;
    let turn = |n: u32| 200. + f64::from(hash(k.wrapping_add(n)) >> 24);
    let phase = |n: u32| TAU * unit(k, n);
    0.3 * DVec3::new((turn(4) * t + phase(7)).sin(), (turn(5) * t + phase(8)).sin(), (turn(6) * t + phase(9)).sin())
}

#[cfg(test)]
mod tests {
    use super::*;

    const EYE: DVec3 = DVec3::new(-1_798_000.3, -4_495_000.7, 4_138_000.1);
    // A 1080-line picture 50 degrees high; the sun an hour before sunset; shaded trees behind.
    const PIXEL_SR: f64 = 6.5e-7;
    const SUN: f64 = 30_000.;
    const SHADE: f64 = 300.;

    #[test]
    fn fluff_lights_up_only_against_the_sun_and_pollen_never() {
        let near_sun = 25f64.to_radians().cos();
        let reach = |k: Kind, mu, background| k.visible_m(mu, SUN, background, PIXEL_SR, 0.05);
        assert!(reach(FLUFF, near_sun, SHADE) > REACH_M);
        // With the sun behind the eye the same tuft fades six times closer.
        assert!(reach(FLUFF, -near_sun, SHADE) < reach(FLUFF, near_sun, SHADE) / 5.);
        // Before a bright sky even backlit fluff is gone within the drawn range.
        assert!(reach(FLUFF, near_sun, 8_000.) < REACH_M);
        // A pollen grain needs the darkest background and a place closer than an arm's length.
        let pollen = reach(GRASS_POLLEN, near_sun, SHADE);
        println!("fluff {:.0} m, front lit {:.1} m, pollen {pollen:.2} m", reach(FLUFF, near_sun, SHADE), reach(FLUFF, -near_sun, SHADE));
        assert!(pollen < 1.);
        // And 200 grains per m^3 dim 10 m of air by less than a millionth of a visible step.
        let area_m2 = std::hint::black_box(GRASS_POLLEN).area_m2;
        assert!(200. * 2. * area_m2 * 10. < 1e-5);
    }

    #[test]
    fn june_has_fluff_and_the_other_months_none() {
        assert_eq!(fluff_per_m3(167., 1., 0.), PEAK_PER_M3);
        for day in [1., 100., 140., 200., 250., 350.] {
            assert_eq!(fluff_per_m3(day, 1., 0.), 0.);
        }
        assert_eq!(fluff_per_m3(167., 0., 0.), 0.);
        assert_eq!(fluff_per_m3(167., 1., 0.3), 0.);
    }

    #[test]
    fn count_matches_the_concentration() {
        let (first, corner) = lattice(EYE, DVec3::ZERO);
        let limit = threshold(PEAK_PER_M3);
        let n = (0..64i32.pow(3)).filter(|n| mote(first, corner, IVec3::new(n % 64, n / 64 % 64, n / 4096), limit, 0.).is_some()).count();
        let want = PEAK_PER_M3 * (64. * CELL_M).powi(3);
        assert!((n as f64 / want - 1.).abs() < 0.01, "{n} against {want}");
        assert_eq!(threshold(0.), 0);
    }

    #[test]
    fn a_mote_keeps_its_place_when_the_eye_moves_and_drifts_with_the_air() {
        let [east, _, up] = axes();
        // The clock of 2026: billions of metres of travel.
        let time = 1.78e9;
        let carried = |t: f64| east * 4. * t - up * FLUFF.fall_m_s * t;
        let all = |eye: DVec3, t: f64| {
            let (first, corner) = lattice(eye, carried(t));
            let mut v = Vec::new();
            for n in 0..SIDE.pow(3) {
                let i = IVec3::new(n % SIDE, n / SIDE % SIDE, n / SIDE / SIDE);
                if let Some(p) = mote(first, corner, i, threshold(PEAK_PER_M3), t) {
                    v.push(p + eye - EYE);
                }
            }
            v
        };
        let nearest = |v: &[DVec3], p: DVec3| v.iter().map(|q| q.distance(p)).fold(f64::MAX, f64::min);
        let (a, b, c) = (all(EYE, time), all(EYE + DVec3::new(9.3, -5.1, 2.2), time), all(EYE, time + 0.1));
        for p in a.iter().filter(|p| p.length() < 15.) {
            assert!(nearest(&b, *p) < 1e-4, "moved with the eye");
            // 0.4 m of wind and at most 0.04 m of swinging in a tenth of a second.
            assert!(nearest(&c, *p + east * 0.4 - up * 0.02) < 0.045, "did not drift with the air");
        }
        // The drawn range lies inside the lattice wherever the eye is in its cell.
        assert!(f64::from(SIDE / 2 - 1) * CELL_M >= REACH_M);
    }
}
