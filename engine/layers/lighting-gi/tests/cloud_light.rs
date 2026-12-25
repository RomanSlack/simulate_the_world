//! ADR 0037 and ADR 0011: one cloud shadow for every surface. The lookup lands on the texel whose
//! cloud stands on the receiver's line to the sun, a cloud takes nothing from the sky light, and
//! every shader that lights by the sun takes `light.sun_vis`, once.

use glam::{DVec3, Vec3};
use std::path::{Path, PathBuf};
use stw_lighting_gi::LightingMode;
use stw_lighting_gi::sun::{CloudMapping, SunDebugTerm, SunDesc, cloud_map};
use stw_lighting_gi::sun_scenes::{self as sc, Rig, RigFrame};
use stw_render_core::GpuContext;

// ---- the lookup ------------------------------------------------------------------------

/// A map of `half_m` for the sun along `sun`, axes as in clouds' shadow.rs (any two at right
/// angles to the sun will do).
fn mapping(centre: DVec3, sun: DVec3, half_m: f64) -> CloudMapping {
    let axis_u = DVec3::Z.cross(sun).normalize();
    CloudMapping { centre, axis_u, axis_v: sun.cross(axis_u), half_m }
}

/// sun_vis.slang's sum, in the shader's own f32.
fn uv(rows: [[f32; 4]; 2], p: DVec3) -> [f64; 2] {
    let p = p.as_vec3();
    rows.map(|r| f64::from(Vec3::new(r[0], r[1], r[2]).dot(p) + r[3]))
}

/// A cloud and every receiver on its shadow line read one texel, at real distances from Earth's
/// centre: valley floor or summit, 40 km away, sun from 3 to 70 degrees.
#[test]
fn lookup_lands_on_the_cloud_between_receiver_and_sun() {
    let up = DVec3::new(-0.28, -0.70, 0.65).normalize();
    let east = DVec3::Z.cross(up).normalize();
    let north = up.cross(east);
    let camera = up * 6_370_000.0;
    let texel = 1.0 / 1024.0;
    for el in [3f64, 8.0, 20.0, 45.0, 70.0] {
        let el = el.to_radians();
        let sun = up * el.sin() + (east * 0.6 - north * 0.8) * el.cos();
        let m = mapping(camera + (east - north) * 700.0, sun, 48_000.0);
        let rows = m.rows(camera);
        for (x, y) in [(0.0, 0.0), (25_000.0, -9_000.0), (-12_000.0, 30_000.0), (28_000.0, 28_000.0)] {
            // The texel of a cloud 4.5 km up, by the map's own definition (ADR 0037).
            let cloud = camera + east * x + north * y + up * 4500.0;
            let want = [m.axis_u, m.axis_v].map(|a| 0.5 + (cloud - m.centre).dot(a) / (2.0 * m.half_m));
            for h in [0.0, 800.0, 2500.0, 4000.0] {
                let receiver = cloud - sun * ((4500.0 - h) / el.sin());
                let got = uv(rows, receiver - camera);
                for k in 0..2 {
                    assert!((got[k] - want[k]).abs() < 0.05 * texel, "sun {el}, cloud ({x}, {y}), receiver {h} m up: {got:?} for {want:?}");
                }
            }
        }
    }
}

/// Height (m) of the test ground: a plain that meets a hillside of 27 degrees.
fn hill(x: f64) -> f64 {
    (0.5 * x).max(0.0)
}

/// Is there cloud at (x, z) of the cloud plane? A chequer of 90 m cells; None near an edge.
fn cloudy(x: f64, z: f64, edge: f64) -> Option<bool> {
    let (a, b) = (x / 90.0, z / 90.0);
    let near = |t: f64| (t - t.round()).abs() * 90.0 < edge;
    (!near(a) && !near(b)).then(|| (a.floor() + b.floor()).rem_euclid(2.0) == 0.0)
}

