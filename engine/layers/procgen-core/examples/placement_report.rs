//! Data behind gallery 172 (procgen-core-0008), written to
//! `out/procgen-core/placement.json`:
//!
//! * `seam`: objects of a placement class (level 18, about 35 m cells, 4
//!   candidates, p = 0.7) in a band of cells along the face 4 / face 2 edge
//!   (the edge the Dive may cross), gathered once from face 4's cells and once
//!   from face 2's cells through `neighborhood`, with positions unfolded into
//!   face 4's frame (finest units).
//! * `lod`: objects of a 64 x 64-cell window (level 22, about 140 m) with a
//!   density gradient, each tagged with the coarsest of three views
//!   (keep 1/16, 1/4, 1) that shows it.
//!
//! `cargo run --release -p stw-procgen-core --example placement_report`

use std::collections::BTreeSet;
use stw_procgen_core::key::FACE_AXES;
use stw_procgen_core::placement::*;
use stw_procgen_core::{CellKey, Dir, LayerSeed};

const M: i64 = 1 << 32;

/// Position of finest unit (face, i, j), unfolded into face `a`'s frame
/// across one edge (finest units, may exceed [0, 2^32)).
fn unfold_into(a: u8, face: u8, i: u32, j: u32) -> (f64, f64) {
    let [n, u, v] = FACE_AXES[face as usize];
    let p: [i64; 3] = std::array::from_fn(|k| {
        M * n[k] + (2 * i as i64 + 1 - M) * u[k] + (2 * j as i64 + 1 - M) * v[k]
    });
    let [na, ua, va] = FACE_AXES[a as usize];
    let dot = |x: [i64; 3]| p[0] * x[0] + p[1] * x[1] + p[2] * x[2];
    let h = dot(na);
    let fold = |c: i64| {
        if face != a && c.abs() >= M {
            c.signum() * (2 * M - h)
        } else {
            c
        }
    };
    let (cu, cv) = (fold(dot(ua)), fold(dot(va)));
    ((cu + M) as f64 / 2.0, (cv + M) as f64 / 2.0)
}

fn main() {
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/procgen-core");
    std::fs::create_dir_all(&out).unwrap();
    let mut json = String::from("{");

    // Seam panel.
    let spec = PlacementSpec {
        layer: 30,
        level: 18,
        log2_count: 2,
        stream: 0,
    };
    let pls = LayerSeed::placement(0x4e50_3139_3931_2030, spec.layer, 1);
    let dir = Dir::ALL
        .into_iter()
        .find(|&d| CellKey::face_root(4).neighbor(d).key.face == 2)
        .expect("face 4 touches face 2");
    let max = (1u32 << spec.level) - 1;
    let strip: Vec<CellKey> = (0..12u32)
        .map(|t| {
            let p = max / 2 - 6 + t;
            match dir {
                Dir::E => CellKey::new(4, spec.level, max, p),
                Dir::W => CellKey::new(4, spec.level, 0, p),
                Dir::N => CellKey::new(4, spec.level, p, max),
                Dir::S => CellKey::new(4, spec.level, p, 0),
            }
        })
        .collect();
    let across: Vec<CellKey> = strip.iter().map(|c| c.neighbor(dir).key).collect();
    let band: BTreeSet<CellKey> = strip.iter().chain(across.iter()).cloned().collect();
    for (name, cells) in [("from_face4", &strip), ("from_face2", &across)] {
        let mut seen = BTreeSet::new();
        for c in cells.iter() {
            for nb in neighborhood(*c) {
                if band.contains(&nb) {
                    seen.insert(nb);
                }
            }
        }
        let mut pts = Vec::new();
        for cell in seen {
            for o in candidates(&pls, &spec, cell) {
                if survives(o.seed[2], 0.7) {
                    let (x, y) = unfold_into(4, o.key.cell.face, o.i, o.j);
                    pts.push(format!("[{x},{y},{}]", o.key.cell.face));
                }
            }
        }
        json.push_str(&format!("\"{name}\":[{}],", pts.join(",")));
    }
    json.push_str(&format!("\"seam_dir\":\"{dir:?}\","));

    // LOD panel.
    let spec = PlacementSpec {
        layer: 30,
        level: 22,
        log2_count: 2,
        stream: 0,
    };
    let window = CellKey::new(4, 16, 5_000 * 4 + 1, 9_000 * 4 + 2);
    let (_, i0, j0, size) = window.footprint();
    let p = |c: &Candidate| (0.15 + 0.85 * (c.i as u64 - i0) as f64 / size as f64) as f32;
    let mut pts = Vec::new();
    for o in objects_in_node(&pls, &spec, window, 1.0, p) {
        let r = stw_procgen_core::rand01(o.0.seed[3]);
        let tier = if r < 1.0 / 16.0 {
            0
        } else if r < 0.25 {
            1
        } else {
            2
        };
        pts.push(format!(
            "[{},{},{tier}]",
            o.0.i as u64 - i0,
            o.0.j as u64 - j0
        ));
    }
    json.push_str(&format!(
        "\"lod\":[{}],\"lod_size\":{size}}}\n",
        pts.join(",")
    ));
    std::fs::write(out.join("placement.json"), json).unwrap();
    println!("wrote {}", out.display());
}
