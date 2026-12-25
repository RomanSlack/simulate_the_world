//! The snow contract between layers (ADR 0016, 0038, 0047, 0059, 0062), without a GPU.
//!
//! Snow is one thing: at one place terrain, stand, grass, shrubs, flowers, trees and the sky must
//! see the same depth and cover. Most readers are shaders, so these tests take the formulas from
//! the shipped text of each reader and evaluate them: a layer that changes its own copy fails here.
//! A reworded line fails too ("no statement"): then update the test together with the formula.
//! Who reads what is listed in layers/snow-ice/README.md. Sameness over distance of the snow
//! shader as a whole is tests/far.rs of lane xc-snow-water.

use std::path::Path;

use stw_procgen_core::noise3::{LatticePoint3, gnoise3};
use stw_snow_ice::storm::{Snapshot, Storm};
use stw_snow_ice::*;

const SNOW: &str = "layers/snow-ice/shaders/snow.slang";
const BED: &str = "layers/snow-ice/shaders/bed.slang";
const GRASS: &str = "layers/grass/shaders/grass.slang";
const SHRUBS: &str = "layers/shrubs/shaders/shrubs.slang";
const SHOOTS: &str = "layers/trees-conifer/stand/shaders/shoots.slang";
const BROADLEAF: &str = "layers/trees-broadleaf/shaders/broadleaf.slang";
const ENGINE: &str = "apps/stw/src/engine.rs";

fn text(file: &str) -> String {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(file);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// The rest of the one statement of `file` that begins with `start`, up to its semicolon.
fn stmt(file: &str, start: &str) -> String {
    let src = text(file);
    let found: Vec<&str> = src.match_indices(start).map(|(i, _)| src[i + start.len()..].split(';').next().unwrap()).collect();
    assert!(!found.is_empty(), "{file}: no statement `{start}`");
    assert!(found.iter().all(|f| *f == found[0]), "{file}: `{start}` differs between places: {found:?}");
    found[0].to_string()
}

/// Value of a scalar shader expression.
fn eval(expr: &str, vars: &[(&str, f64)]) -> f64 {
    let mut p = Expr { s: expr.as_bytes(), i: 0, vars };
    let v = p.sum();
    p.space();
    assert!(p.i == p.s.len(), "`{expr}` stops at {}", p.i);
    v
}

struct Expr<'a> {
    s: &'a [u8],
    i: usize,
    vars: &'a [(&'a str, f64)],
}

impl Expr<'_> {
    fn space(&mut self) {
        while self.s.get(self.i).is_some_and(|c| c.is_ascii_whitespace()) {
            self.i += 1;
        }
    }
    fn eat(&mut self, c: u8) -> bool {
        self.space();
        let hit = self.s.get(self.i) == Some(&c);
        self.i += usize::from(hit);
        hit
    }
    fn sum(&mut self) -> f64 {
        let mut v = self.product();
        loop {
            if self.eat(b'+') {
                v += self.product();
            } else if self.eat(b'-') {
                v -= self.product();
            } else {
                return v;
            }
        }
    }
    fn product(&mut self) -> f64 {
        let mut v = self.atom();
        loop {
            if self.eat(b'*') {
                v *= self.atom();
            } else if self.eat(b'/') {
                v /= self.atom();
            } else {
                return v;
            }
        }
    }
    fn atom(&mut self) -> f64 {
        if self.eat(b'-') {
            return -self.atom();
        }
        if self.eat(b'(') {
            let v = self.sum();
            assert!(self.eat(b')'));
            return v;
        }
        let from = self.i;
        while self.s.get(self.i).is_some_and(|c| c.is_ascii_alphanumeric() || b"._".contains(c)) {
            self.i += 1;
        }
        let word = std::str::from_utf8(&self.s[from..self.i]).unwrap().to_string();
        if let Ok(v) = word.parse::<f64>() {
            return v;
        }
        if !self.eat(b'(') {
            return self.vars.iter().find(|v| v.0 == word).unwrap_or_else(|| panic!("no value for `{word}`")).1;
        }
        let mut a = vec![self.sum()];
        while self.eat(b',') {
            a.push(self.sum());
        }
        assert!(self.eat(b')'));
        match (word.as_str(), &a[..]) {
            ("saturate", [x]) => x.clamp(0.0, 1.0),
            ("exp", [x]) => x.exp(),
            ("pow", [x, y]) => x.powf(*y),
            ("min", [x, y]) => x.min(*y),
            ("max", [x, y]) => x.max(*y),
            ("smoothstep", [lo, hi, x]) => {
                let t = ((x - lo) / (hi - lo)).clamp(0.0, 1.0);
                t * t * (3.0 - 2.0 * t)
            }
            _ => panic!("function {word} with {} values", a.len()),
        }
    }
}

