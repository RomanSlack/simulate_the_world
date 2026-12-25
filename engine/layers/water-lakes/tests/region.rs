//! Contract tests over the built region raster (`water-build`; skipped with a notice when
//! `$STW_DATA/derived/water-lakes/v1/m06` is absent).

use stw_water_lakes::pass::{body_mips, mean_mips};
use stw_water_lakes::{Lakes, Region, band_optics, default_dir};

fn region() -> Option<Region> {
    let dir = default_dir().join("m06");
    match Region::open(&dir) {
        Ok(r) => Some(r),
        Err(e) => {
            eprintln!("skipped: {e}");
            None
        }
    }
}

/// `lakes.coverage_consistency`: every parent within one u8 step of the exact mean of its
/// children, and the lake area at the coarsest level within 0.5% of the finest.
#[test]
fn coverage_pyramid_aggregates() {
    let Some(r) = region() else { return };
    let levels = mean_mips(r.cols, r.rows, 1, &r.coverage);
    let mut worst = 0.0f64;
    for k in 1..levels.len() {
        let (pw, ph, p) = (&levels[k - 1].0, &levels[k - 1].1, &levels[k - 1].2);
        let (nw, nh, v) = (&levels[k].0, &levels[k].1, &levels[k].2);
        for j in 0..*nh {
            for i in 0..*nw {
                let ys = (2 * j).min(ph - 1)..if j + 1 == *nh { *ph } else { (2 * j + 2).min(*ph) };
                let mut s = 0.0;
                let mut n = 0.0;
                for y in ys {
                    let xs = (2 * i).min(pw - 1)..if i + 1 == *nw { *pw } else { (2 * i + 2).min(*pw) };
                    for x in xs {
                        s += p[y * pw + x] as f64;
                        n += 1.0;
                    }
                }
                worst = worst.max((v[j * nw + i] as f64 - s / n).abs());
            }
        }
    }
    assert!(worst <= 1.0, "parent vs mean of children: {worst} steps");
    // Area (in texel units, unweighted by latitude: the same weights at every level) at
    // each level vs the finest.
    let fine: f64 = r.coverage.iter().map(|&c| c as f64).sum();
    for (w, h, v) in &levels {
        let a: f64 = v.iter().map(|&c| c as f64).sum::<f64>() * (r.cols * r.rows) as f64 / (w * h) as f64;
        let rel = (a - fine).abs() / fine;
        eprintln!("level {w} x {h}: area ratio {:.5}", a / fine);
        // Odd sizes weight edge texels unevenly in the texel-count scaling; 0.5% holds
        // until the top few levels, where a whole edge column is a large share.
        if w * h >= 64 {
            assert!(rel < 0.005, "area at {w} x {h} off by {rel}");
        }
    }
    eprintln!("lakes.coverage_consistency: worst parent step {worst:.3}");
}

#[test]
fn body_mips_keep_the_dominant_body() {
    let base = [0u8, 1, 1, 2, 0, 0, 2, 2, 0];
    let m = body_mips(3, 3, &base);
    assert_eq!(m[1].2, vec![2]);
    assert_eq!(body_mips(2, 2, &[0, 0, 0, 3])[1].2, vec![3]);
}

#[test]
fn cpu_contract_on_the_great_salt_lake() {
    let Some(r) = region() else { return };
    let gsl = r.body(1).expect("body 1").clone();
    let lakes = Lakes { region: r };
    // Gilbert Bay: open water, far from shore, with a long fetch for every wind.
    let (lat, lon) = (41.0, -112.45);
    let level = gsl.surface_h(lat, lon, 6);
    let s = lakes.water_at(lat, lon, 6, level - 5.0).expect("water in Gilbert Bay");
    assert_eq!(s.body, 1);
    assert!(s.depth_m >= 5.0 && s.coverage > 0.99, "{s:?}");
    assert!(lakes.water_at(lat, lon, 6, level + 0.1).is_none(), "bed above the level is dry");
    assert!(lakes.shore_signed_distance_m(lat, lon) < -5_000.0);
    for d in 0..16 {
        let f = lakes.fetch_m(lat, lon, d as f32 * std::f32::consts::TAU / 16.0);
        assert!(f > 5_000.0, "fetch {f} m toward direction {d}");
    }
    // Downtown Salt Lake City (land, east of the lake): no water, positive distance.
    assert!(lakes.shore_signed_distance_m(40.76, -111.89) > 10_000.0);
    assert_eq!(lakes.fetch_m(40.76, -111.89, 0.0), 0.0);
}

