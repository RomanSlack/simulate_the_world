//! planet-shape-0005 acceptance tests against GeographicLib GeoidEval
//! (fixture written by tools/make_geoid_fixture.py). Skipped when the EGM2008
//! grid is not installed under $STW_DATA.

use stw_planet_shape::geoid::{GeoidGrid, default_grid_path, geoid_n, global_grid};

struct Ref {
    name: String,
    lat: f64,
    lon: f64,
    cubic: f64,
    bilinear: f64,
}

fn fixture() -> Vec<Ref> {
    include_str!("fixtures/geoid_egm2008.csv")
        .lines()
        .filter(|l| !l.starts_with('#') && !l.starts_with("name"))
        .map(|l| {
            let v: Vec<&str> = l.split(',').collect();
            let f = |k: usize| v[k].parse::<f64>().unwrap();
            Ref {
                name: v[0].to_string(),
                lat: f(1),
                lon: f(2),
                cubic: f(3),
                bilinear: f(4),
            }
        })
        .collect()
}

fn grid() -> Option<&'static GeoidGrid> {
    let g = global_grid();
    if g.is_none() {
        eprintln!(
            "skipping: no EGM2008 grid at {}",
            default_grid_path().display()
        );
    }
    g
}

/// `STW_SKIP_GPU=1` keeps the tests off the GPU.
fn skip_gpu() -> bool {
    use std::io::Write;
    let skip = std::env::var("STW_SKIP_GPU").is_ok_and(|v| v == "1");
    if skip {
        // Not eprintln: the test harness hides that when a test passes.
        let _ = writeln!(std::io::stderr(), "skipped, not tested: STW_SKIP_GPU=1 ({})", std::thread::current().name().unwrap_or("?"));
    }
    skip
}

/// Same data, same bilinear scheme: identical to GeoidEval -l (printed to
/// 0.1 mm), which checks the loader, the indexing and the pole handling.
#[test]
fn bilinear_matches_geoideval() {
    let Some(g) = grid() else { return };
    assert_eq!((g.width, g.height), (8640, 4321));
    for r in fixture() {
        let n = g.n_bilinear(r.lat, r.lon);
        assert!(
            (n - r.bilinear).abs() < 1.5e-4,
            "{}: {n} vs {}",
            r.name,
            r.bilinear
        );
    }
}

/// Our bicubic (Catmull-Rom) is within 0.01 m of GeoidEval's cubic (a
/// different 12-point fit on the same posts) at every fixture point.
#[test]
fn bicubic_within_1cm_of_geoideval() {
    if grid().is_none() {
        return;
    }
    let mut worst = 0.0f64;
    for r in fixture() {
        let n = geoid_n(r.lat.to_radians(), r.lon.to_radians());
        worst = worst.max((n - r.cubic).abs());
        assert!(
            (n - r.cubic).abs() <= 0.01,
            "{}: {n} vs {}",
            r.name,
            r.cubic
        );
    }
    eprintln!("bicubic vs GeoidEval cubic: worst {worst:.4} m");
}

/// The shader reproduces the CPU interpolation on the same (5') grid to
/// within f32 rounding, at every fixture point including the poles and the
/// antimeridian.
#[test]
fn gpu_matches_cpu_on_same_grid() {
    if skip_gpu() {
        return;
    }
    let Some(g) = grid() else { return };
    let g5 = g.subsample(2);
    let probe = match stw_planet_shape::gpu::GeoidProbe::new(&g5) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("skipping GPU part: {e}");
            return;
        }
    };
    let refs = fixture();
    let normals: Vec<glam::Vec3> = refs
        .iter()
        .map(|r| {
            stw_planet_shape::normal_from_geodetic(r.lat.to_radians(), r.lon.to_radians()).as_vec3()
        })
        .collect();
    for bicubic in [false, true] {
        let gpu = probe.run(&normals, bicubic);
        for (r, n) in refs.iter().zip(&gpu) {
            let cpu = if bicubic {
                g5.n_bicubic(r.lat, r.lon)
            } else {
                g5.n_bilinear(r.lat, r.lon)
            };
            assert!(
                (*n as f64 - cpu).abs() < 2e-3,
                "{} bicubic {bicubic}: {n} vs {cpu}",
                r.name
            );
        }
    }
}

#[test]
fn salt_lake_valley_values() {
    if grid().is_none() {
        return;
    }
    let tp = geoid_n(40.5958f64.to_radians(), (-111.7311f64).to_radians());
    assert!((tp + 16.06).abs() < 0.01, "Twin Peaks N = {tp}");
}
