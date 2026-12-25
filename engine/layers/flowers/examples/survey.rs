//! What the placement puts on the ground at given spots (CPU only): community, elevation, plants
//! per m2, leaf area and flower area by species. `cargo run -p stw-flowers --example survey -- DOY LAT,LON ...`

use glam::DVec2;
use stw_ecology::CommunityField;
use stw_ecology::alpine::{plant_share, wood_share};
use stw_flowers::mesh::{LODS, VARIANTS, build, projected};
use stw_flowers::place::{WINDOW, WINDOW_SHIFT, build_window, place};
use stw_flowers::species::{Habitat, SPECIES, bloom, elevation, habitat};
use stw_planet_shape::{cube::normal_to_key, normal_from_geodetic};
use stw_procgen_core::noise::LatticePoint;
use stw_terrain::Terrain;

const R_M: f64 = 20.0;

fn main() {
    let mut args = std::env::args().skip(1);
    let doy: f32 = args.next().and_then(|a| a.parse().ok()).expect("DOY LAT,LON ...");
    let t = Terrain::open_for_day(Some(doy as u32)).expect("terrain pages");
    let field = CommunityField::load(&CommunityField::default_dir()).expect("community field");
    let albedo = |la: f64, lo: f64| t.albedo.as_ref().and_then(|s| s.at_normal(normal_from_geodetic(la.to_radians(), lo.to_radians()), 32)).map(|(c, _)| c);
    // how often the potential vegetation says forest where the 30 m albedo of the day shows open plants
    let (mut wooded, mut open, mut bare) = (0, 0, 0);
    let (mut meadow, mut n) = (0, 0);
    for y in 0..80 {
        for x in 0..80 {
            let (la, lo) = (40.5700 + 0.0002 * y as f64, -111.6300 + 0.00028 * x as f64);
            let (k, _) = normal_to_key(normal_from_geodetic(la.to_radians(), lo.to_radians()), 32);
            let s = field.community_at(LatticePoint { face: k.face, i: k.i, j: k.j, sub: [0.0; 2] }, 18);
            let Some(h) = stw_ecology::communities().get(s.ids[0] as usize).and_then(|c| habitat(&c.name)) else { continue };
            let Some(c) = albedo(la, lo) else { continue };
            n += 1;
            meadow += (h == Habitat::Meadow) as u32;
            if matches!(h, Habitat::Aspen | Habitat::Forest) {
                let (w, p) = (wood_share(c, 0.0), plant_share(c));
                if p < 0.5 { bare += 1 } else if w < 0.35 { open += 1 } else { wooded += 1 }
            }
        }
    }
    println!("Albion Basin, {n} points: community map meadow {meadow}; aspen or forest where the 30 m albedo of the day shows trees {wooded}, open plants {open}, bare {bare}");
    // projected flower and leaf area of a plant seen from 80 degrees
    let area: Vec<[f32; 2]> = (0..SPECIES.len())
        .map(|k| {
            let a: Vec<[f32; 2]> = (0..VARIANTS).map(|v| projected(&build(k, v, LODS - 1), 80f32.to_radians())).collect();
            [0, 1].map(|c| a.iter().map(|x| x[c]).sum::<f32>() / VARIANTS as f32)
        })
        .collect();
    for a in args {
        let (lat, lon) = a.split_once(',').expect("LAT,LON");
        let (lat, lon): (f64, f64) = (lat.parse().unwrap(), lon.parse().unwrap());
        let (k, _) = normal_to_key(normal_from_geodetic(lat.to_radians(), lon.to_radians()), 32);
        let c = |x: u32| (x as i64 >> WINDOW_SHIFT) - WINDOW as i64 / 2;
        let win = build_window(&t, &field, doy, (k.face, c(k.i), c(k.j)));
        let s = field.community_at(LatticePoint { face: k.face, i: k.i, j: k.j, sub: [0.0; 2] }, 18);
        let h = t.height_at_key(k.face, k.i as u64, k.j as u64, DVec2::ZERO, 18).0;
        if let Some(c) = albedo(lat, lon) {
            println!("\n{a} albedo {c:.3?} wood {:.2} plants {:.2}", wood_share(c, 0.0), plant_share(c));
        }
        println!("{a} day {doy}, {h:.0} m");
        for (id, w) in [(s.ids[0], s.w0_q8), (s.ids[1], 255 - s.w0_q8)] {
            if let Some(c) = stw_ecology::communities().get(id as usize) {
                println!("  {:3.0} % {} -> {:?}", w as f32 / 2.55, c.name, habitat(&c.name));
            }
        }
        let (_, plants) = place(&t, &win, None, (k.face, k.i as u64, k.j as u64), R_M);
        let m2 = (std::f64::consts::PI * R_M * R_M) as f32;
        let (mut lai, mut fl, mut hsum) = (0.0, 0.0, 0.0);
        for (q, sp) in SPECIES.iter().enumerate() {
            let of: Vec<_> = plants.iter().filter(|p| p.info[0] == q as u32).collect();
            let s2: f32 = of.iter().map(|p| p.pos[3] * p.pos[3]).sum::<f32>() / m2;
            hsum += of.iter().map(|p| p.pos[3] * sp.stem_m).sum::<f32>();
            lai += s2 * area[q][1];
            fl += s2 * area[q][0];
            println!(
                "  {:6} bloom {:.2} elev {:.2} | {:5.2} plants/m2 | leaf {:.3} flower {:.4} m2/m2",
                sp.code, bloom(sp, doy, h as f32), elevation(sp, h as f32), of.len() as f32 / m2, s2 * area[q][1], s2 * area[q][0]
            );
        }
        let n = plants.len().max(1) as f32;
        println!("  total {:.2} plants/m2, projected leaf area {lai:.2}, flower {fl:.4}, mean stem {:.2} m", plants.len() as f32 / m2, hsum / n);
    }
}
