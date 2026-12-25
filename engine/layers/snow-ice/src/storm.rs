//! Finite weather history, integrated once at five-minute intervals.
//! Water stores in mm SWE (kg/m²), physical depth in metres. Each
//! exposure is a complete column, not an additional source of water.
use std::path::Path;

const STEPS: usize = 12;
const CAPACITY: f64 = 3.5;
/// Time constant of drained ground drying.
const DAMP_HOURS: f64 = 5.;

#[derive(Clone, Copy, Default, Debug)]
struct Pack {
    ice: f64,
    water: f64,
    canopy: f64,
    depth: f64,
    deficit: f64,
    age_h: f64,
    drained: f64,
    damp: f64,
    loading_wind: [f64; 2],
}

impl Pack {
    fn step(&mut self, weather: [f64; 6], sun: f64) {
        let [_, precip, temp, east, north, radiation] = weather;
        let dt = 1.0 / STEPS as f64;
        let wind = east.hypot(north);
        let solid = precip * dt * snow_share(temp);
        let rain = precip * dt - solid;
        let caught = (solid * 0.44).min(CAPACITY - self.canopy);
        self.canopy += caught;
        let release = self.canopy * (1.0 - (-dt * (0.016 + 0.09 * (wind - 5.).max(0.))).exp());
        self.canopy -= release;
        let drip = self.canopy.min(0.16 * temp.max(0.) * dt);
        self.canopy -= drip;
        let fresh = solid - caught + release;
        let density = (62. + 7. * (temp + 9.).max(0.) + wind * 3.).clamp(62., 200.);
        self.depth += fresh / density;
        // A gust over a settled pack cannot rotate its existing drifts.
        if fresh > 0. {
            for (v, incoming) in self.loading_wind.iter_mut().zip([east, north]) {
                *v += (incoming - *v) * (fresh / (self.ice + fresh));
            }
        }
        // The clock starts with the first flake, not in the dry hours before it.
        self.age_h = if self.ice > 0. { (self.age_h + dt) * (-fresh / 3.).exp() } else { 0. };
        self.ice += fresh;
        self.water += drip + rain;

        // Temperature-index melt with a prescribed daytime aspect term.
        // Deficit is stored as the equivalent mm of water that could freeze.
        let melt = if rain > 0. { 4.5 } else { 3.5 };
        let energy = dt * (melt * temp.max(0.) / 24. + 0.72 * radiation * sun);
        let cooling = dt * (-temp).max(0.) * 0.06;
        self.deficit = (self.deficit + cooling).min(self.ice * 0.10);
        let frozen = self.water.min(self.deficit);
        self.water -= frozen;
        self.ice += frozen;
        self.deficit -= frozen;
        let thaw = (energy - self.deficit).max(0.).min(self.ice);
        self.deficit = (self.deficit - energy).max(0.);
        self.water += thaw;
        if self.ice > 0. {
            self.depth *= 1. - thaw / self.ice;
        }
        self.ice -= thaw;
        let drain = (self.water - self.ice * 0.05).max(0.);
        self.water -= drain;
        self.drained += drain;
        self.damp = (self.damp * (-dt / DAMP_HOURS).exp() + drain / 2.).min(1.);
        // Settling decreases volume, never mass. Wet snow settles faster.
        let target = self.ice / 420.;
        let k = if self.water > 0. { 0.14 } else { 0.022 };
        self.depth = target + (self.depth - target).max(0.) * (-dt * k).exp();
    }

    fn visual(self) -> [f32; 4] {
        [
            self.depth as f32,
            (self.water / (self.ice * 0.05).max(0.01)) as f32,
            (self.age_h / 24.) as f32,
            self.damp as f32,
        ]
    }
}