/// The shader itself: a chequer of cloud 600 m up falls on plain and hillside where the lines to
/// the sun say, for a high and a low sun.
#[test]
fn shader_puts_the_shadow_on_the_line_to_the_sun() {
    if std::env::var("STW_SKIP_GPU").is_ok_and(|v| v == "1") {
        eprintln!("skipped: STW_SKIP_GPU=1");
        return;
    }
    const W: u32 = 640;
    const H: u32 = 360;
    const N: usize = 1024;
    const PLANE: f64 = 600.0;
    let gpu = GpuContext::headless().expect("gpu");
    let mut scene = sc::Scene::default();
    scene.ground(-800.0, -800.0, 800.0, 800.0, 8.0, &|x, _| hill(f64::from(x)) as f32);
    let cand: Vec<u32> = (0..scene.set.headers.len() as u32).collect();
    let mut rig = Rig::new(&gpu, &scene, W, H, LightingMode::HistoryFree { spp: 1 }, SunDesc::default(), true, 1);
    let eye = DVec3::new(-500.0, 260.0, 520.0);
    let view = sc::look_at(eye, DVec3::new(120.0, 40.0, -80.0));
    for el in [55f64, 12.0] {
        let el = el.to_radians();
        let sun = DVec3::new(-0.6 * el.cos(), el.sin(), -0.8 * el.cos());
        let m = mapping(DVec3::new(35.0, -20.0, 10.0), sun, 1500.0);
        // Texel (i, j) looks along its own line to the sun at the cloud plane.
        let mut map = vec![0f32; N * N];
        for (k, t) in map.iter_mut().enumerate() {
            let at = |i: usize| ((i as f64 + 0.5) / N as f64 - 0.5) * 2.0 * m.half_m;
            let q = m.centre + m.axis_u * at(k % N) + m.axis_v * at(k / N);
            let q = q + sun * ((PLANE - q.y) / sun.y);
            *t = if cloudy(q.x, q.z, 0.0) == Some(true) { 0.25 } else { 1.0 };
        }
        rig.lighting.set_cloud_map(&mut rig.graph, cloud_map(&gpu, N as u32, &map));
        rig.frame(&gpu, &RigFrame { camera: eye, view, sun, angular_radius: 0.004_625, agl: 260.0, candidates: &cand, horizon: &[], cloud: Some(m), debug: SunDebugTerm::Cloud, frame: 0 });
        let (vis, scale) = rig.read(&gpu);
        // Bilinear blur of one texel, stretched along the ray to the plane.
        let edge = 2.0 * (2.0 * m.half_m / N as f64) / sun.y;
        let (mut seen, mut dark, mut wrong, mut high) = (0, 0, 0, 0);
        for (k, v) in vis.iter().enumerate() {
            let (px, py) = ((k as u32 % W) as f64 + 0.5, (k as u32 / W) as f64 + 0.5);
            if scale[k] <= 0.0 {
                continue;
            }
            // Plain or hillside, whichever the pixel's ray meets first.
            let far = sc::unproject_to_plane(px, py, eye, view, W, H, 0.0).map(|p| (p - eye).normalize());
            let Some(ray) = far else { continue };
            let plain = -eye.y / ray.y;
            let slope = (0.5 * eye.x - eye.y) / (ray.y - 0.5 * ray.x);
            let t = if eye.x + ray.x * plain > 0.0 { slope } else { plain };
            let p = eye + ray * t;
            if p.x.abs() > 780.0 || p.z.abs() > 780.0 || p.x.abs() < 10.0 {
                continue;
            }
            let q = p + sun * ((PLANE - p.y) / sun.y);
            let Some(want) = cloudy(q.x, q.z, edge) else { continue };
            seen += 1;
            dark += usize::from(want);
            high += usize::from(p.y > 100.0);
            wrong += usize::from((*v - if want { 0.25 } else { 1.0 }).abs() > 0.01);
        }
        println!("sun {:.0}: {seen} pixels, {dark} under cloud, {high} above 100 m, {wrong} wrong", el.to_degrees());
        assert!(dark > 1000 && seen - dark > 1000 && high > 1000, "the scene does not test the lookup");
        assert!(wrong * 1000 < seen, "sun {:.0}: {wrong} of {seen} pixels", el.to_degrees());
    }
    let errs = gpu.take_errors();
    assert!(errs.is_empty(), "{errs:?}");
}

