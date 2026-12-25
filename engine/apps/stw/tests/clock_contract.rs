//! One world date for every layer (ADR 0020, 0039): the state at an instant does not depend on
//! how the clock got there, no calendar boundary makes a jump, and the season curves of the
//! layers close over the year. CPU only.
use glam::DVec3;
use stw_app::clock::{MOMENTS, Utc, WorldClock, day_of_year, days_from_civil, from_seconds, moment, mountain_time, sky, to_seconds};

const DAY: f64 = 86_400.0;
/// The Valley View stand (longitude in degrees) and its up.
const LON: f64 = -111.858794;
fn up() -> DVec3 {
    let (la, lo) = (40.701214f64.to_radians(), LON.to_radians());
    DVec3::new(la.cos() * lo.cos(), la.cos() * lo.sin(), la.sin())
}
fn at(y: i32, m: u32, d: u32, h: u32, mi: u32) -> f64 {
    to_seconds((y, m, d, h, mi, 0.0))
}
fn day(t: f64) -> u32 {
    let u = from_seconds(t);
    day_of_year(u.0, u.1, u.2)
}

/// Instants where a calendar or a clock on the wall does something special.
fn boundaries() -> Vec<(&'static str, f64)> {
    vec![
        ("midnight", at(2012, 6, 26, 0, 0)),
        ("month, with a leap second", at(2012, 7, 1, 0, 0)),
        ("into 29 February", at(2028, 2, 29, 0, 0)),
        ("out of 29 February", at(2028, 3, 1, 0, 0)),
        ("28 February of a common year", at(2027, 3, 1, 0, 0)),
        ("new year after 365 days", at(2027, 1, 1, 0, 0)),
        ("new year after 366 days", at(2013, 1, 1, 0, 0)),
        ("a minute before a leap second", at(2016, 12, 31, 23, 58) + 52.0),
        ("summer time starts", at(2026, 3, 8, 9, 0)),
        ("summer time ends", at(2026, 11, 1, 8, 0)),
        ("local midnight", at(2012, 6, 26, 6, 0)),
    ]
}

#[test]
fn running_jumping_and_running_backwards_reach_one_state() {
    let (a, b) = (at(2012, 6, 25, 21, 0), at(2012, 6, 26, 3, 0));
    let state = |t: f64| {
        let s = sky(t).unwrap();
        (s.sun_dir_from(up() * 6.369e6), s.moon_dir_from(up() * 6.369e6), day(t))
    };
    let jump = state(b);
    for (from, rate) in [(a, 600.0), (b + (b - a), -600.0), (a, 60.0)] {
        let mut c = WorldClock { t: from, rate };
        let frames = ((b - from) / rate * 60.0).round() as usize;
        for _ in 0..frames {
            c.advance(1.0 / 60.0);
        }
        assert!((c.t - b).abs() < 1e-3, "rate {rate}: {} s off", c.t - b);
        let run = state(c.t);
        assert!((run.0 - jump.0).length() < 1e-7 && (run.1 - jump.1).length() < 1e-7 && run.2 == jump.2, "rate {rate}");
    }
    // The keys: half hours, five minutes and days, there and back again, land on the same bits.
    let mut t = a;
    for d in [1800.0, 300.0, DAY] {
        t = (0..400).fold(t, |t, _| t + d);
        t = (0..400).fold(t, |t, _| t - d);
    }
    assert_eq!(t.to_bits(), a.to_bits());
}

#[test]
fn an_instant_survives_the_calendar() {
    for (name, t0) in boundaries() {
        for k in -40..=40 {
            let t = t0 + f64::from(k) * 0.25;
            let u: Utc = from_seconds(t);
            assert_eq!(to_seconds(u), t, "{name} {k}");
            assert!(u.3 < 24 && u.4 < 60 && (0.0..60.0).contains(&u.5), "{name} {u:?}");
        }
    }
}