/// `float3(r, g, b)` at the start of `s`.
fn rgb(s: &str) -> [f64; 3] {
    let v: Vec<f64> = s.trim().strip_prefix("float3(").unwrap().split(')').next().unwrap().split(',').map(|x| x.trim().parse().unwrap()).collect();
    v.try_into().unwrap()
}

/// The number that follows `before` in `file` (the same one at every place).
fn number(file: &str, before: &str) -> f64 {
    let src = text(file);
    let v: Vec<f64> = src
        .match_indices(before)
        .map(|(i, _)| src[i + before.len()..].chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect::<String>().parse().unwrap())
        .collect();
    assert!(!v.is_empty() && v.iter().all(|x| *x == v[0]), "{file}: `{before}` {v:?}");
    v[0]
}

/// Share of level ground that a storm depth covers, as the snow shader has it.
fn storm_cover(h: f64) -> f64 {
    static SHARE: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| stmt(SNOW, "float share = 1.0 - "));
    1.0 - eval(&SHARE, &[("h", h)])
}

/// Kept share of the snow on a slope (degrees), as the snow shader has it.
fn kept(slope: f64, f_ground: f64) -> f64 {
    let c = |d: f32| f64::from(d.to_radians().cos());
    let v = |e: String, steep: f64| {
        eval(&e.replace("dot(n, up)", "nu"), &[("nu", slope.to_radians().cos()), ("f_ground", f_ground), ("steep", steep), ("F.shape.y", f64::from(SHED)), ("F.shape.z", c(SLOPE_START_DEG)), ("F.shape.w", c(SLOPE_FULL_DEG))])
    };
    v(stmt(SNOW, "float f_eff = "), v(stmt(SNOW, "float steep = "), 0.0))
}

fn thaw() -> (Storm, f64, f64) {
    let bytes = include_bytes!("../tools/thaw.json");
    let doc: serde_json::Value = serde_json::from_slice(bytes).unwrap();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tools/thaw.json");
    (Storm::read(&path).unwrap(), doc["start_utc_s"].as_f64().unwrap(), 3600.0 / doc["seconds_per_second"].as_f64().unwrap())
}

// ---- cover and slope ----

/// `cover_fine` stands for the shader in tests/cover.rs, so it must be the shader.
#[test]
fn the_cpu_cover_is_the_shader_cover() {
    for slope in 0..=180 {
        for f in [0.0, 0.05, 0.4, 0.8, 1.0] {
            let cpu = f64::from(cover_fine(f as f32, 0.0, 0.0, f64::from(slope).to_radians().cos() as f32));
            assert!((cpu - kept(f64::from(slope), f)).abs() < 1e-4, "{slope} deg, F {f}: CPU {cpu}, shader {}", kept(f64::from(slope), f));
        }
    }
}

/// Steeper ground never holds more, and no degree of slope is an edge.
#[test]
fn steeper_ground_holds_less_without_an_edge() {
    for f in [0.2f32, 0.6, 1.0] {
        let at = |deg: f32| cover_fine(f, 0.0, 0.0, deg.to_radians().cos());
        for d in 0..360 {
            let (a, b) = (at(d as f32 * 0.25), at((d + 1) as f32 * 0.25));
            assert!(b <= a + 1e-6 && a - b < 0.02, "F {f}, {} deg: {a} then {b}", d as f32 * 0.25);
        }
        assert!(at(35.0) == f && at(65.0) < 0.5 * f && at(90.0) < 1e-4);
    }
}

