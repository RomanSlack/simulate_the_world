//! Holds ADR 0034 and ADR 0117 in every layer: reads the reflectance constants from the code
//! itself (`tests/data/colour_constants.txt` says where each one is and what it stands for).
//! To see them all with file and line, and what is wrong with each:
//! `cargo test -p stw-materials --test colour_constants list -- --ignored --nocapture`

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

type C = [f64; 3];

fn layers() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().into()
}

/// Source without comments (blanked, so offsets and lines stay) and without its test module.
fn code(path: &Path) -> String {
    let src = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut out = String::new();
    for line in src.split('\n') {
        if line.starts_with("#[cfg(test)]") {
            break;
        }
        out.push_str(line.split("//").next().unwrap());
        out.push('\n');
    }
    out
}

/// `float3(a, b, c)`, `float4(a, b, c, d)`, `[a, b, c]` or `[a, b, c, d]` of plain numbers that
/// starts at or after `from`: offset and the first three values.
fn triple(s: &str, from: usize) -> Option<(usize, C)> {
    let b = s.as_bytes();
    for i in from..b.len() {
        let open = match b[i] {
            b'[' => i + 1,
            b'f' if s[i..].starts_with("float3(") || s[i..].starts_with("float4(") => i + 7,
            _ => continue,
        };
        let end = open + s[open..].find([']', ')'])?;
        let v: Option<Vec<f64>> = s[open..end].split(',').map(|x| x.trim().parse().ok()).collect();
        if let Some(v) = v.filter(|v| v.len() == 3 || v.len() == 4) {
            return Some((i, [v[0], v[1], v[2]]));
        }
    }
    None
}

struct Row {
    place: String,
    kind: char,
    id: String,
    note: String,
    c: C,
}

fn rows() -> Vec<Row> {
    let mut files = BTreeMap::new();
    let mut lost = vec![];
    let mut out = vec![];
    for l in include_str!("data/colour_constants.txt").lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let f: Vec<&str> = l.split('|').map(str::trim).collect();
        assert_eq!(f.len(), 5, "{l}");
        let s = files.entry(f[0]).or_insert_with(|| code(&layers().join(f[0])));
        let (anchor, nth) = f[1].split_once(" #").map_or((f[1], 1), |(a, n)| (a, n.parse().unwrap()));
        let mut at = Some(0);
        for part in anchor.split(" > ") {
            at = at.and_then(|p| s[p..].find(part).map(|i| p + i + part.len()));
        }
        let mut hit = at.and_then(|p| triple(s, p));
        for _ in 1..nth {
            hit = hit.and_then(|h| triple(s, h.0 + 1));
        }
        // a constant stands close behind its name; further away the name lost its value
        let Some((p, c)) = hit.filter(|h| h.0 - at.unwrap() < 400) else {
            lost.push(format!("{} | {}", f[0], f[1]));
            continue;
        };
        let line = 1 + s[..p].matches('\n').count();
        out.push(Row { place: format!("{}:{line} {anchor}", f[0]), kind: f[2].parse().unwrap(), id: f[3].into(), note: f[4].into(), c });
    }
    assert!(lost.is_empty(), "renamed or gone, change tests/data/colour_constants.txt with the code:\n{}", lost.join("\n"));
    out
}

/// Centre and allowed range of the measured material: the 10 to 90% range of its spectra,
/// 15% wider; 35% either side where only one or two were measured. Never tighter than 0.012.
fn range(db: &serde_json::Value, id: &str, kind: char) -> [C; 3] {
    let e = &db[id];
    assert!(e.is_object(), "no measured material {id}");
    let k = if kind == 'T' { ["trans", "trans_lo", "trans_hi", "trans_n"] } else { ["rgb", "lo", "hi", "n"] };
    let v = |k: &str| -> C { std::array::from_fn(|c| e[k][c].as_f64().unwrap_or_else(|| panic!("{id}: no {k}"))) };
    let (mid, lo, hi) = (v(k[0]), v(k[1]), v(k[2]));
    let few = e[k[3]].as_u64().unwrap() < 3;
    let f = |c: usize, x: f64, s: f64| if few { mid[c] * (1.0 + 0.35 * s) } else { x * (1.0 + 0.15 * s) };
    [
        mid,
        std::array::from_fn(|c| f(c, lo[c], -1.0).min(mid[c] - 0.012).min(lo[c])),
        std::array::from_fn(|c| f(c, hi[c], 1.0).max(mid[c] + 0.012).max(hi[c])),
    ]
}

fn inside(c: C, r: &[C; 3]) -> bool {
    (0..3).all(|k| (r[1][k]..=r[2][k]).contains(&c[k]))
}

fn decode(x: f64) -> f64 {
    if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
}

/// Outside the measured range, and closer to it once sRGB is decoded.
fn looks_encoded(c: C, r: &[C; 3]) -> bool {
    let d = |c: C| (0..3).map(|k| ((c[k] + 0.005) / (r[0][k] + 0.005)).ln().abs()).sum::<f64>();
    !inside(c, r) && d(c.map(decode)) < d(c)
}

