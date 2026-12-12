//! Standpoint facts for grass-0002: terrain height (ellipsoidal and orthometric), the
//! ecology community and cover around the Valley View standpoint, and the CPU cost of
//! terrain's `height_at_key` (the height grid's source).
//!
//! `grass-probe [LAT LON]` (default the Valley View standpoint, 40.7036 N 111.8910 W).
//! `grass-probe LAT LON AZ_DEG` instead walks transects across a line leaving the point at
//! azimuth AZ (level-19 community, the field grass loads) to locate a community edge.

use std::time::Instant;

use glam::DVec2;
use stw_ecology::{CommunityField, communities};
use stw_planet_shape::cube::normal_to_key;
use stw_planet_shape::normal_from_geodetic;
use stw_procgen_core::noise::LatticePoint;
use stw_terrain::Terrain;

fn main() {
    let a: Vec<f64> = std::env::args().skip(1).filter_map(|s| s.parse().ok()).collect();
    let (lat, lon) = if a.len() >= 2 { (a[0], a[1]) } else { (40.7036, -111.8910) };
    if a.len() >= 3 {
        transects(lat, lon, a[2]);
        return;
    }
    let t = Terrain::open_default().expect("terrain pages");
    for level in [20u8, 24, 26, 28, 32] {
        let (h, n) = t.height_at(lat, lon, level);
        let ortho = stw_planet_shape::to_orthometric(h, lat.to_radians(), lon.to_radians());
        println!("terrain level {level}: h_ell {h:.3} m, orthometric {ortho:.3} m, normal {n:.4}");
    }
    let n = normal_from_geodetic(lat.to_radians(), lon.to_radians());
    let (k, frac) = normal_to_key(n, 32);
    println!("finest key face {} i {} j {} frac {:.3}", k.face, k.i, k.j, frac);
    // timing: a 64 x 64 grid at level-24 spacing (256 finest units)
    let t0 = Instant::now();
    let mut s = 0.0;
    for dj in 0..64u64 {
        for di in 0..64u64 {
            s += t.height_at_key(k.face, k.i as u64 + di * 256, k.j as u64 + dj * 256, DVec2::ZERO, 26).0;
        }
    }
    println!("height_at_key: {:.2} us per sample (mean h {:.2})", t0.elapsed().as_secs_f64() * 1e6 / 4096.0, s / 4096.0);

    let dir = CommunityField::default_dir();
    let f = match CommunityField::load(&dir) {
        Ok(f) => f,
        Err(e) => {
            println!("ecology field not loaded: {e}");
            return;
        }
    };
    let names = communities();
    let name = |id: u16| names.get(id as usize).map_or(format!("id {id}"), |c| c.name.to_string());
    for level in [16u8, 18, 21, 24] {
        let p = LatticePoint { face: k.face, i: k.i, j: k.j, sub: [0.0; 2] };
        let c = f.community_at(p, level);
        let cov = f.stratum_cover(p, level);
        println!("level {level}: {} ({}) w0 {} / {} cover {:?}", name(c.ids[0]), c.ids[0], c.w0_q8, name(c.ids[1]), cov);
    }
    // community tally in a 6 km box around the point, level 21 cells, by distance band
    let mut tally: std::collections::BTreeMap<u16, [u32; 3]> = Default::default();
    let step = 1u32 << (32 - 21);
    let r = 700i64; // level-21 cells of ~4.3 m: about 3 km
    for dj in (-r..=r).step_by(4) {
        for di in (-r..=r).step_by(4) {
            let d = ((di * di + dj * dj) as f64).sqrt() * 4.3;
            let band = if d < 300.0 { 0 } else if d < 1000.0 { 1 } else { 2 };
            let p = LatticePoint { face: k.face, i: (k.i as i64 + di * step as i64) as u32, j: (k.j as i64 + dj * step as i64) as u32, sub: [0.0; 2] };
            let c = f.community_at(p, 21);
            tally.entry(c.ids[0]).or_default()[band] += 1;
        }
    }
    let mut v: Vec<_> = tally.into_iter().collect();
    v.sort_by_key(|(_, n)| std::cmp::Reverse(n[0] + n[1] + n[2]));
    println!("dominant community counts within 300 m / 300 m to 1 km / 1 to 3 km (level 21, every 4th cell):");
    for (id, n) in v.iter().take(12) {
        println!("  {:>5} {:>5} {:>6}  {}", n[0], n[1], n[2], name(*id));
    }
}

fn transects(lat: f64, lon: f64, az: f64) {
    let f = stw_grass::load_field().expect("ecology S19 pages");
    let names = communities();
    let name = |id: u16| names.get(id as usize).map_or(format!("id {id}"), |c| c.name.chars().take(28).collect());
    let (s, c) = az.to_radians().sin_cos();
    let m_lat = 111_132.0;
    let m_lon = 111_320.0 * lat.to_radians().cos();
    for along in [300.0, 1000.0, 2500.0] {
        println!("along {along} m:");
        for perp in (-600..=600).step_by(100) {
            let perp = perp as f64;
            let e = along * s + perp * c;
            let nn = along * c - perp * s;
            let (la, lo) = (lat + nn / m_lat, lon + e / m_lon);
            let n = normal_from_geodetic(la.to_radians(), lo.to_radians());
            let (k, _) = normal_to_key(n, 32);
            let cc = f.community_at(LatticePoint { face: k.face, i: k.i, j: k.j, sub: [0.0; 2] }, 19);
            println!("  perp {perp:>5}: {} / {} w0 {}", name(cc.ids[0]), name(cc.ids[1]), cc.w0_q8);
        }
    }
}
