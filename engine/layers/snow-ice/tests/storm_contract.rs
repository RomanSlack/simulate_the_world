//! What the event files promise (ADR 0053, 0057): a seek equals playback, rates split into
//! snow and rain, no rain from a clear sky, wet ground only after water fell, no jumps inside.
use std::path::{Path, PathBuf};
use stw_snow_ice::storm::{Snapshot, Storm};

/// Every event the repository ships, with its first and last instant and its clock rate.
fn events() -> Vec<(String, Storm, f64, f64, f64, Vec<[f64; 6]>)> {
    ["tools/thaw.json", "../weather/valley.json", "../weather/gust.json", "../weather/front/snow.json"]
        .iter()
        .map(|f| {
            let path: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join(f);
            let doc: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
            let (start, rate) = (doc["start_utc_s"].as_f64().unwrap(), doc["seconds_per_second"].as_f64().unwrap());
            let hours: Vec<[f64; 6]> = serde_json::from_value(doc["hours"].clone()).unwrap();
            let end = start + hours.last().unwrap()[0] * 3600. / rate;
            ((*f).to_string(), Storm::read(&path).unwrap(), start, end, rate, hours)
        })
        .collect()
}

fn parts(q: &Snapshot) -> [(&'static str, f32); 9] {
    [
        ("depth", q.shade[0]),
        ("sunny depth", q.sunny[0]),
        ("shaded damp", q.shade[3]),
        ("sunny damp", q.sunny[3]),
        ("canopy", q.plants[0]),
        ("snow", q.rate_mm_h / 7.),
        ("rain", q.rain_mm_h / 7.),
        ("sun", q.solar_fraction),
        ("thaw", q.plants[3]),
    ]
}

#[test]
fn a_seek_equals_playback_in_either_direction() {
    for (name, storm, start, end, ..) in events() {
        // From before the first instant to a quarter past the last.
        let n = 997usize;
        let see = |k: usize| storm.at(start + (end - start) * (k as f64 / 797. - 0.0002));
        let ran: Vec<_> = (0..n).map(see).collect();
        let mut back: Vec<_> = (0..n).rev().map(see).collect();
        back.reverse();
        assert!(ran == back, "{name}");
        assert!((0..n).map(|i| i * 389 % n).all(|k| see(k) == ran[k]), "{name}");
        assert!(ran[0].is_none() && ran[1..].iter().all(Option::is_some), "{name}");
    }
}

#[test]
fn snow_and_rain_share_one_rate_and_end_with_the_event() {
    for (name, storm, start, end, rate, hours) in events() {
        for pair in hours.windows(2) {
            for f in [0., 0.5] {
                let h = pair[0][0] + (pair[1][0] - pair[0][0]) * f;
                // Knots and five-minute points only: between them the parts are interpolated.
                if (h * 12.).fract().abs() > 1e-9 {
                    continue;
                }
                let q = storm.at(start + h * 3600. / rate).unwrap();
                let falls = pair[0][1] + (pair[1][1] - pair[0][1]) * f;
                assert!((f64::from(q.rate_mm_h + q.rain_mm_h) - falls).abs() < 0.02, "{name} at hour {h}");
            }
        }
        let after = storm.at(end + 60.).unwrap();
        assert_eq!((after.rate_mm_h, after.rain_mm_h), (0., 0.), "{name}");
    }
}

/// ADR 0057: "Reject clear-sky precipitation ... and discontinuous cover."
#[test]
fn nothing_falls_from_a_clear_sky_and_nothing_jumps() {
    for (name, storm, start, end, rate, _) in events() {
        let step = 60. / rate;
        let mut last = storm.at(start).unwrap();
        for k in 1..=((end - start) / step) as i64 + 60 {
            let q = storm.at(start + k as f64 * step).unwrap();
            // The deck keeps 1 - solar_fraction of itself.
            if q.rate_mm_h + q.rain_mm_h > 0.05 {
                assert!(q.solar_fraction < 0.5, "{name}: {} mm/h from {} of the sky", q.rate_mm_h + q.rain_mm_h, 1. - q.solar_fraction);
            }
            for ((n, a), (_, b)) in parts(&last).into_iter().zip(parts(&q)) {
                assert!((a - b).abs() < 0.05, "{name}: {n} goes from {a} to {b} in a minute of the event, minute {k}");
            }
            last = q;
        }
    }
}

#[test]
fn ground_is_damp_only_after_water_reached_it() {
    for (name, storm, start, end, rate, hours) in events() {
        // Water needs rain or a thaw: the first hour above -1 C, where rain begins, or sun on snow.
        let mild = hours.windows(2).find(|k| k[1][2] > -1. || k[1][5] > 0.).map_or(f64::MAX, |k| k[0][0]);
        let steps = ((end - start) * rate / 300.) as i64;
        for k in 0..=steps {
            let h = k as f64 / 12.;
            let q = storm.at(start + h * 3600. / rate).unwrap();
            if h <= mild {
                assert!(q.shade[3] == 0. && q.sunny[3] == 0., "{name}: damp at hour {h}, before any water");
            }
        }
        // Dry again five e-folds (5 h each) after the last knot.
        let dry = storm.at(end + 25. * 3600. / rate).unwrap();
        assert!(dry.shade[3] < 0.01 && dry.sunny[3] < 0.01, "{name}");
    }
}

/// The event starts at an instant of the world date, so the clock can run across it.
#[test]
fn an_event_begins_without_a_jump() {
    for (name, storm, start, _, _, _) in events() {
        assert!(storm.at(start - 1.).is_none());
        let first = storm.at(start).unwrap();
        for (n, v) in parts(&first) {
            // The deck has its own test. A thaw without snow or rain shows nowhere.
            if n == "sun" || n == "thaw" {
                continue;
            }
            // Two files are scenes that begin in the middle of a snowfall.
            if n == "snow" && (name.ends_with("gust.json") || name.ends_with("snow.json")) {
                continue;
            }
            assert!(v == 0., "{name}: {n} jumps to {v} at the start");
        }
    }
}

/// The app scales the deck by 1 - solar_fraction in an event with modulate_clouds, and by 1 before it.
#[test]
#[ignore = "bug: valley.json begins with a clear sky, so the prescribed deck vanishes within one frame when the clock enters the event (apps/stw engine.rs `event.map_or(1., ..)`; owner weather; patch in live/hold-storm-fixes.patch)"]
fn the_deck_does_not_jump_when_an_event_begins() {
    for (name, storm, start, ..) in events().into_iter().filter(|e| e.1.modulate_clouds) {
        let clear = storm.at(start).unwrap().solar_fraction;
        assert!(clear < 0.02, "{name}: {clear} of the deck is gone at once");
    }
}
