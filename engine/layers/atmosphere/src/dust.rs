//! Mineral dust over the Salt Lake valley (ADR 0302): what a cold front with a strong south
//! wind lifts from the Sevier, Tule and Great Salt Lake desert playas. Zero on ordinary days.
//! Every number comes from docs/research/air/air-dust.md; the optics are in `dust_table`.

pub use crate::dust_table::{ANGSTROM, PHASE, SSA};
use crate::params::ExtraAerosol;

/// A cold front as the weather sees it. `id` is the integer address of the event (its day
/// number); it decides whether the playas had loose dust to give.
#[derive(Clone, Copy, Debug)]
pub struct Front {
    pub id: u32,
    /// 1 to 12.
    pub month: u32,
    /// Strongest wind from the south at 10 m ahead of the front, m/s.
    pub south_wind_m_s: f32,
    /// Hours since the wind turned to the northwest; negative before.
    pub hours: f32,
    /// Ground wetness, 0 to 1, and snow depth in the source region.
    pub wetness: f32,
    pub snow_depth_m: f32,
}

/// Dust in the air: extinction at 550 nm at the valley floor (1/km), well mixed up to `top_m`
/// above it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Dust {
    pub extinction_km: f32,
    pub top_m: f32,
}

impl Dust {
    pub const NONE: Self = Self { extinction_km: 0., top_m: 0. };

    /// Column optical depth at 550 nm.
    pub fn aod550(self) -> f32 {
        self.extinction_km * self.top_m * 1e-3
    }

    /// The aerosol slot of `AtmosphereParams` (`extra`); `None` without dust. In steps of 1/512
    /// of optical depth, so that a steady wind does not rebuild the sky tables every frame.
    pub fn aerosol(self) -> Option<ExtraAerosol> {
        (self.extinction_km > 0.).then(|| ExtraAerosol { aod550: (self.aod550() * 512.).ceil() / 512., angstrom: ANGSTROM, ssa: SSA, phase: &PHASE, base_m: 0., top_m: self.top_m })
    }

    /// Distance at which a black object keeps 5% contrast (the airport's definition), km.
    pub fn visibility_km(self) -> f32 {
        3. / self.extinction_km
    }

    /// Dust for a visibility in km, with the usual depth of the layer.
    pub fn from_visibility(km: f32) -> Self {
        Self { extinction_km: 3. / km, top_m: TOP_M }
    }
}

/// Median mixed-layer depth of the 17 h sounding on 103 dust days (tools/dust/mixed_depth.py;
/// quartiles 1,200 and 3,700 m).
pub const TOP_M: f32 = 2_600.;
/// Hours after the wind shift by which the cold air has replaced the dusty air.
pub const CLEAR_H: f32 = 8.;

/// Share of days with dust (visibility at or below 10 km) by strongest south wind, at the
/// centres of 2 m/s bins from 9 m/s: Salt Lake City airport 1997 to 2025, March to August and
/// September to February (tools/dust/airport_dust.py). Noisy top bins are held monotone.
const CHANCE: [[f32; 6]; 2] = [[0.009, 0.023, 0.086, 0.286, 0.29, 0.70], [0.007, 0.030, 0.059, 0.067, 0.20, 0.20]];
/// Worst visibility (km) of a dust day at the quantiles 0, 0.05, 0.25, 0.5, 0.75 and 1.
const WORST_KM: [(f32, f32); 6] = [(0., 0.8), (0.05, 1.6), (0.25, 3.2), (0.5, 6.4), (0.75, 8.), (1., 10.)];
/// Dust too thin for the airport to report: it fades out over this much more of the draw.
const FAINT: f32 = 1.5;

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// Chance that dry playas give reportable dust for this strongest south wind.
pub fn chance(south_wind_m_s: f32, month: u32) -> f32 {
    let row = &CHANCE[usize::from(!(3..=8).contains(&month))];
    let x = (south_wind_m_s - 9.) / 2.;
    if x < 0. {
        return row[0] * (1. + x).max(0.);
    }
    let i = (x as usize).min(4);
    let f = (x - i as f32).min(1.);
    row[i] + (row[i + 1] - row[i]) * f
}

