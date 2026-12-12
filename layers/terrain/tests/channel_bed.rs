//! terrain-0036 contract test (ADR 0033 point 1): how far does terrain stand above the
//! water surface inside wetted channels, per vertex level? Samples the baked river product
//! (`water-rivers`, `$STW_DATA/derived/water-rivers/bake/v1`) at segment midpoints, on the
//! centreline and at +-0.5 of the half width, inside a box (default: Big Cottonwood and
//! Little Cottonwood below and in the canyons, UTM-free: lat/lon), and compares
//! `Terrain::height_at` with the water surface (both WGS84 ellipsoidal).
//!
//!   cargo test --release -p stw-terrain --test channel_bed -- --ignored --nocapture
//!   (env STW_CHANNEL_BOX=S,W,N,E, STW_CHANNEL_EVERY=N, STW_CHANNEL_LIDAR_ONLY=1)
//!
//! Needs the terrain pages and the river product, so it is `#[ignore]` in normal runs.
//!
//! Prints one JSON line: per level relative to the point's data level (data, +1, +3, +6,
//! and fixed coarse levels), the share of points with terrain above the surface by more
//! than 0.05 m and 0.3 m, and the median and p95 of (terrain - surface).
use stw_planet_shape::{ecef_to_geodetic, geodetic_to_ecef, normal_from_geodetic, normal_to_key};
use stw_terrain::Terrain;
use stw_water_rivers::Rivers;

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

fn pct(v: &mut [f64], p: f64) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[((v.len() - 1) as f64 * p).round() as usize]
}

#[test]
#[ignore = "needs $STW_DATA terrain pages and the water-rivers product"]
fn channel_bed() {
    let bx: Vec<f64> = env("STW_CHANNEL_BOX").unwrap_or("40.56,-111.80,40.66,-111.60".into()).split(',').map(|s| s.parse().unwrap()).collect();
    let every: usize = env("STW_CHANNEL_EVERY").map_or(7, |s| s.parse().unwrap());
    let lidar_only = env("STW_CHANNEL_LIDAR_ONLY").is_some();
    let r = Rivers::open(&stw_water_rivers::default_dir()).expect("river product");
    let t = Terrain::open_default().expect("terrain pages");
    let (anchor, east, north) = r.plane_frame();
    // plane (e, n) at surface height h -> lat, lon (the plane is an orthographic projection
    // along the anchor's up, so iterate)
    let to_geo = |e: f64, n: f64, h: f64| {
        let (mut la, mut lo, _) = ecef_to_geodetic(anchor + east * e + north * n);
        for _ in 0..4 {
            let (pe, pn) = r.plane(geodetic_to_ecef(la, lo, h));
            let (la2, lo2, _) = ecef_to_geodetic(anchor + east * (2.0 * e - pe) + north * (2.0 * n - pn));
            let (la1, lo1, _) = ecef_to_geodetic(anchor + east * e + north * n);
            la += la2 - la1;
            lo += lo2 - lo1;
        }
        (la, lo)
    };
    let rel = [0i32, 1, 3, 6];
    let coarse = [14u8, 16, 18, 20];
    let mut d_rel: Vec<Vec<f64>> = vec![Vec::new(); rel.len()];
    let mut d_abs: Vec<Vec<f64>> = vec![Vec::new(); coarse.len()];
    let mut data_levels = std::collections::BTreeMap::new();
    let mut n_pts = 0usize;
    for s in r.segments.iter().step_by(every) {
        let reach = &r.reaches[s.reach() as usize];
        if lidar_only && reach.source != "lidar-v2" {
            continue;
        }
        let (e0, n0, e1, n1) = (s.a[0] as f64, s.a[1] as f64, s.a[2] as f64, s.a[3] as f64);
        let (dx, dy) = (e1 - e0, n1 - n0);
        let l = (dx * dx + dy * dy).sqrt().max(1e-6);
        let hw = s.b[2] as f64;
        let h_surf = 0.5 * (s.b[0] + s.b[1]) as f64;
        let (la, lo) = to_geo(0.5 * (e0 + e1), 0.5 * (n0 + n1), h_surf);
        let (lad, lod) = (la.to_degrees(), lo.to_degrees());
        if lad < bx[0] || lad > bx[2] || lod < bx[1] || lod > bx[3] {
            continue;
        }
        let offs: Vec<f64> = env("STW_CHANNEL_OFFSETS").map_or(vec![-0.5, 0.0, 0.5], |v| v.split(',').map(|x| x.parse().unwrap()).collect());
        for &off in &offs {
            let (e, n) = (0.5 * (e0 + e1) - dy / l * off * hw, 0.5 * (n0 + n1) + dx / l * off * hw);
            let Some(c) = r.channel_at_plane(e, n) else { continue };
            let (la, lo) = to_geo(e, n, c.surface_h);
            let nrm = normal_from_geodetic(la, lo);
            let (key, _) = normal_to_key(nrm, 32);
            let p = t.page_for(key.face, key.i as u64, key.j as u64, 32).level;
            *data_levels.entry(p).or_insert(0usize) += 1;
            for (q, &dl) in rel.iter().enumerate() {
                let v = (p as i32 + dl).min(31) as u8;
                let (h, _) = t.height_at(la.to_degrees(), lo.to_degrees(), v);
                d_rel[q].push(h - c.surface_h);
            }
            for (q, &v) in coarse.iter().enumerate() {
                let (h, _) = t.height_at(la.to_degrees(), lo.to_degrees(), v);
                d_abs[q].push(h - c.surface_h);
            }
            n_pts += 1;
        }
    }
    let stat = |v: &mut Vec<f64>| {
        let over5 = v.iter().filter(|&&x| x > 0.05).count() as f64 / v.len() as f64;
        let over30 = v.iter().filter(|&&x| x > 0.3).count() as f64 / v.len() as f64;
        format!("{{\"above_0.05m\":{over5:.4},\"above_0.3m\":{over30:.4},\"median_m\":{:.3},\"p95_m\":{:.3}}}", pct(v, 0.5), pct(v, 0.95))
    };
    let rel_s: Vec<String> = rel.iter().zip(d_rel.iter_mut()).map(|(d, v)| format!("\"data+{d}\":{}", stat(v))).collect();
    let abs_s: Vec<String> = coarse.iter().zip(d_abs.iter_mut()).map(|(l, v)| format!("\"level{l}\":{}", stat(v))).collect();
    let dl: Vec<String> = data_levels.iter().map(|(l, c)| format!("\"{l}\":{c}")).collect();
    println!("{{\"points\":{n_pts},\"data_levels\":{{{}}},{},{}}}", dl.join(","), rel_s.join(","), abs_s.join(","));
}
