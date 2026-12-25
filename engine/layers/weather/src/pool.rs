//! The winter cold-air pool of a mountain basin (ADR 0303): when one exists, how
//! high its flat top stands over the valley floor, and the haze and low cloud it
//! holds. A pure function of the date. Numbers marked "measured" come from
//! docs/research/air/air-inversion.md; there is no city here, so no smoke.

use crate::day::{STORM_END, hash, smooth};

/// State of the pool. `on` is 0 when there is none, and then nothing else counts.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pool {
    /// 0 to 1. It fills and mixes out within hours, never in one step.
    pub on: f32,
    /// Top over the lowest valley floor, m.
    pub top_m: f32,
    /// Extinction of the damp haze under the top, 1/m.
    pub haze: f32,
    /// Extinction of the cloud that hangs from the top, 1/m.
    pub cloud: f32,
    /// Base of that cloud over the lowest valley floor, m. At 0 it is fog.
    pub cloud_base_m: f32,
}

/// Days from the start to the end of a pool: measured quantiles 0, 1/4, 1/2, 3/4, 0.9, 1.
const LENGTH_D: [(f64, f64); 6] = [(0., 1.5), (0.25, 1.5), (0.5, 2.5), (0.75, 4.5), (0.9, 6.5), (1., 9.)];
/// Measured pools: start and end in days since 1970 (local), the height of the top on
/// each day from the start, m, and the airport's low cloud on the night that ends on
/// each of those days: 0 none, 1 a deck, 2 fog.
const MEASURED: [(f64, f64, &[f64], &[u8]); 2] = [
    // 16 to 27 January 2013.
    (15_721.2, 15_732.2, &[1130., 860., 610., 540., 490., 550., 460., 510., 420., 280., 200., 200.], &[0, 1, 2, 1, 1, 0, 0, 0, 0, 1, 2, 2]),
    // 2 to 8 February 2013.
    (15_738.2, 15_744.4, &[210., 200., 430., 390., 320., 300., 340., 340.], &[0, 2, 1, 2, 1, 2, 0]),
];
/// Extinction of the dry particles of clean country air, 1/m. An estimate.
const DRY: f64 = 2.2e-5;
/// Fog and low cloud: visibility 300 m. Fog at the airport is mostly below 366 m.
const CLOUD: f64 = 0.010;

fn line(points: &[(f64, f64)], x: f64) -> f64 {
    let i = points.partition_point(|p| p.0 <= x).clamp(1, points.len() - 1);
    let (a, b) = (points[i - 1], points[i]);
    a.1 + (b.1 - a.1) * ((x - a.0) / (b.0 - a.0)).clamp(0., 1.)
}

/// How much more light damp particles take out than dry ones (kappa growth, 0.3).
fn growth(humidity: f64) -> f64 {
    (1. + 0.3 * humidity / (1. - humidity)).powf(2. / 3.)
}

/// One pool: start and end, days since 1970 (local), and the front it follows.
struct Spell {
    start: f64,
    end: f64,
    front: i64,
    measured: &'static [f64],
    nights: &'static [u8],
}

fn drawn(front: i64, next: i64) -> Spell {
    // It forms one or two days behind the front, in the evening.
    let start = front as f64 + 0.75 + (hash(front, 3) * 2.).floor();
    let end = (start + line(&LENGTH_D, hash(front, 4))).min(next as f64);
    Spell { start, end, front, measured: &[], nights: &[] }
}

/// The pool that the date may lie in. Fronts pass every nine days or so, each
/// with at most one pool behind it. Measured storms and pools take precedence.
fn spell(day: i64, now: f64) -> Option<Spell> {
    if let Some(&(start, end, measured, nights)) = MEASURED.iter().find(|m| (m.0..m.1).contains(&now)) {
        return Some(Spell { start, end, front: 0, measured, nights });
    }
    if let Some(storm) = STORM_END.into_iter().find(|s| (0..11).contains(&(day - s))) {
        let known = MEASURED.iter().any(|m| (0. ..11.).contains(&(m.0 - storm as f64)));
        return (!known).then(|| drawn(storm, storm + 11));
    }
    let front = |c: i64| 9 * c + (hash(c, 2) * 4.) as i64;
    let c = day.div_euclid(9);
    let c = if front(c) <= day { c } else { c - 1 };
    let s = drawn(front(c), front(c + 1));
    let clear = |a: f64, b: f64| s.end <= a || s.start >= b;
    let free = STORM_END.iter().all(|e| clear(*e as f64 - 1., *e as f64 + 11.)) && MEASURED.iter().all(|m| clear(m.0, m.1));
    free.then_some(s)
}