fn snow_share(temp: f64) -> f64 {
    ((2.0 - temp) / 3.0).clamp(0., 1.)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Snapshot {
    /// Depth, liquid saturation, age in days and recently drained fraction.
    pub shade: [f32; 4],
    pub sunny: [f32; 4],
    /// Intercepted share, east/north wind (m/s), thaw share.
    pub plants: [f32; 4],
    pub loading_wind: [f32; 2],
    /// Solid and liquid precipitation in mm water equivalent per hour.
    pub rate_mm_h: f32,
    pub rain_mm_h: f32,
    pub solar_fraction: f32,
    /// Integrated speed on the particle clock, metres since event start.
    pub travel_m: f64,
    /// Signed integral of east and north wind on the same clock.
    pub wind_offset_m: [f64; 2],
    /// East/north transport potential and total dry drift exposure in metres.
    pub transport: [f32; 3],
    pub temp_c: f32,
}

pub struct Storm {
    /// Unit normal at storm centre and inverse chord radius.
    pub domain: [f32; 4],
    /// Opt in to interpreting the solar forcing as a clearing index.
    pub modulate_clouds: bool,
    start: f64,
    speed: f64,
    samples: Vec<Snapshot>,
}

impl Storm {
    pub fn read(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::parse(&bytes)
    }

    fn parse(bytes: &[u8]) -> Result<Self, String> {
        let doc: serde_json::Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        let start = doc["start_utc_s"].as_f64().ok_or("missing start_utc_s")?;
        let speed = doc["seconds_per_second"]
            .as_f64()
            .filter(|x| *x > 0.)
            .ok_or("expected positive seconds_per_second")?;
        let [lat, lon]: [f64; 2] =
            serde_json::from_value(doc["center_deg"].clone()).map_err(|e| e.to_string())?;
        let radius = doc["radius_km"]
            .as_f64()
            .filter(|x| (0.1..=2000.).contains(x))
            .ok_or("radius_km outside 0.1 to 2000")?;
        if lat.abs() > 90. || lon.abs() > 180. {
            return Err("invalid center_deg".into());
        }
        let (sl, cl) = lat.to_radians().sin_cos();
        let (so, co) = lon.to_radians().sin_cos();
        let domain = [
            (cl * co) as f32,
            (cl * so) as f32,
            sl as f32,
            (6371. / radius) as f32,
        ];
        let knots: Vec<[f64; 6]> =
            serde_json::from_value(doc["hours"].clone()).map_err(|e| e.to_string())?;
        if knots.len() < 2
            || knots[0][0] != 0.
            || knots.last().unwrap()[0] > 744.
            || knots.windows(2).any(|k| k[1][0] <= k[0][0])
            || knots.iter().any(|k| {
                !(0.0..=300.).contains(&k[1])
                    || !(-100.0..=60.).contains(&k[2])
                    || k[3].hypot(k[4]) > 150.
                    || !(0.0..=1.).contains(&k[5])
                    || (k[0] * STEPS as f64).fract().abs() > 1e-7
            })
        {
            return Err(
                "invalid storm: use increasing 5-minute knots from hour zero, at most 31 days"
                    .into(),
            );
        }
        let mut samples = Vec::new();
        let mut travel = 0.;
        let mut offset = [0.; 2];
        let step_s = 3600. / (STEPS as f64 * speed);
        let mut transport = [0_f64; 3];
        let mut shade = Pack::default();
        let mut sunny = Pack::default();
        for pair in knots.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let count = ((b[0] - a[0]) * STEPS as f64).round() as usize;
            let at = |t: f64| std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t / count as f64);
            for i in 0..count {
                samples.push(snapshot(shade, sunny, at(i as f64), travel, offset, transport));
                let forcing = at(i as f64 + 0.5);
                offset[0] += forcing[3] * step_s;
                offset[1] += forcing[4] * step_s;
                // Sample both halves so a reversal with a calm midpoint
                // still advances the particle clock.
                for phase in [0.25, 0.75] {
                    let q = at(i as f64 + phase);
                    travel += q[3].hypot(q[4]) * step_s * 0.5;
                }
                // Integrate only mobile snow. Calm periods preserve the last
                // bed, wetting stops transport and thaw eventually erases it.
                let speed_ms = forcing[3].hypot(forcing[4]);
                let wet = f64::from(shade.visual()[1]).max(forcing[2] / 2.).clamp(0., 1.);
                let lift = ((speed_ms - 6.7 - 2.2 * wet) / 6.).clamp(0., 1.).powi(2);
                let active = lift * (1. - wet) * (shade.depth / 0.025).clamp(0., 1.);
                let dt = 3600. / STEPS as f64;
                for (sum, v) in transport.iter_mut().zip([forcing[3], forcing[4], speed_ms]) {
                    *sum += v * active * dt;
                }
                shade.step(forcing, 0.);
                if shade.depth < 0.001 { transport = [0.; 3]; }
                sunny.step(forcing, 1.);
            }
        }
        samples.push(snapshot(shade, sunny, *knots.last().unwrap(), travel, offset, transport));
        Ok(Self {
            domain,
            modulate_clouds: doc["modulate_clouds"].as_bool().unwrap_or(false),
            start,
            speed,
            samples,
        })
    }

    pub fn weight(&self, up: glam::DVec3) -> f32 {
        let d = glam::Vec4::from_array(self.domain);
        let t = ((1. - (up.as_vec3() - d.truncate()).length() * d.w) * 2.5).clamp(0., 1.);
        t * t * (3. - 2. * t)
    }

    /// The mean wind (east, north, m/s) of the gust field, and its integral since the clock's zero
    /// (m), for a place that has the wind `calm` before the storm: `None` before its start. The
    /// storm's first wind comes in over a minute (faster in time lapse), and the integral carries
    /// on from the calm's, so neither the wind nor the pattern of gusts jumps. Depends on `time`
    /// alone, however the clock got there.
    pub fn wind_after(&self, calm: [f32; 2], time: f64) -> Option<([f32; 2], [f64; 2])> {
        let q = self.at(time)?;
        let ease_s = (3600. / self.speed).clamp(2., 60.);
        let calm = calm.map(f64::from);
        let s = time - self.start;
        let share = |s: f64| (s / ease_s).min(1.).powi(2) * (3. - 2. * (s / ease_s).min(1.));
        // travel in excess of the calm's
        let excess = |s: f64| self.at(self.start + s).map_or([0.; 2], |q| std::array::from_fn(|j| q.wind_offset_m[j] - calm[j] * s));
        // integral of share * d(excess) over the ease, by parts and Simpson's rule
        let end = s.min(ease_s);
        const N: usize = 32;
        let mut lost = [0.; 2];
        for k in 0..=N {
            let x = end * k as f64 / N as f64;
            let weight = if k == 0 || k == N { 1. } else { 2. + 2. * (k % 2) as f64 };
            let slope = 6. * (x / ease_s) * (1. - x / ease_s) / ease_s;
            let e = excess(x);
            for j in 0..2 {
                lost[j] += weight * end / (3. * N as f64) * slope * e[j];
            }
        }
        let (now, at_end) = (excess(s), excess(end));
        let wind = std::array::from_fn(|j| (calm[j] + share(s) * (f64::from(q.plants[j + 1]) - calm[j])) as f32);
        let travel = std::array::from_fn(|j| calm[j] * time + share(end) * at_end[j] - lost[j] + now[j] - at_end[j]);
        Some((wind, travel))
    }

    pub fn at(&self, time: f64) -> Option<Snapshot> {
        if time < self.start {
            return None;
        }
        let end = self.samples.len() - 1;
        let t = ((time - self.start) * self.speed * STEPS as f64 / 3600.).min(end as f64);
        let i = t as usize;
        let a = self.samples[i];
        if i == end {
            // Precipitation ends but the last wind persists. Keep its
            // transport running without advancing the stored snowpack.
            // Drained ground goes on drying at the pack's rate.
            let elapsed = ((time - self.start) - end as f64 * 3600. / (STEPS as f64 * self.speed)).max(0.);
            let dry = (-elapsed * self.speed / 3600. / DAMP_HOURS).exp() as f32;
            let drying = |p: [f32; 4]| [p[0], p[1], p[2], p[3] * dry];
            return Some(Snapshot {
                shade: drying(a.shade),
                sunny: drying(a.sunny),
                travel_m: a.travel_m + elapsed * f64::from(a.plants[1].hypot(a.plants[2])),
                wind_offset_m: std::array::from_fn(|j| a.wind_offset_m[j] + elapsed * f64::from(a.plants[j + 1])),
                rate_mm_h: 0.,
                rain_mm_h: 0.,
                ..a
            });
        }
        let b = self.samples[i + 1];
        let mix = |a: f32, b: f32| a + (b - a) * t.fract() as f32;
        let blend = |a: [f32; 4], b: [f32; 4]| std::array::from_fn(|j| mix(a[j], b[j]));
        Some(Snapshot {
            shade: blend(a.shade, b.shade),
            sunny: blend(a.sunny, b.sunny),
            plants: blend(a.plants, b.plants),
            loading_wind: std::array::from_fn(|i| mix(a.loading_wind[i], b.loading_wind[i])),
            rate_mm_h: mix(a.rate_mm_h, b.rate_mm_h),
            rain_mm_h: mix(a.rain_mm_h, b.rain_mm_h),
            travel_m: a.travel_m + (b.travel_m - a.travel_m) * t.fract(),
            // Integrate the linearly varying vector over the partial step.
            wind_offset_m: std::array::from_fn(|j| {
                let f = t.fract();
                let dt = 3600. / (STEPS as f64 * self.speed);
                let initial = f64::from(a.plants[j + 1]) * dt;
                a.wind_offset_m[j] + f * (initial + f * (b.wind_offset_m[j] - a.wind_offset_m[j] - initial))
            }),
            transport: std::array::from_fn(|i| mix(a.transport[i], b.transport[i])),
            solar_fraction: mix(a.solar_fraction, b.solar_fraction),
            temp_c: mix(a.temp_c, b.temp_c),
        })
    }
}

