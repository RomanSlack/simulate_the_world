//! Contract: a struct that Rust writes and Slang reads has the same fields, in the same order, at
//! the same offsets and with the same scalar types on both sides. Two swapped `vec4` fields have
//! the same offsets, so the names are compared too.
//!
//! Covers the whole engine without registration. Every `.slang` file with an entry point or a binding is
//! reflected by `slangc -reflection-json` (no code generation, the layout flags of the build
//! scripts), and each constant or structured buffer of a struct type is compared with the
//! `#[repr(C)]` struct of the same name (or name + `Gpu`, `U`, ...) found in the Rust sources.
//! A new struct needs nothing if the names agree. If they do not, the test says what to add below.
//!
//! Not covered: buffers of plain scalars and vectors indexed by hand (`forms`, `cl_tables`, ...),
//! vertex attributes, and what a component of a `vec4` means.
//!
//! `STW_LAYOUT_ROOT=<dir with layers/ and apps/>` checks another tree with the same binary.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

use serde_json::Value;
use syn::visit::Visit;

/// (shader file, Slang struct, Rust struct as `file.rs::Name`) where the name rule finds none or several.
const PAIRS: &[(&str, &str, &str)] = &[
    ("bench/shaders/standin_terrain.slang", "Header", "layers/render-core/src/vis.rs::ClusterHeader"),
    ("layers/core-coords/shaders/precision_probe.slang", "Sample", "layers/core-coords/src/gpu.rs::ProbeSample"),
    ("layers/render-core/shaders/taau.slang", "TaaParams", "layers/render-core/src/taau.rs::TaauParams"),
    ("layers/shrubs/shaders/near.slang", "Frame", "layers/shrubs/src/near.rs::NearFrame"),
    ("layers/terrain-micro/shaders/talus.slang", "TalusBlock", "layers/terrain-micro/src/talus_pass.rs::GpuBlock"),
    ("layers/terrain-micro/shaders/talus.slang", "TalusVertex", "layers/terrain-micro/src/block_shape.rs::Vertex"),
    ("layers/trees-broadleaf/shaders/broadleaf.slang", "Frame", "layers/trees-broadleaf/src/pass.rs::FrameU"),
    ("layers/trees-broadleaf/shaders/far_shadow.slang", "Frame", "layers/trees-broadleaf/src/far_shadow.rs::FrameU"),
    ("layers/trees-broadleaf/shaders/leaves.slang", "Frame", "layers/trees-broadleaf/src/pass.rs::FrameU"),
    ("layers/trees-broadleaf/shaders/leaves.slang", "Spec", "layers/trees-broadleaf/src/pass.rs::LeafSpecU"),
    ("layers/water-rivers/shaders/river_probe.slang", "RiverSegment", "layers/water-rivers/src/lib.rs::SegmentGpu"),
    ("layers/water-rivers/shaders/rivers.slang", "RiverSegment", "layers/water-rivers/src/lib.rs::SegmentGpu"),
    ("layers/water-rivers/shaders/rivers.slang", "RiverPassFrame", "layers/water-rivers/src/pass.rs::PassFrameGpu"),
    ("layers/weather/shaders/air.slang", "AirFrame", "layers/weather/src/air.rs::AirGpu"),
    ("layers/weather/shaders/air_map.slang", "AirFrame", "layers/weather/src/air.rs::AirGpu"),
    ("layers/wetland/shaders/wetland.slang", "WetFrame", "layers/wetland/src/pass.rs::FrameU"),
];

