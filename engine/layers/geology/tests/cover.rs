//! Rule 4 and ADR 0010 on geology's rock cover: `rock_main` of `rock.slang`, unchanged and without
//! a GPU (tests/cpu), over the built rock field. The rock share of a stretch of the Wasatch must
//! not depend on how far away it is seen from.

mod cpu;

use std::process::Command;

use glam::DVec3;
use stw_geology::{RockField, cube_key_f64};

const N: usize = 96;
/// Half the side of a stretch and the camera's height over it (m): near enough for exact keys.
const HALF: f64 = 350.0;
const HIGH: f64 = 1400.0;

fn ecef(lat: f64, lon: f64, h: f64) -> (DVec3, DVec3) {
    let (la, lo, e2) = (lat.to_radians(), lon.to_radians(), 6.69437999014e-3);
    let n = 6378137.0 / (1.0 - e2 * la.sin().powi(2)).sqrt();
    let up = DVec3::new(la.cos() * lo.cos(), la.cos() * lo.sin(), la.sin());
    (DVec3::new((n + h) * up.x, (n + h) * up.y, (n * (1.0 - e2) + h) * up.z), up)
}

/// `RockFrame` of a camera straight over the ground at (lat, lon), pixels of footprint fp there.
fn frame(lat: f64, lon: f64, fp: f64) -> [u32; 96] {
    let (ground, up) = ecef(lat, lon, 2400.0);
    let cam = ground + up * HIGH;
    let e = DVec3::Z.cross(up).normalize();
    let n = up.cross(e);
    let mut w = [0u32; 96];
    let mut put = |at: usize, v: DVec3, last: f64| w[at..at + 4].copy_from_slice(&[v.x, v.y, v.z, last].map(|x| (x as f32).to_bits()));
    put(0, e * HALF, 0.0); // clip to camera-relative metres, by columns
    put(4, n * HALF, 0.0);
    put(12, -up * HIGH, 1.0);
    put(16, cam, fp / HIGH);
    let (face, i, j) = cube_key_f64(cam);
    let d = [DVec3::X, DVec3::Y, DVec3::Z].map(|a| {
        let (p, q) = (cube_key_f64(cam + a), cube_key_f64(cam - a));
        (0.5 * (p.1 - q.1), 0.5 * (p.2 - q.2))
    });
    put(28, DVec3::new(i.fract(), j.fract(), 0.0), 0.0);
    put(32, DVec3::new(d[0].0, d[1].0, d[2].0), 0.0);
    put(36, DVec3::new(d[0].1, d[1].1, d[2].1), 0.0);
    // the beds: 52.7 deg down towards azimuth 340.1, as lib.rs
    let (dip, az) = (52.7f64.to_radians(), 340.1f64.to_radians());
    put(48, (up * dip.cos() + (e * az.sin() + n * az.cos()) * dip.sin()).normalize(), 0.0);
    put(60, up, 0.0);
    w[20..24].copy_from_slice(&[N as u32, N as u32, 0, 0]);
    w[24..28].copy_from_slice(&[face, i as u32, j as u32, 1]);
    w
}

#[test]
#[ignore = "bug: 0.161 to 0.174 below 3 m a pixel, the measured share is 0.195"]
fn rock_cover_is_the_same_at_every_footprint() {
    let dir = RockField::default_dir();
    let Ok(field) = RockField::open(&dir) else {
        eprintln!("no rock field at {}: skipped", dir.display());
        return;
    };
    // around Mount Olympus, where the field has 2.4 m masks
    let places: Vec<(f64, f64)> = (0..12).map(|k| (40.635 + 0.0095 * (k / 3) as f64, -111.795 + 0.011 * (k % 3) as f64)).collect();
    let fps: Vec<f64> = (0..=20).map(|k| 10f64.powf(-3.0 + 0.25 * k as f64)).collect();
    let frames: Vec<[u32; 96]> = fps.iter().flat_map(|&f| places.iter().map(move |p| frame(p.0, p.1, f))).collect();
    let exe = cpu::build("shaders/rock.slang", "rock_main", "cover.cpp");
    let (tables, slots) = field.gpu_tables();
    let words: [&[u32]; 8] = [frames.as_flattened(), &tables, &slots, &field.cells, &field.mask_base, &field.masks, &field.cover_base, &field.cover];
    let files: Vec<_> = (0..words.len()).map(|k| cpu::tmp(&format!("cover-{k}"))).collect();
    for (f, w) in files.iter().zip(words) {
        std::fs::write(f, bytemuck::cast_slice::<u32, u8>(w)).unwrap();
    }
    let out = cpu::tmp("cover-out");
    cpu::run(Command::new(&exe).arg(&files[0]).arg(&out).args(&files[1..]));
    let c: Vec<f64> = std::fs::read(&out).unwrap().chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap()) as f64).collect();
    for f in files.iter().chain([&out, &exe]) {
        let _ = std::fs::remove_file(f);
    }
    let rows: Vec<(f64, f64)> = c
        .chunks_exact(places.len() * N * N)
        .map(|v| {
            let m = v.iter().sum::<f64>() / v.len() as f64;
            (m, (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / v.len() as f64).sqrt())
        })
        .collect();
    for (f, (m, sd)) in fps.iter().zip(&rows) {
        eprintln!("footprint {f:8.3} m: rock cover {m:.4} +- {sd:.4}");
    }
    // past one 38 m cell the cover is the cells' measured share
    let want = rows[18].0;
    assert!(want > 0.05, "no rock here: {want:.3}");
    for (f, w) in fps[1..].iter().zip(rows.windows(2)) {
        assert!(w[1].1 <= 1.02 * w[0].1, "footprint {f:.3} m: contrast rises from {:.4} to {:.4}", w[0].1, w[1].1);
    }
    for (f, (m, _)) in fps.iter().zip(&rows) {
        assert!((m - want).abs() < 0.02, "footprint {f:.3} m: rock cover {m:.4}, measured share {want:.4}");
    }
}