fn hash(mut n: u32) -> u32 {
    n = (n ^ 0x0302_d057).wrapping_mul(0x9e37_79b9);
    n ^= n >> 16;
    n = n.wrapping_mul(0x7feb_352d);
    n ^= n >> 15;
    n = n.wrapping_mul(0x846c_a68b);
    n ^ (n >> 16)
}

/// Strength through the event, 1 at the wind shift. The rise before it is the haze AERONET sees
/// upwind on dry south winds; the fall is the airport's mean around 74 fronts
/// (tools/dust/front_composite.py).
fn course(hours: f32) -> f32 {
    let before = 0.35 * smooth(-8., -3., hours) + 0.65 * smooth(-1., 0., hours);
    let after = (-(hours - 1.).max(0.) / 2.).exp() * (1. - smooth(CLEAR_H - 3., CLEAR_H, hours));
    before * after
}

/// The dust of a front at one instant, for a weather state that has one.
pub fn at(f: &Front) -> Dust {
    let supply = (1. - 4. * f.wetness).clamp(0., 1.).powi(2);
    let chance = chance(f.south_wind_m_s, f.month);
    if chance <= 0. || supply <= 0. || f.snow_depth_m > 0. {
        return Dust::NONE;
    }
    // Where this event falls among the dust days of its wind class: 0 the worst, 1 the faintest
    // the airport reports, beyond FAINT none.
    let rank = (hash(f.id) >> 8) as f32 / 16_777_216. / chance;
    if rank >= FAINT {
        return Dust::NONE;
    }
    let i = WORST_KM[1..5].iter().take_while(|q| rank > q.0).count();
    let ((q0, v0), (q1, v1)) = (WORST_KM[i], WORST_KM[i + 1]);
    let worst_km = v0 + (v1 - v0) * ((rank - q0) / (q1 - q0)).min(1.);
    let faint = 1. - ((rank - 1.) / (FAINT - 1.)).max(0.);
    let extinction_km = 3. / worst_km * faint * supply * course(f.hours);
    if extinction_km <= 0. { Dust::NONE } else { Dust { extinction_km, top_m: TOP_M } }
}

/// Dust over the eye for what the app knows: clock, place, height above the ground and wind
/// (blowing towards east and north, m/s). `spec` is the `STW_DUST` value: a visibility in km
/// forces the dust of that visibility, `off` forbids it, anything else or nothing leaves it to
/// the wind. A steady wind has no front, so this is the haze ahead of one (two hours before);
/// a weather lane that knows its front calls [`at`]. Linear between local noons, so midnight
/// makes no step.
pub fn here(spec: Option<&str>, unix_s: f64, [lat_deg, lon_deg, height_m]: [f64; 3], wind: [f32; 2], wetness: f32, snow_depth_m: f32) -> Option<ExtraAerosol> {
    let reach = place(lat_deg, lon_deg, height_m);
    let dust = match spec {
        Some("off") => Dust::NONE,
        Some(km) if km.parse::<f32>().is_ok_and(|v| v > 0.) => Dust::from_visibility(km.parse().unwrap_or(10.)),
        _ => {
            let x = unix_s / 86_400. - 19.47 / 24.; // noon at 112 W
            let day = |d: f64| {
                let month = (d.rem_euclid(365.2425) / 30.44) as u32 % 12 + 1;
                at(&Front { id: d as i64 as u32, month, south_wind_m_s: wind[1], hours: -2., wetness, snow_depth_m }).extinction_km
            };
            let f = (x - x.floor()) as f32;
            Dust { extinction_km: day(x.floor()) * (1. - f) + day(x.floor() + 1.) * f, top_m: TOP_M }
        }
    };
    Dust { extinction_km: dust.extinction_km * reach, ..dust }.aerosol()
}

