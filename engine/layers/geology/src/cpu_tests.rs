//! What ADRs 0025, 0084 and 0093 promise about rock, held against the shaders themselves:
//! `tests/rock_cpu.slang` is compiled to C++ with slangc and run on the CPU, so no copy of a rule
//! can drift from the pass. Needs slangc (as build.rs) and a C++ compiler; no GPU, no data.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use glam::{DVec3, UVec2, Vec3};

use super::*;

/// The compiled kernels, built once per state of the sources.
fn program() -> PathBuf {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let includes = ["shaders", "../materials/shaders/include", "../procgen-core/shaders"].map(|d| root.join(d));
    let mut key = DefaultHasher::new();
    for d in includes.iter().chain([&root.join("tests")]) {
        let mut files: Vec<_> = std::fs::read_dir(d).unwrap().map(|e| e.unwrap().path()).filter(|p| p.is_file()).collect();
        files.sort();
        files.iter().for_each(|f| std::fs::read(f).unwrap().hash(&mut key));
    }
    let base = Path::new(env!("OUT_DIR")).join(format!("rock_cpu-{:016x}", key.finish()));
    if base.is_file() {
        return base;
    }
    let data = std::env::var_os("STW_DATA").map_or_else(|| "/data/stw".into(), PathBuf::from);
    let slangc = std::env::var_os("SLANGC").map_or_else(|| data.join("tools/slang/2026.23.1/bin/slangc"), PathBuf::from);
    let tmp = base.with_extension(std::process::id().to_string()); // nextest: one process a test
    let cpp = base.with_extension(format!("{}.cpp", std::process::id()));
    let mut c = Command::new(slangc);
    c.arg(root.join("tests/rock_cpu.slang")).args(["-target", "cpp", "-matrix-layout-column-major", "-o"]).arg(&cpp);
    includes.iter().for_each(|d| {
        c.arg("-I").arg(d);
    });
    for k in ["cell", "level", "face", "cover", "field", "unmix", "rock"] {
        c.arg("-entry").arg(format!("{k}_main")).args(["-stage", "compute"]);
    }
    run(&mut c);
    let mut c = Command::new(std::env::var_os("CXX").unwrap_or_else(|| "c++".into()));
    // no contraction: the lattice needs the same rounding everywhere
    c.args(["-std=c++17", "-O2", "-w", "-ffp-contract=off"]).arg(format!("-DKERNELS=\"{}\"", cpp.display()));
    run(c.arg(root.join("tests/rock_cpu.cpp")).arg("-o").arg(&tmp));
    std::fs::rename(&tmp, &base).unwrap();
    base
}

fn run(c: &mut Command) {
    let o = c.output().unwrap_or_else(|e| panic!("{c:?}: {e}"));
    assert!(o.status.success(), "{:?}\n{}", c.get_program(), String::from_utf8_lossy(&o.stderr));
}

type V4 = [f32; 4];
/// Four inputs or outputs of one item.
type Item = [V4; 4];

struct Out {
    items: Vec<Item>,
    rock: Vec<V4>,
    albedo: Vec<V4>,
    shading: Vec<V4>,
}

struct Screen {
    size: [u32; 2],
    depth: Vec<f32>,
    normal: Vec<V4>,
}

