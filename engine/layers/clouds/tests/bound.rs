//! `bound::RayBound` never cuts a cloud: wherever a column read up to one refetch distance behind
//! a sample has a layer at the sample's height, the sample lies between the ray's bounds.
mod common;
use stw_clouds::bound::{Lag, RayBound, elevation_azimuth};
use stw_clouds::clipmap::CellRange;
use stw_clouds::density::{cloud_column, east_north};
use stw_clouds::pass::CloudSettings;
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
    for h in [1300.0, 3000.0, 14_000.0, 60_000.0, 200_000.0, 400_000.0] {
        let (mut layers, mut outside, mut samples) = (0u32, 0u32, 0u32);
        for far_steps in [24, 128] {
            let lag = Lag::new(&CloudSettings { far_steps, ..CloudSettings::default() });
            for (lat, lon) in [(40.6f64, -111.8f64), (31.0, -108.0), (45.2, 0.02), (62.0, 179.9), (-20.0, 77.0)] {
                let (la, lo) = (lat.to_radians(), lon.to_radians());
                let slop = 1000.0;
                let bound = RayBound::new(&cells, la, lo, slop, lag);
                for _ in 0..150 {
                    // anywhere within the slop of the table's place
                    let (la, lo) = (la + (unit() - 0.5) * slop / 6.4e6, lo + (unit() - 0.5) * slop / 6.4e6);
                    let cam = WGS84.geodetic_to_ecef(la, lo, h);
                    let (e, n) = east_north(la, lo);
                    // towards a point of the cloud layer up to the horizon and beyond
                    let (az, arc) = (unit() * std::f64::consts::TAU, unit().powi(2) * (0.06 + (h / 3.2e6).sqrt()));
                    let r = cam.length() - h + 14_000.0 * unit();
                    let flat = n * az.cos() + e * az.sin();
                    let to = (e.cross(n) * arc.cos() + flat * arc.sin()) * r - cam;
                    let (far, d) = (to.length(), to.normalize());
                    let (sin_el, a) = elevation_azimuth(la, lo, d);
                    let range = bound.range(h, sin_el, a);
                    for k in 0..120 {
                        let t = if k % 2 == 0 { far * (0.8 + 0.4 * unit()) } else { 1.3 * far * unit() };
                        let (_, _, z) = WGS84.ecef_to_geodetic(cam + d * t);
                        if z < 0.0 {
                            continue;
                        }
                        let col = cloud_column(cam + d * (t - lag.at(t) * unit()).max(0.0), s);
                        let here = col.layers.iter().any(|l| l.cover > 0.0 && l.water_path_g_m2 > 0.0 && z > l.base_m && z < l.top_m);
                        let inside = range.is_some_and(|(a, b)| t >= a && t <= b);
                        samples += 1;
                        layers += u32::from(here);
                        outside += u32::from(!inside);
                        assert!(inside || !here, "{far_steps} steps, lat {lat} lon {lon} h {h}: layer at {t:.0} m, height {z:.0} m, outside {range:?}");
                    }
                }
            }
        }
        println!("camera {h} m: {samples} samples, {layers} in a layer, {outside} outside the bound");
        assert!(layers > samples / 50 && outside > samples / 50, "the test must see both sides");
    }
}