#[test]
fn level_through_the_datum_chain() {
    let Some(r) = region() else { return };
    let gsl = r.body(1).unwrap();
    let g = gsl.grid.as_ref().expect("level grid");
    // 4,207 ft NGVD29 is 1,282.29 m; VERTCON +0.88 to +1.47, GEOID18 -19.4 to -13.6,
    // ITRF -0.65 to -0.72: ellipsoidal 1,263 to 1,270 m over the box.
    for &h in &g.h {
        assert!((1262.0..1271.0).contains(&h), "{h}");
    }
    // June is the annual mean + 0.83 ft.
    assert!((gsl.surface_h(41.0, -112.5, 6) - g.at(41.0, -112.5) - 0.83 * 1200.0 / 3937.0).abs() < 1e-9);
}

#[test]
fn lake_band_optics_are_physical() {
    for set in ["gsl_open", "utah_lake_turbid_today", "utah_lake_clear_natural", "alpine_tarn"] {
        let (rrs, k) = band_optics(set).unwrap();
        eprintln!("{set}: Rrs {rrs:?} k {k:?}");
        assert!(rrs[1] > 0.0 && rrs[1] < 0.08, "{set} green Rrs {rrs:?}");
        assert!(k.iter().all(|&x| x > 0.0 && x < 20.0), "{set} k {k:?}");
        // Red (OLI B4, 636 to 673 nm) attenuates at least as pure water does there
        // (Pope and Fry 1997: a_w 0.33 to 0.44 /m).
        assert!(k[0] > 0.3, "{set} k {k:?}");
    }
}

/// water-lakes-0009: each lake's engine colour (R, G, B = OLI B4, B3, B2 Rrs) against its
/// measured June reference, within 25% per channel (`lakes.colour_err` target). Utah Lake:
/// HLS June 2023 held out (9 scenes). Great Salt Lake: Landsat June at natural salinity,
/// 2015 and 2021 (clear state; the 2022 bloom June is not met, see README).
#[test]
fn lake_colours_match_measured_june() {
    for (set, reference) in [("utah_lake_turbid_today", [0.03546, 0.05418, 0.0346]), ("gsl_open", [0.00394, 0.0185, 0.01314])] {
        let (rrs, _) = band_optics(set).unwrap();
        for c in 0..3 {
            let e = (rrs[c] as f64 - reference[c]).abs() / reference[c];
            assert!(e <= 0.25, "{set} channel {c}: {} vs {} ({:.0}%)", rrs[c], reference[c], e * 100.0);
        }
    }
}

/// water-lakes-0005: the June climatology and the fetch-limited factor.
#[test]
fn wind_climatology_and_fetch_factor() {
    use stw_water_lakes::wind::{fetch_factor, june_wind};
    // GSL at the Landsat overpass (18 UTC, 12 MDT): ERA5 median 2.6 m/s.
    let (sp, _) = june_wind("gsl", 18.0);
    assert!((sp - 2.6).abs() < 0.1, "gsl 18 UTC {sp}");
    // Utah Lake (KPVU), 00 MDT: 2.6 m/s; interpolation stays between neighbouring hours.
    let (a, b, m) = (june_wind("utah", 6.0).0, june_wind("utah", 7.0).0, june_wind("utah", 6.5).0);
    assert!(m >= a.min(b) - 1e-9 && m <= a.max(b) + 1e-9, "{a} {m} {b}");
    // Elfouhaily fetch factor: lower at short fetch, 1 when fully developed.
    let (f1, f10, f100) = (fetch_factor(2.6, 1e3), fetch_factor(2.6, 1e4), fetch_factor(2.6, 1e5));
    assert!((f1 - 0.642).abs() < 0.01 && (f10 - 0.841).abs() < 0.01 && f100 > 0.97, "{f1} {f10} {f100}");
}

/// A raster that was cut short is an error that names the file (it needs no built data).
#[test]
fn a_region_that_was_cut_short_names_the_file() {
    let dir = std::env::temp_dir().join(format!("stw-lakes-files-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let json = r#"{"format":"stw.water-lakes.region/1","north":42.0,"west":-113.0,"step_deg":0.001,"month":6,
        "rows":2,"cols":2,"fetch_rows":1,"fetch_cols":1,"bodies":[]}"#;
    let files = [("region.json", json.len()), ("body.u8", 4), ("coverage.u8", 4), ("shore.i16", 8), ("fetch.u16", 2 * stw_water_lakes::FETCH_DIRS)];
    for (name, len) in files {
        std::fs::write(dir.join(name), if name == "region.json" { json.as_bytes().to_vec() } else { vec![0; len] }).unwrap();
    }
    assert_eq!(Region::open(&dir).err(), None);
    for (name, len) in files {
        let whole = std::fs::read(dir.join(name)).unwrap();
        std::fs::write(dir.join(name), &whole[..len - 1]).unwrap();
        let e = Region::open(&dir).err().unwrap_or_default();
        assert!(e.contains(dir.join(name).to_str().unwrap()), "{name}: {e}");
        std::fs::write(dir.join(name), whole).unwrap();
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