/// (Slang struct, bytes, shader folder, who fills it) for buffers with no Rust struct. Only the size is
/// checked: when it changes, read the packing code named here, fix it if needed, then change the number.
const BY_HAND: &[(&str, usize, &str, &str)] = &[
    ("BlockFrame", 192, "apps/stw/", "apps/stw/src/blocks.rs, data[0..12]"),
    ("Block", 96, "apps/stw/", "apps/stw/src/blocks.rs, [[f32; 4]; 6]"),
    ("Flurry", 17440, "apps/stw/", "apps/stw/src/snowfall.rs, u[..], SOURCE_IDS = 25 is particle_sources"),
    ("GroundFrame", 80, "layers/atmosphere/", "layers/atmosphere/src/bin/sky-bench.rs"),
    ("ClParamBlock", 2832, "layers/", "layers/clouds/src/field.rs, one array of vec4"),
    ("FadeFrame", 32, "layers/clouds/", "layers/clouds/src/shadow.rs, fade_uniform"),
    ("Params", 32, "layers/core-coords/", "layers/core-coords/src/gpu.rs, time_determinism_gpu"),
    ("Clump", 32, "layers/grass/", "written by the GPU"),
    ("Query", 64, "layers/wind/", "layers/wind/tests, ask(): 4 u32, 12 f32"),
    ("ProbeParams", 16, "layers/lighting-gi/", "layers/lighting-gi/tests/gpu.rs"),
    ("ProbeIn", 80, "layers/materials/", "layers/materials/tests/foliage.rs"),
    ("ProbeParams", 16, "layers/ocean/", "layers/ocean/src/gpu.rs"),
    ("ProbeParams", 16, "layers/planet-shape/", "layers/planet-shape/src/gpu.rs"),
    ("BusyParams", 16, "layers/render-core/", "layers/render-core/src/testing.rs"),
    ("Oct", 64, "layers/terrain-micro/", "layers/terrain-micro/src/pass.rs, gpu_octaves"),
    ("LevelU", 16, "layers/terrain/", "layers/terrain/src/gpu_select.rs, terrain.sel_levels"),
    ("PageInfo", 48, "layers/terrain/", "written by the GPU, from Edit"),
    ("Mode", 16, "layers/water-lakes/", "layers/water-lakes/src/waves.rs, gpu_modes"),
];

/// (Rust struct, Rust field, its Slang names in memory order): the same thing under other names.
/// Compare the meaning by hand before adding a line.
const RENAMED: &[(&str, &str, &[&str])] = &[
    ("ResolveParams", "woodland.packed", &["woodland"]),
    ("FrameGpu", "woodland.packed", &["woodland"]),
    ("SkyFrameGpu", "twilight", &["twilightDir", "twilightLight", "twilightEast", "twilightNorth"]),
    ("CelestialGpu", "icrs_rows", &["icrs_x", "icrs_y", "icrs_z"]),
    ("ClipFrameGpu", "levels.bx", &["L.box"]),
    ("ClipFrameGpu", "levels.ext", &["L.ext"]),
    ("ClipFrameGpu", "levels.org", &["L.org"]),
    ("ClipFrameGpu", "levels.bake", &["L.bake"]),
    ("ClipFrameGpu", "levels.zr", &["L.zr"]),
    ("CloudFrameGpu", "reg_shells", &["reg"]),
    ("CameraGpu", "near", &["near_m"]),
    ("FrameGpu", "basis", &["basis_e", "basis_n", "basis_u"]),
    ("ClusterHeader", "center", &["center_x", "center_y", "center_z"]),
    ("ClusterHeader", "material_id", &["material_layer"]),
    ("LeafArchU", "origin", &["box"]),
    ("GenJob", "alb", &["alb0", "alb1"]),
    ("GenJob", "fine", &["fine0", "fine1"]),
    ("SlotInfo", "alb", &["alb0", "alb1"]),
    ("SunUniform", "sunset.info", &["sunset"]),
    ("FrameU", "enu", &["enu_e", "enu_n", "enu_u"]),
    ("StandFrame", "map_axes", &["map_e", "map_n", "map_u"]),
    ("StandFrame", "map_i", &["map_i0", "map_i1"]),
    ("StandFrame", "map_j", &["map_j0", "map_j1"]),
];

/// (shader file, bindings) that share one slot on purpose: different entry points of one module.
const SHARED_SLOTS: &[(&str, &[&str])] = &[
    ("apps/stw/shaders/app.slang", &["rp", "sf"]),
    ("apps/stw/shaders/app.slang", &["snow_depth_test", "surface_ldr"]),
    ("apps/stw/shaders/app.slang", &["launch_surface", "vis_depth"]),
    ("layers/atmosphere/shaders/lut.slang", &["transmittance_lut", "transmittance_out"]),
    ("layers/terrain/shaders/terrain.slang", &["du", "jobs"]),
    ("layers/terrain/shaders/terrain.slang", &["c_land", "pages", "slots"]),
    ("layers/terrain/shaders/terrain.slang", &["c_drain", "instances", "verts"]),
    ("layers/terrain/shaders/terrain.slang", &["c_normal", "gp", "rverts"]),
    ("layers/terrain/shaders/terrain.slang", &["albedo_atlas", "c_depth", "slots_w"]),
    ("layers/terrain/shaders/terrain.slang", &["albedo_sampler", "slot_meta_w"]),
];