/// Dust belongs to the eastern Great Basin and to views from the air, not from orbit: full
/// within 250 km of the lake and below 20 km, gone at 600 km and 200 km (as `smoke::at`).
fn place(lat_deg: f64, lon_deg: f64, height_m: f64) -> f32 {
    let north = (lat_deg - 40.2) * 111.2;
    let east = (lon_deg + 112.5 + 180.).rem_euclid(360.) - 180.;
    let km = north.hypot(east * 111.2 * lat_deg.to_radians().cos());
    (1. - smooth(250., 600., km as f32)) * (1. - smooth(2e4, 2e5, height_m as f32))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRONT: Front = Front { id: 0, month: 4, south_wind_m_s: 16., hours: 0.5, wetness: 0., snow_depth_m: 0. };
    /// Airport days per 2 m/s bin of strongest south wind from 8 m/s, and dust days among them,
    /// 1997 to 2025: March to August, September to February.
    const DAYS: [[(u32, u32); 6]; 2] =
        [[(661, 6), (428, 10), (163, 14), (49, 14), (14, 4), (10, 7)], [(438, 3), (270, 8), (135, 8), (45, 3), (5, 1), (4, 0)]];

    fn reported(f: &Front) -> bool {
        let d = at(f);
        d.extinction_km > 0. && d.visibility_km() <= 10.001
    }

    #[test]
    fn the_app_sees_dust_only_in_a_strong_south_wind() {
        let (t, lat, lon) = (1.776e9, 40.7, -111.86); // April 2026
        let auto = |day: i32, wind, height| here(None, t + f64::from(day) * 8_640., [lat, lon, height], wind, 0., 0.);
        for i in 0..5_000 {
            assert!(auto(i, [3.2, -2.6], 2.).is_none()); // the engine's own breeze
            assert!(auto(i, [18., 0.], 2.).is_none());
        }
        let days = (0..5_000).filter(|&i| auto(i, [2., 16.], 2.).is_some()).count();
        assert!((1_000..4_500).contains(&days), "{days}");
        for i in 1..5_000 {
            let e = |i: i32| auto(i, [2., 16.], 2.).map_or(0., |a| a.aod550);
            assert!((e(i) - e(i - 1)).abs() < 0.35, "step in a tenth of a day");
        }
        let forced = here(Some("8"), t, [lat, lon, 2.], [0., 0.], 1., 1.).unwrap();
        assert!((forced.aod550 - 0.975).abs() < 0.004);
        assert!(here(Some("off"), t, [lat, lon, 2.], [0., 20.], 0., 0.).is_none());
        // Not from orbit, not over the sea.
        assert!(here(Some("8"), t, [lat, lon, 4e5], [0., 0.], 0., 0.).is_none());
        assert!(here(Some("8"), t, [40., -125., 2.], [0., 0.], 0., 0.).is_none());
    }

    #[test]
    fn ordinary_days_have_no_dust() {
        for id in 0..20_000 {
            // The engine's afternoon breeze blows from the north; ordinary south winds stay below 7 m/s.
            for south in [-2.6, 0., 4., 7.] {
                assert_eq!(at(&Front { id, south_wind_m_s: south, ..FRONT }), Dust::NONE);
            }
        }
        for id in 0..2_000 {
            assert_eq!(at(&Front { id, wetness: 0.25, ..FRONT }), Dust::NONE);
            assert_eq!(at(&Front { id, snow_depth_m: 0.02, ..FRONT }), Dust::NONE);
            assert_eq!(at(&Front { id, hours: -8., ..FRONT }), Dust::NONE);
            assert_eq!(at(&Front { id, hours: CLEAR_H, ..FRONT }), Dust::NONE);
        }
    }

    #[test]
    fn dust_days_are_as_frequent_as_at_the_airport() {
        let n = 40_000;
        let (mut model, mut measured) = (0., 0.);
        for (season, month) in [(0, 4), (1, 10)] {
            for (bin, &(days, dust)) in DAYS[season].iter().enumerate() {
                let south_wind_m_s = 9. + 2. * bin as f32;
                let share = (0..n).filter(|&id| reported(&Front { id, month, south_wind_m_s, ..FRONT })).count() as f32 / n as f32;
                // Within two standard errors of the counted share.
                let p = dust as f32 / days as f32;
                let error = (p.max(1. / days as f32) * (1. - p) / days as f32).sqrt();
                assert!((share - p).abs() < 2. * error + 0.002, "bin {bin} month {month}: {share} against {p}");
                model += share * days as f32 / 29.;
                measured += dust as f32 / 29.;
            }
        }
        // 2.7 days a year with a south wind before them, of 3.7 in all.
        assert!((model - measured).abs() < 0.3, "{model} against {measured} days a year");
    }

    #[test]
    fn worst_visibility_matches_the_reports() {
        let mut v: Vec<f32> = (0..200_000).map(|id| at(&Front { id, ..FRONT })).filter(|d| d.extinction_km >= 0.3).map(Dust::visibility_km).collect();
        v.sort_by(f32::total_cmp);
        for (q, km) in [(0.05, 1.6), (0.25, 3.2), (0.5, 6.4), (0.75, 8.)] {
            let got = v[(q * v.len() as f32) as usize];
            assert!((got / km - 1.).abs() < 0.05, "{q}: {got} km against {km}");
        }
    }

    #[test]
    fn dust_comes_with_the_front_and_leaves_without_a_step() {
        let id = (0..).find(|&id| at(&Front { id, ..FRONT }).extinction_km > 0.4).unwrap();
        let e = |hours| at(&Front { id, hours, ..FRONT }).extinction_km;
        let mut last = 0.;
        for i in -900..=900 {
            let x = e(i as f32 * 0.01);
            assert!((x - last).abs() < 0.03 * e(0.5), "step at {} h", i as f32 * 0.01);
            assert!(x <= e(0.5));
            last = x;
        }
        assert!(e(-2.) > 0.3 * e(0.5) && e(-2.) < 0.4 * e(0.5));
        assert!(e(5.) < 0.2 * e(0.5));
    }

    #[test]
    fn a_growing_wind_never_switches_dust_on_at_once() {
        for id in 0..500 {
            let e = |i: i32| at(&Front { id, south_wind_m_s: 7. + i as f32 * 0.002, ..FRONT }).extinction_km;
            for i in 1..6_000 {
                assert!((e(i) - e(i - 1)).abs() < 0.06, "id {id} at {} m/s", 7. + i as f32 * 0.002);
            }
        }
    }

    #[test]
    fn optics_are_those_of_pale_coarse_dust() {
        let n = 40_000;
        let (mut norm, mut g) = ([0f64; SSA.len()], [0f64; SSA.len()]);
        for i in 0..n {
            let th = std::f64::consts::PI * (i as f64 + 0.5) / n as f64;
            let w = std::f64::consts::TAU * th.sin() * std::f64::consts::PI / n as f64;
            let p = PHASE.eval(th.cos());
            for c in 0..SSA.len() {
                norm[c] += w * p[c];
                g[c] += w * p[c] * th.cos();
            }
        }
        for c in 0..SSA.len() {
            assert!((norm[c] - 1.).abs() < 0.005, "{norm:?}");
            assert!((0.70..0.77).contains(&g[c]), "{g:?}");
            // Measured column albedo of the ONAQ dust days: 0.93 at 440 nm, 0.99 at 675 nm.
            assert!((0.92..=0.99).contains(&SSA[c]));
        }
        // Blue is absorbed most, extinction is grey: dust is tan in front of dark hills.
        assert!(SSA[0] > SSA[1] && SSA[1] > SSA[2] && ANGSTROM.abs() < 0.2);
    }
}