/// One slope rule for all snow. The alpine ground has its own for lasting snow.
#[test]
#[ignore = "bug: ecology/shaders/alpine.slang drops all snow from 56.6 degrees, snow-ice keeps 20% to 80 (note to alpine)"]
fn alpine_snow_follows_the_same_slope_rule() {
    let line = stmt("layers/ecology/shaders/alpine.slang", "- A.sub.w)\n               * ");
    for d in 0..=90 {
        let (own, shared) = (eval(&line, &[("nu", f64::from(d).to_radians().cos())]), kept(f64::from(d), 1.0));
        assert!((own - shared).abs() < 0.1, "{d} deg: alpine keeps {own:.2}, snow-ice {shared:.2}");
    }
}

// ---- one depth, one cover ----

/// The depth a storm brings covers the same share for the ground, for the light under broadleaf
/// trees and conifers, and for the sky's ground light.
#[test]
fn a_storm_depth_covers_the_same_share_for_every_reader() {
    let tree = [number("layers/trees-broadleaf/src/pass.rs", "1.0 - (-f.snow_depth_m / "), number("layers/trees-conifer/stand/src/shoots.rs", "1.0 - (-f.snow_depth_m / ")];
    let sky = number(ENGINE, "(-(q.shade[0] + q.sunny[0]) / ") / 2.0; // of the sum of both sides
    for h in [0.0, 0.002, 0.01, 0.03, 0.1, 0.5] {
        for scale in [tree[0], tree[1], sky] {
            assert!((1.0 - (-h / scale).exp() - storm_cover(h)).abs() < 1e-3, "{h} m over {scale}");
        }
    }
}

/// `pipeline/snow/build.py` f_ground for the fit of 2012-05-10 and 2026-12-07 (their meta.json).
fn field_cover(depth: f64, density: f64) -> f64 {
    (depth / (0.0798 * (density / 100.0f64).clamp(0.5, 6.0).powf(0.9259))).tanh()
}

/// Under measured snow the light from below on trees must know the cover the ground is drawn with.
#[test]
#[ignore = "bug: trees take 1 - exp(-depth / 0.028 m) for measured snow too, the ground is drawn with the field's f_ground (note to winter)"]
fn measured_snow_covers_the_same_share_under_trees() {
    for (d, rho) in [(0.02, 100.0), (0.05, 100.0), (0.05, 300.0), (0.10, 400.0), (0.30, 400.0)] {
        let (ground, tree) = (field_cover(d, rho), 1.0 - (-d / number("layers/trees-broadleaf/src/pass.rs", "1.0 - (-f.snow_depth_m / ")).exp());
        eprintln!("{d} m at {rho} kg/m3: ground {ground:.2}, trees {tree:.2}");
        assert!((ground - tree).abs() < 0.1, "{d} m at {rho} kg/m3: ground {ground:.2}, trees {tree:.2}");
    }
}

/// Depth of the storm's snow on a slope (positive: facing the equator), ground against plants.
fn ground_and_plants(q: &Snapshot, toward_sun_deg: f64) -> (f64, f64) {
    let e = eval(&stmt(SNOW, "float exposure = ").replace("sign(lat)*dot(n,north)", "north"), &[("north", -toward_sun_deg.to_radians().sin())]);
    let (a, b) = (f64::from(q.shade[0]), f64::from(q.sunny[0]));
    (a + (b - a) * e, 0.5 * (a + b)) // engine.rs snow_depth_m: the mean of both sides
}

#[test]
fn plants_stand_in_the_depth_that_lies_on_level_ground() {
    assert!(text(ENGINE).contains("snow_depth_m += storm_weight * (q.shade[0] + q.sunny[0]) * 0.5;"));
    let (s, start, hour) = thaw();
    for k in 0..=440 {
        let q = s.at(start + f64::from(k) * 0.1 * hour).unwrap();
        let (ground, plants) = ground_and_plants(&q, 0.0);
        assert!((ground - plants).abs() < 0.005, "hour {}: ground {ground} m, plants {plants} m", f64::from(k) * 0.1);
    }
}