/// One 32-bit word of a struct: scalar kind (`f`, `u`, `i`) and the field path it belongs to.
type Words = BTreeMap<usize, (char, String)>;

fn root() -> PathBuf {
    std::env::var_os("STW_LAYOUT_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
}

/// Every file below `layers`, `apps` and `bench` with this extension, as paths relative to the root.
fn files(ext: &str) -> Vec<String> {
    fn walk(root: &Path, dir: &Path, ext: &str, out: &mut Vec<String>) {
        for e in std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()) {
            let name = e.file_name().unwrap().to_string_lossy().to_string();
            if e.is_dir() && !["target", "out", "gallery"].contains(&name.as_str()) {
                walk(root, &e, ext, out);
            } else if e.extension().is_some_and(|x| x == ext) {
                out.push(e.strip_prefix(root).unwrap().to_string_lossy().to_string());
            }
        }
    }
    let (root, mut out) = (root(), Vec::new());
    for top in ["layers", "apps", "bench"] {
        walk(&root, &root.join(top), ext, &mut out);
    }
    out.sort();
    out
}

/// The crate a file belongs to: its path up to `src`, `shaders`, `examples`, ...
fn krate(file: &str) -> &str {
    let cut = ["/src/", "/shaders/", "/examples/", "/tests/", "/benches/"].iter().filter_map(|d| file.find(d)).min();
    &file[..cut.unwrap_or(file.len())]
}

// ---- Rust side -------------------------------------------------------------------------------

struct RustStruct {
    file: String,
    name: String,
    fields: Vec<(String, syn::Type)>,
}

#[derive(Default)]
struct Rust {
    file: String,
    structs: Vec<RustStruct>,
    consts: HashMap<String, Vec<(String, syn::Expr)>>,
    types: HashMap<String, Vec<(String, syn::Type)>>,
}

impl<'a> Visit<'a> for Rust {
    fn visit_item_struct(&mut self, s: &'a syn::ItemStruct) {
        let mut repr_c = false;
        for a in s.attrs.iter().filter(|a| a.path().is_ident("repr")) {
            let _ = a.parse_nested_meta(|m| {
                repr_c |= m.path.is_ident("C");
                if m.input.peek(syn::token::Paren) {
                    let inner;
                    syn::parenthesized!(inner in m.input);
                    inner.parse::<syn::LitInt>()?;
                }
                Ok(())
            });
        }
        if repr_c {
            let name = |(i, f): (usize, &syn::Field)| (f.ident.as_ref().map_or(i.to_string(), |n| n.to_string()), f.ty.clone());
            let fields = s.fields.iter().enumerate().map(name).collect();
            self.structs.push(RustStruct { file: self.file.clone(), name: s.ident.to_string(), fields });
        }
    }
    fn visit_item_const(&mut self, c: &'a syn::ItemConst) {
        self.consts.entry(c.ident.to_string()).or_default().push((self.file.clone(), (*c.expr).clone()));
    }
    fn visit_item_type(&mut self, t: &'a syn::ItemType) {
        self.types.entry(t.ident.to_string()).or_default().push((self.file.clone(), (*t.ty).clone()));
    }
}

/// The definition a name in `file` means: same file, else same crate, else anywhere.
fn nearest<'a, T>(all: &'a [T], file: &str, of: impl Fn(&T) -> &str) -> Option<&'a T> {
    let same_file = all.iter().find(|t| of(t) == file);
    same_file.or_else(|| all.iter().find(|t| krate(of(t)) == krate(file))).or_else(|| all.first())
}

