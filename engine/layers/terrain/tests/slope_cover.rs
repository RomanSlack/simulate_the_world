//! ADR 0104 held against the shipped text of `shaders/slope_cover.slang`, run on the CPU: the
//! covers of a slope share out each place, lie where slope, aspect and water put them, give way
//! over a band, average to the measured colour at every distance, and leave the far forest alone.

#[path = "../../../tools/slang_cpu.rs"]
mod slang_cpu;

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use slang_cpu::{Shader, item, patch};

fn layer(p: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(p)
}

fn read(p: &str) -> String {
    std::fs::read_to_string(layer(p)).unwrap()
}

/// A point of a slope. The planet's axes stand in for the local frame at 40.6 N.
#[derive(Clone, Copy)]
struct At {
    /// metres from the camera: along the contour, up the fall line
    s: [f64; 2],
    /// the camera moved this far along the planet's second axis, metres; the ground stays
    moved: i64,
    /// camera, 2^-8 m units
    cam: [i64; 3],
    rho: [f32; 3],
    /// slope in degrees and the compass direction it faces
    slope: f64,
    faces: f64,
    /// log2 of the contributing area (19 m cells) and height over the surroundings, metres
    area: f64,
    rib: f64,
    foot: f32,
}

#[derive(Clone, Copy, Debug)]
struct Out {
    /// brush, bare soil, dry grass, green forbs, stone
    share: [f32; 5],
    /// colour over the measured colour
    ratio: [f32; 3],
    /// crown cover the far stand reads from the painted and from the measured colour
    trees: [f32; 2],
}

const CAM: [i64; 3] = [-458_000_000, -1_152_000_000, 1_056_000_000];
/// Open slope: dry grass with brush, 30 m albedo in linear Rec.709.
const OPEN: [f32; 3] = [0.125, 0.112, 0.062];
/// Closed conifers and closed oak.
const SPRUCE: [f32; 3] = [0.040, 0.046, 0.026];
const OAK: [f32; 3] = [0.042, 0.054, 0.022];

const PLAIN: At = At { s: [0.0; 2], moved: 0, cam: CAM, rho: OPEN, slope: 28.0, faces: 270.0, area: 2.0, rib: 0.0, foot: 0.2 };

static SHADER: LazyLock<Shader> = LazyLock::new(|| {
    let src = read("terrain/shaders/slope_cover.slang");
    let src = patch(
        &src,
        "    // Relief of the plants:",
        "    g_a = float4(brush, soil * (1.0 - brush / max(1.0 - stone, 1e-6)) * (1.0 - stone), 0.0, 0.0);
    g_a.z = cured * (1.0 - soil) * (1.0 - brush / max(1.0 - stone, 1e-6)) * (1.0 - stone);
    g_a.w = (1.0 - cured) * (1.0 - soil) * (1.0 - brush / max(1.0 - stone, 1e-6)) * (1.0 - stone);
    g_stone = stone;
    // Relief of the plants:",
    );
    // The far stand's reading of the pixel, over a table that runs from no crowns at the
    // colour of the open matrix to closed crowns at 0.35 of it (an estimate of `cover_table`).
    let cover = item(&read("trees-conifer/stand/shaders/stand.slang"), "float pixel_cover(uint id");
    let body = format!(
        "static float4 g_a; static float g_stone;
        {src}
        struct StandFrame {{ float4 unmix; }};
        static StandFrame F;
        static const uint FORM_STRIDE = 0u;
        struct Forms {{ __subscript(uint i) -> float4 {{ get {{ float4 k = float4(0.0, 1.0, 2.0, 3.0) + 4.0 * float(i - 3u); return 1.0 - 0.65 * k / 15.0; }} }} }};
        static Forms forms;
        {cover}
        void probe(uint i)
        {{
            F.unmix = float4(1.0 / 0.098, 1.0 / 0.089, 0.9, 0.0); // OPEN_MATRIX_RGB, MAX_JUNE_COVER
            float4 r0 = a[4u * i], r1 = a[4u * i + 1u], r2 = a[4u * i + 2u], r3 = a[4u * i + 3u];
            float3 rel = r0.xyz, rho = r1.xyz, n = r2.xyz;
            float3 up = float3(0.759271, 0.0, 0.650774);
            float3 c = slope_cover(rho, float4(r0.w, r1.w, 0.0, 0.0), rel, asint(r3.xyz), float3(0.0, 0.0, 0.0), n, up, up, r2.w);
            o[3u * i] = g_a;
            o[3u * i + 1u] = float4(c / rho, g_stone);
            o[3u * i + 2u] = float4(pixel_cover(0u, c), pixel_cover(0u, rho), slope_weight(dot(n, up)), 0.0);
        }}"
    );
    Shader::new("slope_cover", &body, &[layer("procgen-core/shaders"), layer("materials/shaders/include")])
});

