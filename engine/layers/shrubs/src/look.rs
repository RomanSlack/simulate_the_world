//! Do the forms of a thicket look the same where one takes over from the next? Leaves
//! (`shrubs.near`), drawn crowns and statistics (`shrubs.surface`) of the same ground from the same
//! camera, one form forced after the other. Both shaders run here as they are written: slangc turns
//! them into C++, tests/pass_cpu.cpp and tests/leaves_cpu.cpp feed them. Two parts are replaced:
//! `fwidth` (far bark: ridges under a pixel) and `discard` (an empty result).
use super::*;
use crate::near::{HeightFn, NearPlacement, NearShrub};
use crate::*;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, OnceLock};
use stw_ecology::field::pack_state;
use stw_ecology::pages::PageSet;
use stw_planet_shape::{geodetic_to_ecef, normal_from_geodetic, normal_to_key};

const LAT: f64 = 40.62;
const LON: f64 = -111.79;
/// Terrain's own reflectance (June oak slope, linear).
const ALB: [f32; 3] = [0.075, 0.075, 0.048];

struct Exes {
    pass: PathBuf,
    near: PathBuf,
}

/// The two compiled shaders; None (and a note) without slangc or a C++ compiler.
fn exes() -> Option<&'static Exes> {
    static EXE: OnceLock<Option<Exes>> = OnceLock::new();
    EXE.get_or_init(|| {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let slangc = std::env::var_os("SLANGC").map(PathBuf::from).unwrap_or_else(|| {
            std::env::var_os("STW_DATA").map(PathBuf::from).unwrap_or_else(|| "/data/stw".into()).join("tools/slang/2026.23.1/bin/slangc")
        });
        if !slangc.is_file() || Command::new("c++").arg("--version").output().is_err() {
            eprintln!("skipped: no slangc or no c++");
            return None;
        }
        let dir = std::env::temp_dir().join(format!("stw-shrubs-look-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let layers = root.parent().unwrap().to_path_buf();
        let run = |c: &mut Command| {
            let o = c.output().unwrap();
            assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        };
        let text = |name: &str| {
            let t = std::fs::read_to_string(root.join("shaders").join(name)).unwrap();
            t.replace("#include \"../../", &format!("#include \"{}/", layers.display()))
        };
        let swap = |t: String, a: &str, b: &str| {
            assert!(t.contains(a), "the shader has no `{a}` any more");
            t.replace(a, b)
        };
        // the far pass, with its parts as debug pictures: 6 canopy (a: its share), 7 openings
        let far = swap(text("shrubs.slang"), "outv = float4(0.3 * dv * shade, 1.0);", "outv = dbg == 6u ? float4(L_can, cs_v) : dbg == 7u ? float4(L_gap, gsun) : float4(0.3 * dv * shade, 1.0);");
        let far = swap(far, "NEAR_FADE_M = float2(160.0, 110.0)", "NEAR_FADE_M = float2(1000.0, 900.0)");
        // the near pass as a software rasteriser: one group per crown
        let near = swap(swap(text("near.slang"), "discard;", "return (FsOut)0;"), "fwidth(", "far_width(");
        let near = swap(swap(near, "[shader(\"vertex\")]", ""), "[shader(\"fragment\")]", "");
        let near = swap(near, "static const float TAU", "float far_width(float x) { return 10.0; }\nstatic const float TAU");
        let near = near + include_str!("../tests/leaves_cpu.slang");
        let build = |name: &str, src: String, entry: &str| {
            let (s, cpp, exe) = (dir.join(format!("{name}.slang")), dir.join(format!("{name}.cpp")), dir.join(name));
            std::fs::write(&s, src).unwrap();
            let mut c = Command::new(&slangc);
            c.arg(&s).args(["-target", "cpp", "-entry", entry, "-stage", "compute", "-matrix-layout-column-major"]);
            c.arg("-I").arg(root.join("shaders"));
            for l in ["ecology", "procgen-core", "geology"] {
                c.arg("-I").arg(layers.join(l).join("shaders"));
            }
            run(c.arg("-o").arg(&cpp));
            run(Command::new("c++").args(["-O2", "-std=c++17", "-w", "-pthread"]).arg(format!("-DPASS_CPP=\"{}\"", cpp.display()))
                .arg("-I").arg(slangc.parent().unwrap().parent().unwrap().join("include"))
                .arg(root.join(format!("tests/{name}_cpu.cpp"))).arg("-o").arg(&exe));
            exe
        };
        let (pass, near) = (build("pass", far, "shrubs_main"), build("leaves", near, "soft"));
        Some(Exes { pass, near })
    })
    .as_ref()
}

/// Runs a compiled shader over the blocks (through pipes: no files left behind); its picture.
fn run(exe: &PathBuf, px: u32, blocks: &[&[u8]]) -> Vec<[f32; 4]> {
    use std::io::{Read, Write};
    let mut b: Vec<u8> = bytemuck::cast_slice(&[px, px]).to_vec();
    for d in blocks {
        b.extend((d.len() as u32).to_le_bytes());
        b.extend(*d);
    }
    let mut child = Command::new(exe).args(["/dev/stdin", "/dev/stdout"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(&b).unwrap();
    let mut out = Vec::new();
    child.stdout.take().unwrap().read_to_end(&mut out).unwrap();
    assert!(child.wait().unwrap().success() && out.len() == (px * px * 16) as usize);
    out.chunks_exact(16).map(|c| std::array::from_fn(|q| f32::from_le_bytes(c[4 * q..4 * q + 4].try_into().unwrap()))).collect()
}

/// A south facing slope of one lidar cover in the foothill zone.
struct Hill {
    rise: f64,
    place: NearPlacement,
    eco: super::GpuField,
}

impl Hill {
    fn new(degrees: f64, cover: [f32; 4]) -> Self {
        let (key, _) = normal_to_key(normal_from_geodetic(LAT.to_radians(), LON.to_radians()), 32);
        const N: u32 = 24;
        let q = |x: f32, m: f32| (x * m).round() as u32;
        let texel = q(cover[0], 255.0) | q(cover[1], 255.0) << 8 | q(cover[2], 255.0) << 16 | (128 | q(cover[3], 127.0)) << 24;
        let grid = ShrubCover { face: key.face as u32, ci0: (key.i >> 14) - N / 2, cj0: (key.j >> 14) - N / 2, ni: N, nj: N, texels: vec![texel; (N * N) as usize] };
        let id = stw_ecology::table::communities().iter().find(|c| !c.nonvegetated && form_of(&c.name) == ShrubForm::Thicket).unwrap().id as u32;
        let word = pack_state(id, id, 255);
        let state = (12u8..=21)
            .map(|l| {
                let (pi, pj) = (key.i >> (32 - l) >> 6, key.j >> (32 - l) >> 6);
                let keys: Vec<_> = (0..9).map(|k| (key.face as u32, pi + k / 3 - 1, pj + k % 3 - 1)).collect();
                (l, PageSet { level: l, words: 1, data: vec![word; keys.len() * 4096], keys })
            })
            .collect();
        let field = CommunityField { state, cover: Default::default(), cover_table: stw_ecology::table::cover_table() };
        let rise = degrees.to_radians().tan();
        let height: HeightFn = Arc::new(move |lat, _| 1700.0 + rise * (lat - LAT).to_radians() * 6_362_000.0);
        let eco = super::GpuField::build(&field);
        Hill { rise, place: NearPlacement::new(grid, Arc::new(field), height), eco }
    }

    /// East, north and up at the centre.
    fn axes(&self) -> [DVec3; 3] {
        let up = normal_from_geodetic(LAT.to_radians(), LON.to_radians());
        let east = DVec3::Z.cross(up).normalize();
        [east, up.cross(east), up]
    }

    fn normal(&self) -> DVec3 {
        let [_, north, up] = self.axes();
        (up - north * self.rise).normalize()
    }

    fn centre(&self) -> DVec3 {
        geodetic_to_ecef(LAT.to_radians(), LON.to_radians(), 1700.0)
    }

    /// Direction at `el` degrees above the horizon, `az` degrees west of south.
    fn toward(&self, el: f64, az: f64) -> DVec3 {
        let [east, north, up] = self.axes();
        let (el, az) = (el.to_radians(), az.to_radians());
        up * el.sin() - (north * az.cos() + east * az.sin()) * el.cos()
    }
}

/// One picture: a square of the slope from the south, `el` degrees above the horizon.
#[derive(Clone, Copy)]
struct Shot {
    dist: f64,
    el: f64,
    half: f64,
    px: u32,
    /// Radians per screen pixel: what the forms filter and count leaves by.
    px_angle: f64,
    sun: DVec3,
    sun_w: f32,
    sky_w: f32,
}

type Image = Vec<[f32; 4]>;

/// Which far form is forced.
#[derive(Clone, Copy, PartialEq)]
enum Far {
    Crowns,
    /// Crowns are drawn as leaves by the near pass: only their shadows are left.
    Ground,
    Statistics,
}

impl Shot {
    /// Camera; the picture's axes on the ground (half its side long); the centre.
    fn view(&self, hill: &Hill) -> (DVec3, DVec3, DVec3, DVec3) {
        let [east, north, up] = hill.axes();
        let c = hill.centre();
        (c + hill.toward(self.el, 0.0) * self.dist, east * self.half, (north + up * hill.rise).normalize() * self.half, c)
    }

    fn far(&self, hill: &Hill, form: Far, debug: u32) -> Option<Image> {
        let e = exes()?;
        let (camera, x, y, c) = self.view(hill);
        let col = |v: DVec3, w: f32| [v.x as f32, v.y as f32, v.z as f32, w];
        let inv = [col(x, 0.0), col(y, 0.0), [0.0; 4], col(c - camera, 1.0)];
        let f = ShrubFrameInput {
            plant_snow: [0.0; 4],
            wind_field: Zeroable::zeroed(),
            shelter: [[0.0; 4]; 18],
            snow_depth_m: 0.0,
            grass_cured: 0.0,
            near_leaves: form == Far::Ground,
            camera_ecef: camera,
            inv_view_proj: Mat4::from_cols_array_2d(&inv),
            px_angle: self.px_angle,
            sun_dir: self.sun,
            sun_w: [self.sun_w; 3],
            sky_w: [self.sky_w; 3],
            sun_vis: false,
            sky_vis: false,
            sky_bounce: false,
        };
        let mut u = FrameSource::new(&hill.place.cover, None, debug).frame(&f);
        (u.crown[2], u.crown[3]) = if form == Far::Statistics { (1e8, 2e8) } else { (0.0, 1e-9) };
        u.limits[3] = std::env::var("STW_SHRUBS_AB").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0);
        let (n, up) = (hill.normal(), hill.axes()[2]);
        let lit = self.sun_w * n.dot(self.sun).max(0.0) as f32 + self.sky_w * (0.6 + 0.4 * n.dot(up)) as f32;
        let ldr = [ALB[0] * lit, ALB[1] * lit, ALB[2] * lit, 1.0];
        let depth = vec![1f32; (self.px * self.px) as usize];
        let (forms, eco) = (forms_table(), &hill.eco);
        Some(run(&e.pass, self.px, &[
            bytemuck::bytes_of(&u), bytemuck::cast_slice(&forms), bytemuck::cast_slice(&hill.place.cover.texels), bytemuck::cast_slice(&eco.tables),
            bytemuck::cast_slice(&eco.slots), bytemuck::cast_slice(&eco.state), bytemuck::cast_slice(&depth), bytemuck::cast_slice(&ldr),
        ]))
    }

    /// The crowns as `NearShrubs::set_frame` would hand them to the near pass.
    fn near(&self, hill: &Hill, list: &[(DVec3, NearShrub, f32)]) -> Option<Image> {
        let (camera, x, y, c) = self.view(hill);
        draw_near(camera, x, y, c, self, list)
    }
}

/// Leaves and stems over an empty picture of the plane through `c` spanned by `x`, `y`.
fn draw_near(camera: DVec3, x: DVec3, y: DVec3, c: DVec3, shot: &Shot, list: &[(DVec3, NearShrub, f32)]) -> Option<Image> {
    let e = exes()?;
    // a point w (from the camera) is seen where its ray meets the plane
    let (n, c) = (x.cross(y).normalize(), c - camera);
    let wrow = n / n.dot(c);
    let row = |a: DVec3| a / a.length_squared() - wrow * (a.dot(c) / a.length_squared());
    let (rx, ry) = (row(x), row(y));
    let vp: [[f32; 4]; 4] = std::array::from_fn(|k| if k < 3 { [rx[k] as f32, ry[k] as f32, 0.0, wrow[k] as f32] } else { [0.0; 4] });
    let mut f: Vec<f32> = vp.iter().flatten().copied().collect();
    f.extend([shot.sun.x as f32, shot.sun.y as f32, shot.sun.z as f32, shot.px_angle as f32]);
    f.extend([shot.sun_w, shot.sun_w, shot.sun_w, 0.0, shot.sky_w, shot.sky_w, shot.sky_w, 0.0]);
    f.resize(28 + std::mem::size_of::<stw_wind::FieldRows>() / 4, 0.0);
    let inst: Vec<NearShrub> = list
        .iter()
        .map(|(base, s, _)| {
            let rel = *base - camera;
            let up = DVec3::new(s.up_r[0] as f64, s.up_r[1] as f64, s.up_r[2] as f64);
            let h = s.pos_h[3] as f64;
            let px = h / (rel + up * 0.5 * h).length().max(0.5) / shot.px_angle;
            NearShrub { pos_h: [rel.x as f32, rel.y as f32, rel.z as f32, s.pos_h[3]], drawn: ((px * px * near::LEAVES_PER_PX2) as f32).clamp(60.0, s.full), ..*s }
        })
        .collect();
    Some(run(&e.near, shot.px, &[bytemuck::cast_slice(&f), bytemuck::cast_slice(&inst)]))
}

/// What a form shows: share of the picture that is crown, mean light of the crowns, of the ground
/// between them, of the whole; share of that ground in a crown's shadow.
#[derive(Clone, Copy, Debug)]
struct Seen {
    cover: f64,
    crown: [f64; 3],
    ground: [f64; 3],
    all: [f64; 3],
    shadow: f64,
}

/// `kind` per pixel: 0 ground, 1 crown, 2 ground in shadow.
fn seen(img: &Image, kind: impl Fn(usize) -> u8) -> Seen {
    let (mut c, mut g, mut nc, mut ns) = ([0f64; 3], [0f64; 3], 0f64, 0f64);
    for (i, v) in img.iter().enumerate() {
        let k = kind(i);
        let t = if k == 1 { &mut c } else { &mut g };
        (0..3).for_each(|q| t[q] += v[q] as f64);
        nc += (k == 1) as u32 as f64;
        ns += (k == 2) as u32 as f64;
    }
    let n = img.len() as f64;
    let ng = (n - nc).max(1.0);
    Seen { cover: nc / n, crown: c.map(|x| x / nc.max(1.0)), ground: g.map(|x| x / ng), all: std::array::from_fn(|q| (c[q] + g[q]) / n), shadow: ns / ng }
}

fn lum(c: [f64; 3]) -> f64 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

impl Shot {
    fn crowns(&self, hill: &Hill, form: Far) -> Option<(Image, Image)> {
        Some((self.far(hill, form, 0)?, self.far(hill, form, 5)?))
    }

    /// The drawn crowns.
    fn drawn(&self, hill: &Hill) -> Option<Seen> {
        let (img, kind) = self.crowns(hill, Far::Crowns)?;
        Some(seen(&img, |i| if kind[i][0] > 1e-4 { 1 } else if kind[i][1] > 1e-4 { 2 } else { 0 }))
    }

    /// Leaves over the ground the far pass leaves under them.
    fn leaves(&self, hill: &Hill) -> Option<Seen> {
        let list = hill.place.place(hill.centre(), self.half * 1.3 + 40.0);
        let near = self.near(hill, &list)?;
        let (mut img, kind) = self.crowns(hill, Far::Ground)?;
        for (a, b) in img.iter_mut().zip(&near) {
            if b[3] > 0.0 {
                *a = *b;
            }
        }
        Some(seen(&img, |i| if near[i][3] > 0.0 { 1 } else if kind[i][1] > 1e-4 { 2 } else { 0 }))
    }

    fn statistics(&self, hill: &Hill) -> Option<Seen> {
        let (all, can, gap) = (self.far(hill, Far::Statistics, 0)?, self.far(hill, Far::Statistics, 6)?, self.far(hill, Far::Statistics, 7)?);
        let n = all.len() as f64;
        let cover = can.iter().map(|v| v[3] as f64).sum::<f64>() / n;
        let part = |img: &Image, w: &dyn Fn(usize) -> f64| -> [f64; 3] {
            let t: f64 = (0..img.len()).map(w).sum();
            std::array::from_fn(|q| img.iter().enumerate().map(|(i, v)| v[q] as f64 * w(i)).sum::<f64>() / t.max(1e-9))
        };
        Some(Seen {
            cover,
            crown: part(&can, &|i| can[i][3] as f64),
            ground: part(&gap, &|i| 1.0 - can[i][3] as f64),
            all: part(&all, &|_| 1.0),
            shadow: 1.0 - gap.iter().enumerate().map(|(i, v)| v[3] as f64 * (1.0 - can[i][3] as f64)).sum::<f64>() / gap.iter().enumerate().map(|(i, _)| 1.0 - can[i][3] as f64).sum::<f64>(),
        })
    }
}

const THIN: [f32; 4] = [0.12, 0.14, 0.02, 0.06];
const MIXED: [f32; 4] = [0.2, 0.26, 0.1, 0.12];
/// Name, height and azimuth (degrees, west of south: 0 behind the camera), sun and sky weights.
const SUNS: [(&str, f64, f64, f32, f32); 3] = [("high", 65.0, 60.0, 1.0, 0.18), ("low side", 15.0, 75.0, 0.6, 0.15), ("low behind", 15.0, 10.0, 0.6, 0.15)];

fn line(tag: &str, s: &Seen) {
    let y = lum(s.crown);
    eprintln!(
        "{tag:44} cover {:.3} crown Y {:.4} r/g {:.2} b/g {:.2} | ground Y {:.4} r/g {:.2} b/g {:.2} shadow {:.2} | all Y {:.4} r/g {:.2}",
        s.cover, y, s.crown[0] / s.crown[1], s.crown[2] / s.crown[1], lum(s.ground), s.ground[0] / s.ground[1], s.ground[2] / s.ground[1], s.shadow, lum(s.all), s.all[0] / s.all[1]
    );
}

/// The whole table: run with `--ignored --nocapture`.
#[test]
#[ignore = "prints the table, some minutes"]
fn table() {
    use rayon::prelude::*;
    if exes().is_none() {
        return;
    }
    let mut jobs = Vec::new();
    for (cn, cv) in [("thin", THIN), ("mixed", MIXED)] {
        for deg in [0.0, 20.0, 35.0] {
            for sun in SUNS {
                for el in [10.0, 40.0] {
                    jobs.push((cn, cv, deg, sun, el));
                }
            }
        }
    }
    jobs.push(("mixed", MIXED, 15.0, ("mid behind", 45.0, 0.0, 1.0, 0.18), 10.0));
    jobs.par_iter().for_each(|&(cn, cv, deg, (sn, sel, az, sw, kw), el)| {
            let hill = Hill::new(deg, cv);
            let shot = |dist: f64, half: f64, px: u32| Shot { dist, el, half, px, px_angle: 1.0 / 1100.0, sun: hill.toward(sel, az), sun_w: sw, sky_w: kw };
            let tag = |f: &str, d: f64| format!("{cn} {deg} deg, {sn}, eye {el}: {f} {d:.0} m");
            for d in [100.0, 160.0] {
                let s = shot(d, 14.0, 160);
                line(&tag("leaves", d), &s.leaves(&hill).unwrap());
                if d < 101.0 {
                    line(&tag("crowns", d), &s.drawn(&hill).unwrap());
                }
            }
            let s = shot(1250.0, 60.0, 160);
            line(&tag("crowns", s.dist), &s.drawn(&hill).unwrap());
            line(&tag("statistics", s.dist), &s.statistics(&hill).unwrap());
        });
}

/// What holds across the handover at 100 m: the crowns' height and hue, the ground between them.
/// Not the light and the cover: see experiments.jsonl, `table` and `outlines`.
#[test]
fn leaves_and_drawn_crowns_agree_in_height_hue_and_ground() {
    if exes().is_none() {
        return;
    }
    let top = outline(100.0, 12)[2];
    assert!((top - 1.0).abs() < 0.1, "leaf crowns reach {top:.2} of the drawn crowns' height");
    let hill = Hill::new(20.0, THIN);
    let (_, el, az, sun_w, sky_w) = SUNS[1];
    let s = Shot { dist: 100.0, el: 40.0, half: 14.0, px: 96, px_angle: 1.0 / 1100.0, sun: hill.toward(el, az), sun_w, sky_w };
    let (a, b) = (s.leaves(&hill).unwrap(), s.drawn(&hill).unwrap());
    line("leaves", &a);
    line("crowns", &b);
    let rg = |c: [f64; 3]| c[0] / c[1];
    assert!((rg(a.crown) - rg(b.crown)).abs() < 0.06, "crown hue {:.3} {:.3}", rg(a.crown), rg(b.crown));
    assert!((rg(a.ground) - rg(b.ground)).abs() < 0.06, "ground hue {:.3} {:.3}", rg(a.ground), rg(b.ground));
    assert!((lum(a.ground) / lum(b.ground) - 1.0).abs() < 0.1, "ground {:.4} {:.4}", lum(a.ground), lum(b.ground));
}

/// Outline of single leaf crowns against the spheroid the far pass draws: area from above and from
/// the side, the height below which 98% of the outline lies (shares), mean height and radius.
fn outline(dist: f64, crowns: usize) -> [f64; 6] {
    let hill = Hill::new(0.0, MIXED);
    let [east, north, up] = hill.axes();
    let c = hill.centre();
    let list = hill.place.place(c, 60.0);
    let mut sum = [0f64; 6];
    for (_, s, u) in list.iter().take(crowns) {
        let (h, r) = (s.pos_h[3] as f64, s.up_r[3] as f64);
        let one = [(c, NearShrub { slope: [0.0; 2], ..*s }, *u)];
        let half = h.max(r) * 1.3;
        let shot = Shot { dist, el: 0.0, half, px: 256, px_angle: 1.0 / 1100.0, sun: up, sun_w: 1.0, sky_w: 0.2 };
        let m = (2.0 * half / 256.0f64).powi(2);
        let area = |i: &Image| i.iter().filter(|v| v[3] > 0.0).count() as f64 * m;
        let top = draw_near(c + up * dist, east * half, north * half, c + up * 0.5 * h, &shot, &one).unwrap();
        let side = draw_near(c - north * dist + up * 0.5 * h, east * half, up * half, c + up * 0.5 * h, &shot, &one).unwrap();
        let rows: Vec<usize> = side.chunks(256).map(|r| r.iter().filter(|v| v[3] > 0.0).count()).collect();
        let (all, mut t, mut k) = (rows.iter().sum::<usize>() as f64, 0f64, 0);
        while t < 0.02 * all {
            t += rows[k] as f64;
            k += 1;
        }
        let high = 0.5 * h + half * (1.0 - 2.0 * k as f64 / 256.0);
        let pi = std::f64::consts::PI;
        for (q, v) in [area(&top) / (pi * r * r), area(&side) / (pi * r * 0.5 * h), high / h, h, r, 1.0].into_iter().enumerate() {
            sum[q] += v;
        }
    }
    sum.map(|v| v / sum[5])
}

/// `outline` per level of detail.
#[test]
#[ignore = "prints the table"]
fn outlines() {
    if exes().is_none() {
        return;
    }
    for dist in [60.0, 100.0, 135.0, 160.0] {
        let s = outline(dist, 60);
        eprintln!("{dist} m: area from above {:.3}, from the side {:.3} of the spheroid's; top {:.3} of its height; mean crown {:.2} m high, radius {:.2} m", s[0], s[1], s[2], s[3], s[4]);
    }
}