#[test]
#[ignore = "bug: plants near the camera take the mean of sunny and shaded depth on any slope (note to weather and audit-snow)"]
fn plants_stand_in_the_depth_that_lies_on_a_slope() {
    let s = month("slope");
    let mut worst = (0.0, String::new());
    for k in 0..=6720 {
        let q = s.at(f64::from(k) * 0.1).unwrap();
        for slope in [-30.0, 30.0] {
            let (ground, plants) = ground_and_plants(&q, slope);
            if (ground - plants).abs() > worst.0 {
                worst = ((ground - plants).abs(), format!("hour {:.1}, {slope} deg toward the sun: ground {ground:.3} m, plants {plants:.3} m", f64::from(k) * 0.1));
            }
        }
    }
    assert!(worst.0 < 0.01, "{}", worst.1);
}

/// A month: every four days a storm of 12 hours, then colder or warmer spells up to 8 C.
fn month(name: &str) -> Storm {
    let mut hours = vec!["[0,0,-2,2,0,0]".to_string()];
    for k in 0..7u32 {
        let (t, warm) = (k * 96, f64::from(k) * 1.8 - 3.0);
        for (dt, water, temp, sun) in [(6, 0.0, -4.0, 0.0), (9, 2.0 + f64::from(k), -5.0, 0.0), (18, 0.5, -2.0, 0.0), (20, 0.0, warm, 0.5), (60, 0.0, warm, 1.0), (90, 0.0, warm, 0.2)] {
            hours.push(format!("[{},{water},{temp},{},1,{sun}]", t + dt, 2 + k));
        }
    }
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("contract-{name}.json"));
    std::fs::write(&path, format!(r#"{{"start_utc_s":0,"seconds_per_second":3600,"center_deg":[40.6,-111.7],"radius_km":30,"hours":[{}]}}"#, hours.join(","))).unwrap();
    Storm::read(&path).unwrap()
}

// ---- plants in snow ----

/// Shrubs shorter than the snow are gone, taller ones stand in it, and none leaves in one step.
#[test]
fn shrubs_sink_into_the_snow() {
    let line = stmt(SHRUBS, "float exposed = ");
    let at = |h: f64, d: f64, load: f64| eval(&line, &[("F.rock.y", d), ("hbar", h), ("load", load)]);
    for h in [0.4, 0.85, 1.3, 2.5, 9.0] {
        for load in [0.0, 1.0] {
            assert_eq!(at(h, 0.0, load), 1.0);
            assert_eq!(at(h, h, load), 0.0, "a shrub of {h} m under {h} m of snow");
            assert!(at(h, 0.6 * h, load) > 0.2, "a shrub of {h} m in {} m", 0.6 * h);
            for mm in 0..(h * 1000.0) as u32 {
                let (a, b) = (at(h, f64::from(mm) * 1e-3, load), at(h, f64::from(mm + 1) * 1e-3, load));
                assert!(b <= a && a - b < 0.02, "{h} m at {mm} mm: {a} then {b}");
            }
        }
    }
}

/// A tuft that is drawn stands out of the snow; the drifts are made for the same tufts.
#[test]
fn every_drawn_tuft_stands_out_of_the_snow() {
    let emerge = number(GRASS, "SNOW_EMERGE = ");
    assert!(text(GRASS).contains("S.shape.x) * hs < SNOW_EMERGE * fr.snow.x"));
    assert!(text(GRASS).contains("S.shape.x * hs >= SNOW_EMERGE * fr.snow.x"));
    let line = stmt(GRASS, "float h_e = ");
    for d in [0.01, 0.05, 0.3, 1.0] {
        let out = eval(&line, &[("S.shape.x", emerge * d), ("hs", 1.0), ("fr.snow.x", d)]);
        assert!(out > 0.0 && out < 0.2 * d, "{d} m of snow: the shortest tuft shows {out} m");
    }
}

/// Snow that grows by a millimetre must not take a whole layer of plants away.
#[test]
#[ignore = "bug: near shrubs go at the first millimetre (swarm/winter removes it), all forbs at 5 cm, up to 1.15 m tall (note to flowers)"]
fn no_layer_of_plants_leaves_in_one_step() {
    let engine = text(ENGINE);
    assert!(!engine.contains("near_shrubs.as_ref().filter(|_| snow_depth_m <= 0.0)"), "near shrubs are drawn without snow only");
    assert!(!text("layers/flowers/src/pass.rs").contains("s.snowed_in = f.snow_depth_m > SNOWED_IN_M"), "all flowers go at one depth");
}

/// Without weather the wind takes nothing from the load (ADR 0047), or near and far trees differ.
#[test]
#[ignore = "bug: engine.rs puts its default breeze of 4.1 m/s into plant_snow, the far stand's load knows no wind (note to winter)"]
fn near_and_far_conifers_hold_the_same_load() {
    let src = text(ENGINE);
    let wind = [3.2f64, -2.6];
    assert!(src.contains("[3.2, -2.6]") && src.contains("plant_snow[1..3].copy_from_slice(&wind);"));
    let near = eval(&stmt(SHOOTS, "float hold = "), &[("fr.plant_snow.x", 1.0), ("fr.plant_snow.w", 0.0), ("speed", wind[0].hypot(wind[1]))]);
    assert!(near > 0.95, "near conifers hold {near:.2} of what the far ones hold");
}

// ---- the year ----

/// Snow comes and goes without a jump, sun and shade alike, and the sunny side is never deeper.
#[test]
fn cover_grows_and_melts_without_a_jump() {
    let s = month("jump");
    // Seen snow: cover, and cover times what age and wetness leave of the white.
    let seen = |p: [f32; 4]| {
        let c = storm_cover(f64::from(p[0]));
        [c, c * f64::from(albedo(p[2])[1]) * (1.0 - 0.078 * c * f64::from(p[1]))]
    };
    let (mut before, mut most, mut bare) = ([[0.0; 2]; 2], [0.0f64; 2], 0);
    for minute in 0..672 * 60 {
        let q = s.at(f64::from(minute) / 60.0).unwrap();
        assert!(q.sunny[0] <= q.shade[0] + 1e-6, "minute {minute}: sunny {} m, shaded {} m", q.sunny[0], q.shade[0]);
        let now = [seen(q.shade), seen(q.sunny)];
        for (a, b) in before.iter().flatten().zip(now.iter().flatten()) {
            let up = usize::from(b < a);
            most[up] = most[up].max((a - b).abs());
        }
        bare += u32::from(now[1][0] < 1e-3 && before[1][0] >= 1e-3);
        before = now;
    }
    eprintln!("largest step in a minute: up {:.3}, down {:.3}; bare {bare} times", most[0], most[1]);
    assert!(bare >= 2, "the sunny side should melt out more than once: {bare}");
    // 8 mm of water an hour is about 2 mm of new snow a minute: 7% of bare ground.
    assert!(most[0] < 0.08 && most[1] < 0.03, "{most:?}");
}

// ---- colour, sky ----

/// Fresh snow has one colour. The blue of shaded snow comes from the sky's light, not from the snow.
#[test]
#[ignore = "bug: each plant layer has its own fresh snow, up to 13% darker in red than the ground's (xc-snow-water's note to winter)"]
fn fresh_snow_has_one_colour() {
    let all = [
        ("grass", rgb(&stmt(GRASS, "SNOW_CAP_ALB = "))),
        ("far shrubs", rgb(&stmt(SHRUBS, "float3 snow_alb = "))),
        ("broadleaf", rgb(stmt(BROADLEAF, "float3 frost = lerp(").as_str())),
    ];
    let mut bad = Vec::new();
    for (who, c) in all {
        let off: [f64; 3] = std::array::from_fn(|k| c[k] / f64::from(ALBEDO_FRESH[k]) - 1.0);
        eprintln!("{who}: {off:+.3?} of the ground's fresh snow");
        if off.iter().any(|x| x.abs() > 0.05) {
            bad.push(who);
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// A field of 0.1 degree cells round Twin Peaks, given by column, on a bare globe.
fn field(cell: impl Fn(usize) -> [u8; 4]) -> SnowField {
    SnowField {
        key: String::new(),
        instant: (2013, 1, 31, 15, 0),
        box_deg: [39.6, 41.6, -112.7, -110.7],
        res_deg: 0.1,
        width: 20,
        height: 20,
        region: (0..400).map(|k| cell(k % 20)).collect(),
        global: vec![0; SnowField::GLOBAL_W * SnowField::GLOBAL_H],
        meta: Default::default(),
    }
}

/// ADR 0016: the sky is lit by the ground that is drawn. Its albedo is the mean over the disc of
/// bare ground and snow, each point with its own cover and age. Relative to a white field, so that
/// a common factor for terrain in shade may be added.
#[test]
fn the_sky_sees_the_snow_that_lies_there() {
    let white = field(|_| [255, 255, 128, 0]).regional(40.6, -111.7, 20_000.0).0;
    for (f, vis) in [(255u8, 128u8), (77, 255), (128, 200)] {
        let (c, a) = field(|_| [f, vis, 60, 20]).regional(40.6, -111.7, 20_000.0);
        assert!((c / white - f32::from(f) / 255.0 * f32::from(vis) / 255.0).abs() < 1e-3);
        for (x, y) in a.iter().zip(albedo(5.0)) {
            assert!((x - y).abs() < 1e-4);
        }
    }
    // New snow west of the camera, old and thin snow east of it.
    let half = field(|x| if x < 10 { [255, 255, 128, 0] } else { [102, 204, 40, 160] });
    let (c, a) = half.regional(40.6, -111.7, 20_000.0);
    let (mut want, mut n) = (0.0, 0.0);
    for i in -100..=100 {
        for j in -100..=100 {
            let (e, no) = (f64::from(i) * 200.0, f64::from(j) * 200.0);
            if e.hypot(no) <= 20_000.0 {
                let s = half.sample(40.6 + (no / 6.371e6).to_degrees(), -111.7 + (e / (6.371e6 * 40.6f64.to_radians().cos())).to_degrees());
                want += s.f_ground * s.vis * albedo(s.age_days.unwrap())[1];
                n += 1.0;
            }
        }
    }
    assert!((c / white * a[1] - want / n).abs() < 0.01, "sky {}, ground {}", c / white * a[1], want / n);
}

// ---- drifts, relief and the bed ----

/// ADR 0038 amendment 1: a tail is 12 tuft heights long, at most 3 m, 0.4 heights deep at a third.
#[test]
fn drift_tails_have_the_shape_of_the_contract() {
    let (len, deep) = (stmt(SNOW, "float L = "), stmt(SNOW, "sum += F.e_basis_e.w * "));
    for h in [0.05f64, 0.2, 0.6] {
        let l = eval(&len, &[("F.egrid.w", f64::from(TAIL_K)), ("F.e_anchor.w", f64::from(TAIL_MAX_M)), ("h_e", h)]);
        assert!((l - (12.0 * h).min(3.0)).abs() < 1e-6);
        let at = |t: f64| f64::from(TAIL_DEPTH) * eval(&deep, &[("h_e", h), ("share", 1.0), ("t", t), ("across", 0.0), ("sw", 0.1)]);
        let peak = (0..=300).max_by(|a, b| at(f64::from(*a) / 300.0).total_cmp(&at(f64::from(*b) / 300.0))).unwrap();
        assert_eq!(peak, 100);
        assert!((at(1.0 / 3.0) - 0.4 * h).abs() < 1e-3 * h && at(0.0) == 0.0 && at(1.0) == 0.0);
    }
}

/// Grass writes the grid of tufts, snow reads it: one layout, and both fade over the same distance.
#[test]
fn grass_and_snow_mean_the_same_grid_of_tufts() {
    let lib = "layers/grass/src/lib.rs";
    assert_eq!(number(lib, "pub const EMERGENT_N: u32 = "), f64::from(pass::EMERGENT_N));
    assert_eq!(number(lib, "pub const EMERGENT_CELL_M: f32 = ") as f32, pass::EMERGENT_CELL_M);
    assert_eq!([number(GRASS, "SNOW_R0_M = ") as f32, number(GRASS, "SNOW_R1_M = ") as f32], DRIFT_FADE_M);
    let (put, take) = (text(GRASS), text(SNOW));
    for (a, b) in [("uint(h_e / 0.002), 1023u) << 22u", "float(key >> 22u) * 0.002"), ("/ 0.01), 63u) << 16u", "float((key >> 16u) & 63u) * 0.01"), ("uint(o.x * 256.0), 255u) << 8u", "float((key >> 8u) & 255u), float(key & 255u)) / 256.0")] {
        assert!(put.contains(a) && take.contains(b), "{a} against {b}");
    }
}

/// ADR 0059: the relief tilts the normal by its slope in metres per metre, 256 lattice units to one.
#[test]
fn relief_tilts_by_its_own_slope() {
    let line = stmt(SNOW, "grad += ").replace("g.yzw", "d");
    let o = Octaves::new();
    for (i, &w) in o.w.iter().enumerate().filter(|(_, w)| **w <= RELIEF_W_MAX) {
        let lambda = 2f64.powi(w as i32 - 8);
        let height = |x: f64| {
            let q = LatticePoint3::from_metres([-1_862_000.0 + x, -4_552_000.3, 4_134_000.1]);
            let n = gnoise3(&q, w, &o.seed[i]);
            (f64::from(RELIEF_A_M) * lambda.powf(f64::from(RELIEF_H)) * f64::from(n.v), f64::from(n.d[0]))
        };
        let (mut err, mut size) = (0.0, 0.0);
        for k in 0..200 {
            let (x, e) = (f64::from(k) * 0.37 * lambda, lambda * 0.02);
            let slope = (height(x + e).0 - height(x - e).0) / (2.0 * e);
            let tilt = eval(&line, &[("F.relief.x", f64::from(RELIEF_A_M)), ("F.relief.y", f64::from(RELIEF_H)), ("lambda", lambda), ("m", 1.0), ("d", height(x).1)]);
            err += (slope - tilt).powi(2);
            size += slope * slope;
        }
        assert!((err / size).sqrt() < 0.05, "octave {w}: error {}", (err / size).sqrt());
    }
}

/// ADR 0062: alpha holds twice the one-based print and a shelter up to 1, through 16-bit floats.
#[test]
fn a_boot_print_survives_the_bed_texture() {
    assert!(text(BED).contains("owner*2.+shelter") && text(SNOW).contains("uint(bed_map.Load(int3(uv*512.,0)).w*.5)"));
    let half = |x: f32| {
        let step = 2f32.powi(x.max(6e-5).log2().floor() as i32 - 10);
        (x / step).round() * step
    };
    for owner in 0..=64u32 {
        for k in 0..=1000 {
            let w = half(owner as f32 * 2.0 + k as f32 / 1000.0);
            assert_eq!((w * 0.5) as u32, owner, "shelter {}", k as f32 / 1000.0);
        }
    }
}

/// Terrain is raised, stems are cut and the snow is shaded by one bed: it ends at one distance.
#[test]
fn the_bed_ends_where_all_its_readers_end() {
    for (file, line) in [
        ("layers/terrain/shaders/terrain.slang", "float fade = 1.-smoothstep(4.,6.,length(vo.rel))"),
        (GRASS, "(1.-smoothstep(4.,6.,length(base)))"),
        (SNOW, "bed_map.SampleLevel(lin,uv,0.)*(1.-smoothstep(4.,6.,dist))"),
    ] {
        assert!(text(file).contains(line), "{file}: `{line}`");
    }
    // Prints and dunes never dig below the pack.
    assert!(text(BED).contains("clamp(height*scale,-.75*depth,.65*depth)"));
}