fn run(at: &[At]) -> Vec<Out> {
    let ((sl, cl), up) = (40.6f64.to_radians().sin_cos(), [0.759271, 0.0, 0.650774]);
    // at longitude 0: east is y
    let (east, north) = ([0.0, 1.0, 0.0], [-sl, 0.0, cl]);
    let a: Vec<[f32; 4]> = at
        .iter()
        .flat_map(|p| {
            let (sf, cf) = p.faces.to_radians().sin_cos();
            let (ss, cs) = p.slope.to_radians().sin_cos();
            let face: [f64; 3] = std::array::from_fn(|k| east[k] * sf + north[k] * cf);
            let along: [f64; 3] = std::array::from_fn(|k| east[k] * cf - north[k] * sf);
            let n: [f64; 3] = std::array::from_fn(|k| up[k] * cs + face[k] * ss);
            let rel: [f64; 3] = std::array::from_fn(|k| along[k] * p.s[0] + (up[k] * ss - face[k] * cs) * p.s[1]);
            let q = [p.cam[0], p.cam[1] + 256 * p.moved, p.cam[2]].map(|v| f32::from_bits(v as i32 as u32));
            [
                [rel[0] as f32, (rel[1] - p.moved as f64) as f32, rel[2] as f32, (p.area / 16.0) as f32],
                [p.rho[0], p.rho[1], p.rho[2], (0.5 + p.rib / 80.0) as f32],
                [n[0] as f32, n[1] as f32, n[2] as f32, p.foot],
                [q[0], q[1], q[2], 0.0],
            ]
        })
        .collect();
    SHADER
        .run(at.len(), 3, &a)
        .chunks(3)
        .map(|o| Out { share: [o[0][0], o[0][1], o[0][2], o[0][3], o[1][3]], ratio: [o[1][0], o[1][1], o[1][2]], trees: [o[2][0], o[2][1]] })
        .collect()
}

/// `side` by `side` points over `metres` of the slope, off any lattice.
fn over(metres: f64, side: usize, p: At) -> Vec<At> {
    (0..side * side)
        .map(|k| {
            let (x, y) = ((k % side) as f64 + (k * 37 % 101) as f64 / 101.0, (k / side) as f64 + (k * 53 % 97) as f64 / 97.0);
            At { s: [(x / side as f64 - 0.5) * metres, (y / side as f64 - 0.5) * metres], ..p }
        })
        .collect()
}

fn mean(o: &[Out], f: impl Fn(&Out) -> f32) -> f64 {
    o.iter().map(|o| f(o) as f64).sum::<f64>() / o.len() as f64
}

fn luminance(p: At, r: [f32; 3]) -> f32 {
    let w = [0.2126, 0.7152, 0.0722];
    (0..3).map(|k| w[k] * p.rho[k] * r[k]).sum::<f32>() / (0..3).map(|k| w[k] * p.rho[k]).sum::<f32>()
}

#[test]
fn the_covers_share_out_every_place() {
    for foot in [0.05, 0.5, 3.0, 30.0] {
        for (slope, faces) in [(12.0, 0.0), (28.0, 180.0), (42.0, 270.0)] {
            for o in run(&over(700.0, 60, At { foot, slope, faces, ..PLAIN })) {
                let sum: f32 = o.share.iter().sum();
                assert!((sum - 1.0).abs() < 1e-4 && o.share.iter().all(|v| (-1e-5..=1.0001).contains(v)), "{o:?}");
            }
        }
    }
}

#[test]
fn each_cover_lies_where_slope_aspect_and_water_put_it() {
    let share = |p: At| {
        let o = run(&over(900.0, 90, p));
        std::array::from_fn::<f64, 5, _>(|k| mean(&o, |o| o.share[k]))
    };
    let (north, south) = (share(At { faces: 20.0, ..PLAIN }), share(At { faces: 220.0, ..PLAIN }));
    let (hollow, rib) = (share(At { area: 7.0, rib: -10.0, ..PLAIN }), share(At { area: 0.5, rib: 10.0, ..PLAIN }));
    let (gentle, steep) = (share(At { slope: 15.0, ..PLAIN }), share(At { slope: 40.0, ..PLAIN }));
    for (name, s) in [("north", north), ("south", south), ("hollow", hollow), ("rib", rib), ("gentle", gentle), ("steep", steep)] {
        println!("{name:7} brush {:.2} soil {:.2} dry {:.2} green {:.2} stone {:.4}", s[0], s[1], s[2], s[3], s[4]);
    }
    let bare = |s: [f64; 5]| s[1] + s[2] + s[4];
    assert!(north[0] > south[0] + 0.05 && bare(south) > bare(north) + 0.05, "aspect");
    assert!(hollow[0] > rib[0] + 0.10 && bare(rib) > bare(hollow) + 0.10, "water");
    assert!(steep[4] > 0.002 && gentle[4] < 0.0002, "stone chutes keep to steep ground");
}

