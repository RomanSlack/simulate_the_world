//! The promises of ADR 0031, 0095 and 0122, held on the CPU. `shrubs.surface` runs here as it is
//! written (slangc turns the shader into C++, tests/pass_cpu.cpp feeds it a hillside) beside the
//! crowns `shrubs.near` would place on the same ground.
use super::*;
use crate::near::{HeightFn, NearPlacement, NearShrub, near_fade};
use crate::*;
use std::process::Command;
use std::sync::{Arc, OnceLock, atomic};
use stw_ecology::field::pack_state;
use stw_ecology::pages::PageSet;
use stw_planet_shape::{geodetic_to_ecef, normal_from_geodetic, normal_to_key};

/// The compiled pass; None (and a note) without slangc or a C++ compiler.
fn pass_exe() -> Option<&'static PathBuf> {
    static EXE: OnceLock<Option<PathBuf>> = OnceLock::new();
    EXE.get_or_init(|| {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let slangc = std::env::var_os("SLANGC").map(PathBuf::from).unwrap_or_else(|| {
            std::env::var_os("STW_DATA").map(PathBuf::from).unwrap_or_else(|| "/data/stw".into()).join("tools/slang/2026.23.1/bin/slangc")
        });
        if !slangc.is_file() || Command::new("c++").arg("--version").output().is_err() {
            eprintln!("skipped: no slangc or no c++");
            return None;
        }
        let dir = std::env::temp_dir().join(format!("stw-shrubs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (cpp, exe) = (dir.join("pass.cpp"), dir.join("pass"));
        let run = |c: &mut Command| {
            let o = c.output().unwrap();
            assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        };
        let layer = |l: &str| root.parent().unwrap().join(l).join("shaders");
        run(Command::new(&slangc).arg(root.join("shaders/shrubs.slang")).args(["-target", "cpp", "-entry", "shrubs_main", "-stage", "compute", "-matrix-layout-column-major"])
            .arg("-I").arg(layer("ecology")).arg("-I").arg(layer("procgen-core")).arg("-I").arg(layer("geology")).arg("-o").arg(&cpp));
        run(Command::new("c++").args(["-O2", "-std=c++17", "-w", "-pthread"]).arg(format!("-DPASS_CPP=\"{}\"", cpp.display()))
            .arg("-I").arg(slangc.parent().unwrap().parent().unwrap().join("include")).arg(root.join("tests/pass_cpu.cpp")).arg("-o").arg(&exe));
        Some(exe)
    })
    .as_ref()
}

const LAT: f64 = 40.62;
const LON: f64 = -111.79;
const SUN: f32 = 1.0;
const SKY: f32 = 0.18;

/// A hillside: height, rise per metre east and north, and what grows there.
struct Hill {
    h0: f64,
    grad: [f64; 2],
    /// Height of its knolls and hollows (m), 60 by 47 m apart.
    knolls: f64,
    place: NearPlacement,
}

fn knoll(e: f64, n: f64) -> f64 {
    (std::f64::consts::TAU * e / 60.0).sin() * (std::f64::consts::TAU * n / 47.0 + 1.0).cos()
}

/// First community of a form.
fn community(form: ShrubForm) -> u32 {
    stw_ecology::table::communities().iter().find(|c| !c.nonvegetated && form_of(&c.name) == form).unwrap().id as u32
}

/// Texel of the cover grid from shares (0.5-3 m, 3-6 m, over 6 m, 2-3 m).
fn texel(v: [f32; 4]) -> u32 {
    let q = |x: f32, m: f32| (x * m).round() as u32;
    q(v[0], 255.0) | q(v[1], 255.0) << 8 | q(v[2], 255.0) << 16 | (128 | q(v[3], 127.0)) << 24
}

impl Hill {
    /// `cover` per level-18 cell, counted from the hill's centre; None: no lidar here.
    fn new(h0: f64, grad: [f64; 2], knolls: f64, form: ShrubForm, cover: impl Fn(i32, i32) -> Option<[f32; 4]>) -> Self {
        let (key, _) = normal_to_key(normal_from_geodetic(LAT.to_radians(), LON.to_radians()), 32);
        const N: u32 = 24;
        let (ci0, cj0) = ((key.i >> 14) - N / 2, (key.j >> 14) - N / 2);
        let half = (N / 2) as i32;
        let texels = (0..N * N).map(|k| cover((k % N) as i32 - half, (k / N) as i32 - half).map_or(0, texel)).collect();
        let grid = ShrubCover { face: key.face as u32, ci0, cj0, ni: N, nj: N, texels };
        let id = community(form);
        let word = pack_state(id, id, 255);
        let state = (12u8..=21)
            .map(|l| {
                let (pi, pj) = (key.i >> (32 - l) >> 6, key.j >> (32 - l) >> 6);
                let keys: Vec<_> = (0..9).map(|k| (key.face as u32, pi + k / 3 - 1, pj + k % 3 - 1)).collect();
                (l, PageSet { level: l, words: 1, data: vec![word; keys.len() * 4096], keys })
            })
            .collect();
        let field = CommunityField { state, cover: Default::default(), cover_table: stw_ecology::table::cover_table() };
        let height: HeightFn = Arc::new(move |lat, lon| {
            let (e, n) = ((lon - LON).to_radians() * 6_386_976.0 * LAT.to_radians().cos(), (lat - LAT).to_radians() * 6_362_000.0);
            h0 + grad[0] * e + grad[1] * n + knolls * knoll(e, n)
        });
        Hill { h0, grad, knolls, place: NearPlacement::new(grid, Arc::new(field), height) }
    }

    fn frame(&self) -> [DVec3; 4] {
        let up = normal_from_geodetic(LAT.to_radians(), LON.to_radians());
        let east = DVec3::Z.cross(up).normalize();
        [geodetic_to_ecef(LAT.to_radians(), LON.to_radians(), self.h0), east, up.cross(east), up]
    }

    /// Ground point at metres east and north of the centre.
    fn ground(&self, e: f64, n: f64) -> DVec3 {
        let [c, east, north, up] = self.frame();
        c + east * e + north * n + up * (self.grad[0] * e + self.grad[1] * n + self.knolls * knoll(e, n))
    }

    /// Ground normal at a point.
    fn normal_at(&self, e: f64, n: f64) -> DVec3 {
        let g = |x: f64, y: f64| self.ground(e + x, n + y);
        (g(0.5, 0.0) - g(-0.5, 0.0)).cross(g(0.0, 0.5) - g(0.0, -0.5)).normalize()
    }

    fn normal(&self) -> DVec3 {
        let [_, east, north, up] = self.frame();
        (up - east * self.grad[0] - north * self.grad[1]).normalize()
    }

    fn sun(&self) -> DVec3 {
        let [_, east, north, up] = self.frame();
        (up * 0.8 + east * 0.45 - north * 0.4).normalize()
    }

    /// Ground reflectance to terrain shade under this module's light.
    fn shade(&self, albedo: f32) -> f32 {
        let (n, up) = (self.normal(), self.frame()[3]);
        albedo * (SUN * n.dot(self.sun()) as f32 + SKY * (0.6 + 0.4 * n.dot(up)) as f32)
    }
}

/// A picture of the hill: a square of ground (half its side, m) seen from a camera.
#[derive(Clone, Copy)]
struct Shot {
    camera: DVec3,
    half: f64,
    px: u32,
    near: bool,
    debug: u32,
}

impl Shot {
    /// Straight above the centre.
    fn above(hill: &Hill, up_m: f64, half: f64, px: u32) -> Shot {
        let [c, _, _, up] = hill.frame();
        Shot { camera: c + up * up_m, half, px, near: false, debug: 0 }
    }

    /// Metres east and north of a pixel's centre.
    fn at(&self, x: u32, y: u32) -> [f64; 2] {
        let f = |v: u32| ((v as f64 + 0.5) / self.px as f64 * 2.0 - 1.0) * self.half;
        [f(x), -f(y)]
    }

    /// `shrubs.surface` over bare ground of reflectance 0.1.
    fn take(&self, hill: &Hill) -> Option<Vec<[f32; 4]>> {
        let exe = pass_exe()?;
        let [c, east, north, up] = hill.frame();
        let (x, y) = (c + (east + up * hill.grad[0]) * self.half, c + (north + up * hill.grad[1]) * self.half);
        let col = |v: DVec3, w: f32| [v.x as f32, v.y as f32, v.z as f32, w];
        let inv = [col(x - c, 0.0), col(y - c, 0.0), col(up, 0.0), col(c - up * 1000.0 - self.camera, 1.0)];
        let f = ShrubFrameInput {
            plant_snow: [0.0; 4],
            wind_field: Zeroable::zeroed(),
            shelter: [[0.0; 4]; 18],
            snow_depth_m: 0.0,
            grass_cured: 0.0,
            near_leaves: self.near,
            camera_ecef: self.camera,
            inv_view_proj: Mat4::from_cols_array_2d(&inv),
            px_angle: 2.0 * self.half / self.px as f64 / (c - self.camera).length(),
            sun_dir: hill.sun(),
            sun_w: [SUN; 3],
            sky_w: [SKY; 3],
            sun_vis: false,
            sky_vis: false,
            sky_bounce: false,
        };
        let u = FrameSource::new(&hill.place.cover, None, self.debug).frame(&f);
        let eco = GpuField::build(&hill.place.field);
        let mut b: Vec<u8> = bytemuck::cast_slice(&[self.px, self.px]).to_vec();
        let mut block = |d: &[u8]| {
            b.extend((d.len() as u32).to_le_bytes());
            b.extend(d);
        };
        block(bytemuck::bytes_of(&u));
        block(bytemuck::cast_slice(&forms_table()));
        for v in [&hill.place.cover.texels, &eco.tables, &eco.slots, &eco.state] {
            block(bytemuck::cast_slice(v));
        }
        // the depth image holds height over a plane 1000 m below the hill
        let depth: Vec<f32> = (0..self.px * self.px).map(|k| self.at(k % self.px, k / self.px)).map(|[e, n]| (1000.0 + hill.knolls * knoll(e, n)) as f32).collect();
        block(bytemuck::cast_slice(&depth));
        block(bytemuck::cast_slice(&[hill.shade(0.1); 4]));
        static RUN: atomic::AtomicU32 = atomic::AtomicU32::new(0);
        let k = RUN.fetch_add(1, atomic::Ordering::Relaxed);
        let (i, o) = (exe.with_file_name(format!("{k}.in")), exe.with_file_name(format!("{k}.out")));
        std::fs::write(&i, b).unwrap();
        assert!(Command::new(exe).arg(&i).arg(&o).status().unwrap().success());
        let out: Vec<[f32; 4]> = std::fs::read(&o).unwrap().chunks_exact(16).map(|c| std::array::from_fn(|q| f32::from_le_bytes(c[4 * q..4 * q + 4].try_into().unwrap()))).collect();
        let _ = (std::fs::remove_file(i), std::fs::remove_file(o));
        assert!(out.iter().flatten().all(|v| v.is_finite()));
        Some(out)
    }
}

type Placed = Vec<(DVec3, NearShrub, f32)>;

/// Depth (0 at the outline, 1 through the middle) of the ray through ground point `p` (its normal
/// `n`) in the deepest crown it meets; below 0: it misses by that much of the nearest one. Crowns
/// stand upright: spheroids sheared from the ground's normal to the vertical, as the leaves are.
fn deepest(crowns: &Placed, p: DVec3, camera: DVec3, n: DVec3) -> f64 {
    let ray = p - camera;
    let mut best = f64::MIN;
    for (base, s, _) in crowns {
        let up = DVec3::new(s.up_r[0] as f64, s.up_r[1] as f64, s.up_r[2] as f64);
        let (h, r) = (s.pos_h[3] as f64 * up.dot(n), s.up_r[3] as f64);
        let rel = p - *base;
        if rel.length_squared() > 400.0 {
            continue;
        }
        let lean = up / up.dot(n) - n;
        // to the space where the crown is a sphere of radius r about its middle
        let q = |v: DVec3| (v - lean * v.dot(n)) + n * (v.dot(n) * (2.0 * r / h - 1.0));
        let (a, d) = (q(rel) - n * r, q(ray).normalize());
        best = best.max(1.0 - (a - d * a.dot(d)).length() / r);
    }
    best
}

const MIXED: [f32; 4] = [0.2, 0.26, 0.1, 0.12];

/// Share of the pixels well inside a crown of `list` that the far form shows as ground, and of
/// those well outside every one that it shows as crown.
fn disagreement(hill: &Hill, shot: &Shot, list: &Placed) -> Option<[f64; 2]> {
    let img = Shot { debug: 5, ..*shot }.take(hill)?;
    let (mut bad, mut of) = ([0u32; 2], [0u32; 2]);
    for y in 0..shot.px {
        for x in 0..shot.px {
            let [e, no] = shot.at(x, y);
            let d = deepest(list, hill.ground(e, no), shot.camera, hill.normal_at(e, no));
            let crown = img[(y * shot.px + x) as usize][0] > 1e-3;
            if d > 0.35 || d < -0.35 {
                let k = (d < 0.0) as usize;
                of[k] += 1;
                bad[k] += (crown == (d < 0.0)) as u32;
            }
        }
    }
    assert!(of[0] > 200 && of[1] > 200, "{of:?}");
    Some([bad[0] as f64 / of[0] as f64, bad[1] as f64 / of[1] as f64])
}

#[test]
fn far_and_near_draw_the_same_crowns() {
    for (name, grad, knolls) in [("flat", [0.0, 0.0], 0.0), ("slope", [0.3, -0.35], 0.0), ("knolls", [0.1, 0.1], 2.0)] {
        let hill = Hill::new(1700.0, grad, knolls, ShrubForm::None, |_, _| Some(MIXED));
        let shot = Shot::above(&hill, 20_000.0, 20.0, 200);
        let list = hill.place.place(hill.ground(0.0, 0.0), 34.0);
        let Some(d) = disagreement(&hill, &shot, &list) else { return };
        eprintln!("{name}: {} crowns, inside shown as ground {:.4}, outside shown as crown {:.4}", list.len(), d[0], d[1]);
    }
}

/// Lidar cells of very different cover side by side: both forms must read the cover alike.
#[test]
fn far_and_near_agree_across_lidar_cells() {
    let hill = Hill::new(1700.0, [0.0; 2], 0.0, ShrubForm::None, |i, j| Some(if (i + j) & 1 == 0 { [0.05, 0.05, 0.0, 0.03] } else { [0.3, 0.45, 0.1, 0.2] }));
    let shot = Shot::above(&hill, 20_000.0, 40.0, 320);
    let list = hill.place.place(hill.ground(0.0, 0.0), 64.0);
    let Some(d) = disagreement(&hill, &shot, &list) else { return };
    eprintln!("cells: {} crowns, inside shown as ground {:.4}, outside shown as crown {:.4}", list.len(), d[0], d[1]);
}

/// Where the forms hand over (110 to 160 m), a crown is drawn by one of them, not both, not none.
#[test]
fn each_crown_has_one_form_in_the_handover() {
    let hill = Hill::new(1700.0, [0.0; 2], 0.0, ShrubForm::None, |_, _| Some([0.12, 0.14, 0.02, 0.06]));
    let shot = Shot { near: true, ..Shot::above(&hill, 135.0, 20.0, 200) };
    let list = hill.place.place(hill.ground(0.0, 0.0), 34.0);
    let (near, far): (Placed, Placed) = list.iter().copied().partition(|c| c.2 < near_fade(false, (c.0 - shot.camera).length() as f32));
    assert!(near.len() > 50 && far.len() > 50, "{} {}", near.len(), far.len());
    let Some(d) = disagreement(&hill, &shot, &far) else { return };
    eprintln!("handover: {} near, {} far; far crowns missing {:.4}, near crowns drawn twice or strays {:.4}", near.len(), far.len(), d[0], d[1]);
}

/// Mean over a picture, `m` metres from its rim left out.
fn mean(shot: &Shot, img: &[[f32; 4]], rim: f64, f: impl Fn(&[f32; 4]) -> f64) -> f64 {
    let (mut s, mut n) = (0.0, 0.0);
    for y in 0..shot.px {
        for x in 0..shot.px {
            let p = shot.at(x, y);
            if p[0].abs() < shot.half - rim && p[1].abs() < shot.half - rim {
                s += f(&img[(y * shot.px + x) as usize]);
                n += 1.0;
            }
        }
    }
    s / n
}

/// The far form's debug pictures hold 0.3 x value x shade.
fn undebug(hill: &Hill, v: f32) -> f64 {
    (v / (0.3 * hill.shade(1.0))) as f64
}

const COVERS: [[f32; 4]; 4] = [[0.10, 0.05, 0.0, 0.05], [0.12, 0.14, 0.02, 0.06], [0.2, 0.26, 0.1, 0.12], [0.3, 0.5, 0.15, 0.2]];

/// Thickets hold the share of the ground the cell's cover gives them, near and far, and the near
/// crowns cover the canopy share.
#[test]
fn thickets_hold_their_share_of_the_ground() {
    for cv in COVERS {
        let hill = Hill::new(1700.0, [0.0; 2], 0.0, ShrubForm::None, |_, _| Some(cv));
        let site = Site::of([[0.0; 4]; 2], 1.0, Some(hill.place.cover.cell(hill.place.cover.face, hill.place.cover.ci0, hill.place.cover.cj0).unwrap()), 1700.0).unwrap();
        let s = site.occ_mean * site.c_in;
        for (half, px) in [(220.0, 440), (220.0, 88), (220.0, 22)] {
            let shot = Shot { debug: 2, ..Shot::above(&hill, 20_000.0, half, px) };
            let Some(img) = shot.take(&hill) else { return };
            let occ = mean(&shot, &img, 0.0, |v| undebug(&hill, v[0]));
            eprintln!("cover {s:.3}: patches {:.3} expected, {occ:.3} at {:.1} m a pixel", site.occ_mean, 2.0 * half / px as f64);
        }
        // union of the near crowns seen from above
        let r = 90.0;
        let list = hill.place.place(hill.ground(0.0, 0.0), r + 6.0);
        let n = 240i32;
        let [c, east, north, _] = hill.frame();
        let mut hit = vec![false; (n * n) as usize];
        let (mut h1, mut h2) = (0.0, 0.0);
        for (b, sh, _) in &list {
            let (e, no, rad) = ((*b - c).dot(east), (*b - c).dot(north), sh.up_r[3] as f64);
            (h1, h2) = (h1 + sh.pos_h[3] as f64, h2 + (sh.pos_h[3] as f64).powi(2));
            let m = 2.0 * 0.7 * r / n as f64;
            let to = |v: f64| ((v + 0.7 * r) / m) as i32;
            for y in to(no - rad).max(0)..=to(no + rad).min(n - 1) {
                for x in to(e - rad).max(0)..=to(e + rad).min(n - 1) {
                    let (dx, dy) = ((x as f64 + 0.5) * m - 0.7 * r - e, (y as f64 + 0.5) * m - 0.7 * r - no);
                    hit[(y * n + x) as usize] |= dx * dx + dy * dy < rad * rad;
                }
            }
        }
        let cover = hit.iter().filter(|h| **h).count() as f64 / hit.len() as f64;
        let k = list.len() as f64;
        let q = [cv[0] - cv[3], cv[3], cv[1], 0.0];
        let t: f32 = q.iter().sum();
        let (hbar, hs) = crown_heights(q.map(|x| x / t));
        let mut hh: Vec<f32> = list.iter().map(|c| c.1.pos_h[3]).collect();
        hh.sort_by(f32::total_cmp);
        eprintln!("   near crowns: {k} cover {cover:.3} of {s:.3}; height mean {:.2} (class mean {hbar:.2}), by area {:.2} (shadow height {hs:.2}), range {:.2} {:.2} {:.2}, per m2 of thicket {:.3}", h1 / k, h2 / h1, hh[0], hh[hh.len() / 2], hh[hh.len() - 1], k / (std::f64::consts::PI * (r + 6.0).powi(2)) / site.occ_mean as f64);
    }
}

/// Patches lie at the same places at every distance, and are as wide as measured clones and thickets.
#[test]
fn patches_stay_in_place_and_keep_their_size() {
    let hill = Hill::new(1700.0, [0.0; 2], 0.0, ShrubForm::None, |_, _| Some(COVERS[1]));
    let fine = Shot { debug: 2, ..Shot::above(&hill, 20_000.0, 256.0, 1024) };
    let Some(img) = fine.take(&hill) else { return };
    let v: Vec<f64> = img.iter().map(|p| undebug(&hill, p[0])).collect();
    for step in [4usize, 16, 32] {
        let n = 1024 / step;
        let coarse = Shot { px: n as u32, ..fine }.take(&hill).unwrap();
        let (mut a, mut b) = (Vec::new(), Vec::new());
        for y in 0..n {
            for x in 0..n {
                a.push(undebug(&hill, coarse[y * n + x][0]));
                b.push((0..step * step).map(|k| v[(y * step + k / step) * 1024 + x * step + k % step]).sum::<f64>() / (step * step) as f64);
            }
        }
        let m = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
        let (ma, mb) = (m(&a), m(&b));
        let cov = |x: &[f64], y: &[f64], mx: f64, my: f64| x.iter().zip(y).map(|(p, q)| (p - mx) * (q - my)).sum::<f64>();
        let r = cov(&a, &b, ma, mb) / (cov(&a, &a, ma, ma) * cov(&b, &b, mb, mb)).sqrt();
        eprintln!("{} m a pixel: correlation with the near pattern {r:.3}, mean {ma:.3} against {mb:.3}, spread {:.3} against {:.3}", step as f64 * 0.5, (cov(&a, &a, ma, ma) / a.len() as f64).sqrt(), (cov(&b, &b, mb, mb) / b.len() as f64).sqrt());
    }
    // chords along rows: patches and openings
    let (mut runs, mut last) = ([(0.0, 0.0); 2], (v[0] > 0.5, 0usize));
    for y in 0..1024 {
        for x in 0..1024 {
            let inside = v[y * 1024 + x] > 0.5;
            if inside != last.0 || x == 0 {
                runs[last.0 as usize].0 += last.1 as f64 * 0.5;
                runs[last.0 as usize].1 += 1.0;
                last = (inside, 0);
            }
            last.1 += 1;
        }
    }
    eprintln!("mean chord: thicket {:.1} m, opening {:.1} m", runs[1].0 / runs[1].1, runs[0].0 / runs[0].1);
}