// ---- who reads it ----------------------------------------------------------------------

/// How a shader that knows the sun's strength keeps to the one shadow.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Shadow {
    /// Reads `light.sun_vis` in so many places and applies it itself.
    Reads(usize),
    /// Hands the sun's share of its shade to the resolve (app.slang), which applies it.
    Resolve,
    /// Included by a shader that passes the shadow in.
    Given,
    /// Lights no surface: air, cloud (its own march), sky, or albedo ratios.
    None,
}

/// Every engine shader that uses the sun's strength. A new one belongs here only once it takes
/// its shadow in one of these ways; a map or cloud march of its own is never one of them.
const LIT: &[(&str, Shadow)] = &[
    ("apps/stw/shaders/app.slang", Shadow::Reads(2)),
    ("apps/stw/shaders/runoff.slang", Shadow::Given),
    ("layers/atmosphere/shaders/atmosphere_frame.slang", Shadow::None),
    ("layers/celestial/shaders/celestial_sky.slang", Shadow::None),
    ("layers/clouds/shaders/march.slang", Shadow::None),
    ("layers/flowers/shaders/flowers.slang", Shadow::Resolve),
    ("layers/geology/shaders/rock.slang", Shadow::None),
    ("layers/grass/shaders/grass.slang", Shadow::Resolve),
    ("layers/ground-litter/shaders/duff.slang", Shadow::Given),
    ("layers/lighting-gi/shaders/lighting.slang", Shadow::Reads(1)),
    ("layers/materials/shaders/include/foliage.slang", Shadow::None),
    ("layers/micro-plant/shaders/micro_plant.slang", Shadow::Resolve),
    ("layers/ocean/shaders/water_sky.slang", Shadow::None),
    ("layers/shrubs/shaders/near.slang", Shadow::Resolve),
    ("layers/shrubs/shaders/shrubs.slang", Shadow::Reads(1)),
    ("layers/snow-ice/shaders/snow.slang", Shadow::Reads(1)),
    ("layers/trees-broadleaf/shaders/broadleaf.slang", Shadow::Resolve),
    ("layers/trees-broadleaf/shaders/leaves.slang", Shadow::Resolve),
    ("layers/trees-conifer/stand/shaders/shoots.slang", Shadow::Resolve),
    ("layers/trees-conifer/stand/shaders/stand.slang", Shadow::Reads(2)),
    ("layers/water-lakes/shaders/lakes.slang", Shadow::Reads(1)),
    ("layers/water-rivers/shaders/falls.slang", Shadow::Reads(2)),
    ("layers/water-rivers/shaders/rivers.slang", Shadow::Reads(1)),
    ("layers/wetland/shaders/wetland.slang", Shadow::Reads(2)),
];

/// Names that carry the sun's strength (not only its direction) in the engine's shaders.
const SUN_STRENGTH: &[&str] = &["sun_w", "sun_radiance", "water_sun", "sun_e"];

fn engine() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