fn snapshot(shade: Pack, sunny: Pack, w: [f64; 6], travel: f64, wind_offset_m: [f64; 2], transport: [f64;3]) -> Snapshot {
    Snapshot {
        shade: shade.visual(),
        loading_wind: shade.loading_wind.map(|v| v as f32),
        sunny: sunny.visual(),
        plants: [
            (shade.canopy / CAPACITY) as f32,
            w[3] as f32,
            w[4] as f32,
            (w[2] / 4.).clamp(0., 1.) as f32,
        ],
        rate_mm_h: (w[1] * snow_share(w[2])) as f32,
        rain_mm_h: (w[1] * (1. - snow_share(w[2]))) as f32,
        travel_m: travel,
        wind_offset_m,
        transport: transport.map(|x| x as f32),
        solar_fraction: w[5] as f32,
        temp_c: w[2] as f32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn storm_closes_water_budget_and_refreezes() {
        let mut pack = Pack::default();
        let mut input = 0.;
        for (rate, temp, hours) in [(2., -7., 6), (0., 4., 2), (0., -8., 4), (0., 12., 12)] {
            let old = pack;
            for _ in 0..hours * STEPS {
                pack.step([0., rate, temp, 3., 1., 0.], 0.);
                input += rate / STEPS as f64;
                assert!((input - pack.ice - pack.water - pack.canopy - pack.drained).abs() < 1e-9);
                assert!(pack.depth >= 0. && pack.water >= 0. && pack.ice >= 0.);
            }
            if temp == 4. {
                assert!(pack.water > 0. && pack.drained > 0.);
            }
            if temp == -8. {
                assert!(pack.water < old.water && pack.ice > old.ice);
            }
        }
        assert!(pack.depth < 1e-8);
    }
    #[test]
    fn dry_gust_and_rain_are_separate_from_snowfall() {
        let event = Storm::parse(
            br#"{"start_utc_s":0,"seconds_per_second":3600,
            "center_deg":[40,-111],"radius_km":10,"modulate_clouds":true,
            "hours":[[0,3,-6,3,0,0],[1,0,-3,13,0,0],[2,7,6,3,0,0],[3,0,6,0,0,1]]}"#,
        )
        .unwrap();
        let gust = event.at(1.).unwrap();
        assert!(gust.transport[0] > 0. && gust.transport[1] == 0.);
        assert!(event.modulate_clouds && gust.shade[0] > 0.);
        assert_eq!(gust.rate_mm_h + gust.rain_mm_h, 0.);
        let rain = event.at(2.).unwrap();
        assert_eq!((rain.rate_mm_h, rain.rain_mm_h), (0., 7.));
        assert!((rain.travel_m - 16.).abs() < 1e-4);
        assert_eq!(event.at(3.).unwrap().solar_fraction, 1.);
        assert_eq!(event.at(1.).unwrap(), gust);
    }

    #[test]
    fn wind_transport_reverses_and_outlasts_precipitation() {
        let event = Storm::parse(
            br#"{"start_utc_s":0,"seconds_per_second":3600,
            "center_deg":[40,-111],"radius_km":10,
            "hours":[[0,1,-5,4,0,0],[1,1,-5,-4,0,0]]}"#,
        ).unwrap();
        let mid = event.at(0.5).unwrap();
        let end = event.at(1.).unwrap();
        let after = event.at(1.25).unwrap();
        assert!((mid.wind_offset_m[0] - 1.).abs() < 1e-6);
        assert!(end.wind_offset_m[0].abs() < 1e-6);
        assert!((end.travel_m - 2.).abs() < 1e-6);
        assert!((after.travel_m - 3.).abs() < 1e-6);
        assert!((after.wind_offset_m[0] + 1.).abs() < 1e-6);
        assert_eq!(after.rate_mm_h, 0.);
        assert_eq!(after.shade, end.shade);
        assert_eq!(event.at(0.5).unwrap(), mid);
    }

    /// Neither the mean wind nor its integral jumps when a storm begins, and the integral is the
    /// wind's, at real time and in time lapse.
    #[test]
    fn wind_eases_into_a_storm() {
        for speed in [1., 60., 3600.] {
            let start = 1.8e9;
            let event = Storm::parse(
                format!(r#"{{"start_utc_s":{start},"seconds_per_second":{speed},
                "center_deg":[40,-111],"radius_km":10,"hours":[[0,1,-5,9,4,0],[1,1,-5,14,-2,0],[6,1,-5,-6,1,0]]}}"#).as_bytes(),
            )
            .unwrap();
            let calm = [3.2f32, -2.6];
            let at = |t: f64| event.wind_after(calm, t).unwrap_or((calm, calm.map(|v| f64::from(v) * t)));
            assert!(event.wind_after(calm, start - 0.02).is_none());
            let dt = 0.02;
            for k in -50..5000 {
                let t = start + f64::from(k) * dt;
                let ((a, x), (b, y)) = (at(t), at(t + dt));
                for j in 0..2 {
                    assert!((b[j] - a[j]).abs() < 0.5, "speed {speed}: the wind steps from {} to {} at {t}", a[j], b[j]);
                    let mean = 0.5 * f64::from(a[j] + b[j]);
                    assert!((y[j] - x[j] - mean * dt).abs() < 2e-3, "speed {speed}: the gusts move {} m, the wind {} m", y[j] - x[j], mean * dt);
                }
            }
            let (late, q) = (start + 70., event.at(start + 70.).unwrap());
            assert_eq!(at(late).0, [q.plants[1], q.plants[2]]);
        }
    }

    #[test]
    fn reversal_and_exposure() {
        let s = Storm::parse(include_bytes!("../tools/thaw.json")).unwrap();
        let at = |h: f64| s.at(s.start + h * 3600. / s.speed).unwrap();
        assert!(s.at(s.start - 1.).is_none());
        let peak = at(6.);
        assert!(peak.plants[0] > 0. && peak.shade[0] > 0.05);
        assert!(at(16.).sunny[0] < at(16.).shade[0]);
        for h in [0., 3., 6., 9., 13., 17., 23., 30., 36., 44.] {
            let q = at(h);
            eprintln!(
                "hour {h} shaded/sunny {:.3}/{:.3}m wet {:.2} canopy {:.2}",
                q.shade[0], q.sunny[0], q.shade[1], q.plants[0]
            );
        }
        assert_eq!(at(6.), peak);
        assert_eq!(at(45.).rate_mm_h, 0.);
    }
    #[test]
    fn settled_drifts_ignore_dry_wind() {
        let mut p = Pack::default();
        p.step([0., 2., -5., 4., 0., 0.], 0.);
        p.canopy = 0.;
        p.step([0., 0., -4., -8., 2., 0.], 0.);
        assert_eq!(p.loading_wind, [4., 0.]);
    }

    /// Dry hours before the first flake are not snow age.
    #[test]
    fn first_snow_on_bare_ground_is_new() {
        let mut p = Pack::default();
        for _ in 0..72 * STEPS {
            p.step([0., 0., -4., 2., 0., 0.], 0.);
        }
        p.step([0., 1., -4., 2., 0., 0.], 0.);
        assert!(p.ice > 0. && p.age_h < 0.1, "born {} h old", p.age_h);
        // A pack that is there does age.
        for _ in 0..10 * STEPS {
            p.step([0., 0., -4., 2., 0., 0.], 0.);
        }
        assert!(p.age_h > 9.9);
    }

    /// Ground wetted by the last rain dries at the pack's own rate after the event.
    #[test]
    fn wet_ground_dries_after_the_last_knot() {
        let s = Storm::parse(
            br#"{"start_utc_s":0,"seconds_per_second":3600,
            "center_deg":[40,-111],"radius_km":10,
            "hours":[[0,6,8,0,0,0],[2,6,8,0,0,0]]}"#,
        ).unwrap();
        let (end, later) = (s.at(2.).unwrap(), s.at(2. + 20.).unwrap());
        assert!(end.shade[3] > 0.5);
        for (a, b) in [(end.shade, later.shade), (end.sunny, later.sunny)] {
            assert!((b[3] - a[3] * (-4f32).exp()).abs() < 1e-3, "{} then {}", a[3], b[3]);
            assert_eq!(a[..3], b[..3]);
        }
    }

    #[test]
    fn wind_unloads_and_invalid_data_fails() {
        let mut calm = Pack::default();
        calm.step([0., 20., -5., 0., 0., 0.], 0.);
        let mut gale = calm;
        calm.step([0., 0., -5., 0., 0., 0.], 0.);
        gale.step([0., 0., -5., 14., 0., 0.], 0.);
        assert!(gale.canopy < calm.canopy && gale.ice > calm.ice);
        assert!(Storm::parse(br#"{"start_utc_s":0,"seconds_per_second":1,"hours":[]}"#).is_err());
    }
}
