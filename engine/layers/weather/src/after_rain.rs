//! The hours after rain (ADR 0307): one wetness and one aerosol state for every
//! layer, a pure function of the showers so far, the place and the clock.
//! Measurements and sources: docs/research/air/air-wet.md.

/// One fall of rain. Showers are given in order and do not overlap.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shower {
    pub start_s: f64,
    pub end_s: f64,
    pub mm_h: f64,
}

/// Rain older than this has dried everywhere.
const MEMORY_S: f64 = 10. * 86_400.;
const STEP_S: f64 = 900.;
const HOUR_S: f64 = 3600.;

/// Washout of fine aerosol, 1/h, for `mm_h` of rain: hourly PM2.5 at the ground
/// across the United States over ten years (Neupane et al., table 1).
fn washout_per_h(mm_h: f64) -> f64 {
    0.0404 * mm_h.max(0.).powf(0.5951)
}
/// Hours for the haze to come back by 1/e. PM2.5 rose 0.46 of a 30 ug/m3 gap per
/// hour in the first day after 6,882 rains (Atmosphere 2021, 12, 759).
const REFILL_H: f64 = 65.;

/// Evaporation from a wet surface turned away from the sun, mm/h, at night and at
/// midday: the wet subalpine forest US-NR1, Colorado (EGUsphere 2025-1755).
const SHADE_MM_H: [f64; 2] = [0.02, 0.08];
/// Evaporation in mm/h per W/m2 of beam on the surface: Priestley and Taylor's
/// 1.26 times the energy share of evaporation at 15 C and 860 hPa (0.65), 0.8 of
/// the beam absorbed, 2.45 MJ/kg.
const BEAM_MM_H: f64 = 1.26 * 0.65 * 0.8 * HOUR_S / 2.45e6;

/// Level evaporation (mm) that carries off 63% of the damp the rain left in the
/// air. Fitted to 166 rains at Salt Lake City airport, 2013 to 2025.
const AIR_MM: f64 = 3.;
/// Temperature minus dew point when rain ends, C: the middle of the same record
/// (4.4 by day, 3.3 in the evening, 2.2 at night).
const RAIN_SPREAD_C: f64 = 3.3;
/// Hours for low cloud to clear by 1/e. Same record: cloud below 600 m at the end
/// of 21% of the rains, and after 1, 2 and 4 hours at 16, 9 and 3%.
const LOW_CLOUD_H: f64 = 2.2;

/// What holds the water.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Surface {
    Leaf,
    Rock,
    Bark,
    Soil,
}

impl Surface {
    /// Most water it holds, mm. Soil: water a sandy to loamy top layer gives off
    /// freely (FAO 56: 2 to 10 mm). Bark: a wet US-NR1 canopy takes 14 h to dry.
    /// Leaf and rock are estimates.
    pub fn store_mm(self) -> f64 {
        match self {
            Self::Leaf => 0.15,
            Self::Rock => 0.3,
            Self::Bark => 0.7,
            Self::Soil => 5.,
        }
    }
}

/// The one state all layers read. The default is a dry, usual day.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AfterRain {
    /// Column of aerosol over its usual amount, 1 on a usual day.
    pub aerosol: f64,
    /// Damp the rain left in the air near the ground, 0 (usual) to 1 (as at rain's end).
    pub damp_air: f64,
    /// Low cloud torn along the slopes, 0 to 1, where a rain leaves any.
    pub low_cloud: f64,
    /// Rain of the last shower, mm.
    pub rain_mm: f64,
    /// Water the shower before it left on level ground, and the drying between the
    /// two as below. Older showers count only through this water.
    pub earlier_mm: f64,
    pub earlier_shade_mm: f64,
    pub earlier_sun_mm: [f64; 3],
    /// Drying since then: mm on a surface facing away from the sun, and ECEF
    /// vector of the sun's share. A face `n` has lost `shade + max(0, n . sun)`.
    pub shade_mm: f64,
    pub sun_mm: [f64; 3],
    /// Outward normal of the place, ECEF.
    pub up: [f64; 3],
}