/// Engine shaders and Rust sources by path from `engine/`, comments cut (line numbers kept).
/// Benches, probes, tests and spikes are left out.
fn sources(ext: &str) -> Vec<(String, String)> {
    fn walk(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap().map(|e| e.unwrap()) {
            let (p, name) = (e.path(), e.file_name().into_string().unwrap());
            if e.file_type().unwrap().is_dir() {
                if !["target", "gen", "tests", "examples", "bin", "spikes", "tools"].contains(&name.as_str()) {
                    walk(&p, ext, out);
                }
            } else if name.ends_with(ext) && !["bench", "probe", "test"].iter().any(|w| name.contains(w)) {
                out.push(p);
            }
        }
    }
    let root = engine();
    let mut files = Vec::new();
    for d in ["apps", "layers"] {
        walk(&root.join(d), ext, &mut files);
    }
    files.sort();
    files
        .into_iter()
        .map(|p| {
            let text = std::fs::read_to_string(&p).unwrap();
            let code = text.lines().map(|l| l.split("//").next().unwrap()).collect::<Vec<_>>().join("\n");
            (p.strip_prefix(&root).unwrap().to_str().unwrap().replace('\\', "/"), code)
        })
        .collect()
}

/// Lines (from 1) of `code` that hold `word` as a whole name.
fn lines_with(code: &str, word: &str) -> Vec<usize> {
    let part = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    let hit = |l: &str| l.match_indices(word).any(|(i, w)| !part(l[..i].chars().next_back()) && !part(l[i + w.len()..].chars().next()));
    code.lines().enumerate().filter(|(_, l)| hit(l)).map(|(i, _)| i + 1).collect()
}

/// Lines that read `light.sun_vis` (bound as sun_vis or light_sun_vis).
fn reads(code: &str) -> Vec<usize> {
    code.lines().enumerate().filter(|(_, l)| l.contains("sun_vis.Load") || l.contains("sun_vis.Sample")).map(|(i, _)| i + 1).collect()
}

