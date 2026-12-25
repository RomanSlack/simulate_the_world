//! What the storm promises (ADR 0110, and 0057 for rain and snow): one storm per world date,
//! rain under the cloud that feeds it, wet ground only after rain, no jumps, dry clear days.
use glam::DVec3;
use stw_clouds::{CloudNoise, CloudParams, Snapshot, snapshot::winter_deck};
use stw_planet_shape::geodetic_to_ecef;
use stw_weather::{air, day};

const LAT: f64 = 40.7;
const LON: f64 = -111.86;
/// Local midnight, 2012-06-25.
const DAY: f64 = 1_340_582_400. - LON * 240.;

fn storm(hour: f64) -> day::Now {
    day::at(DAY + hour * 3600., LAT, LON, 40., "storm")
}

fn sky() -> (Snapshot, CloudParams, CloudNoise) {
    let params = CloudParams { fine_shapes: true, ..CloudParams::default() };
    (winter_deck("wasatch-shower").unwrap(), params, CloudNoise::new(&stw_clouds::layer_seed(stw_clouds::NP_WORLD_SEED)))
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
        (now, clock.to_bits(), air::rain_mm_h(eye, clock, &now, &deck, &params, &noise).to_bits(), day::snow_share(t, LAT, 2500.).to_bits())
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
        [("deck", q.deck.unwrap()), ("rain", q.rain), ("wet", q.wet), ("mist", q.mist), ("fog", q.fog), ("haze", q.haze)]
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
    assert_eq!(air::cloud_tau_near(eye, &clear, &params), 0.);
    // Even in the storm's hours there is no rain without a cloud.
    assert!(valley().all(|p| air::rain_mm_h(p, 0., &storm(16.), &clear, &params, &noise) == 0.));
    // Fair-weather decks are too thin to rain on a usual day.
    for id in ["winter-broken", "winter-overcast"] {
        assert!(air::cloud_tau_near(eye, &winter_deck(id).unwrap(), &params) < usual.threshold, "{id}");
    }
}

/// The optical depth of the storm's cloud over a point of the ground, summed here.
fn cloud_over(p: DVec3, clock: f64, amount: f64, deck: &Snapshot, params: &CloudParams, noise: &CloudNoise) -> f64 {
    let (lat, lon, h) = stw_planet_shape::ecef_to_geodetic(p);
    let up = stw_planet_shape::normal_from_geodetic(lat, lon);
    let mut c = deck.column(lat.to_degrees(), lon.to_degrees());
    for l in &mut c.layers {
        l.cover *= amount;
        l.cover_lod0 *= amount;
        l.water_path_g_m2 *= amount;
    }
    let (lo, hi) = (c.layers[0].base_m, c.layers[1].top_m.max(c.layers[0].top_m));
    let dz = (hi - lo) / 60.;
    (0..60)
        .map(|k| {
            let z = lo + (f64::from(k) + 0.5) * dz;
            let mut low = c;
            low.layers[2].cover = 0.;
            low.layers[2].cover_lod0 = 0.;
            dz * f64::from(stw_clouds::density::density_at(p + up * (z - h), lat, lon, z, &low, clock, 150., params, noise).sigma_t_per_m)
        })
        .sum()
}

#[test]
fn rain_falls_from_the_cloud_upwind_that_can_feed_it() {
    let (deck, params, noise) = sky();
    let mut rains = 0;
    for h in [14.6, 15.5, 16.8] {
        let now = storm(h);
        let clock = day::storm_clock(DAY + h * 3600., LON);
        for p in valley() {
            let mm = air::rain_mm_h(p, clock, &now, &deck, &params, &noise);
            // The shaft leans with the low cloud's wind, 5 m/s east and 2 north.
            let (lat, lon, _) = stw_planet_shape::ecef_to_geodetic(p);
            let (e, n) = stw_clouds::density::east_north(lat, lon);
            let tau = |fallen: f64| cloud_over(p - (e * 5. + n * 2.) * air::rain_lean_s(fallen), clock, now.deck.unwrap().into(), &deck, &params, &noise);
            // The base lies between those of the two decks.
            let depth = [1210., 1800., 2500., 3350.].map(tau);
            let most = depth.into_iter().fold(0., f64::max);
            assert!(mm == 0. || most > 0.8 * f64::from(now.threshold), "{mm} mm/h under a depth of {most:.0} at {h} h");
            rains += i32::from(mm > 0.);
        }
        // None above the base.
        assert!(valley().all(|p| air::rain_mm_h(p * (1. + 6000. / p.length()), clock, &now, &deck, &params, &noise) == 0.));
    }
    assert!((60..1000).contains(&rains), "rain at {rains} of 1200 places");
    let q = storm(11.);
    assert!(valley().all(|p| air::rain_mm_h(p, day::storm_clock(DAY + 11. * 3600., LON), &q, &deck, &params, &noise) == 0.));
}

