//! The promises of ADR 0031, 0095 and 0122, held on the CPU. `shrubs.surface` runs here as it is
//! written (slangc turns the shader into C++, tests/pass_cpu.cpp feeds it a hillside) beside the
//! crowns `shrubs.near` places on the same ground, and its leaves (tests/near_cpu.slang).
//!
//! Held elsewhere: curing dates, constants shared with the shader, sagebrush steppe (`lib.rs`), a
//! placement's rasters (`near.rs`), leaf sizes across levels (tests/shading.rs).
//! Not held here, and why:
//! - near conifers and `trees-broadleaf`'s oak keep out of the thickets (ADR 0095 points 3 and 4):
//!   wiring in the app (`taken`, `leave`), which no CPU test builds;
//! - 16% sagebrush cover and its fades (point 5): `SAGE_ON` is false, nothing is drawn;
//! - geology writes the over 6 m share as tree cover (ADR 0031 point 2): this layer reads the lidar
//!   itself since ADR 0095, the field build is a data step;
//! - darks, hue against photos (ADR 0122 points 1 and 3): judged in pictures, not numbers a rule gives.
use super::*;
use crate::near::{HeightFn, NearPlacement, NearShrub, near_fade};
use crate::*;
use std::process::Command;
use std::sync::{Arc, OnceLock, atomic};
use stw_ecology::field::pack_state;
use stw_ecology::pages::PageSet;
use stw_planet_shape::{geodetic_to_ecef, normal_from_geodetic, normal_to_key};

/// A shader's entry point as a program: slangc turns it into C++, `tests/<main>` runs it. None (and a
/// note) without slangc or a C++ compiler.
fn program(shader: &str, entry: &str, main: &str) -> Option<PathBuf> {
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
    let (cpp, exe) = (dir.join(format!("{entry}.cpp")), dir.join(entry));
    let run = |c: &mut Command| {
        let o = c.output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    };
    let layer = |l: &str| root.parent().unwrap().join(l).join("shaders");
    run(Command::new(&slangc).arg(root.join(shader)).args(["-target", "cpp", "-entry", entry, "-stage", "compute", "-matrix-layout-column-major"])
        .arg("-I").arg(root.join("shaders")).arg("-I").arg(layer("ecology")).arg("-I").arg(layer("procgen-core")).arg("-I").arg(layer("geology")).arg("-o").arg(&cpp));
    run(Command::new("c++").args(["-O2", "-std=c++17", "-w", "-pthread"]).arg(format!("-DPASS_CPP=\"{}\"", cpp.display()))
        .arg("-I").arg(slangc.parent().unwrap().parent().unwrap().join("include")).arg(root.join("tests").join(main)).arg("-o").arg(&exe));
    Some(exe)
}

/// Runs a program on `input` and reads the rgba image it writes.
fn image(exe: &Path, input: Vec<u8>) -> Vec<[f32; 4]> {
    static RUN: atomic::AtomicU32 = atomic::AtomicU32::new(0);
    let k = RUN.fetch_add(1, atomic::Ordering::Relaxed);
    let (i, o) = (exe.with_file_name(format!("{k}.in")), exe.with_file_name(format!("{k}.out")));
    std::fs::write(&i, input).unwrap();
    assert!(Command::new(exe).arg(&i).arg(&o).status().unwrap().success());
    let out: Vec<[f32; 4]> = std::fs::read(&o).unwrap().chunks_exact(16).map(|c| std::array::from_fn(|q| f32::from_le_bytes(c[4 * q..4 * q + 4].try_into().unwrap()))).collect();
    let _ = (std::fs::remove_file(i), std::fs::remove_file(o));
    assert!(out.iter().flatten().all(|v| v.is_finite()));
    out
}

/// `size` words, then each block behind its byte count.
fn blocks(size: &[u32], parts: &[&[u8]]) -> Vec<u8> {
    let mut b: Vec<u8> = bytemuck::cast_slice(size).to_vec();
    for d in parts {
        b.extend((d.len() as u32).to_le_bytes());
        b.extend(*d);
    }
    b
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
    albedo: f32,
    debug: u32,
}

impl Shot {
    /// Straight above the centre.
    fn above(hill: &Hill, up_m: f64, half: f64, px: u32) -> Shot {
        let [c, _, _, up] = hill.frame();
        Shot { camera: c + up * up_m, half, px, near: false, debug: 0, albedo: 0.1 }
    }

