//! Counts what the cloud passes spend on empty air, on the CPU (no GPU needed):
//! `cargo run --release -p stw-clouds --example cloud_waste -- [clip|rays]`.
//! `clip`: texels the clipmap bakes per frame and how many lie outside every cloud layer.
//! `rays`: primary march steps of the Valley View profile, by what they find.
use glam::{DVec3, EulerRot};
use stw_clouds::bound::{Lag, RayBound, elevation_azimuth};
use stw_clouds::clipmap::{CellRange, ClipPlanner, ClipSettings};
use stw_clouds::density::{cloud_column, density_at};
use stw_clouds::pass::{CloudSettings, REGION_M};
use stw_clouds::{CloudNoise, CloudParams, NP_WORLD_SEED, Snapshot, calibrate, layer_seed};
use stw_planet_shape::ellipsoid::WGS84;

fn load(id: &str, noise: &CloudNoise) -> Snapshot {
    let data = std::path::PathBuf::from(std::env::var_os("STW_DATA").unwrap_or_else(|| "/data/stw".into()));
    let mut s = Snapshot::read_file(&data.join(format!("derived/clouds/snapshots/{id}.stwc"))).expect("snapshot");
    assert!(calibrate::load_cached(&mut s, noise, &data.join("derived/clouds/calibration"), 4), "no calibration cache for {id}");
    s
}

fn clip(s: &Snapshot) {
    let cells = CellRange::from_snapshot(s);
    let shell = stw_clouds::field::shell_heights(s);
    for trim_refresh in [false, true] {
        let set = ClipSettings { trim_refresh, ..ClipSettings::default() };
        println!("trim_refresh {trim_refresh}");
        println!("clipmap, {}: Mtexel per frame over 600 frames at 100 fps after the first full bake", s.id);
        println!("height_km speed_mps  baked  of it outside every layer  valid levels, enabled levels");
        for (h, v) in [(1.5e3, 0.0), (3e3, 0.0), (3e3, 300.0), (10e3, 0.0), (10e3, 1000.0), (50e3, 5000.0), (200e3, 0.0), (1000e3, 0.0)] {
            let mut p = ClipPlanner::new();
            let (mut total, mut empty) = (0u64, 0u64);
            for f in 0..660 {
                let lon = -111.8f64.to_radians() + f as f64 * 0.01 * v / 4.8e6;
                let cam = WGS84.geodetic_to_ecef(40.65f64.to_radians(), lon, h);
                let (jobs, u) = p.plan(&set, cam, h, 0.0021, shell, &cells);
                if f < 60 {
                    continue;
                }
                for j in jobs {
                    let lv = &u.levels[j.level];
                    // a standing camera has only refresh jobs; for a moving one this is all jobs
                    total += j.texels();
                    let dz = f64::from(lv.bake[2]);
                    let out = (j.g0..j.g0 + j.ng).filter(|&g| ((4 * g + 4) as f64) * dz < f64::from(lv.zr[0]) - dz || (4 * g) as f64 * dz > f64::from(lv.zr[1]) + dz).count() as u64;
                    empty += j.texels() / j.ng as u64 * out;
                }
            }
            let k = 1.0 / 600.0 / 1e6;
            println!("{:7.1} {v:8.0}  {:.4}  {:.4}   {:08b} {:08b}", h / 1e3, total as f64 * k, empty as f64 * k, p.stats.valid_mask, p.stats.enabled_mask);
        }
    }
}

/// Roots of the unit ray `d` from `cam` with the ellipsoid of height `z` (NaN: miss).
fn roots(cam: DVec3, d: DVec3, z: f64) -> (f64, f64) {
    let m = DVec3::new(1.0 / (WGS84.a + z), 1.0 / (WGS84.a + z), 1.0 / (WGS84.b + z));
    let (o, d) = (cam * m, d * m);
    let (a, b, c) = (d.dot(d), o.dot(d), o.dot(o) - 1.0);
    let q = (b * b - a * c).sqrt();
    ((-b - q) / a, (-b + q) / a)
}

/// `shell_interval` of march.slang.
fn interval(cam: DVec3, h: f64, d: DVec3, lo: f64, hi: f64, ground: f64) -> (f64, f64) {
    let (b, t, g) = (roots(cam, d, lo), roots(cam, d, hi), roots(cam, d, ground));
    let hits = g.0 > 0.0;
    let down = b.0 > 0.0;
    if h > hi {
        if t.1 > 0.0 { (t.0.max(0.0), if down && hits { b.0 } else { t.1 }) } else { (0.0, -1.0) }
    } else if h >= lo {
        (0.0, if down && hits { b.0 } else { t.1 })
    } else if !hits {
        (b.1.max(0.0), t.1)
    } else {
        (0.0, -1.0)
    }
}

