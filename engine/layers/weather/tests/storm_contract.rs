//! What the storm promises (ADR 0110, and 0057 for rain and snow): one storm per world date,
//! rain under the cloud that feeds it, wet ground only after rain, no jumps, dry clear days.
use glam::DVec3;
use stw_clouds::density::{density_at, east_north};
use stw_clouds::{CloudNoise, CloudParams, Snapshot, snapshot::winter_deck};
use stw_planet_shape::{ecef_to_geodetic, geodetic_to_ecef, normal_from_geodetic};
use stw_weather::{air, day};

const LAT: f64 = 40.7;
const LON: f64 = -111.86;
/// Local midnight, 2012-06-25.
const DAY: f64 = 1_340_582_400. - LON * 240.;

fn storm(hour: f64) -> day::Now {
    day::at(DAY + hour * 3600., LAT, LON, 40., "storm")
}

type Sky = (Snapshot, CloudParams, CloudNoise);

fn sky() -> &'static Sky {
    static SKY: std::sync::OnceLock<Sky> = std::sync::OnceLock::new();
    SKY.get_or_init(|| {
        let params = CloudParams { fine_shapes: true, ..CloudParams::default() };
        (winter_deck("wasatch-shower").unwrap(), params, CloudNoise::new(&stw_clouds::layer_seed(stw_clouds::NP_WORLD_SEED)))
    })
}

/// Points 1.5 km apart on the valley floor.
fn valley() -> impl Iterator<Item = DVec3> {
    (0..400).map(|i| geodetic_to_ecef((40.4 + 0.0135 * f64::from(i % 20)).to_radians(), (-112.2 + 0.018 * f64::from(i / 20)).to_radians(), 1350.))
}

#[test]
fn a_date_has_one_storm_however_the_clock_got_there() {
    let (deck, params, noise) = sky();
    let eye = geodetic_to_ecef(LAT.to_radians(), LON.to_radians(), 1350.);
    let see = |k: usize| {
        let t = DAY + k as f64 * 1200.;
        let (now, clock) = (day::at(t, LAT, LON, 40., "storm"), day::storm_clock(t, LON));
        (now, clock.to_bits(), air::rain_mm_h(eye, clock, &now, deck, params, noise).to_bits(), day::snow_share(t, LAT, 2500.).to_bits())
    };
    let ran: Vec<_> = (0..216).map(see).collect();
    let mut back: Vec<_> = (0..216).rev().map(see).collect();
    back.reverse();
    assert_eq!(ran, back);
    // 73 and 216 share no factor, so this visits every instant once, two thirds of a day apart.
    assert!((0..216).map(|i| i * 73 % 216).all(|k| see(k) == ran[k]));
    assert!(ran.iter().any(|r| f32::from_bits(r.2) > 1.), "it never rains at the eye");
}

/// Every strength over two whole cycles, across midnight and the 03:00 wrap.
#[test]
fn a_cycle_starts_and_ends_without_a_jump() {
    let parts = |h: f64| {
        let q = storm(h);
        [("deck", q.deck.unwrap()), ("rain", q.rain), ("mist", q.mist), ("fog", q.fog), ("haze", q.haze)]
    };
    for s in 0..2 * 86_400 {
        let h = f64::from(s) / 3600.;
        for ((n, a), (_, b)) in parts(h).into_iter().zip(parts(h + 1. / 3600.)) {
            assert!((a - b).abs() < 0.002, "{n} goes from {a} to {b} within a second at {h:.4} h");
        }
        // The clouds' own clock may only jump while there is no cloud.
        let clock = |h: f64| day::storm_clock(DAY + h * 3600., LON);
        if (clock(h + 1. / 3600.) - clock(h) - 1.).abs() > 0.01 {
            assert!(storm(h).deck.unwrap() < 1e-3, "the clouds jump at {h:.4} h in plain sight");
        }
    }
}

#[test]
#[ignore = "bug: `storm` in day.rs drops the wetness from 0.013 to 0 at local midnight, the hours after 24:00 do not count as after the rain (owner weather; patch in live/hold-storm-fixes.patch)"]
fn wet_ground_has_no_step_at_midnight() {
    for s in 0..2 * 86_400 {
        let h = f64::from(s) / 3600.;
        let (a, b) = (storm(h).wet, storm(h + 1. / 3600.).wet);
        assert!((a - b).abs() < 0.002, "wet goes from {a} to {b} within a second at {h:.4} h");
    }
}

