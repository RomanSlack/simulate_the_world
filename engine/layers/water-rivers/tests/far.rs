//! Rule 4 on the shipped river shader, without a GPU: slangc turns `rivers.slang` into C++
//! (`tests/cpu/`), the system compiler builds it, and it runs over five reaches from 1.2 to 20 m
//! wide at 3 m to 6.4 km, 60 and 25 degrees down. The sky, sun and dry gravel are constant, there
//! are no stones, falls or shadows, and the banks rise 1 in 4 (tests/cpu/driver.cpp).
//!
//! A river keeps its drawn width, its foam and its brightness when it gets narrower than a pixel.

use std::path::{Path, PathBuf};
use std::process::Command;

struct Row {
    reach: String,
    dist: f64,
    width: f64,
    red: f64,
    foam: f64,
}

fn run(cmd: &mut Command) -> String {
    let o = cmd.output().unwrap_or_else(|e| panic!("{cmd:?}: {e}"));
    assert!(o.status.success(), "{cmd:?}\n{}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8(o.stdout).unwrap()
}

fn rows() -> Vec<Row> {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let tmp = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let slangc = std::env::var_os("SLANGC").map(PathBuf::from).unwrap_or_else(|| {
        let data = std::env::var_os("STW_DATA").map_or_else(|| "/data/stw".into(), PathBuf::from);
        data.join("tools/slang/2026.23.1/bin/slangc") // as build.rs
    });
    let end = "    // premultiplied: dst = src.rgb + dst x (1 - a)\n";
    let src = std::fs::read_to_string(here.join("shaders/rivers.slang")).unwrap();
    assert_eq!(src.matches(end).count(), 1, "the tap's place in rivers.slang");
    let src = src.replace("discard;", "return float4(0.0);").replace("#include \"falls.slang\"", "").replace(end, &format!("    XC_TAP\n{end}"));
    std::fs::write(tmp.join("rivers_gen.slang"), src).unwrap();
    let (cpp, exe) = (tmp.join("far.cpp"), tmp.join("far"));
    let mut c = Command::new(slangc);
    c.arg(here.join("tests/cpu/far.slang")).args(["-target", "cpp", "-entry", "far_main", "-stage", "compute", "-o"]).arg(&cpp);
    for inc in [here.join("tests/cpu/stub"), tmp.to_path_buf(), here.join("shaders"), here.join("../ocean/shaders")] {
        c.arg("-I").arg(inc);
    }
    run(&mut c);
    let mut c = Command::new("c++");
    c.args(["-std=c++17", "-O2", "-w", "-pthread"]).arg(format!("-DKERNEL=\"{}\"", cpp.display()));
    if std::fs::read_to_string(&cpp).unwrap().contains("local_sun_0") {
        c.arg("-DHAS_LOCAL_SUN");
    }
    run(c.arg(here.join("tests/cpu/driver.cpp")).arg("-o").arg(&exe));
    let out = run(Command::new(exe).args(["20000", "4"]));
    out.lines()
        .skip(1)
        .map(|l| {
            let f: Vec<&str> = l.split('|').collect();
            let n = |i: usize| f[i].parse::<f64>().unwrap();
            Row { reach: format!("{} at {} degrees", f[0], f[1]), dist: n(2), width: n(4), red: n(6), foam: n(9) }
        })
        .collect()
}

#[test]
fn a_river_narrower_than_a_pixel_is_the_same_river() {
    let rows = rows();
    assert_eq!(rows.len(), 120);
    let mut bad = Vec::new();
    for r in rows.chunk_by(|a, b| a.reach == b.reach) {
        let spread = |f: fn(&Row) -> f64, from: f64| {
            let v: Vec<f64> = r.iter().filter(|x| x.dist >= from).map(f).collect();
            (v.iter().copied().fold(f64::MAX, f64::min), v.iter().copied().fold(0.0, f64::max))
        };
        let (width, foam) = (spread(|x| x.width, 0.0), spread(|x| x.foam, 0.0));
        // Closer than 50 m the drawn cobbles still replace the brighter dry gravel.
        let red = spread(|x| x.red, 50.0);
        eprintln!("{}: width {width:.3?}, foam {foam:.3?}, red {red:.4?}", r[0].reach);
        if width.1 - width.0 > 0.035 || foam.1 - foam.0 > 0.02 || red.1 / red.0 > 1.25 {
            bad.push(r[0].reach.clone());
        }
    }
    assert!(bad.is_empty(), "changes with distance: {bad:?}");
}
