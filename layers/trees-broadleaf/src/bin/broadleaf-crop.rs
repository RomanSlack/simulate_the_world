//! Crops ecology's community field pages to a box around a point, so the live engine can
//! load the Valley View without the full 2 GB AOI field:
//! `broadleaf-crop LAT LON RADIUS_M IN_DIR OUT_DIR`. Pure subset: same pages, same words.
use stw_ecology::PageSet;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (lat, lon, r): (f64, f64, f64) = (a[1].parse().unwrap(), a[2].parse().unwrap(), a[3].parse().unwrap());
    let (inp, out) = (std::path::Path::new(&a[4]), std::path::Path::new(&a[5]));
    std::fs::create_dir_all(out).unwrap();
    let n = stw_planet_shape::ellipsoid::normal_from_geodetic(lat.to_radians(), lon.to_radians());
    let (k21, _) = stw_planet_shape::cube::normal_to_key(n, 21);
    // 4.4 m leaves at 40.7 N (generous: the box is only a crop).
    let span21 = (r / 4.0).ceil() as i64;
    for kind in ['S', 'C'] {
        for level in 12u8..=21 {
            let p = inp.join(format!("{kind}{level:02}.pages"));
            if !p.exists() {
                continue;
            }
            let ps = PageSet::read(&p).unwrap();
            let sh = 21 - level as i64;
            let page = stw_ecology::PAGE as i64;
            let lo = |c: u32| ((c as i64 - span21) >> sh) / page;
            let hi = |c: u32| ((c as i64 + span21) >> sh) / page;
            let mut keys = Vec::new();
            let mut data = Vec::new();
            for (idx, &(f, pi, pj)) in ps.keys.iter().enumerate() {
                if f == k21.face as u32 && (lo(k21.i)..=hi(k21.i)).contains(&(pi as i64)) && (lo(k21.j)..=hi(k21.j)).contains(&(pj as i64)) {
                    keys.push((f, pi, pj));
                    data.extend_from_slice(&ps.data[idx * ps.page_words()..(idx + 1) * ps.page_words()]);
                }
            }
            println!("{kind}{level:02}: {} of {} pages", keys.len(), ps.keys.len());
            PageSet { level: ps.level, words: ps.words, keys, data }.write(&out.join(format!("{kind}{level:02}.pages"))).unwrap();
        }
    }
}
