//! What ADR 0044, 0047, 0096 and 0101 promise about grass, tested on the shader text that draws:
//! slangc turns `tests/contracts.slang` (which includes all of `grass.slang`) into C++, the system
//! compiler builds it once per test run (5 s of CPU), and each test runs dispatches of it on made
//! ground. No GPU and no data files. Skipped with a message without a C++ compiler.
use super::*;
use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;

/// Entry points in the order of `run[]` in tests/contracts.cpp.
#[derive(Clone, Copy)]
enum Entry {
    Place,
    PlaceFar,
    Plant,
    Pixel,
    Ground,
}

/// The program, or None without a compiler.
fn program() -> Option<&'static PathBuf> {
    static P: OnceLock<Option<PathBuf>> = OnceLock::new();
    P.get_or_init(|| {
        if Command::new("c++").arg("--version").output().is_err() {
            eprintln!("skipped: no c++ compiler");
            return None;
        }
        let layer = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let slang = std::env::var_os("SLANGC").map(PathBuf::from).unwrap_or_else(|| {
            let data = std::env::var_os("STW_DATA").map_or_else(|| "/data/stw".into(), PathBuf::from);
            data.join("tools/slang/2026.23.1/bin/slangc")
        });
        let base = std::env::temp_dir().join(format!("stw-grass-contracts-{}", std::process::id()));
        let (cpp, exe) = (base.with_extension("cpp"), base.with_extension("exe"));
        let mut c = Command::new(slang);
        c.arg(layer.join("tests/contracts.slang")).args(["-target", "cpp", "-matrix-layout-column-major", "-stage", "compute"]);
        for i in ["shaders", "../planet-shape/shaders", "../procgen-core/shaders"] {
            c.arg("-I").arg(layer.join(i));
        }
        for e in ["place_cs", "place_far_cs", "plant_probe", "pixel_probe", "ground_probe", "number_probe"] {
            c.arg("-entry").arg(e);
        }
        let out = c.arg("-o").arg(&cpp).output().expect("slangc");
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        // Slang numbers the names it writes: look them up, in the driver as well.
        let made = std::fs::read_to_string(&cpp).unwrap();
        let globals = &made[made.find("struct GlobalParams_0").unwrap()..];
        let globals = &globals[..globals.find("};").unwrap()];
        let named = |name: &str| {
            let at = globals.match_indices(name).find(|(i, _)| {
                globals[..*i].ends_with([' ', '*']) && globals[i + name.len()..].strip_prefix('_').is_some_and(|r| r.trim_start_matches(|c: char| c.is_ascii_digit()).starts_with(';'))
            });
            let rest = &globals[at.unwrap_or_else(|| panic!("no global {name}")).0..];
            rest[..rest.find(';').unwrap()].to_string()
        };
        let mut driver = include_str!("../tests/contracts.cpp").to_string();
        for (mark, name) in [
            ("g.FR", "fr"), ("g.SPECIES", "species"), ("g.PROFILES", "profiles"), ("g.OPT", "opt"), ("g.CLUMPS_RO", "clumps_ro"), ("g.TUFTS", "tufts_ro"),
            ("g.HEIGHTS", "heights"), ("g.ECO_NEAR", "eco_near"), ("g.ECO_FAR", "eco_far"), ("g.NORM", "norm_tex"), ("g.WET", "wet_tex"), ("g.FAR", "far_ground"),
            ("g.DEPTH", "depth_tex"), ("g.BED", "snow_bed"), ("g.ARGS", "args"), ("g.EMERGENT", "emergent"), ("g.CLUMPS", "clumps"), ("g.PROBE", "probe"),
        ] {
            driver = [(' ', ' '), ('.', '.'), (';', ';')].iter().fold(driver, |d, (end, _)| d.replace(&format!("{mark}{end}"), &format!("g.{}{end}", named(name))));
        }
        let frame = globals.split_whitespace().find(|w| w.starts_with("Frame_") && w.ends_with('*')).unwrap();
        driver = driver.replace("FRAME", frame.trim_end_matches('*'));
        std::fs::write(&cpp, format!("{made}\n{driver}")).unwrap();
        let out = Command::new("c++").args(["-std=c++17", "-O1", "-w", "-o"]).arg(&exe).arg(&cpp).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let _ = std::fs::remove_file(&cpp);
        Some(exe)
    })
    .as_ref()
}

#[derive(Clone)]
struct Tex(u32, u32, u32, Vec<f32>);

impl Tex {
    fn flat(n: u32, v: &[f32]) -> Self {
        Self(n, n, v.len() as u32, v.repeat((n * n) as usize))
    }
}

type Clump = ([f32; 4], [u32; 4]);