#[test]
fn ground_is_wet_only_after_rain_and_dries() {
    let first = (0..1440).find(|m| storm(f64::from(*m) / 60.).rain > 0.).unwrap();
    let last = (0..1440).rev().find(|m| storm(f64::from(*m) / 60.).rain > 0.).unwrap();
    let wet = |m: i32| storm(f64::from(m) / 60.).wet;
    assert!((8 * 60..=first).all(|m| wet(m) < 0.001), "wet before the rain at minute {first}");
    assert!(wet(last) > 0.5);
    assert!((last..1440 + first).all(|m| wet(m + 1) <= wet(m)), "wetter without rain");
}

#[test]
fn clear_days_have_no_rain_no_wet_ground_and_no_storm_light() {
    let (deck, params, noise) = sky();
    let mut clear = deck.clone();
    for l in &mut clear.layers {
        l.cover.fill(0.);
        l.cover_lod0.fill(0.);
    }
    let eye = geodetic_to_ecef(LAT.to_radians(), LON.to_radians(), 1350.);
    for h in 0..24 * 366 {
        let q = day::at(DAY + f64::from(h) * 3600., LAT, LON, 20., "auto");
        assert_eq!((q.deck, q.wet, q.mist), (None, 0., 0.), "hour {h}");
    }
    let usual = day::at(DAY + 12. * 3600., LAT, LON, 60., "auto");
    assert_eq!(air::cloud_tau_near(eye, &clear, params), 0.);
    // Even in the storm's hours there is no rain without a cloud.
    assert!(valley().all(|p| air::rain_mm_h(p, 0., &storm(16.), &clear, params, noise) == 0.));
    // Fair-weather decks are too thin to rain on a usual day.
    for id in ["winter-broken", "winter-overcast"] {
        assert!(air::cloud_tau_near(eye, &winter_deck(id).unwrap(), params) < usual.threshold, "{id}");
    }
}

/// Optical depth and mean base of the storm's low and middle cloud over a point of the
/// ground, with the storm's cloud amount and the depth-weighted base of `map_main`.
fn cloud_over(p: DVec3, h: f64, amount: f64, (deck, params, noise): &Sky) -> (f64, f64) {
    let (lat, lon, z0) = ecef_to_geodetic(p);
    let up = normal_from_geodetic(lat, lon);
    let mut column = deck.column(lat.to_degrees(), lon.to_degrees());
    for l in &mut column.layers {
        l.cover *= amount;
        l.cover_lod0 *= amount;
        l.water_path_g_m2 *= amount;
    }
    let (mut tau, mut base, mut weight) = (0., 0., 0.);
    for i in 0..2 {
        // One layer alone, since the two overlap. Its neighbour's wind still bends it.
        let mut one = column;
        for o in (0..3).filter(|o| *o != i) {
            (one.layers[o].cover, one.layers[o].cover_lod0) = (0., 0.);
        }
        let l = &column.layers[i];
        let dz = (l.top_m - l.base_m) / 8.;
        let t: f64 = (0..8)
            .map(|k| {
                let z = l.base_m + (f64::from(k) + 0.5) * dz;
                dz * f64::from(density_at(p + up * (z - z0), lat, lon, z, &one, day::storm_clock(DAY + h * 3600., LON), 150., params, noise).sigma_t_per_m)
            })
            .sum();
        tau += t;
        base += (t + 0.001) * l.base_m;
        weight += t + 0.001;
    }
    (tau, base / weight)
}