#[test]
fn the_sky_makes_no_jump_at_a_calendar_boundary() {
    // The Earth turns 7.3e-5 rad/s; Sun and Moon share it.
    let p = up() * 6.369e6;
    for (name, t0) in boundaries() {
        let s: Vec<_> = (-8..=8).map(|k| sky(t0 + f64::from(k) * 0.25).unwrap()).collect();
        for w in s.windows(2) {
            for (body, step) in [
                ("sun", w[0].sun_dir_from(p).distance(w[1].sun_dir_from(p))),
                ("moon", w[0].moon_dir_from(p).distance(w[1].moon_dir_from(p))),
                ("stars", w[0].star_dir_from(DVec3::X, p).distance(w[1].star_dir_from(DVec3::X, p))),
            ] {
                assert!((1e-5..2e-5).contains(&step), "{name}: {body} moves {step:.2e} rad in 0.25 s");
            }
        }
    }
}

#[test]
fn the_day_counts_up_by_one_and_starts_again_on_new_year() {
    let mut last = 0;
    for z in days_from_civil(1999, 12, 31)..=days_from_civil(2101, 1, 1) {
        let t = z as f64 * DAY;
        let (u, d) = (from_seconds(t), day(t));
        assert_eq!(d, day(t + DAY - 0.001), "{u:?}");
        if (u.1, u.2) == (1, 1) {
            assert!(d == 1 && (last == 0 || last == if from_seconds(t - DAY).0 % 4 == 0 && u.0 != 2101 { 366 } else { 365 }), "{u:?}: {last}");
        } else if last != 0 {
            assert_eq!(d, last + 1, "{u:?}");
        }
        last = d;
    }
    assert_eq!((day_of_year(2012, 6, 25), day_of_year(2028, 2, 29), day_of_year(2028, 3, 1), day_of_year(2027, 3, 1)), (177, 60, 61, 60));
}

/// The time zone is a label: it shifts by whole hours and changes nothing else, and the named
/// moments follow the Sun through it.
#[test]
fn the_time_zone_moves_only_the_label() {
    for (name, t0) in boundaries() {
        for t in [t0 - 1.0, t0, t0 + 1.0] {
            let (local, zone) = mountain_time(t);
            assert_eq!(t - to_seconds(local), if zone == "MDT" { 6.0 } else { 7.0 } * 3600.0, "{name}");
        }
    }
    for day in [at(2026, 3, 8, 19, 30), at(2028, 2, 29, 19, 30)] {
        for m in [MOMENTS[1], MOMENTS[3]] {
            let on = |k: f64| moment(m, day + k * DAY, LON, up() * 6.369e6, up()).unwrap();
            for step in [on(0.0) - on(-1.0), on(1.0) - on(0.0)] {
                assert!((step - DAY).abs() < 150.0, "{m} comes {:.0} s more than a day after the last", step - DAY);
            }
        }
    }
}

/// The largest change from one day to the next over days 1 to 366 and back to 1, and its day.
fn largest_step(f: impl Fn(u32) -> f32) -> (f32, u32) {
    (1..=366)
        .flat_map(|d| if d == 365 { vec![(d, 366), (d, 1)] } else { vec![(d, d % 366 + 1)] })
        .map(|(a, b)| ((f(a) - f(b)).abs(), a))
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap()
}

#[test]
fn season_curves_have_no_jump_and_close_over_the_year() {
    let mut curves: Vec<(String, f32, (f32, u32))> = vec![
        ("cured grass between shrubs".into(), 0.05, largest_step(stw_shrubs::grass_cured)),
        ("alpine snow threshold".into(), 0.01, largest_step(|d| stw_ecology::alpine::snow_threshold(f64::from(d)))),
        ("declination of the forest's reference sun".into(), 0.008, largest_step(|d| stw_trees_conifer_stand::solar_declination(d as f32))),
    ];
    for s in stw_flowers::species::SPECIES {
        for h in (1300..=3500).step_by(100) {
            curves.push((format!("{} in flower at {h} m", s.name), 0.16, largest_step(|d| stw_flowers::species::bloom(s, d as f32, h as f32))));
        }
    }
    for (name, most, (step, day)) in curves {
        assert!(step <= most, "{name}: {step:.3} from day {day} to the next");
    }
}