#[test]
fn the_cover_comes_in_over_a_band_of_slope() {
    // Nothing on flats, all of it on mountain slopes; the grass canopy gives way by the same weight.
    let w = |slope: f64| { let n = (1.0 - slope.to_radians().cos()) as f32; let t = ((n - 0.010) / 0.020).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) };
    let src = read("terrain/shaders/slope_cover.slang");
    assert!(item(&src, "float slope_weight(float nu)").contains("smoothstep(0.010, 0.030, 1.0 - nu)"));
    assert!(read("grass/shaders/grass.slang").contains("1.0 - smoothstep(0.010, 0.030, 1.0 - dot(gn, up)) * smoothstep(70.0, 200.0, d)"), "the grass canopy's own weight");
    assert!(w(8.0) == 0.0 && w(14.1) > 0.999);
    assert!((80..=141).all(|t| w(t as f64 / 10.0 + 0.1) - w(t as f64 / 10.0) < 0.05), "a line in the slope");
}

#[test]
fn a_change_of_moisture_moves_the_covers_over_a_band() {
    // From a dry rib to a wet hollow: the mean over the contour never jumps.
    let line: Vec<f64> = (0..=40)
        .map(|k| {
            let t = k as f64 / 40.0;
            let o = run(&over(600.0, 60, At { area: 0.5 + 7.0 * t, rib: 10.0 - 20.0 * t, ..PLAIN }));
            mean(&o, |o| o.share[0])
        })
        .collect();
    let cut = line.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f64::max);
    println!("brush from {:.2} to {:.2}, largest of 40 steps {cut:.3}", line[0], line[40]);
    assert!(line[40] > line[0] + 0.1 && cut < 0.2 * (line[40] - line[0]));
}

#[test]
fn the_mean_stays_the_measured_colour_at_every_distance() {
    // ADR 0104: the mean slope colour shifts by no more than 5 % with distance.
    let mut bad = Vec::new();
    for (name, rho) in [("open", OPEN), ("pale", [0.19, 0.16, 0.10]), ("green", [0.075, 0.092, 0.038]), ("half closed", [0.066, 0.074, 0.036]), ("spruce", SPRUCE)] {
        for (slope, faces, area, rib) in [(20.0, 0.0, 2.0, 0.0), (32.0, 220.0, 1.0, 5.0), (40.0, 270.0, 0.5, 10.0), (25.0, 90.0, 6.0, -8.0)] {
            let mut line = format!("{name:12} {slope} deg facing {faces:3}:");
            for foot in [0.1, 0.5, 1.5, 4.0, 20.0] {
                let p = At { rho, slope, faces, area, rib, foot, ..PLAIN };
                let o = run(&over(2_000.0, 100, p));
                let y = mean(&o, |o| luminance(p, o.ratio));
                let hue: [f64; 3] = std::array::from_fn(|k| mean(&o, |o| o.ratio[k]) / y);
                line += &format!("  {foot} m {y:.3}");
                if (y - 1.0).abs() > 0.05 || hue.iter().any(|h| (h - 1.0).abs() > 0.10) {
                    bad.push(format!("{name}, {slope} deg facing {faces}, {foot} m per pixel: luminance {y:.3}, hue {hue:.2?}"));
                }
            }
            println!("{line}");
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn far_forest_keeps_its_own_colour_and_its_trees() {
    // T5 left this lane out because straw and soil streaks tore up the far forest: the stand reads
    // its crowns from the pixel. It takes over from drawn conifers at 2.8 km, where a pixel is 2 m.
    let mut bad = Vec::new();
    for (name, rho) in [("spruce", SPRUCE), ("oak", OAK), ("open forest", [0.058, 0.064, 0.034])] {
        for foot in [0.5, 1.0, 2.0, 3.0, 4.0, 12.0] {
            let p = At { rho, foot, slope: 33.0, faces: 270.0, ..PLAIN };
            let o = run(&over(1_500.0, 120, p));
            let lost = mean(&o, |o| (o.trees[1] - o.trees[0]).max(0.0));
            let bright = o.iter().filter(|o| luminance(p, o.ratio) > 1.25).count() as f64 / o.len() as f64;
            let soil = mean(&o, |o| o.share[1] + o.share[2] + o.share[4]);
            println!("{name:12} {foot:4} m: crowns {:.2}, lost {lost:.3}; bright pixels {:.2} %; soil, straw and stone {soil:.3}", o[0].trees[1], 100.0 * bright);
            if foot >= 2.0 && (lost > 0.05 || bright > 0.02) || name != "open forest" && soil > 0.0 {
                bad.push(format!("{name} at {foot} m per pixel: {lost:.3} of the crowns lost, {:.1} % bright pixels, soil {soil:.3}", 100.0 * bright));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn the_pattern_is_fixed_to_the_planet() {
    let here = over(200.0, 60, At { foot: 0.3, ..PLAIN });
    let there: Vec<At> = here.iter().map(|p| At { moved: 64, ..*p }).collect();
    let off = run(&here).iter().zip(run(&there)).filter(|(a, b)| (a.ratio[1] - b.ratio[1]).abs() > 0.05).count();
    assert!(off * 100 < here.len(), "{off} of {} places change with the camera", here.len());
}