/// Pool on local day `day` at `hour`; `winter` is 1 in midwinter.
pub fn at(day: i64, hour: f64, winter: f64) -> Pool {
    let now = day as f64 + hour / 24.;
    let Some(Spell { start, end, front, measured, nights }) = spell(day, now).filter(|s| (s.start..s.end).contains(&now)) else {
        return Pool::default();
    };
    // The top sinks from the crests and settles (measured medians by age).
    let height = if measured.is_empty() {
        (0.6 + 0.9 * hash(front, 5)) * (350. + 280. * (-(now - start) / 2.5).exp())
    } else {
        let i = (now - start).min(measured.len() as f64 - 1.001);
        let k = i as usize;
        measured[k] + (measured[k + 1] - measured[k]) * (i - k as f64)
    };
    let age = now - start;
    // Most pools fall in December and January, few in late February.
    let season = if measured.is_empty() { smooth(0.85, 0.96, winter) } else { 1. };
    let on = smooth(0., 0.5, age) * (1. - smooth(-0.25, 0., now - end)) * season;
    if on <= 0. {
        return Pool::default();
    }
    // Deepest around 17:00, thinnest before dawn. In the last day wind eats it from above.
    let tau = std::f64::consts::TAU;
    let top = height * (1. + 0.15 * ((hour - 17.) / 24. * tau).cos()) * (1. - 0.6 * smooth(-0.8, 0., now - end));
    // Humidity under the top, measured by age and hour.
    let humidity = 0.68 + 0.15 * (1. - (-age / 2.).exp()) + 0.07 * ((hour - 6.) / 24. * tau).cos();
    let haze = DRY * (1. + 0.12 * age.min(8.)) * growth(humidity);
    // Low cloud belongs to a night: it forms under the top in the evening, its base
    // sinks until dawn, and it thins by noon. Older pools hold it more often.
    let night = (now + 0.5).floor() as i64;
    let since = (now + 0.5 - night as f64) * 24. - 9.; // hours after 21:00
    let known = nights.get((night - start as i64).max(0) as usize);
    let cloudy = hash(night, 6) < (0.26 + 0.09 * (age - since / 24.).max(0.)).min(0.60);
    let cloudy = known.map_or(cloudy, |k| *k > 0);
    let life = smooth(0., 3., since) * (1. - smooth(12., 15., since));
    let lands = known.map_or(hash(night, 7) < 0.65, |k| *k == 2);
    let hangs = top * (0.72 - if lands { 0.80 } else { 0.35 } * smooth(1., 9., since) + 0.45 * smooth(11., 15., since));
    Pool {
        on: on as f32,
        top_m: top as f32,
        haze: (haze * on) as f32,
        cloud: if cloudy { (CLOUD * life * on) as f32 } else { 0. },
        cloud_base_m: hangs.clamp(0., 0.95 * top) as f32,
    }
}

// CPU twin of shaders/pool.slang. All depths are metres under the top.

/// Rounding of the haze top and of the cloud's top and base, m.
pub const EDGE_M: [f32; 3] = [60., 20., 50.];

fn ramp(x: f32, e: f32) -> f32 {
    let x = x.max(0.);
    if x < e { 0.5 * x * x / e } else { x - 0.5 * e }
}

/// Haze between the top and depth `d`, in metres of mean air: the integral of the
/// relative density, which grows from 0.45 under the top to 1.55 on the floor.
pub fn haze_above(d: f32, top: f32) -> f32 {
    let e = EDGE_M[0].min(0.5 * top);
    let x = d.clamp(0., e);
    let thin = 0.45 * x * x / (2. * e) + 1.1 * x * x * x / (3. * e * top);
    let y = d.clamp(e, top);
    thin + 0.45 * (y - e) + 0.55 * (y * y - e * e) / top + 1.55 * (d - top).max(0.)
}