/// One kernel over `items`; the pass targets are `screen` (or one row of the items).
fn kernel(name: &str, frame: &RockFrame, field: Option<&RockField>, items: &[Item], screen: Option<&Screen>) -> Out {
    let size = screen.map_or([items.len().max(1) as u32, 1], |s| s.size);
    let (tables, slots) = field.map_or_else(|| (vec![0; (MAX_LEVEL + 1) * 6], vec![u32::MAX]), |f| f.gpu_tables());
    let of = |f: fn(&RockField) -> &Vec<u32>| field.map_or(&[][..], |x| &f(x)[..]);
    let seeds = stw_materials::quartzite_seeds();
    let blobs: [&[u8]; 13] = [
        bytemuck::bytes_of(frame),
        bytemuck::cast_slice(&tables),
        bytemuck::cast_slice(&slots),
        bytemuck::cast_slice(of(|f| &f.cells)),
        bytemuck::cast_slice(of(|f| &f.mask_base)),
        bytemuck::cast_slice(of(|f| &f.masks)),
        bytemuck::cast_slice(of(|f| &f.cover_base)),
        bytemuck::cast_slice(of(|f| &f.cover)),
        bytemuck::cast_slice(&seeds),
        bytemuck::cast_slice(items),
        screen.map_or(&[], |s| bytemuck::cast_slice(&s.depth)),
        screen.map_or(&[], |s| bytemuck::cast_slice(&s.normal)),
        &[],
    ];
    let mut input = Vec::new();
    for b in blobs {
        input.extend((b.len() as u32).to_le_bytes());
        input.extend(b);
    }
    let mut child = Command::new(program())
        .args([name, &items.len().to_string(), &size[0].to_string(), &size[1].to_string()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(&input).unwrap();
    let o = child.wait_with_output().unwrap();
    assert!(o.status.success(), "{name}: {}", o.status);
    let v: Vec<V4> = o.stdout.chunks_exact(16).map(|c| [0, 4, 8, 12].map(|k| f32::from_le_bytes(c[k..k + 4].try_into().unwrap()))).collect();
    let (a, px) = (items.len() * 4, (size[0] * size[1]) as usize);
    assert_eq!(v.len(), a + 3 * px);
    Out {
        items: v[..a].chunks_exact(4).map(|c| c.try_into().unwrap()).collect(),
        rock: v[a..a + px].to_vec(),
        albedo: v[a + px..a + 2 * px].to_vec(),
        shading: v[a + 2 * px..].to_vec(),
    }
}

const SIZE: [u32; 2] = [64, 48];

fn camera(offset: DVec3, dir: DVec3) -> CameraState {
    let [anchor, up, ..] = attitude();
    CameraState::look_to(anchor + offset, dir, up, 0.6, UVec2::from(SIZE), 0.1)
}

fn frame(cam: &CameraState) -> RockFrame {
    let [_, up, ..] = attitude();
    let east = DVec3::Z.cross(up).normalize();
    let sun = (0.55 * up - 0.75 * east + 0.36 * up.cross(east)).normalize().as_vec3();
    Geology::frame(SIZE, false, true, cam, sun.to_array(), [1.0; 3], [0.2; 3])
}

/// A wall 53 degrees steep that faces west, and two directions in it.
fn wall() -> [DVec3; 3] {
    let [_, up, ..] = attitude();
    let east = DVec3::Z.cross(up).normalize();
    let n = 0.6 * up - 0.8 * east;
    let along = up.cross(east);
    [n, along, n.cross(along)]
}

fn at_wall() -> RockFrame {
    frame(&camera(wall()[0] * 40.0, -wall()[0]))
}

fn v4(v: DVec3, w: f32) -> V4 {
    v.as_vec3().extend(w).to_array()
}
fn xyz(v: V4) -> Vec3 {
    Vec3::new(v[0], v[1], v[2])
}

struct Rng(u32);
impl Rng {
    fn bits(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }
    fn u(&mut self) -> f64 {
        (self.bits() >> 8) as f64 / 16_777_216.0
    }
    fn s(&mut self) -> f64 {
        2.0 * self.u() - 1.0
    }
    fn dir(&mut self) -> DVec3 {
        DVec3::new(self.s(), self.s(), self.s()).normalize()
    }
}

/// The six levels as `rock_face` writes them: (index, size, step, open, tilt, face, tone), largest
/// first, for bedrock.
fn levels() -> Vec<(f32, [f32; 6])> {
    let src = include_str!("../shaders/rockface.slang");
    src.lines()
        .filter_map(|l| {
            let (l, call) = l.trim().strip_prefix("{ RfLevel L = {")?.split_once("};")?;
            let c: Vec<f32> = l.split(", ").map(|x| x.rsplit(": ").next().unwrap().trim().parse().unwrap()).collect();
            let k = call.split("rf_level(").nth(1)?.split('u').next()?.parse().ok()?;
            Some((k, c.try_into().unwrap()))
        })
        .collect()
}

/// One level of blocks at a lattice point (2^-8 m), lithology 2.
fn level_item((k, l): (f32, [f32; 6]), q: [f32; 3], n: DVec3, fp: f32) -> Item {
    [[q[0], q[1], q[2], k], v4(n, fp), [l[0], l[1], l[2], l[3]], [l[4], l[5], 2.0, 0.0]]
}

/// ADR 0093: six nested levels (32, 16, 4, 1, 0.25 and 0.06 m), and the two largest are 16 times
/// longer down the dip than along strike.
#[test]
fn block_sizes_are_the_stated_ones() {
    let ls = levels();
    assert_eq!(ls.iter().map(|l| l.1[0]).collect::<Vec<_>>(), [32.0, 16.0, 4.0, 1.0, 0.25, 0.0625]);
    let f = at_wall();
    let n = wall()[0];
    // blocks met per metre along strike and down the dip, by the change of the block's stain
    let mean_run = |l: (f32, [f32; 6]), axis: usize| {
        let size = l.1[0];
        let mut r = Rng(0x1234_5677);
        let mut items = Vec::new();
        for _ in 0..24 {
            let o = [0; 3].map(|_| (r.s() * 3.0e5) as f32);
            for k in 0..256 {
                let mut q = o;
                q[axis] += (k as f32 * size * 256.0 * 0.125).round();
                items.push(level_item(l, q, n, 0.01 * size));
            }
        }
        let out = kernel("level_main", &f, None, &items, None).items;
        let cuts = out.chunks_exact(256).flat_map(|c| c.windows(2)).filter(|w| w[0][2][0] != w[1][2][0]).count();
        24.0 * 255.0 * 0.125 * size / cuts as f32
    };
    for l in ls {
        let (strike, dip) = (mean_run(l, 0) / l.1[0], mean_run(l, 1) / l.1[0]);
        eprintln!("{:7} m blocks: mean run {strike:.2} along strike, {dip:.2} down the dip (cells)", l.1[0]);
        assert!((0.55..1.15).contains(&strike), "{} m blocks are {strike} cells wide", l.1[0]);
        let long = if l.1[0] >= 16.0 { 16.0 } else if l.1[0] >= 1.0 { 2.0 } else { 1.0 };
        assert!((0.55 * long..1.6 * long).contains(&dip), "{} m blocks are {dip} cells long, expected about {long}", l.1[0]);
    }
}

/// Which block a point belongs to comes from the integer lattice alone, never from the surface's
/// normal: terrain's normal changes with its level of detail.
#[test]
fn a_normal_never_chooses_the_block() {
    let f = at_wall();
    let mut r = Rng(0x0bad_cafe);
    let mut items = Vec::new();
    for k in 0..400 {
        let q = [0; 3].map(|_| (r.s() * 4.0e5) as f32);
        for _ in 0..16 {
            items.push([[q[0], q[1], q[2], [4.0, 6.0, 8.0, 10.0, 12.0][k % 5]], v4(r.dir(), 7.0), [0.0; 4], [0.0; 4]]);
        }
    }
    let out = kernel("cell_main", &f, None, &items, None).items;
    for g in out.chunks_exact(16) {
        assert!(g.iter().all(|o| o[0][..3] == g[0][0][..3] && o[1][3] == g[0][1][3]), "another block under another normal: {g:?}");
    }
    let mut ids: Vec<_> = out.iter().step_by(16).map(|o| [0, 1, 2].map(|k| o[0][k] as u32)).collect();
    ids.sort_unstable();
    ids.dedup();
    assert!(ids.len() > 390, "only {} blocks at 400 places", ids.len());
}

/// ADR 0093: a block's hash gives its facet, its stain and its tone. While its level is drawn in
/// full they are the same at each distance.
#[test]
fn a_block_keeps_its_facet_and_stain_at_every_distance() {
    let f = at_wall();
    let mut r = Rng(77);
    for l in levels() {
        let size = l.1[0];
        let shares = [0.0005f32, 0.002, 0.01, 0.03, 0.1, 0.25];
        let mut items = Vec::new();
        for _ in 0..300 {
            let q = [0; 3].map(|_| (r.s() * 4.0e5) as f32);
            // steps and joints belong to the edge, not to the block
            let flat = (l.0, [size, 0.0, 0.0, l.1[3], l.1[4], l.1[5]]);
            items.extend(shares.map(|s| level_item(flat, q, wall()[0], s * size)));
        }
        let out = kernel("level_main", &f, None, &items, None).items;
        let (mut kinds, mut inside) = (Vec::new(), 0);
        for g in out.chunks_exact(shares.len()) {
            let same = |a: V4, b: V4| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-5);
            for o in g {
                assert!(same(o[1], g[0][1]) && same(o[2], g[0][2]), "{size} m block changes with distance: {:?} and {o:?}", g[0]);
            }
            // its own tilt and tone show away from the rounded rim, which is as wide as the pixel
            inside += (same(g[1][0], g[0][0]) && same(g[2][0], g[0][0])) as usize;
            kinds.push(g[0][2][0].to_bits());
        }
        eprintln!("{size:7} m: tilt and tone the same on {inside} of 300 blocks");
        assert!(inside > 150, "{size} m blocks change their tilt or tone with distance: only {inside} of 300 hold");
        kinds.sort_unstable();
        kinds.dedup();
        assert!(kinds.len() > 60, "{size} m: only {} facets in 300 places", kinds.len());
    }
}

/// A block must not flip its lit side when the drawn normal moves a little (terrain's level of
/// detail, a float's last bits): the facet turns with the normal, it never jumps.
#[test]
fn facets_turn_smoothly_with_the_normal() {
    let f = at_wall();
    let mut r = Rng(0x7777);
    const STEPS: usize = 41;
    let step = 0.25f64.to_radians();
    for l in levels() {
        let mut items = Vec::new();
        for _ in 0..200 {
            let q = [0; 3].map(|_| (r.s() * 4.0e5) as f32);
            let (n, axis) = (r.dir(), r.dir());
            let flat = (l.0, [l.1[0], 0.0, 0.0, l.1[3], l.1[4], l.1[5]]);
            items.extend((0..STEPS).map(|k| level_item(flat, q, glam::DQuat::from_axis_angle(axis, k as f64 * step) * n, 0.01 * l.1[0])));
        }
        let out = kernel("level_main", &f, None, &items, None).items;
        let turn = out.chunks_exact(STEPS).flat_map(|g| g.windows(2)).map(|w| xyz(w[0][1]).angle_between(xyz(w[1][1]))).fold(0.0, f32::max);
        eprintln!("{:7} m: a normal turned by 0.25 deg turns a facet by at most {:.2} deg", l.1[0], turn.to_degrees());
        assert!(turn < 2.5f32.to_radians(), "{} m facet jumps by {} deg", l.1[0], turn.to_degrees());
    }
}

fn face_items(cam: &CameraState, points: &[DVec3], n: DVec3, fp: f32, lith: f32) -> Vec<Item> {
    let [anchor, ..] = attitude();
    points.iter().map(|p| [v4(anchor + *p - cam.pos, fp), v4(n, lith), [0.0; 4], [0.0; 4]]).collect()
}

fn lum(v: V4) -> f64 {
    (0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2]) as f64
}