impl Rust {
    fn load() -> Rust {
        let mut r = Rust::default();
        for f in files("rs") {
            let text = std::fs::read_to_string(root().join(&f)).unwrap();
            let ast = syn::parse_file(&text).unwrap_or_else(|e| panic!("{f}: {e}"));
            r.file = f;
            r.visit_file(&ast);
        }
        r
    }

    fn eval(&self, e: &syn::Expr, file: &str) -> usize {
        match e {
            syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Int(n), .. }) => n.base10_parse().unwrap(),
            syn::Expr::Paren(p) => self.eval(&p.expr, file),
            syn::Expr::Cast(c) => self.eval(&c.expr, file),
            syn::Expr::Binary(b) => {
                let (x, y) = (self.eval(&b.left, file), self.eval(&b.right, file));
                match b.op {
                    syn::BinOp::Add(_) => x + y,
                    syn::BinOp::Sub(_) => x - y,
                    syn::BinOp::Mul(_) => x * y,
                    syn::BinOp::Div(_) => x / y,
                    syn::BinOp::Shl(_) => x << y,
                    _ => panic!("{file}: operator in an array length: teach eval() about it"),
                }
            }
            syn::Expr::Path(p) => {
                let name = p.path.segments.last().unwrap().ident.to_string();
                let c = self.consts.get(&name).and_then(|c| nearest(c, file, |c| &c.0));
                let (f, e) = c.unwrap_or_else(|| panic!("{file}: constant {name} not found"));
                self.eval(e, f)
            }
            _ => panic!("{file}: array length is not a plain expression: teach eval() about it"),
        }
    }

    /// Writes the words of `ty` at `at` and returns (size, alignment), by the rules of `repr(C)`.
    fn lay(&self, ty: &syn::Type, file: &str, at: usize, path: &str, out: &mut Words) -> (usize, usize) {
        match ty {
            syn::Type::Array(a) => {
                let (size, align) = self.lay(&a.elem, file, at, path, out);
                let n = self.eval(&a.len, file);
                for i in 1..n {
                    self.lay(&a.elem, file, at + i * size, path, out);
                }
                (n * size, align)
            }
            syn::Type::Path(p) => {
                let name = p.path.segments.last().unwrap().ident.to_string();
                let (kind, size) = match name.as_str() {
                    "f32" => ('f', 4),
                    "u32" => ('u', 4),
                    "i32" => ('i', 4),
                    // Smaller integers share a word that the shader unpacks from a uint.
                    "u16" | "i16" => ('u', 2),
                    "u8" | "i8" => ('u', 1),
                    _ => {
                        if let Some((f, t)) = self.types.get(&name).and_then(|t| nearest(t, file, |t| &t.0)) {
                            return self.lay(t, f, at, path, out);
                        }
                        let named: Vec<&RustStruct> = self.structs.iter().filter(|s| s.name == name).collect();
                        let s = nearest(&named, file, |s| &s.file).unwrap_or_else(|| panic!("{file}: type {name} has no layout this test knows"));
                        return self.lay_struct(s, at, path, out);
                    }
                };
                out.entry(at / 4 * 4).or_insert((kind, path.to_string()));
                (size, size)
            }
            _ => panic!("{file}: field {path} has a type this test does not know"),
        }
    }

    fn lay_struct(&self, s: &RustStruct, at: usize, path: &str, out: &mut Words) -> (usize, usize) {
        let (mut size, mut align) = (0usize, 1);
        for (name, ty) in &s.fields {
            // The alignment is only known after a layout, so lay out once into a scratch map.
            let a = self.lay(ty, &s.file, 0, "", &mut Words::new()).1;
            size = size.next_multiple_of(a);
            let path = if path.is_empty() { name.clone() } else { format!("{path}.{name}") };
            size += self.lay(ty, &s.file, at + size, &path, out).0;
            align = align.max(a);
        }
        (size.next_multiple_of(align), align)
    }

    /// The Rust struct a Slang struct is written from, or why there is none.
    fn partner(&self, shader: &str, slang: &str) -> Result<&RustStruct, String> {
        if let Some((_, _, rust)) = PAIRS.iter().find(|p| p.0 == shader && p.1 == slang) {
            let (file, name) = rust.split_once("::").unwrap();
            let s = self.structs.iter().find(|s| s.file == file && s.name == name);
            return s.ok_or_else(|| format!("PAIRS names {rust}, which does not exist"));
        }
        let base = |n: &str| ["Uniforms", "Uniform", "Gpu", "U"].iter().find_map(|x| n.strip_suffix(x)).unwrap_or(n).trim_start_matches("Gpu").to_string();
        let all: Vec<&RustStruct> = self.structs.iter().filter(|s| base(&s.name) == base(slang)).collect();
        let own: Vec<&RustStruct> = all.iter().filter(|s| krate(&s.file) == krate(shader)).copied().collect();
        let exact: Vec<&RustStruct> = own.iter().filter(|s| s.name == slang).copied().collect();
        match (&exact[..], &own[..], &all[..]) {
            ([s], _, _) | (_, [s], _) | (_, [], [s]) => Ok(s),
            _ => Err(format!(
                "{} Rust structs could be its writer. Give both sides the same name, or add a line to PAIRS (or BY_HAND) in {}",
                if own.is_empty() { all.len() } else { own.len() },
                file!()
            )),
        }
    }
}