/// The same for the cloud between the top and `thick` metres under it.
pub fn cloud_above(d: f32, thick: f32) -> f32 {
    ramp(d, EDGE_M[1]) - ramp(d - thick, EDGE_M[2])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Winters of 90 days (December to February), one sample an hour.
    fn winters(mut f: impl FnMut(i64, f64, Pool)) {
        for year in 0..60 {
            let first = 14_579 + (f64::from(year) * 365.2425) as i64; // 1 December 2009 + year
            for d in first..first + 90 {
                for h in 0..24 {
                    f(d, f64::from(h), at(d, f64::from(h), crate::day::winter(d as f64 * 86_400., 40.7)));
                }
            }
        }
    }

    fn quantile(v: &mut [f32], q: f64) -> f32 {
        v.sort_by(f32::total_cmp);
        v[(q * (v.len() - 1) as f64) as usize]
    }

    #[test]
    fn pools_fill_as_much_of_the_winter_as_measured() {
        let (mut n, mut inside, mut starts, mut was) = (0., 0., 0., false);
        let mut tops = vec![];
        winters(|_, _, p| {
            let is = p.on > 0.5;
            n += 1.;
            inside += f64::from(is as u8);
            starts += f64::from((is && !was) as u8);
            was = is;
            if is { tops.push(p.top_m) }
        });
        // Measured: 0.31 of the time, 7.8 pools a winter; top 262, 492, 702 m (quartiles).
        let (share, count) = (inside / n, starts / 60.);
        eprintln!("share {share} count {count}");
        assert!((0.24..0.38).contains(&share), "share {share}");
        assert!((6.5..9.).contains(&count), "count {count}");
        let q = [0.25, 0.5, 0.75].map(|q| quantile(&mut tops, q));
        eprintln!("tops {q:?}");
        assert!((250. ..420.).contains(&q[0]) && (400. ..560.).contains(&q[1]) && (500. ..720.).contains(&q[2]), "tops {q:?}");
    }

    #[test]
    fn low_cloud_and_fog_are_as_common_as_reported() {
        let (mut n, mut cloud, mut fog, mut fog_noon, mut fog_dawn) = (0., 0., 0., 0., 0.);
        winters(|_, h, p| {
            if p.on > 0.5 {
                let c = f64::from((p.cloud > 0.004) as u8);
                let f = c * f64::from((p.cloud_base_m < 40.) as u8);
                n += 1.;
                cloud += c;
                fog += f;
                if (13. ..17.).contains(&h) { fog_noon += f }
                if (5. ..9.).contains(&h) { fog_dawn += f }
            }
        });
        // Airport reports inside pools: visibility under 1 km 0.081, ceiling under 900 m 0.156.
        eprintln!("fog {} cloud {} dawn {fog_dawn} noon {fog_noon}", fog / n, cloud / n);
        assert!((0.05..0.12).contains(&(fog / n)), "fog {}", fog / n);
        assert!((0.15..0.32).contains(&(cloud / n)), "cloud {}", cloud / n);
        assert!(fog_dawn > 3. * fog_noon, "{fog_dawn} {fog_noon}");
    }

    #[test]
    fn january_2013_follows_the_soundings() {
        // 05:00 local on the 13th, 18th, 21st, 23rd and 29th. Top measured: none, 612, 552, 532, none.
        let top = |d: i64| { let p = at(15_705 + d, 5., 1.); if p.on > 0.5 { p.top_m } else { 0. } };
        assert_eq!(top(13), 0.);
        for (d, m) in [(18, 612.), (21, 552.), (23, 532.)] {
            assert!((top(d) - m).abs() < 120., "{d}: {} against {m}", top(d));
        }
        assert_eq!(top(29), 0.);
    }

    #[test]
    fn no_pool_in_summer_and_none_right_behind_a_front() {
        for d in 0..4000 {
            assert_eq!(at(d, 5., 0.2), Pool::default());
        }
        assert_eq!(at(20_793, 12., 1.), Pool::default()); // 6 December 2026, storm end
    }

    #[test]
    fn closed_form_matches_a_fine_sum_and_long_steps_do_not_band() {
        for top in [90f32, 320., 510., 1100.] {
            for thick in [60f32, 0.5 * top, top] {
                let sum = |f: &dyn Fn(f32) -> f32, d: f32| (0..20_000).map(|i| f(d * (i as f32 + 0.5) / 20_000.) as f64).sum::<f64>() * f64::from(d) / 20_000.;
                for d in [5f32, 40., 200., top, 1.2 * top] {
                    let e = EDGE_M[0].min(0.5 * top);
                    let haze = |x: f32| (x / e).clamp(0., 1.) * (0.45 + 1.1 * (x / top).min(1.));
                    let cloud = |x: f32| (x / EDGE_M[1]).clamp(0., 1.) - ((x - thick) / EDGE_M[2]).clamp(0., 1.);
                    assert!((sum(&haze, d) - f64::from(haze_above(d, top))).abs() < 0.2, "haze {top} {d}");
                    assert!((sum(&cloud, d) - f64::from(cloud_above(d, thick))).abs() < 0.2, "cloud {top} {thick} {d}");
                }
            }
        }
        // Looking down on a 500 m deck from 1,300 m above the floor at 2 degrees, in 48
        // steps over 50 km. One point sample per step misses by whole factors as the
        // sample moves; the closed form gives one answer for any step layout.
        let slope = 2f32.to_radians().sin();
        let point = |shift: f32| -> f32 {
            (0..48).map(|i| {
                let d = 500. - 1300. + (i as f32 + shift) * 50_000. / 48. * slope;
                let inside = (d / 20.).clamp(0., 1.) * f32::from(u8::from(d < 60.));
                inside * 50_000. / 48.
            }).sum()
        };
        let all: Vec<f32> = (0..20).map(|i| point(i as f32 / 20.)).collect();
        let spread = quantile(&mut all.clone(), 1.) - quantile(&mut all.clone(), 0.);
        let exact = cloud_above(60., 1e6) / slope;
        assert!(spread > 0.5 * exact, "point samples agree now ({spread} of {exact}): this test guards nothing");
        let halves = (cloud_above(60., 1e6) - cloud_above(33., 1e6)) / slope + cloud_above(33., 1e6) / slope;
        assert!((halves - exact).abs() < 1e-3 * exact);
    }
}
