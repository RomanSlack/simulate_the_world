//! What ADR 0044, 0047, 0096 and 0101 promise about grass, tested on the shader text that draws:
//! slangc turns `tests/contracts.slang` (which includes all of `grass.slang`) into C++, the system
//! compiler builds it once per test run (5 s of CPU), and each test runs dispatches of it on made
//! ground. No GPU and no data files. Skipped with a message without a C++ compiler.
use super::*;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::OnceLock;

/// Entry points in the order of `run[]` in tests/contracts.cpp.
#[derive(Clone, Copy)]
enum Entry {
    Place,
    PlaceFar,
    Plant,
    Pixel,
    Ground,
    Number,
    Porous,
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
        let base = PathBuf::from(env!("OUT_DIR")).join("contracts");
        let (cpp, exe) = (base.with_extension("cpp"), base.with_extension("exe"));
        // The two functions of the app's resolve that read grass.surface, as they are written.
        let app = std::fs::read_to_string(layer.join("../../apps/stw/shaders/app.slang")).unwrap();
        let text = |head: &str| {
            let rest = &app[app.find(head).unwrap_or_else(|| panic!("app.slang has no {head}"))..];
            rest[..rest.find("\n}\n").unwrap() + 3].replace("rp.", "fr.").replace("sun_vis.", "depth_tex.")
        };
        std::fs::write(base.with_file_name("resolve_part.slang"), text("float3 sun_share(") + &text("float blade_sun(")).unwrap();
        let mut c = Command::new(slang);
        c.arg("-I").arg(env!("OUT_DIR"));
        c.arg(layer.join("tests/contracts.slang")).args(["-target", "cpp", "-matrix-layout-column-major", "-stage", "compute"]);
        for i in ["shaders", "../planet-shape/shaders", "../procgen-core/shaders"] {
            c.arg("-I").arg(layer.join(i));
        }
        for e in ["place_cs", "place_far_cs", "plant_probe", "pixel_probe", "ground_probe", "number_probe", "porous_probe"] {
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
            ("g.DEPTH", "depth_tex"), ("g.BED", "snow_bed"), ("g.ARGS", "args"), ("g.EMERGENT", "emergent"), ("g.CLUMPS", "clumps"), ("g.ORDER", "clump_order"), ("g.PROBE", "probe"),
        ] {
            driver = [(' ', ' '), ('.', '.'), (';', ';')].iter().fold(driver, |d, (end, _)| d.replace(&format!("{mark}{end}"), &format!("g.{}{end}", named(name))));
        }
        let frame = globals.split_whitespace().find(|w| w.starts_with("Frame_") && w.ends_with('*')).unwrap();
        driver = driver.replace("FRAME", frame.trim_end_matches('*'));
        std::fs::write(&cpp, format!("{made}\n{driver}")).unwrap();
        let out = Command::new("c++").args(["-std=c++17", "-O1", "-w", "-o"]).arg(&exe).arg(&cpp).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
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
    /// Vertex layout, bucket, clumps, layer height (mm): see tests/contracts.slang.
    opt: [u32; 4],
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
            opt: [layout(), 0, 0, 50],
            clumps: Vec::new(),
            tufts: Vec::new(),
            tex: [Tex::flat(1, &[0.0]), Tex::flat(1, &[0.0; 4]), Tex::flat(1, &[0.0; 4]), Tex::flat(1, &[0.0, 0.0, 1.0, 0.0]), Tex::flat(1, &[0.0; 2]), Tex::flat(1, &[0.0; 2]), Tex::flat(1, &[1.0]), Tex::flat(1, &[0.0; 4])],
        };
        s.light(45.0, NOON);
        s.shares(std::array::from_fn(|k| f32::from(u8::from(k == q))));
        s.look_at([0.0, 0.0], 60.0);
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

    /// Looks for plants only within `r` metres of `at` (east, north; m from the anchor), wherever
    /// the eye is: the same lattice cells, fewer of them.
    fn look_at(&mut self, at: [f32; 2], r: f32) {
        let cell = |k: usize| ((self.f.l2f[k] * at[0] + self.f.l2f[k + 1] * at[1]) / 64.0).floor() as i32;
        self.f.window = [cell(0), cell(2), (r / self.f.lod[2]).ceil() as i32 + 1, 6];
    }

    /// Moves the eye to `at` (m from the anchor).
    fn eye(&mut self, at: [f32; 3]) {
        self.f.cam_local = [at[0], at[1], at[2], 0.0];
        for k in 0..3 {
            self.f.anchor_rel[k] = -(self.f.basis_e[k] * at[0] + self.f.basis_n[k] * at[1] + self.f.basis_u[k] * at[2]);
        }
    }

    fn run(&self, entry: Entry, groups: [u32; 3], outs: usize) -> Out {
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
        let mut child = Command::new(exe).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        child.stdin.take().unwrap().write_all(&job).unwrap(); // the driver reads all before it writes
        let out = child.wait_with_output().unwrap();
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

    /// This scene with `clumps` in `bucket`.
    fn with(&self, bucket: usize, clumps: &[Clump]) -> Self {
        let mut s = self.clone();
        s.clumps = vec![0; bucket * CAPACITY as usize * 32];
        for c in clumps {
            s.clumps.extend_from_slice(bytemuck::bytes_of(&c.0));
            s.clumps.extend_from_slice(bytemuck::bytes_of(&c.1));
        }
        s.opt = [s.opt[0], bucket as u32, clumps.len() as u32, s.opt[3]];
        s
    }

    /// What `plant_probe` sums per clump.
    fn plants(&self, bucket: usize, clumps: &[Clump]) -> Vec<Vec<[f32; 4]>> {
        let s = self.with(bucket, clumps);
        s.run(Entry::Plant, [clumps.len() as u32, 1, 1], 35 * clumps.len()).probe.chunks_exact(35).map(<[_]>::to_vec).collect()
    }

    /// One pixel in the middle of every element of `clumps`: colour, grass.surface.
    fn pixels(&self, bucket: usize, clumps: &[Clump]) -> Vec<([f32; 4], [f32; 4])> {
        let (n, blades) = (clumps.len(), [128, 64, 16, 6][bucket]);
        let s = self.with(bucket, clumps);
        s.run(Entry::Pixel, [n as u32, blades, 1], 2 * n * blades as usize).probe.chunks_exact(2).map(|c| (c[0], c[1])).collect()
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

/// Direct and sky weights (S, K) as apps/stw makes them (Lighting::new: S is the terrain's sun
/// tint, K that times sky over sun irradiance): high sun, and a sun 5 to 12 degrees up.
const NOON: ([f32; 3], [f32; 3]) = ([2.0, 1.92, 1.80], [0.14, 0.211, 0.36]);
const LOW: ([f32; 3], [f32; 3]) = ([1.0, 0.96, 0.90], [0.35, 0.576, 1.26]);

const LUMA: [f32; 3] = [0.2126, 0.7152, 0.0722];
fn luma(c: &[f32]) -> f32 {
    c[0] * LUMA[0] + c[1] * LUMA[1] + c[2] * LUMA[2]
}

fn mean(v: impl Iterator<Item = f32>) -> f32 {
    let (s, n) = v.fold((0.0, 0.0), |(s, n), x| (s + x, n + 1.0));
    s / f32::max(n, 1.0)
}

/// How grass.draw numbers its vertices (tests/contracts.slang, `corner`).
fn layout() -> u32 {
    let g = include_str!("../shaders/grass.slang");
    if g.contains("blade += (group >> 18u)") { 2 } else { u32::from(!g.contains("uint per_blade = segs * 6u;")) }
}

/// What stays the same when the eye moves: species, cured patch and the two seeds.
fn key(c: &Clump) -> [u32; 4] {
    [c.1[0] & 0xff, c.1[0] >> 24, c.1[1], c.1[2]]
}

/// Tufts of grass (not forbs, forest plants or logs) within `r` metres of the anchor.
fn tufts(s: &Scene, o: &Out, r: f32) -> Vec<Clump> {
    let near = |c: &Clump| s.root(c)[0].hypot(s.root(c)[1]) < r;
    o.clumps.iter().flatten().filter(|c| c.1[0] & 0xff < 128 && near(c)).copied().collect()
}

/// ADR 0096: b (and g on blades) is the direct sun's share of the shade: 1 without sky, 0 without
/// sun, and the sun's and the sky's part add up to the whole, so nothing is lit twice.
#[test]
fn direct_and_sky_parts_add_up_at_every_sun_height() {
    if program().is_none() {
        return;
    }
    let none = [0.0; 3];
    for (up, (sun, sky)) in [(5.0, LOW), (20.0, LOW), (45.0, NOON), (72.0, NOON)] {
        for q in 0..NUM_PROFILES {
            let mut s = Scene::new(q, 1.7);
            let look = |s: &mut Scene, l| {
                s.light(up, l);
                s.ground([0.0, 45.0], [20.0, 25.0], 12)
            };
            let (both, day, dusk) = (look(&mut s, (sun, sky)), look(&mut s, (sun, none)), look(&mut s, (none, sky)));
            for ((b, d), k) in both.iter().zip(&day).zip(&dusk) {
                assert!(b.0[3] > 0.99, "ground of a grass community is covered: {}", b.0[3]);
                for c in 0..3 {
                    assert!((d.0[c] + k.0[c] - b.0[c]).abs() < 2e-3 * b.0[c], "profile {q}, sun {up}: {:?} + {:?} is not {:?}", d.0, k.0, b.0);
                }
                assert!(b.1[0] == 0.0 && b.1[1] == 0.0 && b.1[3] == b.0[3], "the canopy claims blades: {:?}", b.1);
                assert!((b.1[2] - luma(&d.0) / luma(&b.0)).abs() < 2e-3, "profile {q}, sun {up}: share {} of {:?} over {:?}", b.1[2], d.0, b.0);
                assert!((d.1[2] - 1.0).abs() < 1e-3 && k.1[2] == 0.0, "one light alone: {} and {}", d.1[2], k.1[2]);
            }
        }
    }
}

/// The same on blades, wisps and forbs, which also must leave the canopy's channels alone
/// (ADR 0101 rule 2: r coverage, g the share, b and a the canopy's).
#[test]
fn blades_publish_their_direct_share() {
    if program().is_none() {
        return;
    }
    let none = [0.0; 3];
    let mut seen = 0;
    for (up, (sun, sky)) in [(8.0, LOW), (45.0, NOON)] {
        let mut s = Scene::new(0, 1.7);
        s.light(up, (sun, sky));
        s.look_at([0.0, 5.0], 2.0);
        let o = s.place();
        for (b, list) in o.clumps.iter().enumerate() {
            let some: Vec<Clump> = list.iter().step_by(7).take(40).copied().collect();
            let look = |s: &mut Scene, l| {
                s.light(up, l);
                s.pixels(b, &some)
            };
            let (both, day) = (look(&mut s, (sun, sky)), look(&mut s, (sun, none)));
            for (x, d) in both.iter().zip(&day).filter(|(x, _)| x.0[3] > 0.0) {
                seen += 1;
                assert!(x.1[0] == 1.0 && x.1[2] == 0.0 && x.1[3] == x.0[3], "surface {:?}", x.1);
                assert!((0.0..=1.0).contains(&x.1[1]));
                let want = luma(&d.0) / luma(&x.0);
                assert!((x.1[1] - want).abs() < 5e-3, "sun {up}: share {} but the sun gives {want}", x.1[1]);
            }
        }
    }
    assert!(seen > 500, "{seen} blade pixels looked at");
}

/// No leaf gives back more light than it gets, and more plants give more cover, not more light.
#[test]
fn leaves_do_not_make_light() {
    for s in SPECIES {
        // Reflected, and transmitted as leaf_shade passes it on (T times R, greener).
        for c in 0..3 {
            for (r, t) in [(s.green[c] * 1.36, s.green_t * 4.0), (s.cured[c] * 1.20, 0.35), (s.head[c] * 1.06, 0.25)] {
                let back = r * 1.28 * (1.0 + t * [0.9, 1.25, 0.6][c]);
                assert!(back < 1.0, "{} channel {c}: {back}", s.name);
            }
        }
    }
    if program().is_none() {
        return;
    }
    let mut s = Scene::new(0, 8.0);
    for up in [5.0, 20.0, 45.0, 72.0] {
        let l = if up < 30.0 { LOW } else { NOON };
        s.light(up, l);
        let mut last = 0.0;
        for density in [0.0, 4.0, 12.0, 23.0, 60.0] {
            s.profiles[0].ground[3] = density;
            s.f.debug[0] = 0.0;
            let all = s.ground([0.0, 70.0], [15.0, 15.0], 12);
            for (c, _) in &all {
                for k in 0..3 {
                    assert!(c[k] >= 0.0 && c[k] < l.0[k] + l.1[k], "sun {up}, {density} tufts per m2: {c:?} of {l:?}");
                }
            }
            s.f.debug[0] = 3.0;
            let cover = mean(s.ground([0.0, 70.0], [15.0, 15.0], 12).iter().map(|p| p.0[0]));
            assert!(cover <= 1.0 && (density == 0.0 && cover == 0.0 || cover > last), "{density} tufts per m2 cover {cover}, fewer covered {last}");
            last = cover;
        }
    }
}

/// How many tufts, where and which is decided by integers of the address: another eye position,
/// lens, sun, wind and snow load find the same plants at the same spots.
#[test]
fn the_same_plants_from_anywhere() {
    if program().is_none() {
        return;
    }
    let mut a = Scene::new(0, 1.7);
    a.look_at([0.0, 0.0], 6.0);
    let mut b = a.clone();
    b.eye([9.0, -7.0, 4.0]);
    b.f.anchor_rel[3] = 2100.0;
    b.light(9.0, LOW);
    b.f.plant_snow = [0.8, 9.0, 3.0, 0.4];
    let (oa, ob) = (a.place(), b.place());
    let list = |s: &Scene, o: &Out| {
        let mut v: Vec<_> = tufts(s, o, 5.0).iter().map(|c| (key(c), s.root(c), c.1[3] & 0xffff)).collect();
        v.sort_by_key(|x| x.0);
        v
    };
    let (la, lb) = (list(&a, &oa), list(&b, &ob));
    assert!(la.len() > 500, "{} tufts", la.len());
    assert_eq!(la.len(), lb.len());
    for (x, y) in la.iter().zip(&lb) {
        assert_eq!((x.0, x.2), (y.0, y.2), "another plant");
        assert!((x.1[0] - y.1[0]).hypot(x.1[1] - y.1[1]) < 1e-3, "{:?} moved to {:?}", x.1, y.1);
    }
    assert_eq!(oa.emergent, ob.emergent);
}

/// The profile's density is what stands on the ground (the patches average to 1 over the planet,
/// and all profiles share them here, so their ratio is exact but for chance).
#[test]
fn density_is_the_profiles() {
    if program().is_none() {
        return;
    }
    let r = 7.0f32;
    let n: Vec<f32> = (0..NUM_PROFILES)
        .map(|q| {
            let mut s = Scene::new(q, 1.7);
            s.look_at([0.0, 0.0], 8.0);
            tufts(&s, &s.place(), r).len() as f32 / PROFILES[q].density
        })
        .collect();
    let m = mean(n.iter().copied());
    eprintln!("tufts per m2 over the profile's density: {:?}", n.iter().map(|n| n / (std::f32::consts::PI * r * r)).collect::<Vec<_>>());
    for (q, n) in n.iter().enumerate() {
        let chance = 4.0 / (n * PROFILES[q].density).sqrt();
        assert!((n / m - 1.0).abs() < chance + 0.02, "profile {q}: {} of the others", n / m);
    }
}

/// ADR 0044: no root in water or on rock (mask at or over half), near or far; the other bank
/// keeps every plant it had.
#[test]
fn no_roots_in_water_or_rock() {
    if program().is_none() {
        return;
    }
    let mut dry = Scene::new(0, 1.7);
    dry.look_at([0.0, 0.0], 6.0);
    let mut wet = dry.clone();
    // the half of the grid with the lower i is water
    let half = |n: u32, v: f32| Tex(n, n, 2, (0..n * n).flat_map(|k| [if k % n < n / 2 { v } else { 0.0 }, 0.0]).collect());
    wet.tex[4] = half(GRID, 1.0);
    let east = |s: &Scene, c: &Clump| {
        let [e, n] = s.root(c);
        (s.f.l2f[0] * e + s.f.l2f[1] * n) / GRID_UNITS as f32 // height texels from the shore's texel
    };
    let (d, w) = (dry.place(), wet.place());
    let (d, w) = (tufts(&dry, &d, 5.0), tufts(&wet, &w, 5.0));
    let shore = w.iter().map(|c| east(&wet, c)).fold(f32::MAX, f32::min);
    assert!(shore >= -0.51, "a root {shore} texels into the water");
    let bank = |s: &Scene, l: &[Clump]| l.iter().filter(|c| east(s, c) > 0.0).map(key).collect::<std::collections::BTreeSet<_>>();
    assert!(bank(&wet, &w).len() > 200);
    assert_eq!(bank(&dry, &d), bank(&wet, &w), "the dry bank lost or gained plants");
    // far tufts, on their own coarser grid
    wet.tex[5] = Tex(FAR, FAR, 2, (0..FAR * FAR).flat_map(|k| [0.0, if k % FAR < FAR / 2 { 1.0 } else { 0.0 }]).collect());
    let far = &wet.place_far().clumps[3];
    let into = far.iter().map(|c| east(&wet, c) * GRID_UNITS as f32 / FAR_UNITS as f32).fold(f32::MAX, f32::min);
    assert!(far.len() > 1000 && into > -0.66, "{} far tufts, {into} texels into the water", far.len());
}

/// ADR 0038 and 0047: a tuft stands out of the snow whole or is buried whole, none under deep
/// snow; no wisps and none beyond 40 m, where the fitted snow cover holds them.
#[test]
fn deep_snow_buries_grass() {
    if program().is_none() {
        return;
    }
    let mut last = usize::MAX;
    for depth in [0.0, 0.05, 0.15, 0.3, 1.2] {
        let mut n = 0;
        for q in 0..NUM_PROFILES {
            let mut s = Scene::new(q, 1.7);
            s.look_at([0.0, 0.0], 4.0);
            s.f.snow[0] = depth;
            let o = s.place();
            for c in tufts(&s, &o, 4.0) {
                let leaf = SPECIES[(c.1[0] & 0xff) as usize].leaf_m * (c.1[3] & 0xffff) as f32 / 16384.0;
                assert!(leaf > 1.39 * depth, "a leaf of {leaf} m drawn in {depth} m of snow");
                n += 1;
            }
            if depth > 0.0 {
                assert!(s.place_far().clumps[3].is_empty(), "far tufts on snow");
            }
        }
        assert!(n < last, "{n} tufts in {depth} m of snow, {last} in less");
        last = n;
    }
    assert_eq!(last, 0, "grass in 1.2 m of snow");
}

/// `grass.emergent`, which snow and the ground between tufts read, holds plants that are drawn:
/// each entry is the root and height of a tuft in its cell, and no cell with a tuft is empty.
#[test]
fn the_published_tufts_are_the_drawn_ones() {
    if program().is_none() {
        return;
    }
    for snow in [0.0, 0.1] {
        let mut s = Scene::new(0, 1.7);
        s.look_at([0.0, 0.0], 6.0);
        s.f.snow[0] = snow;
        let o = s.place();
        let mut cells = std::collections::BTreeMap::<usize, Vec<([f32; 2], f32)>>::new();
        for c in tufts(&s, &o, 5.5) {
            let g = s.root(&c).map(|v| v / EMERGENT_CELL_M + (EMERGENT_N / 2) as f32);
            let leaf = SPECIES[(c.1[0] & 0xff) as usize].leaf_m * (c.1[3] & 0xffff) as f32 / 16384.0;
            cells.entry(g[1] as usize * EMERGENT_N as usize + g[0] as usize).or_default().push(([g[0].fract(), g[1].fract()], 0.8 * leaf - snow));
        }
        let mut n = 0;
        for (at, mine) in &cells {
            let e = [at % EMERGENT_N as usize, at / EMERGENT_N as usize].map(|v| (v as f32 - (EMERGENT_N / 2) as f32) * EMERGENT_CELL_M);
            if e[0].hypot(e[1]) > 4.5 {
                continue;
            }
            let tall = mine.iter().map(|t| t.1).fold(0.0, f32::max);
            let k = o.emergent[*at];
            if tall < 0.012 {
                continue;
            }
            n += 1;
            let (h, x, y) = ((k >> 22) as f32 * 0.002, (k >> 8 & 255) as f32 / 256.0, (k & 255) as f32 / 256.0);
            assert!((h - tall).abs() < 0.0045, "snow {snow}: {h} m published, {tall} m drawn");
            assert!(mine.iter().any(|t| (t.1 - h).abs() < 0.0045 && (t.0[0] - x).abs() < 0.012 && (t.0[1] - y).abs() < 0.012), "no such root in the cell");
        }
        assert!(n > 100, "{n} cells looked at");
    }
}

/// ADR 0047: snow on blades needs snow at hand, goes with the thaw and thins in wind; the
/// drivers never move a plant or change the ground depth.
#[test]
fn drivers_load_and_clear_the_blades() {
    if program().is_none() {
        return;
    }
    let mut s = Scene::new(0, 1.7);
    s.look_at([0.0, 4.0], 1.5);
    s.f.snow[0] = 0.05;
    let o = s.place();
    let (b, list) = o.clumps.iter().enumerate().max_by_key(|c| c.1.len()).unwrap();
    let some: Vec<Clump> = list.iter().take(60).copied().collect();
    let mut with = |d: [f32; 4]| {
        s.f.plant_snow = d;
        assert_eq!(s.place().clumps.iter().map(Vec::len).sum::<usize>(), o.clumps.iter().map(Vec::len).sum::<usize>(), "{d:?} changed the plants");
        let p = s.plants(b, &some);
        (mean(p.iter().map(|p| p[0][3])), p.iter().map(|p| p[2]).collect::<Vec<_>>())
    };
    let (dry, roots) = with([0.0; 4]);
    let (half, _) = with([0.5, 0.0, 0.0, 0.0]);
    let (full, same) = with([1.0, 0.0, 0.0, 0.0]);
    let (blown, _) = with([1.0, 9.0, 3.0, 0.0]);
    let (thawing, _) = with([1.0, 0.0, 0.0, 0.5]);
    let (thawed, _) = with([1.0, 0.0, 0.0, 1.0]);
    let (gale_dry, _) = with([0.0, 9.0, 3.0, 0.7]);
    eprintln!("load: none {dry}, half {half}, full {full}, full in wind {blown}, half thawed {thawing}, thawed {thawed}");
    assert!(dry == 0.0 && gale_dry == 0.0 && thawed == 0.0);
    assert!(half > 0.0 && half < full && thawing < full && blown < 0.8 * full);
    assert_eq!(roots, same);
}

/// ADR 0096 point 2 and ADR 0101 rule 2: from the one number grass publishes, the app's resolve
/// (its own `sun_share`) finds the direct share of each colour channel again, so grass in shadow
/// keeps its colour.
#[test]
fn the_resolve_finds_the_share_of_each_channel() {
    if program().is_none() {
        return;
    }
    let none = [0.0; 3];
    for (up, (sun, sky)) in [(12.0, LOW), (45.0, NOON), (70.0, NOON)] {
        for q in 0..NUM_PROFILES {
            let mut s = Scene::new(q, 1.7);
            let look = |s: &mut Scene, l| {
                s.light(up, l);
                s.ground([0.0, 45.0], [20.0, 25.0], 12)
            };
            let (day, both) = (look(&mut s, (sun, none)), look(&mut s, (sun, sky)));
            let table = s.run(Entry::Number, [256, 1, 1], 256).probe;
            assert!(table[0][..3] == [0.0; 3] && table.windows(2).all(|w| (0..3).all(|c| w[0][c] <= w[1][c] && w[1][c] <= 1.0)));
            for c in 0..3 {
                let off = mean(both.iter().zip(&day).map(|(b, d)| {
                    let (at, f) = ((b.1[2] * 255.0) as usize, (b.1[2] * 255.0).fract());
                    let share = table[at][c] * (1.0 - f) + table[(at + 1).min(255)][c] * f;
                    share - d.0[c] / b.0[c]
                }));
                assert!(off.abs() < 0.04, "profile {q}, sun {up}: channel {c} gets {off} more sun than it has");
            }
        }
    }
}

/// ADR 0096 point 3: one dark ray beside a blade does not blacken it, a shadow does.
#[test]
fn a_clump_is_porous_to_the_sun() {
    if program().is_none() {
        return;
    }
    let mut s = Scene::new(0, 1.7);
    let mut look = |sun: &dyn Fn(i32, i32) -> f32| {
        s.tex[6] = Tex(24, 24, 1, (0..24 * 24).map(|k| sun(k % 24, k / 24)).collect());
        s.run(Entry::Porous, [3, 1, 1], 3).probe.iter().map(|p| p[0]).collect::<Vec<_>>() // 2, 20 and 60 m away
    };
    assert!(look(&|_, _| 1.0).iter().all(|v| (v - 1.0).abs() < 1e-6));
    assert!(look(&|_, _| 0.0).iter().all(|v| *v == 0.0));
    let hole = look(&|x, y| f32::from(u8::from((x, y) != (12, 12))));
    assert!(hole.iter().all(|v| *v > 0.75), "one dark pixel: {hole:?}");
    let ray = look(&|x, y| f32::from(u8::from((x, y) == (12, 12))));
    assert!(ray[0] < 0.25, "one lit pixel in shadow: {ray:?}");
}

/// Patches thin and thicken the field about the profile's density.
#[test]
fn patches_keep_the_mean_density() {
    if program().is_none() {
        return;
    }
    let t: Vec<f32> = Scene::new(0, 1.7).run(Entry::Number, [256, 1, 1], 256).probe.iter().map(|p| p[3]).collect();
    assert!(t.windows(2).all(|w| w[0] <= w[1]) && t[0] > 0.0);
    assert!((mean(t.iter().copied()) / 256.0 - 1.0).abs() < 0.01, "mean {}", mean(t.iter().copied()));
}