// ---- Slang side ------------------------------------------------------------------------------

struct Module {
    shader: String,
    /// Reflection, or the compiler's message.
    json: Result<Value, String>,
}

/// Reflects every shader that has an entry point or a binding.
fn modules() -> &'static [Module] {
    static ALL: OnceLock<Vec<Module>> = OnceLock::new();
    ALL.get_or_init(|| {
        let slangc = std::env::var_os("SLANGC").map(PathBuf::from).unwrap_or_else(|| {
            let data = std::env::var_os("STW_DATA").map(PathBuf::from).unwrap_or_else(|| "/data/stw".into());
            data.join("tools/slang/2026.23.1/bin/slangc")
        });
        assert!(slangc.is_file(), "slangc not found at {}: set SLANGC", slangc.display());
        let shaders = files("slang");
        let dirs: BTreeSet<PathBuf> = shaders.iter().map(|s| root().join(s).parent().unwrap().to_path_buf()).collect();
        // A file with entry points that another file includes is checked as part of that file.
        let text: Vec<String> = shaders.iter().map(|s| std::fs::read_to_string(root().join(s)).unwrap()).collect();
        let included: BTreeSet<&str> = text
            .iter()
            .flat_map(|t| t.lines().filter_map(|l| l.trim().strip_prefix("#include")))
            .filter_map(|l| l.split('"').nth(1)?.rsplit('/').next())
            .collect();
        let has = |t: &str| ["[shader(", "[numthreads(", "vk::binding("].iter().any(|m| t.contains(m));
        let entry = |(s, t): &(&String, &String)| has(t) && !included.contains(s.rsplit('/').next().unwrap());
        let shaders: Vec<&String> = shaders.iter().zip(&text).filter(entry).map(|(s, _)| s).collect();
        // Cargo's own scratch folder: the next run overwrites the files, nothing is deleted.
        let tmp = std::env::var_os("STW_LAYOUT_TMP").map_or_else(|| Path::new(env!("CARGO_TARGET_TMPDIR")).join("gpu-layout"), PathBuf::from);
        std::fs::create_dir_all(&tmp).unwrap();
        let (next, done) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
        std::thread::scope(|s| {
            for _ in 0..std::thread::available_parallelism().map_or(2, |n| n.get().min(6)) {
                s.spawn(|| {
                    while let Some(shader) = shaders.get(next.fetch_add(1, Ordering::Relaxed)) {
                        let out = tmp.join(shader.replace('/', "_"));
                        let mut c = Command::new(&slangc);
                        c.arg(root().join(shader)).args(["-target", "spirv", "-no-codegen", "-matrix-layout-column-major", "-fvk-use-entrypoint-name"]);
                        for d in &dirs {
                            c.arg("-I").arg(d);
                        }
                        let o = c.arg("-reflection-json").arg(&out).output().unwrap();
                        let json = if o.status.success() {
                            Ok(serde_json::from_slice(&std::fs::read(&out).unwrap()).unwrap())
                        } else {
                            Err(String::from_utf8_lossy(&o.stderr).to_string())
                        };
                        done.lock().unwrap().push(Module { shader: shader.to_string(), json });
                    }
                });
            }
        });
        let mut all = done.into_inner().unwrap();
        all.sort_by(|a, b| a.shader.cmp(&b.shader));
        all
    })
}

