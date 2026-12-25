//! Placement report around a point: `broadleaf-probe LAT LON RADIUS_M [field dir]`.
//! Flat ground (height 0): positions and species only.
use stw_trees_broadleaf::crown::shape_of;
use stw_trees_broadleaf::place::{density_per_ha, place};
use stw_trees_broadleaf::species::SPECIES;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (lat, lon, r): (f64, f64, f64) = (a[1].parse().unwrap(), a[2].parse().unwrap(), a[3].parse().unwrap());
    let dir = a.get(4).map(std::path::PathBuf::from).unwrap_or_else(|| stw_ecology::CommunityField::default_dir().join("dive"));
    let field = stw_ecology::CommunityField::load(&dir).expect("field");
    for (n, d) in density_per_ha() {
        println!("{d:8.1} trees/ha  {n}");
    }
    key_of(lat, lon);
    let t0 = std::time::Instant::now();
    let trees = place(&field, lat, lon, r, &|_: f64, _: f64| 0.0);
    println!("{} trees within {r} m in {:.0} ms", trees.len(), t0.elapsed().as_secs_f64() * 1e3);
    let p0 = stw_planet_shape::geodetic_to_ecef(lat.to_radians(), lon.to_radians(), 0.0);
    let enu = stw_planet_shape::ellipsoid::enu_basis(stw_planet_shape::ellipsoid::normal_from_geodetic(lat.to_radians(), lon.to_radians()));
    let mut by = [0usize; SPECIES.len()];
    let mut near: Vec<(f64, f64, u8, f32, u32)> = trees
        .iter()
        .map(|t| {
            by[t.species as usize] += 1;
            let d = enu.transpose() * (t.base - p0);
            (d.truncate().length(), d.x.atan2(d.y).to_degrees().rem_euclid(360.0), t.species, t.height_m, shape_of(t.species, t.height_m, t.look[0]))
        })
        .collect();
    for (k, n) in by.iter().enumerate() {
        println!("{n:6} {}", SPECIES[k].name);
    }
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (d, az, s, h, v) in near.iter().take(25) {
        println!("{d:7.1} m az {az:5.1}  {:22} {h:5.1} m  shape {v}", SPECIES[*s as usize].name);
    }
    // Nearest riparian trees (species 0 to 3), for picking a creek standpoint.
    for (d, az, s, h, v) in near.iter().filter(|t| t.2 != 4).take(3000) {
        let (e, n) = (d * az.to_radians().sin(), d * az.to_radians().cos());
        println!("riparian {d:7.1} m az {az:5.1}  at {:.6},{:.6}  {:22} {h:5.1} m  shape {v}", lat + n / 111_000.0, lon + e / (111_000.0 * lat.to_radians().cos()), SPECIES[*s as usize].name);
    }
    let inview = near.iter().filter(|t| (t.1 - 156.0).abs() < 33.0).count();
    println!("{inview} trees within heading 156 +- 33 deg");
}

#[allow(dead_code)]
fn key_of(lat: f64, lon: f64) {
    let (k, _) = stw_planet_shape::cube::normal_to_key(stw_planet_shape::ellipsoid::normal_from_geodetic(lat.to_radians(), lon.to_radians()), 21);
    println!("level-21 key face {} i {} j {}", k.face, k.i, k.j);
}