struct Pose {
    name: &'static str,
    lat: f64,
    lon: f64,
    h: f64,
    heading: f64,
    pitch: f64,
    fov_v: f64,
    aspect: f64,
    height_px: f64,
    snap: &'static str,
}

fn rays(noise: &CloudNoise) {
    let p = |name, lat, lon, h, heading, pitch, fov_v, aspect, height_px, snap| Pose { name, lat, lon, h, heading, pitch, fov_v, aspect, height_px, snap };
    let poses = [
        p("owner", 40.701214, -111.858794, 1302.0, 156.0, 2.0, 60.0, 16.0 / 9.0, 1080.0, "era5-2012-06-25T21-blcu"),
        p("up", 40.701214, -111.858794, 1302.0, 156.0, 35.0, 60.0, 16.0 / 9.0, 1080.0, "era5-2012-06-25T21-blcu"),
        p("vv014", 40.684627, -111.79797, 1500.0, 145.63, 14.64, 16.2, 1.494, 1285.0, "era5-2012-06-25T18"),
        p("olympus-air", 40.6560, -111.79, 2100.0, 95.0, -8.0, 45.0, 16.0 / 9.0, 1080.0, "era5-2012-06-25T18"),
    ];
    println!("\nprimary far steps, 128 per ray, 64 x 36 rays; terrain is the ellipsoid at 1,300 m, so low rays run on where a mountain would stop them");
    println!("percent of steps taken until the ray is opaque or done:");
    println!("pose         rays_cloud steps  before_first_layer after_last_layer other_no_layer  layer_but_clear  cloud | before_first_cloud after_last_cloud  column_fetches/ray");
    let mut snaps: std::collections::HashMap<&str, Snapshot> = Default::default();
    for q in &poses {
        let s = snaps.entry(q.snap).or_insert_with(|| load(q.snap, noise));
        let cells = CellRange::from_snapshot(s);
        let shell = stw_clouds::field::shell_heights(s);
        let bound = RayBound::new(&cells, q.lat.to_radians(), q.lon.to_radians(), 1000.0, Lag::new(&CloudSettings { far_steps: 128, ..Default::default() }));
        let (mut b_before, mut b_after, mut b_cut) = (0u64, 0u64, 0u64);
        let par = CloudParams { fine_shapes: true, ..CloudParams::default() };
        let (la, lo) = (q.lat.to_radians(), q.lon.to_radians());
        let cam = WGS84.geodetic_to_ecef(la, lo, q.h);
        let (e, n) = stw_clouds::density::east_north(la, lo);
        let up = e.cross(n);
        let rot = glam::DQuat::from_euler(EulerRot::ZXY, -q.heading.to_radians(), q.pitch.to_radians(), 0.0);
        let t = (q.fov_v.to_radians() * 0.5).tan();
        let pa = 2.0 * t / (q.height_px / 2.0);
        let mut c = [0u64; 8];
        let (mut cloudy, mut total_rays, mut fetches) = (0u64, 0u64, 0u64);
        for iy in 0..36 {
            for ix in 0..64 {
                let x = ((ix as f64 + 0.5) / 32.0 - 1.0) * t * q.aspect;
                let z = (1.0 - (iy as f64 + 0.5) / 18.0) * t;
                let l = rot * DVec3::new(x, 1.0, z).normalize();
                let d = e * l.x + n * l.y + up * l.z;
                let ground = 1300.0f64.min(q.h - 2.0);
                let mut iv = (f64::INFINITY, -1.0f64);
                let mut add = |r: (f64, f64)| {
                    if r.1 > r.0 {
                        iv = (iv.0.min(r.0), iv.1.max(r.1));
                    }
                };
                let g = interval(cam, q.h, d, shell.0, shell.1, ground);
                add((g.0.max(REGION_M[1]), g.1));
                for k in 0..2 {
                    if let Some((a, b)) = cells.query(la, lo, REGION_M[k]) {
                        let r = interval(cam, q.h, d, a.max(shell.0), b.min(shell.1), ground);
                        let near = if k == 0 { 0.0 } else { REGION_M[0] };
                        add((r.0.max(near), r.1.min(REGION_M[k])));
                    }
                }
                let gr = roots(cam, d, ground);
                if gr.0 > 0.0 {
                    iv.1 = iv.1.min(gr.0);
                }
                total_rays += 1;
                if iv.1 <= iv.0 {
                    continue;
                }
                let (ta, len) = (iv.0, iv.1 - iv.0);
                let steps = (len / (ta.max(1.0) * pa).max(1.0)).clamp(4.0, 128.0);
                let ek = len / ta.max(50.0);
                let k = ek.ln_1p();
                let map = |x: f64| ta + len * ((k * x).exp() - 1.0) / ek;
                let j = ((ix * 37 + iy * 17) % 64) as f64 / 64.0;
                let (sin_el, az) = elevation_azimuth(la, lo, d);
                let rb = bound.range(q.h, sin_el, az).unwrap_or((f64::INFINITY, f64::INFINITY));
                let mut kinds = Vec::new();
                let mut trans = 1.0f64;
                let mut c_at = ta;
                fetches += 1;
                let mut col = cloud_column(cam + d * ta, s);
                for i in 0..steps.ceil() as u32 {
                    let (t0, t1) = (map(i as f64 / steps), map(((i + 1) as f64 / steps).min(1.0)));
                    let tt = t0 + (t1 - t0) * j;
                    let pos = cam + d * tt;
                    if (tt - c_at).abs() > (t1 - t0).max(2000.0) {
                        col = cloud_column(pos, s);
                        c_at = tt;
                        fetches += 1;
                    }
                    let (lat, lon, h) = WGS84.ecef_to_geodetic(pos);
                    let spans = col.layers.iter().any(|l| (l.cover > 0.0 || l.cover_lod0 > 0.0) && l.water_path_g_m2 > 0.0 && h > l.base_m && h < l.top_m);
                    let sig = if spans { f64::from(density_at(pos, lat, lon, h, &col, 60.0, tt * pa, &par, noise).sigma_t_per_m) } else { 0.0 };
                    b_before += u64::from(t1 < rb.0);
                    b_after += u64::from(t0 > rb.1);
                    b_cut += u64::from(spans && (t1 < rb.0 || t0 > rb.1));
                    kinds.push(if sig > 0.0 { 2u8 } else { spans as u8 });
                    trans *= (-sig * (t1 - t0)).exp();
                    if trans < 0.01 {
                        break;
                    }
                }
                let first_layer = kinds.iter().position(|&x| x > 0).unwrap_or(kinds.len());
                let last_layer = kinds.iter().rposition(|&x| x > 0).map_or(kinds.len(), |x| x + 1);
                let first_cloud = kinds.iter().position(|&x| x == 2).unwrap_or(kinds.len());
                let last_cloud = kinds.iter().rposition(|&x| x == 2).map_or(kinds.len(), |x| x + 1);
                cloudy += (first_cloud < kinds.len()) as u64;
                c[0] += kinds.len() as u64;
                c[1] += first_layer as u64;
                c[2] += (kinds.len() - last_layer) as u64;
                c[3] += (kinds.iter().filter(|&&x| x == 0).count() - first_layer - (kinds.len() - last_layer)) as u64;
                c[4] += kinds.iter().filter(|&&x| x == 1).count() as u64;
                c[5] += kinds.iter().filter(|&&x| x == 2).count() as u64;
                c[6] += first_cloud as u64;
                c[7] += (kinds.len() - last_cloud) as u64;
            }
        }
        let pc = |x: u64| 100.0 * x as f64 / c[0] as f64;
        println!(
            "{:12} {:9.2} {:6.1} {:12.1} {:14.1} {:14.1} {:14.1} {:8.1} | {:10.1} {:14.1} {:14.1}",
            q.name, cloudy as f64 / total_rays as f64, c[0] as f64 / total_rays as f64, pc(c[1]), pc(c[2]), pc(c[3]), pc(c[4]), pc(c[5]), pc(c[6]), pc(c[7]), fetches as f64 / total_rays as f64
        );
        println!("             ray bound skips {:.1}% of the steps before the first ring with cloud and {:.1}% after the last; steps with a layer it cut: {b_cut}", pc(b_before), pc(b_after));
    }
}

fn main() {
    let noise = CloudNoise::new(&layer_seed(NP_WORLD_SEED));
    let what = std::env::args().nth(1).unwrap_or_default();
    if what != "rays" {
        clip(&load("era5-2012-06-25T18", &noise));
    }
    if what != "clip" {
        rays(&noise);
    }
}