/// ADR 0110: "Rain falls only where the cloud above can feed it." Above the cloud base, and
/// outside the storm's hours, none does.
#[test]
fn rain_needs_a_thick_cloud_overhead_and_stays_below_it() {
    let sky = sky();
    let mut rains = 0;
    for h in [11., 14.6, 15.5, 16.8, 18.5] {
        let now = storm(h);
        let mm = |p: DVec3| air::rain_mm_h(p, day::storm_clock(DAY + h * 3600., LON), &now, &sky.0, &sky.1, &sky.2);
        for p in valley() {
            if mm(p) > 0. {
                assert!(now.rain > 0., "rain at {h} h");
                rains += 1;
                // 1.6: the depth is taken here for the full deck.
                let tau = cloud_over(p, h, 1., sky).0;
                assert!(1.6 * tau > f64::from(now.threshold), "{} mm/h under a depth of {tau:.0} at {h} h", mm(p));
            }
        }
        assert!(valley().all(|p| mm(p * (1. + 6000. / p.length())) == 0.), "rain above the clouds at {h} h");
    }
    assert!((60..1100).contains(&rains), "rain at {rains} of 1200 places");
}

/// The drops at the eye fall where the shaft is drawn: `rain_at` in air.slang leans a shaft
/// with the wind, and this reads how far from the shipped text.
#[test]
#[ignore = "bug: `rain_mm_h` takes the cloud straight overhead, with the snapshot's full cloud amount and the overlap of the two layers counted twice, while the shaft drawn there comes from about 250 m upwind (owner weather; patch in live/hold-storm-fixes.patch)"]
fn drops_fall_where_the_shaft_is_drawn() {
    let src = include_str!("../shaders/air.slang");
    let from = src.find("float2 q = l.xy - af.wind.zw").expect("rain_at finds the source of a drop");
    let line = &src[from..from + src[from..].find(';').unwrap() + 1];
    let body = format!(
        "struct F {{ float4 wind; }};\nvoid probe(uint i)\n{{\n    F af; af.wind = float4(0.0, 0.0, a[i].yz);\n    float3 l = 0.0; float fallen = a[i].x;\n    {line}\n    o[i] = float4(q, 0.0, 0.0);\n}}\n"
    );
    let shader = slang_cpu::Shader::new("lean", &body, &[]);
    let sky = sky();
    let (mut wrong, mut wet, mut worst) = (0, 0, 0f32);
    for h in [14.6, 15.5, 16.8] {
        let now = storm(h);
        let amount = f64::from(now.deck.unwrap());
        let places: Vec<DVec3> = valley().collect();
        // The wind the app passes, 0.05 of the low cloud's (air.rs `set_frame`): 5 east, 2 north.
        let fallen: Vec<[f32; 4]> = places.iter().map(|p| [(cloud_over(*p, h, amount, sky).1 - 1350.) as f32, 0.05 * 5., 0.05 * 2., 0.]).collect();
        for (p, q) in places.iter().zip(shader.run(fallen.len(), 1, &fallen)) {
            let (lat, lon, _) = ecef_to_geodetic(*p);
            let (e, n) = east_north(lat, lon);
            let tau = cloud_over(*p + e * f64::from(q[0]) + n * f64::from(q[1]), h, amount, sky).0 as f32;
            // The threshold of `map_main` and the 12 mm/h of `rain_mm_h`.
            let t = ((tau / now.threshold - 1.) / 1.6).clamp(0., 1.);
            let drawn = 12. * now.rain * t * t * (3. - 2. * t);
            let felt = air::rain_mm_h(*p, day::storm_clock(DAY + h * 3600., LON), &now, &sky.0, &sky.1, &sky.2);
            wet += i32::from(drawn > 0. || felt > 0.);
            wrong += i32::from((drawn - felt).abs() > 2.);
            worst = worst.max((drawn - felt).abs());
        }
    }
    println!("{wrong} of {wet} wet places differ by more than 2 mm/h, at most by {worst:.1}");
    assert!(wrong * 50 < wet, "{wrong} of {wet} wet places differ by more than 2 mm/h, at most by {worst:.1}");
}

/// Snow share of an event at a steady temperature, from the rates snow-ice hands out.
fn ground_share() -> impl Fn(f64) -> f64 {
    let file = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("snow-line-{}.json", std::process::id()));
    // From -10 to 10 C in 20 hours at 4 mm/h, one second an hour.
    std::fs::write(&file, r#"{"start_utc_s":0,"seconds_per_second":3600,"center_deg":[40.7,-111.8],"radius_km":10,"hours":[[0,4,-10,0,0,0],[20,4,10,0,0,0]]}"#).unwrap();
    let event = stw_snow_ice::storm::Storm::read(&file).unwrap();
    move |temp_c| {
        let q = event.at((temp_c + 10.).clamp(0., 19.99)).unwrap();
        f64::from(q.rate_mm_h / (q.rate_mm_h + q.rain_mm_h))
    }
}