    /// Metres east and north of a pixel's centre.
    fn at(&self, x: u32, y: u32) -> [f64; 2] {
        let f = |v: u32| ((v as f64 + 0.5) / self.px as f64 * 2.0 - 1.0) * self.half;
        [f(x), -f(y)]
    }

    /// `shrubs.surface` over ground of the shot's albedo.
    fn take(&self, hill: &Hill) -> Option<Vec<[f32; 4]>> {
        static EXE: OnceLock<Option<PathBuf>> = OnceLock::new();
        let exe = EXE.get_or_init(|| program("shaders/shrubs.slang", "shrubs_main", "pass_cpu.cpp")).as_ref()?;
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
            doy: 173.0,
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
        // the depth image holds height over a plane 1000 m below the hill
        let depth: Vec<f32> = (0..self.px * self.px).map(|k| self.at(k % self.px, k / self.px)).map(|[e, n]| (1000.0 + hill.knolls * knoll(e, n)) as f32).collect();
        let (forms, grid) = (forms_table(), &hill.place.cover.texels);
        let ground = [hill.shade(self.albedo); 4];
        let parts: [&[u8]; 8] = [
            bytemuck::bytes_of(&u),
            bytemuck::cast_slice(&forms),
            bytemuck::cast_slice(grid),
            bytemuck::cast_slice(&eco.tables),
            bytemuck::cast_slice(&eco.slots),
            bytemuck::cast_slice(&eco.state),
            bytemuck::cast_slice(&depth),
            bytemuck::cast_slice(&ground),
        ];
        Some(image(exe, blocks(&[self.px, self.px], &parts)))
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
    const TILE: u32 = 20;
    for tile in 0..(shot.px / TILE).pow(2) {
        let (tx, ty) = (tile % (shot.px / TILE) * TILE, tile / (shot.px / TILE) * TILE);
        let [e, n] = shot.at(tx + TILE / 2, ty + TILE / 2);
        // the ring that reads the ground's hollows is cut off at the picture's rim
        if hill.knolls > 0.0 && e.abs().max(n.abs()) > shot.half - 12.0 {
            continue;
        }
        let mid = hill.ground(e, n);
        let close: Placed = list.iter().filter(|c| (c.0 - mid).length_squared() < 144.0).copied().collect();
        for k in 0..TILE * TILE / 4 {
            let (x, y) = (tx + 2 * (k % (TILE / 2)), ty + 2 * (k / (TILE / 2)));
            let [e, n] = shot.at(x, y);
            let d = deepest(&close, hill.ground(e, n), shot.camera, hill.normal_at(e, n));
            let crown = img[(y * shot.px + x) as usize][0] > 1e-3;
            if d.abs() > 0.35 {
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
        let shot = Shot::above(&hill, 20_000.0, 30.0, 300);
        let list = hill.place.place(hill.ground(0.0, 0.0), 48.0);
        let Some(d) = disagreement(&hill, &shot, &list) else { return };
        eprintln!("{name}: {} crowns, inside shown as ground {:.4}, outside shown as crown {:.4}", list.len(), d[0], d[1]);
        assert!(d[0] < 0.03 && d[1] < 0.03, "{name}: {d:?}");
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
    assert!(d[0] < 0.01 && d[1] < 0.01, "{d:?}");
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
    assert!(d[0] < 0.003 && d[1] < 0.003, "{d:?}");
}

/// The far form's cast shadows are those of its crowns: each ground pixel well inside a crown's
/// shadow is dark, each one well outside every shadow is not.
#[test]
fn far_crowns_cast_whole_shadows() {
    let hill = Hill::new(1700.0, [0.0; 2], 0.0, ShrubForm::None, |_, _| Some(MIXED));
    let shot = Shot { debug: 5, ..Shot::above(&hill, 20_000.0, 24.0, 160) };
    let list = hill.place.place(hill.ground(0.0, 0.0), 48.0);
    let Some(img) = shot.take(&hill) else { return };
    let (n, sun) = (hill.normal(), hill.sun());
    let (mut bad, mut of) = ([0u32; 2], [0u32; 2]);
    for k in 0..shot.px * shot.px {
        let p = img[k as usize];
        if p[0] > 1e-3 {
            continue; // crown
        }
        let [e, no] = shot.at(k % shot.px, k / shot.px);
        let q = hill.ground(e, no);
        let d = deepest(&list, q, q + sun * 1e4, n);
        if d.abs() > 0.35 {
            let k = (d < 0.0) as usize;
            of[k] += 1;
            bad[k] += ((p[1] > 1e-3) == (d < 0.0)) as u32;
        }
    }
    let d = [bad[0] as f64 / of[0] as f64, bad[1] as f64 / of[1] as f64];
    eprintln!("shadows: missing {:.4} of {}, too many {:.4} of {}", d[0], of[0], d[1], of[1]);
    assert!(d[0] < 0.02 && d[1] < 0.02, "{d:?}");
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
            assert!((occ - site.occ_mean as f64).abs() < 0.04, "{occ} for {}", site.occ_mean);
        }
        // union of the near crowns seen from above
        let r = 60.0;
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
        // the patches of this very window: 84 m hold too few clones for the cell's mean
        let shot = Shot { debug: 2, ..Shot::above(&hill, 20_000.0, 0.7 * r, 84) };
        let here = mean(&shot, &shot.take(&hill).unwrap(), 0.0, |v| undebug(&hill, v[0]));
        let s = here * site.c_in as f64;
        let within = |v: DVec3| v.dot(east).abs() < 0.7 * r && v.dot(north).abs() < 0.7 * r;
        let per_m2 = list.iter().filter(|b| within(b.0 - c)).count() as f64 / (1.4 * r).powi(2) / here;
        let k = list.len() as f64;
        let q = [cv[0] - cv[3], cv[3], cv[1], 0.0];
        let t: f32 = q.iter().sum();
        let (hbar, hs) = crown_heights(q.map(|x| x / t));
        let mut hh: Vec<f32> = list.iter().map(|c| c.1.pos_h[3]).collect();
        hh.sort_by(f32::total_cmp);
        eprintln!("   near crowns: {k} cover {cover:.3} of {s:.3}; height mean {:.2} (class mean {hbar:.2}), by area {:.2} (shadow height {hs:.2}), range {:.2} {:.2} {:.2}, per m2 of thicket {:.3}", h1 / k, h2 / h1, hh[0], hh[hh.len() / 2], hh[hh.len() - 1], per_m2);
        // crowns shrink at a patch's rim, so they cover up to a quarter less than the cell's share
        assert!((0.7..1.05).contains(&(cover / s)), "crowns cover {cover:.3} of the ground, the cell {s:.3}");
        assert!((h2 / h1 / hs as f64 - 1.0).abs() < 0.2, "shadows use {hs:.2} m, the drawn canopy is {:.2} m", h2 / h1);
        assert!(hh[0] > 0.25 && hh[hh.len() - 1] < 13.5);
        assert!((0.2..0.31).contains(&per_m2), "{per_m2} crowns on a square metre of thicket");
    }
}

/// Patches lie at the same places at every distance, and are as wide as measured clones and thickets.
#[test]
fn patches_stay_in_place_and_keep_their_size() {
    // ADR 0122 point 4: 2 to 64 m, strength growing as wavelength to the 0.2
    let octaves = seeds().0;
    assert_eq!(octaves.iter().map(|o| o.0).collect::<Vec<_>>(), (9..=14).collect::<Vec<_>>());
    assert!(octaves.iter().all(|o| (o.1 - 2f32.powf(0.2 * (o.0 as f32 - 8.0))).abs() < 1e-4));
    let hill = Hill::new(1700.0, [0.0; 2], 0.0, ShrubForm::None, |_, _| Some(COVERS[1]));
    let fine = Shot { debug: 2, ..Shot::above(&hill, 20_000.0, 128.0, 512) };
    let Some(img) = fine.take(&hill) else { return };
    let v: Vec<f64> = img.iter().map(|p| undebug(&hill, p[0])).collect();
    for step in [4usize, 16, 32] {
        let n = 512 / step;
        let coarse = Shot { px: n as u32, ..fine }.take(&hill).unwrap();
        let (mut a, mut b) = (Vec::new(), Vec::new());
        for y in 0..n {
            for x in 0..n {
                a.push(undebug(&hill, coarse[y * n + x][0]));
                b.push((0..step * step).map(|k| v[(y * step + k / step) * 512 + x * step + k % step]).sum::<f64>() / (step * step) as f64);
            }
        }
        let m = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
        let (ma, mb) = (m(&a), m(&b));
        let cov = |x: &[f64], y: &[f64], mx: f64, my: f64| x.iter().zip(y).map(|(p, q)| (p - mx) * (q - my)).sum::<f64>();
        let r = cov(&a, &b, ma, mb) / (cov(&a, &a, ma, ma) * cov(&b, &b, mb, mb)).sqrt();
        eprintln!("{} m a pixel: correlation with the near pattern {r:.3}, mean {ma:.3} against {mb:.3}, spread {:.3} against {:.3}", step as f64 * 0.5, (cov(&a, &a, ma, ma) / a.len() as f64).sqrt(), (cov(&b, &b, mb, mb) / b.len() as f64).sqrt());
        assert!(r > 0.86 - 0.016 * step as f64 * 0.5 && (ma - mb).abs() < 0.02);
    }
    // chords along rows: patches and openings
    let (mut runs, mut last) = ([(0.0, 0.0); 2], (v[0] > 0.5, 0usize));
    for y in 0..512 {
        for x in 0..512 {
            let inside = v[y * 512 + x] > 0.5;
            if inside != last.0 || x == 0 {
                runs[last.0 as usize].0 += last.1 as f64 * 0.5;
                runs[last.0 as usize].1 += 1.0;
                last = (inside, 0);
            }
            last.1 += 1;
        }
    }
    eprintln!("mean chord: thicket {:.1} m, opening {:.1} m", runs[1].0 / runs[1].1, runs[0].0 / runs[0].1);
    let [open, thick] = runs.map(|(l, n)| l / n);
    assert!((3.0..12.0).contains(&open) && (3.0..12.0).contains(&thick));
}

/// ADR 0095 point 1: full below 2,150 m, none above 2,450 m, the 0.5 to 6 m canopy of every
/// community, closed to 1 - (1 - s)^1.8; without lidar only the thicket communities' own cover.
#[test]
fn foothill_zone_takes_the_canopy_to_6_m() {
    let conifer = [[0.0f32; 4]; 2];
    let share = |f, cv, h| Site::of(f, 1.0, cv, h).map_or(0.0, |s: Site| s.occ_mean * s.c_in);
    let cv = Some([0.2f32, 0.26, 0.1, 0.12]);
    let close = |s: f32| 1.0 - (1.0 - s).powf(1.8);
    for h in [1500.0, 2150.0] {
        assert!((share(conifer, cv, h) - close(0.46)).abs() < 2e-3, "{h} m: {}", share(conifer, cv, h));
    }
    for h in [2450.0, 3000.0] {
        assert!((share(conifer, cv, h) - 0.2).abs() < 2e-3, "{h} m: {}", share(conifer, cv, h));
    }
    let mut last = close(0.46);
    for h in 0..=30 {
        let s = share(conifer, cv, 2150.0 + 10.0 * h as f32);
        assert!(s <= last + 1e-3 && last - s < 0.06, "a step at {h}");
        last = s;
    }
    // ADR 0031: a thicket community gives all its canopy at every height, 0.5 m up
    let oak = [[1.0f32, 0.5, 1.0, 0.0]; 2];
    assert!((share(oak, cv, 3000.0) - 0.56).abs() < 2e-3);
    assert!((share(oak, None, 1700.0) - close(0.5)).abs() < 2e-3);
    assert_eq!(share(conifer, None, 1700.0), 0.0);
}

/// ADR 0031: a cell of two communities splits its 3 to 6 m share by their weights.
#[test]
fn mixed_cells_split_the_tall_canopy_by_weight() {
    let f = |w: f32| Site::of([[1.0, 0.5, 1.0, 0.0], [0.0, 0.3, 3.0, 0.0]], w, Some([0.2, 0.3, 0.0, 0.1]), 3000.0).unwrap();
    for w in [0.55f32, 0.75, 0.95] {
        let s = f(w);
        assert!((s.occ_mean * s.c_in - (0.2 + 0.3 * w)).abs() < 2e-3);
    }
}

/// ADR 0095: conifers keep patches in the zone, as large as the lidar's share over 6 m asks (1.3 times it).
#[test]
fn conifer_groves_take_the_share_over_6_m() {
    let hill = Hill::new(1700.0, [0.0; 2], 0.0, ShrubForm::None, |_, _| Some(MIXED));
    for tall in [0.1f32, 0.3, 0.5] {
        let n = 100;
        let own: f64 = (0..n * n).map(|k| shrub_owns(hill.ground((k % n) as f64 * 37.0, (k / n) as f64 * 37.0), tall) as f64).sum::<f64>() / (n * n) as f64;
        assert!((1.0 - own - 1.3 * tall as f64).abs() < 0.04, "tall {tall}: groves {:.3}", 1.0 - own);
    }
}

/// ADR 0095 point 2: alpha over 1 is the share of the stand's weight the shrubs own; it is the
/// CPU's `shrub_owns` there, and the resolve takes that much from the stand.
#[test]
fn alpha_carries_what_the_stand_must_leave() {
    let hill = Hill::new(1700.0, [0.0; 2], 0.0, ShrubForm::None, |_, _| Some(MIXED));
    let shot = Shot::above(&hill, 20_000.0, 120.0, 120);
    let Some(img) = shot.take(&hill) else { return };
    let tall = MIXED[2] / (MIXED[0] + MIXED[1] + MIXED[2]);
    let (mut worst, mut off) = (0f32, 0);
    for y in 0..shot.px {
        for x in 0..shot.px {
            let [e, n] = shot.at(x, y);
            let a = img[(y * shot.px + x) as usize][3];
            assert!((1.0..=2.0).contains(&a), "{a}");
            let d = (a - 1.0 - shrub_owns(hill.ground(e, n), tall)).abs();
            worst = worst.max(d);
            off += (d > 0.08) as u32;
        }
    }
    assert!(off < 15, "{off} of 14400 pixels differ, worst {worst}");
    // above the zone, in no shrub community, the stand loses nothing
    let high = Hill::new(2600.0, [0.0; 2], 0.0, ShrubForm::None, |_, _| Some(MIXED));
    let img = Shot { half: 40.0, px: 40, ..Shot::above(&high, 20_000.0, 40.0, 40) }.take(&high).unwrap();
    assert!(img.iter().all(|p| p[3] <= 1.0 + 1e-5));
}

/// The crowns do not depend on where the camera, and so the placement, stands.
#[test]
fn placement_does_not_follow_the_camera() {
    let hill = Hill::new(1700.0, [0.2, 0.1], 2.0, ShrubForm::None, |i, j| Some(if (i + j) & 1 == 0 { MIXED } else { COVERS[0] }));
    let mid = hill.ground(12.0, 0.0);
    let key = |l: Placed| -> Vec<_> {
        let mut v: Vec<_> = l.iter().filter(|c| (c.0 - mid).length() < 30.0).map(|c| (c.1.seed, c.0.to_array().map(f64::to_bits), c.1.pos_h[3].to_bits(), c.1.up_r[3].to_bits(), c.2.to_bits())).collect();
        v.sort_unstable();
        v
    };
    let (a, b) = (key(hill.place.place(hill.ground(0.0, 0.0), 60.0)), key(hill.place.place(hill.ground(24.0, 5.0), 60.0)));
    assert!(a.len() > 100, "{}", a.len());
    assert_eq!(a, b);
}

/// The handover takes a share of the crowns that falls steadily from all to none across 110 to 160 m.
#[test]
fn handover_is_gradual() {
    let us: Vec<f32> = (0..20_000u32).map(|i| near::near_u(stw_procgen_core::noise::pcg3d([i, 3, 5]))).collect();
    let mut last = 1.0;
    for d in (90..=180).step_by(5) {
        let f = near_fade(false, d as f32);
        let share = us.iter().filter(|u| **u < f).count() as f32 / us.len() as f32;
        assert!((share - f).abs() < 0.015 && f <= last && last - f < 0.16, "{d} m: {share} {f} {last}");
        last = f;
    }
    assert_eq!((near_fade(false, 110.0), near_fade(false, 160.0)), (1.0, 0.0));
}

/// ADR 0122 point 2: openings on oak slopes stay under a luminance of 0.105, on ground as pale as 0.3 too.
#[test]
fn openings_stay_under_the_ceiling() {
    let hill = Hill::new(1700.0, [0.0; 2], 0.0, ShrubForm::Thicket, |_, _| Some(COVERS[1]));
    let shot = Shot { debug: 4, albedo: 0.3, ..Shot::above(&hill, 20_000.0, 40.0, 80) };
    let Some(img) = shot.take(&hill) else { return };
    let y = |v: &[f32; 4]| (0..3).map(|c| undebug(&hill, v[c]) / 4.0 * [0.2126, 0.7152, 0.0722][c]).sum::<f64>();
    let top = img.iter().map(y).fold(0.0, f64::max);
    assert!(top <= OPEN_Y_MAX as f64 * 1.001 && top > 0.09, "{top}");
}

/// The leaves of `shrubs.near` seen from the shot's camera (straight above): rgb, 0 in w where none is.
fn leaves(hill: &Hill, shot: &Shot, crowns: &Placed) -> Option<Vec<[f32; 4]>> {
    static EXE: OnceLock<Option<PathBuf>> = OnceLock::new();
    let exe = EXE.get_or_init(|| program("tests/near_cpu.slang", "near_draw", "near_cpu.cpp")).as_ref()?;
    let [c, east, north, up] = hill.frame();
    let v = |d: DVec3, w: f64| [d.x as f32, d.y as f32, d.z as f32, w as f32];
    let height = (shot.camera - c).dot(up);
    // 1080 lines over 60 degrees, as in flight
    let px_angle = 60f64.to_radians() / 1080.0;
    let mut frame = vec![[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0], v(hill.sun(), px_angle), [SUN, SUN, SUN, 173.17], [SKY, SKY, SKY, 0.0]];
    frame.extend(<stw_wind::FieldRows as Zeroable>::zeroed());
    let view = [v(east, height), v(north, shot.half), v(up, shot.px as f64)];
    let list: Vec<NearShrub> = crowns
        .iter()
        .map(|(b, s, _)| {
            let rel = *b - shot.camera;
            let mut s = *s;
            s.pos_h = v(rel, s.pos_h[3] as f64);
            s.drawn = near::leaves_drawn(s.pos_h[3] as f64, rel.length(), px_angle, s.full);
            s
        })
        .collect();
    Some(image(exe, blocks(&[shot.px], &[bytemuck::cast_slice(&frame), bytemuck::cast_slice(&view), bytemuck::cast_slice(&list)])))
}

/// The mean colour of an oak slope is the same drawn as leaves and as crowns, where the forms meet.
#[test]
#[ignore = "bug: seen from above at 105 m a closed thicket of leaves is 1.6 to 1.9 times as bright as its far crowns, after the factor of ADR 0122 point 5 (shrubs lane)"]
fn oak_slope_keeps_its_colour_in_the_handover() {
    for (name, cv) in [("half open", COVERS[2]), ("closed", COVERS[3])] {
        let hill = Hill::new(1700.0, [0.0; 2], 0.0, ShrubForm::Thicket, |_, _| Some(cv));
        let shot = Shot::above(&hill, 105.0, 8.0, 256);
        let list = hill.place.place(hill.ground(0.0, 0.0), 18.0);
        let Some(top) = leaves(&hill, &shot, &list) else { return };
        let ground = Shot { near: true, ..shot }.take(&hill).unwrap();
        let far = shot.take(&hill).unwrap();
        let crown = Shot { debug: 5, ..shot }.take(&hill).unwrap();
        let near: Vec<[f32; 4]> = top.iter().zip(&ground).map(|(t, g)| if t[3] != 0.0 { *t } else { *g }).collect();
        // mean over the pixels a mask holds, and the mask's share
        let m = |img: &[[f32; 4]], on: &dyn Fn(usize) -> bool| -> ([f64; 3], f64) {
            let k: Vec<usize> = (0..img.len()).filter(|&k| on(k)).collect();
            (std::array::from_fn(|c| k.iter().map(|&k| img[k][c] as f64).sum::<f64>() / k.len() as f64), k.len() as f64 / img.len() as f64)
        };
        let ratio = |a: [f64; 3], b: [f64; 3]| [a[0] / b[0], a[1] / b[1], a[2] / b[2]];
        let whole = ratio(m(&near, &|_| true).0, m(&far, &|_| true).0);
        let ((leaf, a), (drawn, b)) = (m(&top, &|k| top[k][3] != 0.0), m(&far, &|k| crown[k][0] > 1e-3));
        eprintln!("{name}: near over far {whole:.3?}, on the crowns alone {:.3?}; leaves over {a:.3} of the ground, far crowns over {b:.3}", ratio(leaf, drawn));
        // as reflectance (measured whole crowns from the air: 0.043, 0.041, 0.018)
        eprintln!("   leaves {:.3?}, far crowns {:.3?}", leaf.map(|c| c / hill.shade(1.0) as f64), drawn.map(|c| c / hill.shade(1.0) as f64));
        assert!(whole.iter().all(|r| (0.85..1.15).contains(r)), "{name}: {whole:?}");
    }
}