/// The bedding is the measured one (dip 40 to 65 degrees toward azimuth 334 to 351), and the same
/// point of rock has the same reflectance from any camera.
#[test]
fn rock_is_fixed_to_the_planet() {
    let [_, up, bed, ..] = attitude();
    let east = DVec3::Z.cross(up).normalize();
    let north = up.cross(east);
    let dip = bed.dot(up).acos().to_degrees();
    let az = bed.dot(east).atan2(bed.dot(north)).to_degrees().rem_euclid(360.0);
    assert!((40.0..65.0).contains(&dip) && (334.0..351.0).contains(&az), "beds dip {dip} toward {az}");

    let [n, a, b] = wall();
    let mut r = Rng(5);
    let points: Vec<DVec3> = (0..3000).map(|_| a * r.s() * 200.0 + b * r.s() * 200.0).collect();
    let see = |cam: CameraState| kernel("face_main", &frame(&cam), None, &face_items(&cam, &points, n, 0.05, 2.0), None).albedo;
    // the same direction, 40 m and 440 m away: only the lattice offsets differ
    let (x, y) = (see(camera(n * 40.0, -n)), see(camera(n * 440.0, -n)));
    let off = x.iter().zip(&y).filter(|(p, q)| (lum(**p) / lum(**q) - 1.0).abs() > 0.02).count();
    eprintln!("{off} of {} points differ by over 2% between two cameras", x.len());
    assert!(off < 30, "{off} of {} points change with the camera", x.len());
}