fn num(v: &Value) -> usize {
    v.as_u64().unwrap_or_else(|| panic!("not a number: {v}")) as usize
}

/// The words of a reflected type at `at`.
fn slang_words(t: &Value, at: usize, path: &str, out: &mut Words) {
    let kind = |t: &Value| match t["scalarType"].as_str().unwrap() {
        "float32" => 'f',
        "uint32" => 'u',
        "int32" => 'i',
        other => panic!("{path}: scalar type {other}: teach slang_words() about it"),
    };
    match t["kind"].as_str().unwrap() {
        "scalar" => {
            out.insert(at, (kind(t), path.to_string()));
        }
        "vector" => (0..num(&t["elementCount"])).for_each(|i| slang_words(&t["elementType"], at + 4 * i, path, out)),
        // Column major: a column of 3 takes the room of 4.
        "matrix" => {
            for c in 0..num(&t["columnCount"]) {
                (0..num(&t["rowCount"])).for_each(|r| slang_words(&t["elementType"], at + 16 * c + 4 * r, path, out));
            }
        }
        "array" => (0..num(&t["elementCount"])).for_each(|i| slang_words(&t["elementType"], at + i * num(&t["uniformStride"]), path, out)),
        "struct" => {
            for f in t["fields"].as_array().unwrap() {
                let name = f["name"].as_str().unwrap();
                let path = if path.is_empty() { name.to_string() } else { format!("{path}.{name}") };
                slang_words(&f["type"], at + num(&f["binding"]["offset"]), &path, out);
            }
        }
        other => panic!("{path}: kind {other}: teach slang_words() about it"),
    }
}

/// The element type of a constant or structured buffer.
fn element(p: &Value) -> Option<(&Value, bool)> {
    let mut t = &p["type"];
    while t["kind"] == "array" {
        t = &t["elementType"];
    }
    match t["kind"].as_str()? {
        "constantBuffer" | "parameterBlock" | "pushConstantBuffer" => Some((&t["elementType"], false)),
        "resource" if t["baseShape"] == "structuredBuffer" => Some((&t["resultType"], true)),
        _ => None,
    }
}

// ---- The checks ------------------------------------------------------------------------------

/// Whether a Slang and a Rust field path are the same field: equal but for case, `_` and nesting, or
/// listed in RENAMED (then: the how-maniest name of the group).
fn same_field(rust_struct: &str, slang: &str, rust: &str) -> Option<usize> {
    let plain = |s: &str| s.replace(['_', '.'], "").to_lowercase();
    if plain(slang) == plain(rust) {
        return Some(0);
    }
    let group = RENAMED.iter().find(|r| r.0 == rust_struct && r.1 == rust)?;
    group.2.iter().position(|n| *n == slang)
}

fn is_pad(path: &str) -> bool {
    path.rsplit('.').next().unwrap().trim_start_matches('_').starts_with("pad")
}

/// Differences between the two sides, at most one line per pair of fields. `tail`: Rust may write
/// more fields at the end than this shader declares (one buffer read by several shaders).
fn compare(rust_struct: &str, slang: &Words, rust: &Words, tail: bool) -> Vec<String> {
    let end = slang.keys().last().copied().unwrap_or(0);
    let (mut out, mut seen, mut order) = (Vec::new(), BTreeSet::new(), HashMap::new());
    for at in slang.keys().chain(rust.keys()).copied().collect::<BTreeSet<_>>() {
        let (s, r) = (slang.get(&at), rust.get(&at));
        let what = match (s, r) {
            (Some((_, s)), _) if is_pad(s) => continue,
            (None, Some((_, r))) if is_pad(r) || (tail && at > end) => continue,
            (Some((_, s)), None) => format!("Slang reads `{s}`, Rust has nothing there"),
            (None, Some((_, r))) => format!("Rust writes `{r}`, Slang has nothing there"),
            (Some((a, s)), Some((b, r))) => match same_field(rust_struct, s, r) {
                None => format!("Slang `{s}` is Rust `{r}`"),
                Some(i) if order.insert(r, i).is_some_and(|last| last > i) => format!("`{s}` is out of order in Slang (Rust `{r}`)"),
                Some(_) if a != b => format!("`{s}` is {a}32 in Slang and {b}32 in Rust"),
                Some(_) => continue,
            },
            (None, None) => unreachable!(),
        };
        if seen.insert(what.clone()) {
            out.push(format!("byte {at}: {what}"));
        }
    }
    out
}

