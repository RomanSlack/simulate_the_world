//! `bound::RayBound` never cuts a cloud: wherever a column read up to one refetch distance behind
//! a sample has a layer at the sample's height, the sample lies between the ray's bounds.
mod common;
use stw_clouds::bound::{RayBound, elevation_azimuth, lag_m};
use stw_clouds::clipmap::CellRange;
use stw_clouds::density::{cloud_column, east_north};
use stw_planet_shape::ellipsoid::WGS84;

#[test]
fn ray_bound_keeps_every_layer() {
    let s = common::synthetic();
    let cells = CellRange::from_snapshot(s);
    let mut rng = 0x9e37_79b9u32;
    let mut unit = || {
        rng ^= rng << 13;
        rng ^= rng >> 17;
        rng ^= rng << 5;
        f64::from(rng) / f64::from(u32::MAX)
    };
    let (mut layers, mut outside, mut samples) = (0u32, 0u32, 0u32);
    for (lat, lon) in [(40.6f64, -111.8f64), (31.0, -108.0), (45.2, 0.02), (62.0, 179.9), (-20.0, 77.0)] {
        for h in [1300.0, 3000.0, 8000.0, 14_000.0] {
            let (la, lo) = (lat.to_radians(), lon.to_radians());
            let slop = 1000.0;
            let bound = RayBound::new(&cells, la, lo, h, slop);
            for _ in 0..200 {
                // anywhere within the slop of the table's place
                let (la, lo) = (la + (unit() - 0.5) * slop / 6.4e6, lo + (unit() - 0.5) * slop / 6.4e6);
                let cam = WGS84.geodetic_to_ecef(la, lo, h);
                let (e, n) = east_north(la, lo);
                let (az, el) = (unit() * std::f64::consts::TAU, (unit() * 2.0 - 0.6).powi(3) * 0.5);
                let d = (n * az.cos() + e * az.sin()) * el.cos() + e.cross(n) * el.sin();
                let (sin_el, a) = elevation_azimuth(la, lo, d);
                let range = bound.range(sin_el, a);
                for _ in 0..200 {
                    let t = 700_000.0 * unit().powi(2);
                    let (_, _, z) = WGS84.ecef_to_geodetic(cam + d * t);
                    if z < 0.0 {
                        continue;
                    }
                    let col = cloud_column(cam + d * (t - lag_m(t) * unit()).max(0.0), s);
                    let here = col.layers.iter().any(|l| l.cover > 0.0 && l.water_path_g_m2 > 0.0 && z > l.base_m && z < l.top_m);
                    let inside = range.is_some_and(|(a, b)| t >= a && t <= b);
                    samples += 1;
                    layers += u32::from(here);
                    outside += u32::from(!inside);
                    assert!(inside || !here, "lat {lat} lon {lon} h {h}: layer at {t:.0} m, height {z:.0} m, outside {range:?}");
                }
            }
        }
    }
    println!("{samples} samples, {layers} in a layer, {outside} outside the bound");
    assert!(layers > samples / 20 && outside > samples / 20, "the test must see both sides");
}