impl Default for AfterRain {
    fn default() -> Self {
        Self {
            aerosol: 1.,
            damp_air: 0.,
            low_cloud: 0.,
            rain_mm: 0.,
            earlier_mm: 0.,
            earlier_shade_mm: 0.,
            earlier_sun_mm: [0.; 3],
            shade_mm: 0.,
            sun_mm: [0.; 3],
            up: [0., 0., 1.],
        }
    }
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Direction of the sun in ECEF axes. The Astronomical Almanac's low precision
/// series, good to about 0.01 degrees until 2050.
fn sun_ecef(unix_s: f64) -> [f64; 3] {
    let d = unix_s / 86_400. - 10_957.5;
    let g = (357.529 + 0.985_600_28 * d).to_radians();
    let l = (280.459 + 0.985_647_36 * d + 1.915 * g.sin() + 0.020 * (2. * g).sin()).to_radians();
    let tilt = 23.439f64.to_radians();
    let turn = (280.460_618_37 + 360.985_647_366_29 * d).rem_euclid(360.).to_radians();
    let (x, y, z) = (l.cos(), tilt.cos() * l.sin(), tilt.sin() * l.sin());
    [x * turn.cos() + y * turn.sin(), y * turn.cos() - x * turn.sin(), z]
}

/// Evaporation in the shade (mm/h) and the sun's vector (mm/h) at an instant.
fn drying(unix_s: f64, up: [f64; 3]) -> (f64, [f64; 3]) {
    let sun = sun_ecef(unix_s);
    let height = dot(sun, up);
    let day = (height / 60f64.to_radians().sin()).clamp(0., 1.);
    let shade = SHADE_MM_H[0] + (SHADE_MM_H[1] - SHADE_MM_H[0]) * day;
    if height <= 0. {
        return (shade, [0.; 3]);
    }
    // Clear sky beam by air mass (Meinel), W/m2.
    let beam = 1353. * 0.7f64.powf((1. / (height + 0.01)).powf(0.678));
    (shade, sun.map(|s| s * beam * BEAM_MM_H))
}

/// Drying between two instants on a fixed grid of the clock, so the sum grows
/// smoothly with time.
fn dried(from_s: f64, to_s: f64, up: [f64; 3]) -> (f64, [f64; 3]) {
    let (mut shade, mut sun) = (0., [0.; 3]);
    let mut t = from_s;
    while t < to_s {
        let next = (((t / STEP_S).floor() + 1.) * STEP_S).min(to_s);
        let (a, b) = drying(0.5 * (t + next), up);
        let h = (next - t) / HOUR_S;
        shade += a * h;
        sun = std::array::from_fn(|k| sun[k] + b[k] * h);
        t = next;
    }
    (shade, sun)
}

/// The state at `now_s` over a place with this outward normal (ECEF).
pub fn at(showers: &[Shower], now_s: f64, up: [f64; 3]) -> AfterRain {
    let mut s = AfterRain { up, ..AfterRain::default() };
    let mut last: Option<f64> = None;
    let refill = |a: f64, hours: f64| 1. - (1. - a) * (-hours / REFILL_H).exp();
    let level = |(shade, sun): (f64, [f64; 3])| shade + dot(sun, up).max(0.);
    for r in showers {
        let end = r.end_s.min(now_s);
        if r.start_s >= now_s || r.end_s <= r.start_s || now_s - end > MEMORY_S || r.mm_h <= 0. {
            continue;
        }
        if let Some(before) = last {
            let store = Surface::Soil.store_mm();
            let left = (s.earlier_mm.min(store) - level((s.earlier_shade_mm, s.earlier_sun_mm))).max(0.);
            s.earlier_mm = left + s.rain_mm;
            (s.earlier_shade_mm, s.earlier_sun_mm) = dried(before, r.start_s, up);
            let gone = level((s.earlier_shade_mm, s.earlier_sun_mm));
            s.damp_air *= (-gone / AIR_MM).exp();
            let hours = (r.start_s - before) / HOUR_S;
            s.low_cloud *= (-hours / LOW_CLOUD_H).exp();
            s.aerosol = refill(s.aerosol, hours);
        }
        let hours = (end - r.start_s) / HOUR_S;
        s.rain_mm = r.mm_h * hours;
        // Washout against the usual sources, which do not stop for rain.
        let rate = washout_per_h(r.mm_h) + 1. / REFILL_H;
        let floor = 1. / (REFILL_H * rate);
        s.aerosol = floor + (s.aerosol - floor) * (-rate * hours).exp();
        // Falling rain cools and wets the air within about an hour (assumed).
        let soak = |v: f64| 1. - (1. - v) * (-2. * hours).exp();
        (s.damp_air, s.low_cloud) = (soak(s.damp_air), soak(s.low_cloud));
        last = Some(end);
    }
    let Some(end) = last else { return s };
    (s.shade_mm, s.sun_mm) = dried(end, now_s, up);
    let hours = (now_s - end) / HOUR_S;
    s.aerosol = refill(s.aerosol, hours);
    s.low_cloud *= (-hours / LOW_CLOUD_H).exp();
    s.damp_air *= (-level((s.shade_mm, s.sun_mm)) / AIR_MM).exp();
    s
}

impl AfterRain {
    /// Water left on a surface that faces `normal` (ECEF), share of its store.
    /// `sunlit` is the share of the sun it gets: 0 under a closed crown.
    pub fn water(&self, surface: Surface, normal: [f64; 3], sunlit: f64) -> f64 {
        let store = surface.store_mm();
        let left = |mm: f64, shade: f64, sun| (mm.min(store) - shade - sunlit * dot(sun, normal).max(0.)).max(0.);
        let earlier = left(self.earlier_mm, self.earlier_shade_mm, self.earlier_sun_mm);
        left(earlier + self.rain_mm, self.shade_mm, self.sun_mm) / store
    }