fn db() -> serde_json::Value {
    serde_json::from_str(include_str!("../data/measured_optics.json")).unwrap()
}

/// What is wrong with a row, if anything.
fn fault(r: &Row, db: &serde_json::Value) -> Option<String> {
    if !r.c.iter().all(|x| (0.0..1.0).contains(x)) {
        return Some("not between 0 and 1".into());
    }
    if r.id == "-" {
        return None;
    }
    let m = range(db, &r.id, r.kind);
    // B: the shader adds the leaf's gloss itself, measured reflectance holds it
    let c = if r.kind == 'B' { r.c.map(|x| x + 0.02) } else { r.c };
    if looks_encoded(c, &m) {
        return Some(format!("looks sRGB encoded: {} is {:.3?}", r.id, m[0]));
    }
    (!inside(c, &m)).then(|| format!("{} is {:.3?}, allowed {:.3?} to {:.3?}", r.id, m[0], m[1], m[2]))
}

#[test]
fn constants_lie_in_their_measured_range() {
    let db = db();
    let bad: Vec<String> = rows()
        .iter()
        .filter(|r| !r.note.starts_with("known:"))
        .filter_map(|r| fault(r, &db).map(|f| format!("{} = {:?}: {f}", r.place, r.c)))
        .collect();
    assert!(bad.is_empty(), "{} constants:\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn a_leaf_returns_less_light_than_it_gets() {
    let rows = rows();
    let mut n = 0;
    for p in rows.windows(2).filter(|p| p[1].kind == 'T') {
        assert!(matches!(p[0].kind, 'R' | 'B'), "{} follows no reflectance", p[1].place);
        let sum: C = std::array::from_fn(|k| p[0].c[k] + p[1].c[k]);
        assert!(sum.iter().all(|x| *x < 0.95), "{} and {}: R + T {sum:?}", p[0].place, p[1].place);
        n += 1;
    }
    assert!(n > 25, "only {n} pairs");
    for (id, e) in db().as_object().unwrap() {
        if let Some(t) = e["trans"].as_array() {
            assert!((0..3).all(|k| t[k].as_f64().unwrap() + e["rgb"][k].as_f64().unwrap() < 0.95), "{id}");
        }
    }
}

/// Names that hold a reflectance, and those among them that hold a factor on one.
const REFLECTANCE: [&str; 14] = ["refl", "rho", "alb", "bark", "soil", "straw", "litter", "leaf_r", "leaf_t", "leaf_u", "lichen", "petal", "needle_r", "_rgb"];
const FACTORS: [(&str, &str, &str); 4] = [
    ("materials/shaders/include/steppe.slang", "soil", "ratio to the pixel's mean ground"),
    ("materials/shaders/include/steppe.slang", "straw", "ratio to the pixel's mean ground"),
    ("trees-conifer/src/eval/render.rs", "bark_young", "bytes, offline viewer"),
    ("trees-conifer/src/eval/render.rs", "bark_old", "bytes, offline viewer"),
];

/// Whether the value that follows `head` is multiplied into something: `x * v`, or `x * lerp(v`.
fn is_factor(head: &str) -> bool {
    if head.trim_end().ends_with(['*', '/', '+', '-']) {
        return true;
    }
    let mut depth = 0;
    for (i, c) in head.char_indices().rev() {
        match c {
            ')' => depth += 1,
            '(' if depth > 0 => depth -= 1,
            '(' => {
                let call = head[..i].trim_end_matches(|c: char| c.is_alphanumeric() || c == '_');
                if call.trim_end().ends_with(['*', '/']) {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

/// Every constant assigned to something called a reflectance, listed or not: file, line, name, value.
fn assigned() -> Vec<(String, usize, String, C)> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let mut v: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().map(|e| e.unwrap().path()).collect();
        v.sort();
        for p in v {
            if p.is_dir() {
                if p.file_name().unwrap() != "bin" { walk(&p, out) }
            } else if p.extension().is_some_and(|e| e == "rs" || e == "slang") {
                out.push(p);
            }
        }
    }
    let mut files = vec![];
    for l in std::fs::read_dir(layers()).unwrap() {
        let l = l.unwrap().path();
        for d in ["src", "shaders", "stand/src", "stand/shaders"] {
            walk(&l.join(d), &mut files);
        }
    }
    files.sort();
    let mut out = vec![];
    for f in files {
        let name = f.strip_prefix(layers()).unwrap().to_string_lossy().into_owned();
        let s = code(&f);
        let mut from = 0;
        while let Some((p, c)) = triple(&s, from) {
            from = p + 1;
            let head = &s[s[..p].rfind([';', '{', '}']).map_or(0, |i| i + 1)..p];
            // the last `name =` or `name:` before the value; a product is a factor, not a colour
            let Some(e) = head.rfind(|c| c == '=' || c == ':') else { continue };
            let target = head[..e].trim_end();
            if target.ends_with(['*', '+', '-', '/', '=', '<', '>', '!']) || is_factor(head) {
                continue;
            }
            // `const X: [f32; 3] = [..]`: the name stands before the type
            let target = if target.ends_with(']') { target.rsplit_once(": [").map_or(target, |t| t.0) } else { target };
            let ident = target.rsplit(|c: char| !(c.is_alphanumeric() || c == '_')).next().unwrap().to_lowercase();
            if REFLECTANCE.iter().any(|r| ident.contains(r)) && !FACTORS.iter().any(|x| x.0 == name && x.1 == ident) {
                out.push((name.clone(), 1 + s[..p].matches('\n').count(), ident, c));
            }
        }
    }
    out
}

#[test]
fn no_layer_assigns_a_reflectance_outside_0_to_1() {
    let all = assigned();
    assert!(all.len() > 100, "the scan finds only {} constants", all.len());
    let bad: Vec<String> = all.iter().filter(|a| !a.3.iter().all(|x| (0.0..=1.0).contains(x))).map(|a| format!("{}:{} {} {:?}", a.0, a.1, a.2, a.3)).collect();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Munsell value to luminance (ASTM D1535, relative to magnesium oxide at 0.975).
fn munsell_y(v: f64) -> f64 {
    0.00975 * (1.1914 * v - 0.22533 * v.powi(2) + 0.23352 * v.powi(3) - 0.020484 * v.powi(4) + 0.00081939 * v.powi(5))
}

/// Soil and stone colours read off a Munsell chart: their luminance is that of the chip only if
/// they are linear (encoded, value 4 would read 0.38 instead of 0.12).
#[test]
fn munsell_colours_are_linear() {
    let mut n = 0;
    let mut check = |what: &str, munsell: &str, c: C| {
        let v: f64 = munsell.split_once(' ').unwrap().1.split('/').next().unwrap().parse().unwrap();
        let y = 0.2126729 * c[0] + 0.7151522 * c[1] + 0.0721750 * c[2];
        assert!((y / munsell_y(v) - 1.0).abs() < 0.08, "{what} {munsell}: luminance {y:.3}, chip {:.3}", munsell_y(v));
        n += 1;
    };
    for l in include_str!("../data/soil_series_rgb.csv").lines().skip(1) {
        let f: Vec<&str> = l.rsplitn(5, ',').collect(); // b, g, r, munsell, rest
        check("soil", f[3], [2, 1, 0].map(|i| f[i].parse().unwrap()));
    }
    let s = code(&layers().join("terrain-micro/src/recipe.rs"));
    for (i, _) in s.match_indices("Lithology { name: \"") {
        let name = s[i..].split('"').nth(1).unwrap();
        let chip = name.rsplit_once('(').unwrap().1.trim_end_matches(')');
        check(name, chip, triple(&s, i).unwrap().1);
    }
    assert!(n > 60, "{n} colours");
}

/// The three copies of the measured table hold the same numbers.
#[test]
fn rust_and_slang_hold_the_measured_table() {
    let (rs, sl) = (code(&layers().join("materials/src/measured.rs")), code(&layers().join("materials/shaders/include/measured.slang")));
    for (id, e) in db().as_object().unwrap() {
        for (key, suffix) in [("rgb", "R"), ("trans", "T")] {
            let Some(v) = e[key].as_array() else { continue };
            for (s, name) in [(&rs, format!("const {}_{suffix}:", id.to_uppercase())), (&sl, format!("MO_{}_{suffix} =", id.to_uppercase()))] {
                let c = triple(s, s.find(&name).unwrap_or_else(|| panic!("{name} missing"))).unwrap().1;
                assert!((0..3).all(|k| (c[k] - v[k].as_f64().unwrap().max(0.0)).abs() < 1e-6), "{name} {c:?} against {v:?}");
            }
        }
    }
}

#[test]
#[ignore = "bug: constants still in satellite bands or placeholders, see the rows marked known"]
fn departures_from_the_measured_ranges() {
    let db = db();
    let bad: Vec<String> = rows().iter().filter(|r| r.note.starts_with("known:")).filter_map(|r| fault(r, &db).map(|f| format!("{} = {:?}: {f} ({})", r.place, r.c, r.note))).collect();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
#[ignore = "prints the list, checks nothing"]
fn list() {
    let db = db();
    let rows = rows();
    for r in &rows {
        println!("{}\t{:?}\t{}\t{}\t{}\t{}", r.place, r.c, r.kind, r.id, r.note, fault(r, &db).unwrap_or("ok".into()));
    }
    println!("\nassigned to a reflectance, not in the table:");
    for (f, l, name, c) in assigned() {
        if !f.ends_with("measured.slang") && !rows.iter().any(|r| r.c == c && r.place.starts_with(&format!("{f}:{l} "))) {
            println!("{f}:{l} {name}\t{c:?}{}", if c.iter().fold(0.0f64, |a, x| a.max(*x)) > 0.6 { "\tbright" } else { "" });
        }
    }
}