/// "Rain turns to snow at one height that all layers share": what falls (`day::snow_share`,
/// by date and height) against what reaches the ground (snow-ice, by temperature), from
/// 1,280 to 3,600 m in every month, at one and the same temperature.
#[test]
#[ignore = "bug: two functions snow_share, half snow at 0.75 C (weather day.rs) and at 0.5 C (snow-ice storm.rs), and an event's temperature knows no height (owner weather; proposal in layers/weather/README.md)"]
fn rain_turns_to_snow_at_one_height() {
    // Weather publishes no temperature, so this reads it back from its own share: half snow at
    // 0.75 C, 6.5 C a km (day.rs). With one published function, compare that at `air_c` instead.
    const HALF_C: f64 = 0.75;
    const LAPSE: f64 = 6.5e-3;
    let ground = ground_share();
    let line = |f: &dyn Fn(f64) -> f64| (-300..700).map(|k| f64::from(k) * 10.).find(|z| f(*z) >= 0.5).unwrap();
    let (mut worst_m, mut worst_share) = (0f64, 0f64);
    for month in 0..12 {
        // The middle of each month of 2013.
        let t = 1_358_208_000. + f64::from(month) * 30.44 * 86_400.;
        let falling = |z: f64| f64::from(day::snow_share(t, LAT, z));
        let air_line = line(&falling);
        let lying = |z: f64| ground(HALF_C - LAPSE * (z - air_line));
        let ground_line = line(&lying);
        let (gap, at) = (128..=360).map(|k| f64::from(k) * 10.).map(|z| ((falling(z) - lying(z)).abs(), z)).fold((0., 0.), |a, b| if b.0 > a.0 { b } else { a });
        println!("month {:2}: falling {air_line:5.0} m, lying {ground_line:5.0} m, {:3.0} m apart; from 1,280 to 3,600 m the shares differ by up to {gap:.2} (at {at:.0} m)", month + 1, ground_line - air_line);
        worst_m = worst_m.max((ground_line - air_line).abs());
        worst_share = worst_share.max(gap);
    }
    assert!(worst_m <= 10. && worst_share < 0.02, "snow lines {worst_m} m apart, shares by {worst_share:.2}");
}

/// The same with the temperatures the shipped events bring along: at one date and place an
/// event may snow where the date says rain.
#[test]
#[ignore = "bug: an event brings its own temperature, valid at no stated height, and `day::snow_share` ignores it (owner weather; proposal in layers/weather/README.md)"]
fn events_and_the_date_agree_on_snow_or_rain() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut apart = Vec::new();
    for file in ["../snow-ice/tools/thaw.json", "valley.json", "gust.json", "front/snow.json"] {
        let event = stw_snow_ice::storm::Storm::read(&root.join(file)).unwrap();
        // The world instants of the event, ten hours at most.
        let text = std::fs::read_to_string(root.join(file)).unwrap();
        let start: f64 = text.split("\"start_utc_s\"").nth(1).unwrap().trim_start_matches([':', ' ']).split(',').next().unwrap().trim().parse().unwrap();
        for z in [1280., 2000., 2800., 3600.] {
            let gap = (0..150_000).map(|s| start + 0.25 * f64::from(s)).filter_map(|t| event.at(t).map(|q| (q, t))).filter(|(q, _)| q.rate_mm_h + q.rain_mm_h > 0.1)
                .map(|(q, t)| (q.rate_mm_h / (q.rate_mm_h + q.rain_mm_h) - day::snow_share(t, LAT, z)).abs()).fold(0., f32::max);
            println!("{file} at {z} m: snow shares differ by up to {gap:.2}");
            if gap > 0.1 { apart.push(format!("{file} at {z} m by {gap:.2}")); }
        }
    }
    assert!(apart.is_empty(), "{apart:?}");
}

#[path = "../../../tools/slang_cpu.rs"]
mod slang_cpu;