/// Flat ground at one place, one community, an eye above the anchor looking level.
#[derive(Clone)]
struct Scene {
    f: FrameGpu,
    profiles: Vec<species::ProfileGpu>,
    species: Vec<species::SpeciesGpu>,
    opt: [u32; 2],
    clumps: Vec<u8>,
    tufts: Vec<u32>,
    /// heights, eco near, eco far, normals, wet, far ground, depth, snow bed.
    tex: [Tex; 8],
}

struct Out {
    probe: Vec<[f32; 4]>,
    emergent: Vec<u32>,
    clumps: [Vec<Clump>; 4],
}

/// Clumps are kept to this distance in the tests that need them all.
const REACH: f32 = 30.0;

impl Scene {
    /// Profile `q` everywhere, eye `eye` metres up.
    fn new(q: usize, eye: f32) -> Self {
        let (face, i0, j0) = (4u8, 1_500_002_048u64, 2_200_002_048u64);
        let off = OffsetAnchor::enu(face, i0, j0, 1300.0);
        let (cx, cy, ang) = stw_planet_shape::cell_metrics(stw_planet_shape::CellKey::new(face, CLUMP_LEVEL, (i0 >> 6) as u32, (j0 >> 6) as u32));
        let cell = (cx * cy).sqrt();
        let b = off.basis;
        let c4 = |v: DVec3, w: f32| v.as_vec3().extend(w).to_array();
        let mut f: FrameGpu = bytemuck::Zeroable::zeroed();
        f.view_proj[3][3] = 1e6; // everything is in view
        f.anchor = off.gpu();
        f.anchor_rel = c4(-b.z_axis * f64::from(eye), 1300.0);
        (f.basis_e, f.basis_n, f.basis_u) = (c4(b.x_axis, 0.0), c4(b.y_axis, 0.0), c4(b.z_axis, 0.0));
        f.cam_local = [0.0, 0.0, eye, 0.0];
        f.seed = LayerSeed::placement(WORLD_SEED, CLUMP_LAYER, PLACEMENT_VERSION).state;
        f.lod = [22.0, 54.0, cell as f32, (f64::from(GRID_UNITS) * cell / 64.0) as f32];
        let g0 = -((GRID / 2 * GRID_UNITS) as i32);
        f.grid = [GRID as i32, GRID_UNITS as i32, g0, g0];
        let half = |shift: u32| -(1i32 << (shift + 7));
        f.eco = [ECO as i32, ECO_NEAR_SHIFT as i32, half(ECO_NEAR_SHIFT), half(ECO_NEAR_SHIFT)];
        f.eco_far = [ECO as i32, ECO_FAR_SHIFT as i32, half(ECO_FAR_SHIFT), half(ECO_FAR_SHIFT)];
        f.norm = [NORM as i32, NORM_SHIFT as i32, -(1 << (NORM_SHIFT + 8)), -(1 << (NORM_SHIFT + 8))];
        f.cell0 = [u32::from(face), (i0 >> 6) as u32, (j0 >> 6) as u32, u32::from(CLUMP_LAYER)];
        f.wind = [0.6, -0.8, 0.0, 0.0];
        f.debug[3] = 1300.0;
        let st = 1i64 << 16;
        let axis = |i, j| b.transpose() * stw_planet_shape::offset::rel_offset_f64_ecef(&off, i, j, DVec2::ZERO, 0.0) / st as f64;
        let (di, dj) = (axis(st, 0), axis(0, st));
        let m = glam::DMat2::from_cols(DVec2::new(di.x, di.y), DVec2::new(dj.x, dj.y)).inverse();
        f.l2f = [m.x_axis.x as f32, m.y_axis.x as f32, m.x_axis.y as f32, m.y_axis.y as f32];
        let mut s = Self {
            f,
            profiles: species::profiles_gpu(cx * cy * ang.sin()),
            species: species::species_gpu(),
            opt: [u32::from(!include_str!("../shaders/grass.slang").contains("uint per_blade = segs * 6u;")), 0],
            clumps: Vec::new(),
            tufts: Vec::new(),
            tex: [Tex::flat(1, &[0.0]), Tex::flat(1, &[0.0; 4]), Tex::flat(1, &[0.0; 4]), Tex::flat(1, &[0.0, 0.0, 1.0, 0.0]), Tex::flat(1, &[0.0; 2]), Tex::flat(1, &[0.0; 2]), Tex::flat(1, &[1.0]), Tex::flat(1, &[0.0; 4])],
        };
        s.light(45.0, NOON);
        s.shares(std::array::from_fn(|k| f32::from(u8::from(k == q))));
        s.window([0, 0]);
        s
    }

    fn shares(&mut self, w: [f32; NUM_PROFILES]) {
        for k in [1, 2] {
            self.tex[k] = Tex(1, 512, 4, [[w[0], w[1], w[2], w[3]].repeat(256), [w[4], 0.0, 0.0, 0.0].repeat(256)].concat());
        }
    }