/// The drops at the eye and the shaft drawn there come from one place: the lean of
/// `rain_at` in air.slang, read from the shader text and run on the CPU.
#[test]
fn drops_lean_like_the_drawn_shafts() {
    let src = include_str!("../shaders/air.slang");
    let from = src.find("float2 q = l.xy - af.wind.zw").expect("rain_at finds the source of a drop");
    let line = &src[from..from + src[from..].find(';').unwrap() + 1];
    let body = format!(
        "struct F {{ float4 wind; }};\nvoid probe(uint i)\n{{\n    F af; af.wind = float4(0.0, 0.0, a[i].yz);\n    float3 l = 0.0; float fallen = a[i].x;\n    {line}\n    o[i] = float4(q, 0.0, 0.0);\n}}\n"
    );
    // Winds of 5 and 2 m/s (af.wind holds 0.05 of them), falls to 2.5 km.
    let a: Vec<[f32; 4]> = (0..26).map(|k| [100. * k as f32, 0.25, 0.1, 0.]).collect();
    for (r, q) in a.iter().zip(slang_cpu::Shader::new("lean", &body, &[]).run(a.len(), 1, &a)) {
        let s = air::rain_lean_s(f64::from(r[0]));
        let off = (f64::from(q[0]) + 5. * s).hypot(f64::from(q[1]) + 2. * s);
        // A tenth of a texel of the sky map (400 m).
        assert!(off < 40., "{off:.0} m apart after a fall of {} m", r[0]);
    }
}

#[path = "../../../tools/slang_cpu.rs"]
mod slang_cpu;

/// Snow turns to rain at one height: the snowpack's own rule (snow-ice, by temperature) and
/// the falling snow's (by date and height) put the half and half point in one place.
#[test]
fn the_snow_line_is_one_height() {
    let file = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("snow-line.json");
    // Temperature climbs from -5 to 5 C in ten hours, one second an hour, at 4 mm/h.
    std::fs::write(&file, r#"{"start_utc_s":0,"seconds_per_second":3600,"center_deg":[40.7,-111.8],"radius_km":10,"hours":[[0,4,-5,0,0,0],[10,4,5,0,0,0]]}"#).unwrap();
    let pack = stw_snow_ice::storm::Storm::read(&file).unwrap();
    let melt_c = (0..1000).map(|k| f64::from(k) * 0.01).find(|t| { let q = pack.at(*t).unwrap(); q.rain_mm_h >= q.rate_mm_h }).unwrap() - 5.;
    for month in 0..12 {
        let t = DAY + f64::from(month) * 30.4 * 86_400.;
        let share = |z: f64| day::snow_share(t, LAT, z);
        assert!((0..600).all(|k| share(f64::from(k) * 10. + 10.) >= share(f64::from(k) * 10.)), "more rain higher up");
        let Some(line) = (-300..900).map(|k| f64::from(k) * 10.).find(|z| share(*z) >= 0.5) else { continue };
        // Temperature falls 6.5 C a km, so this many metres separate the two rules.
        let half_width = (0..900).map(|k| line + f64::from(k) * 10.).find(|z| share(*z) >= 1.).unwrap() - line;
        assert!(half_width < 250., "a mixed zone {half_width} m deep above {line} m");
    }
    // `snow_share` is half at 0.75 C.
    assert!((melt_c - 0.75).abs() * 1000. / 6.5 < 60., "snow-ice melts at {melt_c} C");
}
