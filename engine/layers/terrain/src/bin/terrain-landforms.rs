//! Writes the generated height pages (levels 19 to 23) of a square of ground outside the lidar (ADR 0350).
//!
//!   terrain-landforms LAT LON N OUT_DIR [name,name or none] [--hide-survey]    N level-19 pages (about 1.1 km) per side
//!
//! `STW_LANDFORMS=OUT_DIR` then shows them in every program that opens the terrain.

use std::path::PathBuf;
use std::time::Instant;

use stw_terrain::landforms::fields::{Fields, Pages};
use stw_terrain::landforms::site::Site;
use stw_terrain::landforms::{self, BASE, Generator, Region};
use stw_terrain::{PageStore, Terrain};

fn main() -> Result<(), String> {
    let mut a: Vec<String> = std::env::args().skip(1).collect();
    let hide = a.iter().position(|x| x == "--hide-survey").map(|k| a.remove(k)).is_some();
    let [lat, lon, n, out, rest @ ..] = &a[..] else {
        return Err("usage: terrain-landforms LAT LON N OUT_DIR [name,name] [--hide-survey]".into());
    };
    let num = |s: &String| s.parse::<f64>().map_err(|e| format!("{s}: {e}"));
    let (lat, lon, n, out) = (num(lat)?, num(lon)?, num(n)? as u32, PathBuf::from(out));
    if std::env::var_os("STW_LANDFORMS").is_some() {
        return Err("unset STW_LANDFORMS: the relief is laid on the measured pages".into());
    }
    let gens: Vec<&Generator> = match rest.first() {
        Some(names) if names == "none" => vec![],
        Some(names) => names.split(',').map(|x| landforms::ALL.iter().chain(landforms::WAITING).find(|g| g.name == x).ok_or(format!("no landform {x}"))).collect::<Result<_, _>>()?,
        None => landforms::ALL.iter().collect(),
    };
    let t = Terrain::open_default()?;
    let (k, _) = stw_planet_shape::normal_to_key(stw_planet_shape::normal_from_geodetic(lat.to_radians(), lon.to_radians()), 32);
    let p = PageStore::key_at(BASE, k.face, k.i.into(), k.j.into());
    let r = Region { face: k.face, pi: p.pi - n / 2, pj: p.pj - n / 2, n };

    let t0 = Instant::now();
    // no map of rock here yet: form-place estimates bare rock and its kind from the slope
    let src = Pages { store: &t.store, rock: |_, _, _| None };
    let fields = Fields::new(&src, r.face, i64::from(r.pi) * 64 - 4, i64::from(r.pj) * 64 - 4, n as usize * 64 + 8);
    println!("fields in {:.1} s", t0.elapsed().as_secs_f64());
    let t0 = Instant::now();
    let levels = landforms::pages(&t, r, &|i, j, f| {
        let s = fields.site(i, j);
        let (kinds, n) = fields.grounds(i, j);
        kinds[..n].iter().for_each(|&(ground, share)| f(&Site { ground, ..s }, share));
    }, &gens, t.ls.state, hide)?;
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    for (level, pages) in &levels {
        landforms::write_level(&out.join(format!("L{level:02}.pages")), *level, pages).map_err(|e| e.to_string())?;
    }
    let names: Vec<_> = gens.iter().map(|g| g.name).collect();
    println!("{r:?} landforms {names:?}: {} pages in {:.1} s", levels.iter().map(|l| l.1.len()).sum::<usize>(), t0.elapsed().as_secs_f64());
    Ok(())
}
