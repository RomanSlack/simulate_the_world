//! What the broadleaf passes send, by view: `STW_ASPEN=1 cargo test --release -p stw-trees-broadleaf
//! --test cb_count -- --ignored --nocapture`. A twin of the choices in `set_frame` on flat ground.
use glam::DVec3;
use stw_trees_broadleaf::{crown::{VARIANTS, library}, place::*, species::{QUAKING_ASPEN, SPECIES}};

#[test]
#[ignore]
fn count() {
    let lib = library();
    for (k, c) in lib.iter().enumerate().take(0) {
        let a = &c.arch;
        println!("ARCH {k} sp {} h {:.1} leaves {} bark tris {:?} verts {:?}", a.species, a.height_m, c.leaves.len(), a.bark.each_ref().map(|m| m.triangles()), a.bark.each_ref().map(|m| m.vertices.len()));
    }
    let load = |d: &str| stw_ecology::CommunityField::load(&stw_ecology::CommunityField::default_dir().join(d));
    println!("fields {:?}", std::fs::read_dir(stw_ecology::CommunityField::default_dir()).map(|d| d.flatten().map(|e| e.file_name()).collect::<Vec<_>>()));
    // name, lat, lon, heading, pitch, eye, vertical fov, height px, sun azimuth and elevation (degrees)
    for (name, lat, lon, head, pitch, eye, fov, hpx, saz, sel) in [
        ("backlit", 40.695578, -111.858071, 262.0, 12.0, 2.0, 60.0, 1080.0, 293.0, 10.0),
        ("tele", 40.701214, -111.858794, 200.0, 1.0, 2.0, 15.0, 1080.0, 245.0, 60.0),
        ("olympus", 40.6560, -111.7900, 95.0, -8.0, 300.0, 45.0, 1080.0, 280.0, 25.0),
        ("top", 40.6260, -111.6424, 0.0, -30.0, 700.0, 50.0, 1080.0, 220.0, 68.0),
        ("inside", 40.632404, -111.642418, 20.0, 4.0, 1.7, 50.0, 1080.0, 220.0, 68.0),
        ("edge", 40.626465, -111.641441, 20.0, 6.0, 1.7, 50.0, 1080.0, 220.0, 68.0),
    ] {
        let Ok(mut field) = load("valley") else { println!("no field"); return };
        if stw_ecology::clones::groves_on() { field.merge(load("dive").unwrap()); }
        let g = |_: f64, _: f64| 0.0;
        let trees = place(&field, lat, lon, 3000.0, &g);
        let anchor = stw_planet_shape::geodetic_to_ecef(f64::to_radians(lat), f64::to_radians(lon), 0.0);
        let enu = stw_planet_shape::ellipsoid::enu_basis(stw_planet_shape::ellipsoid::normal_from_geodetic(f64::to_radians(lat), f64::to_radians(lon)));
        let dir = |az: f64, el: f64| { let (a, e) = (az.to_radians(), el.to_radians()); DVec3::new(a.sin() * e.cos(), a.cos() * e.cos(), e.sin()) };
        let (fw, sun) = (dir(head, pitch), dir(saz, sel));
        let right = fw.cross(DVec3::Z).normalize();
        let up = right.cross(fw);
        let (ty, tx) = ((fov * 0.5f64).to_radians().tan(), (fov * 0.5f64).to_radians().tan() * 16.0 / 9.0);
        let planes = [(fw * tx + right), (fw * tx - right), (fw * ty + up), (fw * ty - up)].map(|p| p.normalize());
        let px_angle = 2.0 * ty / hpx;
        let sr = sun.cross(DVec3::Z).normalize();
        let su = sun.cross(sr);
        let mut n = [0usize; 4]; // in 3 km, visible, casting, casting and visible
        let mut bark = [[0usize; 2]; 6]; // per px class: trees, tris
        let mut leaf = [[0.0f64; 4]; 2]; // camera, sun: needed, submitted now, submitted with quarter steps, trees
        let mut sunbark = 0usize;
        let mut inner = 0usize;
        for t in &trees {
            let k = (t.species as u32 * VARIANTS + t.look[0] % VARIANTS) as usize;
            let (c, a) = (&lib[k], &lib[k].arch);
            let scale = (t.height_m / a.height_m) as f64;
            let rel = enu.transpose() * (t.base - anchor) - DVec3::new(0.0, 0.0, eye);
            let asp = a.species == QUAKING_ASPEN;
            if asp && clone_rank(t.look[3]) >= clone_keep(rel.length()) { continue; }
            n[0] += 1;
            if (rel.dot(sr)).abs() < 922.0 && rel.dot(su).abs() < 922.0 { inner += 1; }
            let h = t.height_m as f64;
            let p = rel + DVec3::Z * 0.5 * h;
            let r = a.bound_r as f64 * scale;
            let vis = planes.iter().all(|q| q.dot(p) >= -r);
            let rs = r + 3.0;
            let casts = p.dot(sr).abs().max(p.dot(su).abs()) <= 256.0 + rs && planes.iter().all(|q| q.dot(p) + 1024.0 * (-q.dot(sun)).max(0.0) >= -rs);
            let px = h / p.length().max(1e-3) / px_angle;
            if px < 1.0 { continue; }
            n[1] += vis as usize; n[2] += casts as usize; n[3] += (vis && casts) as usize;
            let nl = c.leaves.len() as f64;
            let full = nl * scale.min(1.0).powi(2);
            let mut add = |s: usize, want: f64| {
                let need = want.clamp(24f64.min(full), full);
                let kk = (1.02 * want).max(25.0).min(full + 1.0);
                let l = (nl / kk).log2().max(0.0);
                leaf[s][0] += need;
                leaf[s][1] += (nl / l.floor().exp2()).min(nl);
                leaf[s][2] += (nl / ((4.0 * l).floor() / 4.0).exp2()).min(nl);
                leaf[s][3] += 1.0;
            };
            if vis {
                let share = if asp { (5.0 * a.crown_r.x * a.crown_r.z / (a.height_m * a.height_m)).min(1.0) as f64 } else { 1.0 };
                add(0, share * px * px);
                let lod = if px > 350.0 { 0 } else if px > 70.0 { 1 } else { 2 };
                let class = [4.0, 10.0, 25.0, 70.0, 350.0].iter().filter(|&&e| px > e).count();
                bark[class][0] += 1;
                bark[class][1] += a.bark[lod].triangles();
            }
            if casts {
                add(1, full * (SPECIES[a.species as usize].blade_m as f64 / 0.42).powi(2));
                sunbark += a.bark[2].triangles();
            }
        }
        println!("VIEW {name}: placed {} thinned to {} visible {} casting {} both {} in inner ring {inner}", trees.len(), n[0], n[1], n[2], n[3]);
        println!("  leaves (needed, submitted, quarter steps, trees) camera {:.0?} sun {:.0?}", leaf[0], leaf[1]);
        println!("  bark tris by px class <4 <10 <25 <70 <350 more: {bark:?}; sun bark tris {sunbark}");
    }
}