    /// For shaders: water on level rock and level soil when the last shower ended, mm,
    /// and their stores, mm. A face `n` has lost `shade_mm + max(0, n . sun_mm)` since.
    pub fn ground(&self) -> [f64; 4] {
        let before = Self { shade_mm: 0., sun_mm: [0.; 3], ..*self };
        let up = self.up;
        let [rock, soil] = [Surface::Rock, Surface::Soil].map(|m| [before.water(m, up, 1.) * m.store_mm(), m.store_mm()]);
        [rock[0], soil[0], rock[1], soil[1]]
    }

    /// Temperature minus dew point near the ground, C, where a usual day has `usual_c`.
    pub fn spread_c(&self, usual_c: f64) -> f64 {
        usual_c + (RAIN_SPREAD_C.min(usual_c) - usual_c) * self.damp_air
    }
}

/// How dark a surface looks, 0 dry to 1 wet, for its share of water. Sand holds
/// 32% water and is as dark at 5% as at 25% (PLOS ONE 9, e112151), so ground
/// stays dark for most of its drying and then pales quickly.
pub fn darkness(water: f64) -> f64 {
    let x = (water / 0.16).clamp(0., 1.);
    x * (2. - x)
}

/// Diffuse reflectance under a film of water, from the dry one. Lekner and Dorf
/// 1988, equations 1, 9 and 11, without the film's own mirror reflection. Apply it
/// per colour channel: dark channels lose more, which is why wet rock and bark
/// look more saturated.
pub fn wet_reflectance(dry: f64) -> f64 {
    // Mirror reflection of the film, share of diffuse light it throws back, and
    // absorption over that of the dry surface where little is absorbed. The paper
    // has 1.07 to 1.10 for a film on solid grains. 1.3 fits 32 real rock and cement
    // surfaces, whose pores fill as well.
    const FILM: f64 = 0.0204;
    const BACK: f64 = 0.475;
    const DEEPER: f64 = 1.3;
    let dry = dry.clamp(0., 1.);
    let absorbed = (1. - dry) * (dry * DEEPER + 1. - dry);
    let total = (1. - FILM) * absorbed / (1. - BACK * (1. - absorbed));
    (1. - total - FILM).max(0.)
}

/// Relative humidity (0 to 1) from temperature and its spread over the dew point (Magnus).
pub fn humidity(temp_c: f64, spread_c: f64) -> f64 {
    vapour_hpa(temp_c - spread_c.max(0.)) / vapour_hpa(temp_c)
}

fn vapour_hpa(t: f64) -> f64 {
    6.112 * (17.62 * t / (243.12 + t)).exp()
}

/// Height at which rising air makes cloud, m above the ground: 125 m per C.
pub fn cloud_base_m(spread_c: f64) -> f64 {
    125. * spread_c.max(0.)
}

/// Extinction (1/m) of the mist over wet ground at `ground_c` in air of `air_c`:
/// the most water any mixture of the two sets free. Zero unless the air is nearly
/// saturated. Fog visibility after Kunkel 1984, 3.912 over 0.027 km LWC^-0.88.
pub fn steam_extinction(ground_c: f64, air_c: f64, spread_c: f64) -> f64 {
    let (hot, cold) = (vapour_hpa(ground_c), vapour_hpa(air_c - spread_c.max(0.)));
    let mut best = 0f64;
    for k in 0..=16 {
        let f = f64::from(k) / 16.;
        let t = air_c + f * (ground_c - air_c);
        // Half or so of the excess condenses, since condensing warms the air.
        let slope = vapour_hpa(t) * 17.62 * 243.12 / (243.12 + t).powi(2);
        let excess = (cold + f * (hot - cold) - vapour_hpa(t)) / (1. + slope / 0.56);
        best = best.max(216.7 * excess / (t + 273.15));
    }
    if best <= 1e-6 { 0. } else { 3.912 / 27. * best.powf(0.88) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAT: f64 = 40.7;
    const LON: f64 = -111.86;
    // 2012-06-25 00:00 UTC.
    const DAY: f64 = 1_340_582_400.;

    fn clock(solar_hour: f64) -> f64 {
        DAY + (solar_hour - LON / 15.) * HOUR_S
    }

    /// East, north and up at the test site.
    fn axes() -> [[f64; 3]; 3] {
        let (a, b) = (LAT.to_radians(), LON.to_radians());
        [
            [-b.sin(), b.cos(), 0.],
            [-a.sin() * b.cos(), -a.sin() * b.sin(), a.cos()],
            [a.cos() * b.cos(), a.cos() * b.sin(), a.sin()],
        ]
    }

    /// The median rain of the record: 1.5 mm/h for three hours.
    fn rain_until(end: f64) -> [Shower; 1] {
        [Shower { start_s: clock(end - 3.), end_s: clock(end), mm_h: 1.5 }]
    }

    #[test]
    fn a_dry_day_is_the_default_state() {
        let up = axes()[2];
        let s = at(&[], clock(12.), up);
        assert_eq!(s, AfterRain { up, ..AfterRain::default() });
        assert_eq!(s.ground()[..2], [0., 0.]);
        assert_eq!(at(&rain_until(12.), clock(8.), up), s);
        assert_eq!(at(&rain_until(12.), clock(12.) + MEMORY_S + 1., up), s);
        for m in [Surface::Leaf, Surface::Rock, Surface::Bark, Surface::Soil] {
            assert_eq!(s.water(m, up, 1.), 0.);
        }
        assert_eq!((darkness(0.), s.spread_c(17.)), (0., 17.));
    }

    #[test]
    fn sun_stands_where_the_almanac_puts_it() {
        let up = axes()[2];
        // June solstice noon: 90 - 40.7 + 23.4 = 72.7 degrees. December: 25.9.
        let high = dot(sun_ecef(clock(12.)), up).asin().to_degrees();
        let low = dot(sun_ecef(clock(12.) + 179. * 86_400.), up).asin().to_degrees();
        assert!((high - 72.7).abs() < 0.2 && (low - 25.9).abs() < 0.2, "{high} {low}");
    }

    #[test]
    fn rain_washes_out_as_much_haze_as_measured() {
        let up = axes()[2];
        let wash = |mm_h: f64, h: f64| {
            let r = [Shower { start_s: clock(12.), end_s: clock(12. + h), mm_h }];
            at(&r, clock(12. + h), up).aerosol
        };
        // One hour of 15 mm: 16 to 19% less PM2.5. Of 3.5 mm: 9 to 11%.
        assert!((0.81..0.84).contains(&wash(15., 1.)), "{}", wash(15., 1.));
        assert!((0.89..0.93).contains(&wash(3.5, 1.)), "{}", wash(3.5, 1.));
        // More than 50 mm: about half (eastern China). The American rate removes 61%.
        assert!((0.35..0.6).contains(&wash(5., 10.)), "{}", wash(5., 10.));
        // NEON_ONAQ optical depth the day after 10 mm and more: 0.052 of 0.066 (0.79),
        // paired days 0.66 to 1.07.
        let r = [Shower { start_s: clock(12.), end_s: clock(16.), mm_h: 3. }];
        let next = at(&r, clock(36.), up).aerosol;
        assert!((0.66..0.95).contains(&next), "{next}");
    }

    #[test]
    fn air_dries_as_at_the_airport() {
        let up = axes()[2];
        // Hours after the rain and the medians of temperature minus dew point.
        let check = |end: f64, usual: [f64; 2], rows: &[(f64, f64)]| {
            for &(h, seen) in rows {
                let hour = (end + h).rem_euclid(24.);
                let usual = if (9.0..19.).contains(&hour) { usual[0] } else { usual[1] };
                let got = at(&rain_until(end), clock(end + h), up).spread_c(usual);
                assert!((got - seen).abs() < 3.2, "rain to {end} h, {h} h later: {got:.1} C, measured {seen} C");
            }
        };
        check(12.5, [18., 9.], &[(0., 4.4), (1., 6.7), (2., 7.8), (4., 10.), (24., 18.9)]);
        check(19., [18., 9.], &[(0., 3.3), (2., 3.3), (4., 4.4), (8., 5.), (18., 16.1)]);
        check(1., [18., 9.], &[(0., 2.2), (2., 2.8), (4., 4.4), (12., 16.7)]);
    }

    #[test]
    fn low_cloud_clears_as_at_the_airport() {
        let up = axes()[2];
        for (h, seen) in [(1., 0.76), (2., 0.43), (4., 0.14)] {
            let c = |h: f64| at(&rain_until(12.), clock(12. + h), up).low_cloud;
            assert!((c(h) / c(0.) - seen).abs() < 0.13, "{h} h: {}", c(h) / c(0.));
        }
    }

    #[test]
    fn canopy_and_ground_dry_by_the_sun() {
        let [_, north, up] = axes();
        let tilt = |a: f64| std::array::from_fn(|k| up[k] * 30f64.to_radians().cos() + a * north[k] * 30f64.to_radians().sin());
        let (sunny, shady) = (tilt(-1.), tilt(1.));
        let r = [Shower { start_s: clock(15.), end_s: clock(18.), mm_h: 4. }];
        let dry_after = |m: Surface, n: [f64; 3], sunlit: f64| {
            (0..960).map(|k| f64::from(k) * 0.25).find(|h| at(&r, clock(18. + h), up).water(m, n, sunlit) <= 0.).unwrap()
        };
        // US-NR1: about 14 h for a shaded wet canopy.
        let bark = dry_after(Surface::Bark, up, 0.);
        assert!((11.0..19.).contains(&bark), "{bark}");
        // Leaves and rock dry before the ground, the sunny side before the shady one.
        assert!(dry_after(Surface::Leaf, up, 1.) < dry_after(Surface::Rock, up, 1.));
        assert!(dry_after(Surface::Rock, up, 1.) < bark);
        let [s, n] = [sunny, shady].map(|n| dry_after(Surface::Soil, n, 1.));
        assert!((16.0..48.).contains(&s) && n >= s, "{s} {n}");
        // Midday rock in the sun is dry within the hour, in the shade by evening.
        let r = [Shower { start_s: clock(11.), end_s: clock(12.), mm_h: 4. }];
        let rock = |h: f64, sunlit| at(&r, clock(12. + h), up).water(Surface::Rock, up, sunlit);
        assert!(rock(0.75, 1.) == 0. && rock(2., 0.) > 0.3);
    }

    #[test]
    fn sun_vector_agrees_with_a_step_by_step_sum() {
        let [east, north, up] = axes();
        for dir in [up, east, north, north.map(|v| -v), east.map(|v| -v)] {
            let slope: [f64; 3] = std::array::from_fn(|k| 0.9 * up[k] + 0.435_889_9 * dir[k]);
            let len = dot(slope, slope).sqrt();
            let n = slope.map(|v| v / len);
            let (mut sum, mut t) = (0., clock(12.) + 450.);
            while t < clock(17.) {
                let (a, b) = drying(t, up);
                sum += 0.25 * (a + dot(b, n).max(0.));
                t += STEP_S;
            }
            let (shade, sun) = dried(clock(12.), clock(17.), up);
            let got = shade + dot(sun, n).max(0.);
            assert!((got - sum).abs() < 0.03 * sum, "{got} {sum}");
        }
    }

    #[test]
    fn nothing_jumps() {
        let up = axes()[2];
        let r = [
            Shower { start_s: clock(13.), end_s: clock(14.), mm_h: 6. },
            Shower { start_s: clock(17.), end_s: clock(18.), mm_h: 2. },
            Shower { start_s: clock(22.), end_s: clock(23.), mm_h: 3. },
        ];
        let slope: [f64; 3] = std::array::from_fn(|k| 0.8 * up[k] - 0.6 * axes()[1][k]);
        let q = |k: u32| at(&r, clock(12.) + f64::from(k) * 30., up);
        for k in 1..12_000 {
            let (a, b) = (q(k - 1), q(k));
            assert!((a.aerosol - b.aerosol).abs() < 0.002, "{k}");
            assert!((a.damp_air - b.damp_air).abs() < 0.02 && (a.low_cloud - b.low_cloud).abs() < 0.02, "{k}");
            let water = |s: &AfterRain, m| s.water(m, slope, 1.);
            assert!((water(&a, Surface::Soil) - water(&b, Surface::Soil)).abs() < 0.02, "{k}");
            assert!((water(&a, Surface::Rock) - water(&b, Surface::Rock)).abs() < 0.2, "{k}");
        }
    }

    #[test]
    fn wet_surfaces_darken_as_measured() {
        // Dry and wet albedo of 32 weathered concretes with basalt, granite,
        // plagioclase and chert (LBNL-48334, WE5 and WE4), and Angstrom's sand and mould.
        const SEEN: [(f64, f64); 34] = [
            (0.27, 0.18), (0.34, 0.14), (0.30, 0.13), (0.36, 0.22), (0.23, 0.14), (0.25, 0.12), (0.30, 0.15),
            (0.23, 0.11), (0.20, 0.12), (0.31, 0.18), (0.24, 0.19), (0.20, 0.10), (0.37, 0.18), (0.40, 0.17),
            (0.44, 0.19), (0.40, 0.19), (0.37, 0.21), (0.61, 0.34), (0.60, 0.34), (0.40, 0.19), (0.27, 0.13),
            (0.48, 0.26), (0.47, 0.25), (0.37, 0.19), (0.46, 0.29), (0.46, 0.37), (0.45, 0.41), (0.40, 0.21),
            (0.57, 0.33), (0.78, 0.56), (0.79, 0.58), (0.67, 0.45), (0.182, 0.091), (0.141, 0.084),
        ];
        // The measured albedo includes the film's mirror reflection.
        let off: Vec<f64> = SEEN.iter().map(|&(dry, wet)| wet_reflectance(dry) + 0.0204 - wet).collect();
        let mean = off.iter().sum::<f64>() / off.len() as f64;
        let rms = (off.iter().map(|x| x * x).sum::<f64>() / off.len() as f64).sqrt();
        println!("wet albedo, model less measured: mean {mean:.3}, rms {rms:.3}");
        assert!(mean.abs() < 0.01 && rms < 0.05, "{mean} {rms}");
        // Darker, and more saturated: red keeps more of itself than blue.
        let [r, g, b] = [0.36, 0.27, 0.18].map(|v| wet_reflectance(v) / v);
        assert!(r > g && g > b && r < 0.7, "{r} {g} {b}");
        assert!(wet_reflectance(0.) == 0. && wet_reflectance(1.) < 1.);
        assert!(darkness(5. / 32.) > 0.99 && darkness(0.04) < 0.5);
    }

    #[test]
    fn mist_needs_nearly_saturated_air() {
        // Ground 7 C warmer than the air. The median air at the airport after rain gives none.
        assert_eq!(steam_extinction(19., 12., 2.2), 0.);
        let thick = steam_extinction(19., 12., 0.2);
        assert!((0.002..0.06).contains(&thick), "{thick}");
        assert_eq!(steam_extinction(12., 12., 0.5), 0.);
        assert!((humidity(15., 3.3) - 0.81).abs() < 0.01);
        assert!((cloud_base_m(4.4) - 550.).abs() < 1.);
    }
}