    /// Sun `up` degrees high in the south-west.
    fn light(&mut self, up: f32, (sun, sky): ([f32; 3], [f32; 3])) {
        let (s, c) = up.to_radians().sin_cos();
        self.f.sun = std::array::from_fn(|k| self.f.basis_u[k] * s - (self.f.basis_n[k] * 0.8 + self.f.basis_e[k] * 0.6) * c);
        self.f.sun_w = [sun[0], sun[1], sun[2], 1.0];
        self.f.sky_w = [sky[0], sky[1], sky[2], 0.0];
    }

    /// Candidate window round the camera cell `at` (cells from the anchor's).
    fn window(&mut self, at: [i32; 2]) {
        self.f.window = [at[0], at[1], (self.f.lod[1] * 1.1 / self.f.lod[2]).ceil() as i32 + 2, 6];
    }

    fn run(&self, entry: Entry, groups: [u32; 3], outs: usize) -> Out {
        static JOB: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let exe = program().unwrap();
        let mut job: Vec<u8> = bytemuck::cast_slice(&[entry as u32, groups[0], groups[1], groups[2], outs as u32]).to_vec();
        let mut put = |b: &[u8]| {
            job.extend((b.len() as u32).to_le_bytes());
            job.extend(b);
        };
        put(bytemuck::bytes_of(&self.f));
        put(bytemuck::cast_slice(&self.species));
        put(bytemuck::cast_slice(&self.profiles));
        put(bytemuck::cast_slice(&self.opt));
        put(&self.clumps);
        put(bytemuck::cast_slice(&self.tufts));
        for t in &self.tex {
            job.extend_from_slice(bytemuck::cast_slice(&[t.0, t.1, t.2]));
            job.extend_from_slice(bytemuck::cast_slice(&t.3));
        }
        let file = exe.with_extension(format!("job{}", JOB.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        std::fs::write(&file, &job).unwrap();
        let out = Command::new(exe).arg(&file).output().unwrap();
        let _ = std::fs::remove_file(&file);
        assert!(out.status.success(), "driver failed: {:?}", out.status);
        let w: Vec<u32> = out.stdout.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
        let (probe, rest) = w.split_at(4 * outs);
        let (emergent, rest) = rest.split_at((EMERGENT_N * EMERGENT_N) as usize);
        let (n, mut rest) = rest.split_at(4);
        let clumps = std::array::from_fn(|b| {
            let (mine, more) = rest.split_at(8 * n[b] as usize);
            rest = more;
            mine.chunks_exact(8).map(|c| (std::array::from_fn(|k| f32::from_bits(c[k])), std::array::from_fn(|k| c[4 + k]))).collect()
        });
        Out { probe: probe.chunks_exact(4).map(|c| std::array::from_fn(|k| f32::from_bits(c[k]))).collect(), emergent: emergent.to_vec(), clumps }
    }

    fn place(&self) -> Out {
        let n = (2 * self.f.window[2] as u32 + 1).div_ceil(16);
        self.run(Entry::Place, [n, n, 1], 0)
    }

    fn place_far(&self) -> Out {
        let n = (2 * (FAR_R1_M / (self.f.lod[2] * 4.0)) as u32 + 4).div_ceil(16);
        self.run(Entry::PlaceFar, [n, n, 1], 0)
    }

    /// Root in anchor metres (east, north).
    fn root(&self, c: &Clump) -> [f32; 2] {
        let dot = |a: [f32; 4]| (0..3).map(|k| a[k] * (c.0[k] - self.f.anchor_rel[k])).sum::<f32>();
        [dot(self.f.basis_e), dot(self.f.basis_n)]
    }

    /// The drawn elements of `clumps` (all in one bucket), summed per clump.
    fn plants(&self, bucket: usize, clumps: &[Clump]) -> Vec<[[f32; 4]; 5]> {
        let mut s = self.clone();
        s.clumps = vec![0; bucket * CAPACITY as usize * 32];
        for c in clumps {
            s.clumps.extend_from_slice(bytemuck::bytes_of(&c.0));
            s.clumps.extend_from_slice(bytemuck::bytes_of(&c.1));
        }
        // one group row per bucket: only the asked one has clumps, so ask for its row alone
        s.opt[1] = 0;
        let n = clumps.len() as u32;
        let out = s.run(Entry::Plant, [n.max(1), bucket as u32 + 1, 1], 5 * clumps.len().max(1));
        out.probe.chunks_exact(5).take(clumps.len()).map(|c| std::array::from_fn(|k| c[k])).collect()
    }

    /// Canopy and grass.surface over the ground rectangle centred `at` (east, north; m) with half
    /// sides `half`, `n` x `n` points.
    fn ground(&self, at: [f32; 2], half: [f32; 2], n: u32) -> Vec<([f32; 4], [f32; 4])> {
        let mut s = self.clone();
        s.tex[6] = Tex::flat(n, &[1.0]);
        let v = |e: f32, r: f32| std::array::from_fn(|k| if k < 3 { self.f.basis_e[k] * e + self.f.basis_n[k] * r } else { 0.0 });
        let c = v(at[0], at[1]);
        s.f.inv_view_proj = [v(half[0], 0.0), v(0.0, half[1]), [0.0; 4], std::array::from_fn(|k| if k < 3 { c[k] + self.f.anchor_rel[k] } else { 1.0 })];
        s.run(Entry::Ground, [n, n, 1], 2 * (n * n) as usize).probe.chunks_exact(2).map(|c| (c[0], c[1])).collect()
    }
}

/// Direct and sky weights (S, K): clear noon and a low sun (colours of the order the app passes).
const NOON: ([f32; 3], [f32; 3]) = ([2.6, 2.45, 2.2], [0.42, 0.55, 0.78]);
const LOW: ([f32; 3], [f32; 3]) = ([1.2, 0.78, 0.40], [0.30, 0.38, 0.52]);

const LUMA: [f32; 3] = [0.2126, 0.7152, 0.0722];
fn luma(c: &[f32]) -> f32 {
    c[0] * LUMA[0] + c[1] * LUMA[1] + c[2] * LUMA[2]
}

fn key(c: &Clump) -> [u32; 3] {
    [c.1[0] & 0xff00_00ff, c.1[1], c.1[2]]
}

#[test]
fn explore() {
    if program().is_none() {
        return;
    }
    let t = std::time::Instant::now();
    for q in 0..NUM_PROFILES {
        for eye in [1.7f32, 8.0] {
            println!("profile {q} eye {eye}");
            for d in [12.0f32, 18.0, 24.0, 32.0, 40.0, 50.0, 60.0, 80.0, 120.0] {
                let half = [6.0f32, 4.0];
                let area = 4.0 * half[0] * half[1];
                let mut row = String::new();
                // each alone at full weight, then as drawn
                let mut b = Scene::new(q, eye);
                let inside = |s: &Scene, c: &Clump| { let r = s.root(c); (r[0]).abs() < half[0] && (r[1] - d).abs() < half[1] };
                let mu = eye / (eye * eye + d * d).sqrt();
                let sum = |s: &Scene, o: &Out| {
                    let mut t = [[0f32; 4]; 4];
                    for k in 0..4 {
                        let mine: Vec<_> = o.clumps[k].iter().filter(|c| inside(s, c)).copied().collect();
                        if mine.is_empty() { continue; }
                        for p in s.plants(k, &mine) {
                            for (a, b) in t.iter_mut().zip(p) { for i in 0..4 { a[i] += b[i]; } }
                        }
                    }
                    t
                };
                let show = |n: &str, t: [[f32; 4]; 4]| {
                    let a = t[0][0].max(1e-9);
                    format!(" | {n} tau {:.2} h {:.2} lit {:.3} {:.3} {:.3} g/r {:.3}", t[0][0] / area / mu, t[0][1] / a, t[1][0] / a, t[1][1] / a, t[1][2] / a, t[3][1] / t[3][0].max(1e-9))
                };
                if d < 65.0 {
                    let o = b.place();
                    row += &show("drawn", sum(&b, &o));
                }
                let o = b.place_far();
                row += &show("wisps", sum(&b, &o));
                for (n, lod) in [("canopy", [22.0, 54.0]), ("canopy full", [0.01, 0.02])] {
                    (b.f.lod[0], b.f.lod[1]) = (lod[0], lod[1]);
                    b.f.debug[0] = 3.0;
                    let cov = b.ground([0.0, d], half, 24).iter().map(|p| -(1.0 - p.0[0]).max(1e-6).ln()).sum::<f32>() / 576.0;
                    b.f.debug[0] = 6.0;
                    let g = b.ground([0.0, d], half, 24);
                    let c: Vec<f32> = (0..3).map(|k| g.iter().map(|p| p.0[k]).sum::<f32>() / 576.0 / (1.0 - (-cov).exp()).max(1e-6)).collect();
                    row += &format!(" | {n} tau {cov:.2} lit {:.3} {:.3} {:.3}", c[0], c[1], c[2]);
                }
                println!("{d:5} {row}");
            }
        }
    }
    println!("{:.1} s", t.elapsed().as_secs_f32());
    let _ = (key(&([0.0; 4], [0; 4])), LOW, REACH, luma(&[0.0; 3]), Entry::Pixel as u32);
}