#[test]
fn rust_and_slang_structs_agree() {
    let rust = Rust::load();
    let (mut bad, mut checked, mut by_hand) = (Vec::new(), BTreeSet::new(), BTreeSet::new());
    for m in modules() {
        let json = match &m.json {
            Ok(j) => j,
            Err(e) => {
                bad.push(format!("{} does not compile:\n{e}", m.shader));
                continue;
            }
        };
        for p in json["parameters"].as_array().unwrap() {
            let Some((t, array)) = element(p).filter(|(t, _)| t["kind"] == "struct") else { continue };
            let name = t["name"].as_str().unwrap();
            let mut sw = Words::new();
            slang_words(t, 0, "", &mut sw);
            if let Some((_, bytes, _, by)) = BY_HAND.iter().find(|b| b.0 == name && m.shader.starts_with(b.2)) {
                let now = sw.keys().last().unwrap() + 4;
                if now != *bytes {
                    bad.push(format!("{}: {name} is {now} bytes, BY_HAND says {bytes}. Check that {by} still fills it right, then change the number", m.shader));
                }
                by_hand.insert((m.shader.as_str(), name));
                continue;
            }
            let s = match rust.partner(&m.shader, name) {
                Ok(s) => s,
                Err(e) => {
                    bad.push(format!("{}: {name}: {e}", m.shader));
                    continue;
                }
            };
            let mut rw = Words::new();
            let size = rust.lay_struct(s, 0, "", &mut rw).0;
            let mut diff = compare(&s.name, &sw, &rw, !array);
            let u = t["sizes"].as_array().and_then(|s| s.iter().find(|s| s["kind"] == "uniform"));
            if let (true, Some(u)) = (array, u) {
                let stride = num(&u["value"]).next_multiple_of(num(&u["alignment"]));
                if stride != size {
                    diff.push(format!("an array element takes {stride} bytes in Slang and {size} in Rust"));
                }
            }
            if !diff.is_empty() {
                let more = diff.len().saturating_sub(12);
                diff.truncate(12);
                bad.push(format!("{}: {name} and {}::{}\n    {}\n    ({more} more)", m.shader, s.file, s.name, diff.join("\n    ")));
            }
            checked.insert((m.shader.as_str(), name));
        }
    }
    println!("{} shaders, {} struct buffers compared, {} packed by hand", modules().len(), checked.len(), by_hand.len());
    bad.sort();
    bad.dedup();
    assert!(bad.is_empty(), "\n{} problems\n\n{}\n", bad.len(), bad.join("\n\n"));
}

#[test]
fn no_binding_slot_is_used_twice() {
    let mut bad = Vec::new();
    for m in modules() {
        let Ok(json) = &m.json else { continue }; // reported by the other test
        let mut slots: BTreeMap<(u64, u64), Vec<&str>> = BTreeMap::new();
        for p in json["parameters"].as_array().unwrap() {
            let b = &p["binding"];
            if b["kind"] == "descriptorTableSlot" {
                slots.entry((b["space"].as_u64().unwrap_or(0), num(&b["index"]) as u64)).or_default().push(p["name"].as_str().unwrap());
            }
        }
        for ((space, index), mut names) in slots {
            names.sort();
            if names.len() > 1 && !SHARED_SLOTS.iter().any(|s| s.0 == m.shader && names.iter().all(|n| s.1.contains(n))) {
                bad.push(format!("{}: binding({index}, {space}) is {}", m.shader, names.join(" and ")));
            }
        }
    }
    assert!(bad.is_empty(), "\n{}\nGive one of them a free number, or list the group in SHARED_SLOTS if no entry point uses both.\n", bad.join("\n"));
}
