//! planet-shape-0002 acceptance tests: geodetic conversions against the
//! 60-digit mpmath reference in tests/fixtures/geodetic_wgs84.csv (generated
//! by tools/make_geodetic_fixture.py), plus a 10^6-point round trip.

use glam::DVec3;
use stw_planet_shape::{Ellipsoid, WGS84, ecef_to_geodetic, geodetic_to_ecef};

struct Row {
    lat: f64,
    lon: f64,
    h: f64,
    xyz: DVec3,
    tlat: f64,
    tlon: f64,
    th: f64,
    proj_xyz: DVec3,
}

fn fixture() -> Vec<Row> {
    let text = include_str!("fixtures/geodetic_wgs84.csv");
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.starts_with("lat"))
        .map(|l| {
            let v: Vec<f64> = l.split(',').map(|s| s.parse().unwrap()).collect();
            Row {
                lat: v[0],
                lon: v[1],
                h: v[2],
                xyz: DVec3::new(v[3], v[4], v[5]),
                tlat: v[6],
                tlon: v[7],
                th: v[8],
                proj_xyz: DVec3::new(v[9], v[10], v[11]),
            }
        })
        .collect()
}

/// Position error, metres, between two geodetic triples (lat, lon in degrees).
fn geodetic_err_m(e: &Ellipsoid, a: (f64, f64, f64), b: (f64, f64, f64)) -> f64 {
    let lat = a.0.to_radians();
    let m = e.meridian_radius(lat) + a.2;
    let n = (e.prime_vertical_radius(lat) + a.2) * lat.cos();
    let dlon = ((b.1 - a.1 + 540.0) % 360.0) - 180.0;
    let dlat_m = (b.0 - a.0).to_radians() * m;
    let dlon_m = dlon.to_radians() * n.abs();
    (dlat_m * dlat_m + dlon_m * dlon_m + (b.2 - a.2) * (b.2 - a.2)).sqrt()
}

fn check_against_fixture(e: &Ellipsoid) -> (f64, f64) {
    let (mut fwd, mut inv) = (0.0f64, 0.0f64);
    for r in fixture() {
        let p = e.geodetic_to_ecef(r.lat.to_radians(), r.lon.to_radians(), r.h);
        fwd = fwd.max((p - r.xyz).length());
        let (lat, lon, h) = e.ecef_to_geodetic(r.xyz);
        inv = inv.max(geodetic_err_m(
            e,
            (r.tlat, r.tlon, r.th),
            (lat.to_degrees(), lon.to_degrees(), h),
        ));
    }
    (fwd, inv)
}

#[test]
fn agrees_with_mpmath_reference_within_1um() {
    let rows = fixture();
    assert_eq!(rows.len(), 1000);
    let (fwd, inv) = check_against_fixture(&WGS84);
    eprintln!("vs mpmath: forward max {fwd:.3e} m, inverse max {inv:.3e} m");
    // f64 spacing at 1e8 m is 1.5e-8 m, so the forward error floor there is
    // about 2e-8 m; 1 um is the contract.
    assert!(fwd < 1e-6, "forward {fwd}");
    assert!(inv < 1e-6, "inverse {inv}");
}

#[test]
fn agrees_with_proj_forward() {
    // PROJ 9.8.1 `cart +ellps=WGS84`, an independent implementation (forward
    // only: its inverse is a one-step approximation, 0.19 m off at 1e7 m).
    let worst = fixture()
        .iter()
        .map(|r| {
            (geodetic_to_ecef(r.lat.to_radians(), r.lon.to_radians(), r.h) - r.proj_xyz).length()
        })
        .fold(0.0f64, f64::max);
    assert!(worst < 1e-6, "{worst}");
}

#[test]
fn wrong_ellipsoid_is_detected() {
    // Known-offset injection: GRS80 differs from WGS84 only in 1/f
    // (298.257222101), which moves the poles by 0.105 mm. The fixture check
    // must catch it.
    let grs80 = Ellipsoid::new(6_378_137.0, 298.257_222_101);
    let (fwd, _) = check_against_fixture(&grs80);
    assert!(fwd > 5e-5 && fwd < 2e-4, "GRS80 vs WGS84 forward {fwd}");
}

/// Small deterministic generator (SplitMix64) so the test needs no crates.
struct SplitMix(u64);
impl SplitMix {
    fn next_f64(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
    }
}

/// `planet-shape/geodetic_roundtrip_err_m`: geodetic -> ECEF -> geodetic ->
/// ECEF, distance between the two ECEF points, 10^6 points, heights -11 km to
/// 10^7 m (log-uniform above 1 mm), uniform on the sphere, plus both poles and
/// the antimeridian.
pub fn roundtrip_max_err(n: usize) -> f64 {
    let mut rng = SplitMix(0x5354_5732_3032_3631);
    let mut worst = 0.0f64;
    for i in 0..n {
        let lat = match i % 1000 {
            0 => std::f64::consts::FRAC_PI_2,
            1 => -std::f64::consts::FRAC_PI_2,
            _ => (rng.next_f64() * 2.0 - 1.0).asin(),
        };
        let lon = match i % 1000 {
            2 | 3 => std::f64::consts::PI * if i % 2 == 0 { 1.0 } else { -1.0 },
            _ => (rng.next_f64() * 2.0 - 1.0) * std::f64::consts::PI,
        };
        let h = if rng.next_f64() < 0.2 {
            -11_000.0 * rng.next_f64()
        } else {
            10f64.powf(-3.0 + 10.0 * rng.next_f64())
        };
        let p = geodetic_to_ecef(lat, lon, h);
        let (lat2, lon2, h2) = ecef_to_geodetic(p);
        worst = worst.max((geodetic_to_ecef(lat2, lon2, h2) - p).length());
    }
    worst
}

#[test]
fn roundtrip_1e6_points_within_1um() {
    let e = roundtrip_max_err(1_000_000);
    eprintln!("roundtrip max {e:.3e} m");
    assert!(e < 1e-6, "{e}");
}