#[test]
#[ignore = "bug: every cottonwood and oak drops its leaves between two frames, day 304 to 305, and grows them back on day 110 (trees-broadleaf leaf_off; owners winter and autumn)"]
fn broadleaf_leaves_have_no_jump() {
    let (step, day) = largest_step(|d| f32::from(u8::from(stw_trees_broadleaf::pass::leaf_off(d))));
    assert!(step <= 0.16, "{step} from day {day} to the next");
}

/// The day changes at 00:00 UTC, five or six in the afternoon in Utah: in daylight.
#[test]
#[ignore = "bug: the day is a whole number, so the season moves a day at once at 00:00 UTC. A fraction is not possible while swarm/autumn keeps the elevation in the fraction of `doy`"]
fn the_season_makes_no_jump_at_midnight() {
    let t = at(2012, 6, 13, 0, 0);
    let step = stw_shrubs::grass_cured(day(t)) - stw_shrubs::grass_cured(day(t - 1.0));
    assert!(step.abs() < 1e-3, "{step} within a second");
}

/// The level of a lake steps on the first of the month. 1 cm of level moves the shore of the
/// Great Salt Lake (slope 5e-4) by 20 m.
#[test]
#[ignore = "bug: the lake level is a table by month, up to 0.4 m between two frames (water-lakes surface_h; owner water-lakes)"]
fn lake_levels_have_no_jump() {
    let r = stw_water_lakes::Region::open(&stw_water_lakes::default_dir().join("m06")).expect("lake region");
    for b in &r.bodies {
        let (step, day) = largest_step(|d| b.surface_h(40.6, -111.7, from_seconds(at(2027, 1, 1, 0, 0) + f64::from(d - 1) * DAY).1) as f32);
        assert!(step <= 0.02, "{}: {step:.3} m from day {day} to the next", b.name);
    }
}

/// The reference sun of the forest is the sky's Sun on the same day of the year.
#[test]
fn the_forest_and_the_sky_agree_on_the_day() {
    for d in 1..=365 {
        let t = at(2027, 1, 1, 19, 30) + f64::from(d - 1) * DAY;
        assert_eq!(day(t), d);
        let sun = sky(t).unwrap().sun_dir_from(up() * 6.369e6).z.asin().to_degrees();
        let forest = f64::from(stw_trees_conifer_stand::solar_declination(d as f32)).to_degrees();
        assert!((sun - forest).abs() < 1.6, "day {d}: sky {sun:.2}, forest {forest:.2}");
    }
}

/// Every seasonal input of the frame is made from the engine's one instant.
#[test]
fn every_layer_reads_the_engines_date() {
    let src = include_str!("../src/engine.rs");
    let src = &src[src.find("    pub fn set_utc(").unwrap()..src.find("#[cfg(test)]").unwrap()];
    let lines: Vec<&str> = src.lines().map(|l| l.split("//").next().unwrap()).collect();
    let mut seen = 0;
    for (i, l) in lines.iter().enumerate() {
        for key in ["day_of_year(", "leaf_off: ", "doy: ", "day_of_year: ", "month: ", "utc_hour: ", "grass_cured: "] {
            if l.contains(key) {
                seen += 1;
                let here = lines[i..(i + 3).min(lines.len())].join(" ");
                assert!(here.contains("self.utc"), "not from the world date: {}", l.trim());
            }
        }
    }
    assert!(seen >= 10, "only {seen} seasonal inputs found: has the frame moved?");
}

/// The clouds stand where the wind has carried them by the world date (ADR 0039 decision 2).
#[test]
#[ignore = "bug: engine.rs adds up frame time (`cloud_time_s + dt_s * clock_rate`), so a jump of the date or a clock running backwards leaves the clouds where they were (ADR 0042 decision 7 is not built; owners clouds and weather)"]
fn clouds_follow_the_world_date() {
    let src = include_str!("../src/engine.rs");
    assert!(!src.contains("self.cloud_time_s + dt_s"), "cloud time is a sum over frames");
}