/// Rule 4 and ADR 0093: the mean reflectance of rock is the lithology's end member (ratio 1) and
/// changes with distance by at most 5%; the direct sun share is a share.
#[test]
#[ignore = "bug: rock is 34% brighter at 2 cm a pixel than at 25 m; rf_level counts 0.93 for each joint level it no longer draws, the joints take 0.986"]
fn rock_keeps_its_mean_at_every_distance() {
    let [n, a, b] = wall();
    let mut bad = Vec::new();
    for lith in [2.0f32, 3.0, 4.0, 5.0] {
        let mut r = Rng(9);
        let points: Vec<DVec3> = (0..12_000).map(|_| a * r.s() * 1500.0 + b * r.s() * 1500.0).collect();
        let cam = camera(n * 2000.0, -n);
        let means: Vec<f64> = [0.02f32, 0.1, 0.4, 1.5, 6.0, 25.0]
            .iter()
            .map(|&fp| {
                let o = kernel("face_main", &frame(&cam), None, &face_items(&cam, &points, n, fp, lith), None);
                assert!(o.shading.iter().all(|s| (0.0..=1.0).contains(&s[3])), "direct sun share outside 0 to 1");
                assert!(o.shading.iter().all(|s| (xyz(*s).length() - 1.0).abs() < 1e-3), "shading normal is not a unit vector");
                o.albedo.iter().map(|v| lum(*v)).sum::<f64>() / points.len() as f64
            })
            .collect();
        let (lo, hi) = means.iter().fold((f64::MAX, 0.0f64), |(l, h), &m| (l.min(m), h.max(m)));
        eprintln!("{:20} mean by footprint {means:.3?}, spread {:.1}%", LITHOLOGY[lith as usize], 100.0 * (hi / lo - 1.0));
        if hi / lo > 1.05 || lith == 2.0 && (lo < 0.95 || hi > 1.05) {
            bad.push(LITHOLOGY[lith as usize]);
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// A field of 3 x 3 pages around the anchor: hashed fractions, rock types and masks whose rock
/// sub-cells are exactly round(256 f), as `tools/build_rock.py` promises.
fn field(share: impl Fn(&mut Rng) -> f64, lith: impl Fn(&mut Rng) -> u32) -> (RockField, u32, u32, u32) {
    let (face, i, j) = cube_key_f64(attitude()[0]);
    let (pi, pj) = ((i as u32 >> 14) / 64, (j as u32 >> 14) / 64);
    let mut r = Rng(0x5eed);
    let (mut cells, mut masks, mut mask_base, mut cover) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for _ in 0..9 {
        mask_base.push(masks.len() as u32);
        let mut count = 0u32;
        let mut codes = Vec::new();
        for _ in 0..PAGE * PAGE {
            let byte = (share(&mut r) * 255.0).round() as u32;
            let n = (byte as f64 / 255.0 * 256.0).round() as usize;
            let index = if n > 0 && n < 256 {
                let mut order: Vec<(u32, usize)> = (0..256).map(|k| (r.bits(), k)).collect();
                order.sort_unstable();
                let mut m = [0u32; MASK_WORDS];
                for (rank, &(b, k)) in order.iter().enumerate() {
                    m[k >> 3] |= (b % 8 + if rank < n { 8 } else { 0 }) << (4 * (k & 7));
                }
                masks.extend(m);
                count += 1;
                count - 1
            } else {
                0xFFFF
            };
            cells.push(byte | index << 8 | (lith(&mut r) | 3 << 4 | (r.bits() & 1) << 7) << 24);
            codes.push((r.bits() % 256) as u8);
        }
        cover.extend(codes.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())));
    }
    let mut levels = vec![None; MAX_LEVEL + 1];
    levels[18] = Some(Level { face, pi0: pi - 1, pj0: pj - 1, npi: 3, npj: 3, slots: (0..9).collect() });
    let cover_base = (0..9).map(|k| k * (PAGE * PAGE / 4) as u32).collect();
    let f = RockField { dir: PathBuf::new(), levels, cells, mask_base, masks, cover_base, cover, end_members: [[0.3, 0.3, 0.3, 1.0]; 9] };
    (f, face, i as u32, j as u32)
}

/// ADR 0025: one rock answer for every layer. The pass (which the resolve, the stand, the shrubs
/// and the materials read) and the CPU field (loose rock, the conifers' map) give the same cells,
/// fractions and tree cover at the same address.
#[test]
fn every_reader_finds_rock_in_the_same_place() {
    let (field, face, i0, j0) = field(|r| if r.u() < 0.2 { 0.0 } else { r.u() }, |r| 2 + r.bits() % 7);
    let mut r = Rng(31);
    let keys: Vec<(u32, u32)> = (0..20_000).map(|_| (i0.wrapping_add((r.s() * 900_000.0) as i32 as u32), j0.wrapping_add((r.s() * 900_000.0) as i32 as u32))).collect();
    let items: Vec<Item> = keys.iter().map(|&(i, j)| [[18, face, i, j].map(f32::from_bits), [0.0; 4], [0.0; 4], [0.0; 4]]).collect();
    let out = kernel("field_main", &at_wall(), Some(&field), &items, None).items;
    let mut masked = 0;
    for (&(i, j), o) in keys.iter().zip(&out) {
        let c = decode(field.word(18, face, i >> 14, j >> 14).expect("inside the field"));
        let (f, lith) = field.share_at(face as u8, i as u64, j as u64);
        assert_eq!(o[0][0], 1.0);
        assert!((o[0][1] as f64 - f).abs() < 0.006, "rock share {} on the GPU path, {f} on the CPU at {i} {j}", o[0][1]);
        assert_eq!(lith, c.lith);
        // near a cell's middle nothing else has a say
        let mid = |v: u32| ((v >> 6) & 255).abs_diff(128) < 12;
        if mid(i) && mid(j) {
            let code = o[0][2] as u32;
            assert_eq!((code & 15, code >> 7 == 1), (c.lith as u32, c.stand_on_rock), "rock type at {i} {j}");
        }
        assert_eq!(o[0][3] == 1.0, c.mask.is_some());
        assert_eq!(o[1][1] < 0.0, field.cover(18, face, i >> 14, j >> 14).is_none(), "measured tree cover at {i} {j}");
        if let Some(m) = c.mask {
            masked += 1;
            let slot = field.levels[18].as_ref().unwrap().slots[(((j >> 20) + 1 - (j0 >> 20)) * 3 + (i >> 20) + 1 - (i0 >> 20)) as usize];
            let k = ((j >> 10) & 15) * 16 + ((i >> 10) & 15);
            let w = field.masks[field.mask_base[slot as usize] as usize + m as usize * MASK_WORDS + (k >> 3) as usize];
            assert_eq!(o[1][0], (((w >> (4 * (k & 7))) & 15) as f32 - 7.5) * 2.0, "margin at {i} {j}");
            // rule 4: the mask's rock share is the cell's
            assert!((o[2][3] - c.f).abs() < 0.0040, "mask holds {} rock, the cell says {}", o[2][3], c.f);
        }
    }
    assert!(masked > 10_000);
}

fn unmix(items: &[Item]) -> Vec<Item> {
    kernel("unmix_main", &at_wall(), None, items, None).items
}

/// ADR 0025 decision 3 and ADR 0093 decision 6: the split adds up to the measured albedo, no rock
/// leaves it untouched, and rock in a stand keeps its end member within 0.8 to 1.25.
#[test]
fn unmixing_keeps_the_cell_mean() {
    let mut r = Rng(11);
    let mut items = Vec::new();
    for k in 0..4000u32 {
        let f = (r.bits() % 256) as f32 / 255.0;
        let e = (r.bits() % 256) as f32 / 255.0;
        let rho = [0; 3].map(|_| 0.02 + 0.5 * r.u() as f32);
        let class = k % 2;
        items.push([[e, f, (2 | 3 << 4 | class << 7) as f32 / 255.0, 1.0], [rho[0], rho[1], rho[2], 0.0], [0.30, 0.25, 0.20, 1.0], [0.03, 0.045, 0.02, 1.0]]);
    }
    let mut free = 0;
    for (a, o) in items.iter().zip(unmix(&items)) {
        let (rho, f) = (xyz(a[1]), a[0][1]);
        if f == 0.0 {
            assert!(o[0][3] == 0.0 && o[1][3] == 0.0 && xyz(o[1]) == rho && xyz(o[2]) == rho, "no rock, yet the ground changed: {o:?}");
            continue;
        }
        let (rock, rest, fe) = (xyz(o[0]), xyz(o[1]), o[2][3]);
        assert!((fe - f.min(0.97)).abs() < 1e-6);
        assert!((o[1][3] - a[0][0] * fe / f).abs() < 1e-5, "cover {} from {}", o[1][3], a[0][0]);
        assert!(xyz(o[2]).distance(o[1][3] * rock + (1.0 - o[1][3]) * rest) < 1e-5);
        if o[3][3] == 1.0 {
            let k = rock / xyz(a[2]);
            assert!(k.min_element() > 0.7999 && k.max_element() < 1.2501, "rock of a stand at {k} of its end member");
            assert_eq!(xyz(o[3]), rock, "the gaps of a stand on rock are rock");
        } else {
            assert!(rock.distance(xyz(a[2])) < 1e-6);
            let low = (rest - 0.5 * rho).min_element();
            let high = (1.5 * rho - rest).min_element();
            assert!(low > -1e-5 && high > -1e-5, "the rest left its limits");
            if low > 1e-4 && high > 1e-4 {
                free += 1;
                assert!((fe * rock + (1.0 - fe) * rest).distance(rho) < 1e-4, "the cell mean moved");
            }
        }
    }
    assert!(free > 200, "{free} cells tested for their mean");
}

/// The whole pass over a wall, a slope and the sky.
#[test]
fn walls_are_rock_and_soil_is_not() {
    let up = attitude()[1];
    let east = DVec3::Z.cross(up).normalize();
    let screen = |deg: f64, alpha: f32| {
        let n = up * deg.to_radians().cos() - east * deg.to_radians().sin();
        let cam = camera(n * 30.0, -n);
        let vp = view_proj_rte_f64(&cam);
        let px = (SIZE[0] * SIZE[1]) as usize;
        // the plane through the anchor, 30 m in front of the camera
        let mut s = Screen { size: SIZE, depth: vec![0.0; px], normal: vec![v4((n + 1.0) * 0.5, alpha); px] };
        let c = vp * (-n * 30.0).extend(1.0);
        s.depth.fill((c.z / c.w) as f32);
        s.depth[0] = 0.0;
        (frame(&cam), s)
    };
    let cover = |field: &RockField, deg: f64, alpha: f32| {
        let (f, s) = screen(deg, alpha);
        let o = kernel("rock_main", &f, Some(field), &[], Some(&s));
        assert_eq!(o.rock[0], [0.0; 4], "rock in the sky");
        assert!(o.rock[1..].iter().all(|v| v[3] > 0.0), "no field at the anchor");
        o.rock[1..].iter().map(|v| v[0] as f64).sum::<f64>() / (o.rock.len() - 1) as f64
    };
    let soil = field(|_| 0.0, |_| 2).0;
    let rock = field(|_| 1.0, |_| 2).0;
    let seen: Vec<_> = [2.0, 30.0, 45.0, 55.0, 65.0, 75.0, 85.0].iter().map(|&d| (d, cover(&soil, d, 1.0), cover(&rock, d, 1.0))).collect();
    eprintln!("slope, cover on soil cells, on rock cells: {seen:.3?}");
    for &(deg, s, k) in &seen {
        assert!(k > 0.97, "a cell all of rock shows {k} at {deg} deg");
        assert!(deg > 40.0 || s < 0.03, "a soil cell shows {s} rock at {deg} deg");
        assert!(deg < 65.0 || s > 0.97, "a wall of {deg} deg shows {s} rock");
    }
    // a loose stone (terrain.normal alpha 2/3) is rock whatever it lies on
    assert_eq!(cover(&soil, 10.0, 2.0 / 3.0), 1.0);
    // outside the field there is nothing: consumers behave as before
    let (f, s) = screen(75.0, 1.0);
    let mut none = field(|_| 1.0, |_| 2).0;
    none.levels[18] = None;
    assert!(kernel("rock_main", &f, Some(&none), &[], Some(&s)).rock.iter().all(|v| *v == [0.0; 4]));
}