#[test]
fn every_surface_takes_the_one_shadow() {
    let mut wrong = Vec::new();
    let mut seen = Vec::new();
    for (path, code) in sources(".slang") {
        let lit = SUN_STRENGTH.iter().find_map(|w| lines_with(&code, w).first().copied());
        let at = reads(&code);
        let Some((_, shadow)) = LIT.iter().find(|(p, _)| *p == path) else {
            if let Some(l) = lit.or(at.first().copied()) {
                wrong.push(format!("{path}:{l}: lights by the sun but is not in LIT: does it take light.sun_vis?"));
            }
            continue;
        };
        seen.push(path.clone());
        let want = if let Shadow::Reads(n) = shadow { *n } else { 0 };
        if at.len() != want {
            wrong.push(format!("{path}: {want} reads of light.sun_vis expected ({shadow:?}), found at lines {at:?}"));
        }
        for l in at {
            println!("{path}:{l}");
        }
    }
    // water_sky.slang takes the sun with ADR 0145; every other entry must exist.
    wrong.extend(LIT.iter().filter(|(p, _)| !seen.iter().any(|s| s == p)).map(|(p, _)| format!("{p}: in LIT but gone")));
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// Known exception: valley fog, haze and rain shafts shade their air with a coarse cloud depth
/// of their own (exp(-0.55 tau), about the map's shadow but not equal to it). No surface reads it.
const FOG: &str = "layers/weather/shaders/air_map.slang";

/// One map, one lookup: only clouds writes `clouds.sun_transmittance`, only sun_vis.slang samples
/// it, and no other layer marches the cloud density.
#[test]
fn nobody_keeps_a_cloud_shadow_of_their_own() {
    let mut wrong = Vec::new();
    for (path, code) in sources(".rs") {
        for word in ["clouds.sun_transmittance", "SUN_TRANSMITTANCE", "CLOUD_TRANSMITTANCE_INPUT"] {
            if !path.starts_with("layers/clouds/") && !path.starts_with("layers/lighting-gi/") {
                wrong.extend(lines_with(&code, word).iter().map(|l| format!("{path}:{l}: uses {word}")));
            }
        }
    }
    let mut lookups = Vec::new();
    for (path, code) in sources(".slang") {
        lookups.extend(code.lines().enumerate().filter(|(_, l)| l.contains("cloud_map.") || l.contains("sun_transmittance_map.")).map(|(i, _)| format!("{path}:{}", i + 1)));
        if !path.starts_with("layers/clouds/") && path != FOG {
            for word in ["cl_column", "cl_weather_sigma", "cloud_density", "cloud_field"] {
                wrong.extend(lines_with(&code, word).iter().map(|l| format!("{path}:{l}: marches the clouds itself ({word})")));
            }
        }
    }
    assert!(lookups.len() == 1 && lookups[0].starts_with("layers/lighting-gi/shaders/sun_vis.slang:"), "lookups of the cloud map: {lookups:?}");
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// The code of one shader, comments cut.
fn shader(path: &str) -> String {
    sources(".slang").into_iter().find(|(p, _)| p == path).unwrap_or_else(|| panic!("{path} is gone")).1
}

/// In the resolve each shadow (light.sun_vis, rocks, trees, far trees) enters `sunlight` once, and
/// the surfaces that already applied light.sun_vis are mixed in without it.
#[test]
fn the_resolve_counts_each_shadow_once() {
    let app = shader("apps/stw/shaders/app.slang");
    let calls = |what: &str| app.lines().filter(|l| l.contains(what) && !l.trim_start().starts_with("float ")).map(str::trim).collect::<Vec<_>>();
    let defs = |what: &str| app.lines().filter(|l| l.contains(what)).count();
    assert_eq!(defs("own_sun = saturate(sun_vis.Load("), 1);
    assert_eq!(defs("direct_visibility(p, rp.block_sun"), 1, "rock shadow");
    assert_eq!(defs("direct_visibility(p, rp.tree_sun"), 1, "tree shadow");
    assert_eq!(calls("sunlight *="), ["sunlight *= lerp(far_tree_sun(tree_far, substrate_sampler, mul(rp.tree_far, float4(p, 1.0)).xyz), 1.0, 1.0 - smoothstep(.84, .998, max(m.x, m.y)));"], "far tree shadow");
    for surface in ["st.rgb", "sb.rgb"] {
        let mixes = calls(surface);
        assert!(!mixes.is_empty(), "{surface} is gone: which surfaces apply light.sun_vis themselves now?");
        for l in mixes {
            for factor in ["sunlight", "own_sun", "incident", "f_snow *", "* f "] {
                assert!(!l.contains(factor), "{surface} has light.sun_vis in it already: {l}");
            }
        }
    }
    // Sky light has no sun factor: only root_sky and light.sky_vis may cut it.
    for l in app.lines().filter(|l| l.contains("slope_sky(") && !l.contains("num") && !l.contains("float3 slope_sky(")) {
        let sky = l.split("slope_sky(").nth(1).unwrap().split(['+', ',']).next().unwrap();
        assert!(!sky.contains("sunlight"), "sky light cut by the sun's shadow: {l}");
    }
}

/// Snow hands its shade to the resolve, which applies the shadow to all of it, so its crystal
/// glints must not carry light.sun_vis as well.
#[test]
#[ignore = "bug: snow.slang multiplies the facet glint by light.sun_vis and the resolve multiplies it by f_snow (NOTE-hold-cloudlight-to-water-snow)"]
fn snow_glints_take_the_shadow_once() {
    assert_eq!(reads(&shader("layers/snow-ice/shaders/snow.slang")), [0usize; 0]);
}

/// Water that hangs clear of the cliff leaves the cliff's own shadow behind, not the cloud's.
#[test]
#[ignore = "bug: falls.slang drops light.sun_vis, cloud included, once the jet is clear of the cliff (NOTE-hold-cloudlight-to-one-light)"]
fn free_falling_water_keeps_the_cloud_shadow() {
    let falls = shader("layers/water-rivers/shaders/falls.slang");
    let vis = falls.lines().find(|l| l.contains("float vis =")).expect("vis is gone");
    assert!(!vis.contains("lerp(exposed, local, contact)") || falls.contains("exposed *="), "{}", vis.trim());
}
