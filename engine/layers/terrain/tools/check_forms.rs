//! check-forms: lays landform generators on real coarse fields. Built by check_forms.sh, which puts the
//! generator modules, form-place's fields and `forms.rs` (the table FORMS) beside it.
//!   check fields H16.f32 N X0 Y0 MAP OUT           N x N heights (rows run north, 16 m), corner in m from 440000 4500000
//!   check weight FORM CELLS N X0 Y0 OUT             weight at every cell
//!   check raw FORM CELLS N X0 Y0 SEEDS OUT x y ...  per window 128 x 128 raw of each seed, then weight, corner x y in m
mod fields;
mod forms;
mod site;
use site::*;
use std::fs;
use std::os::unix::fs::FileExt;

fn read(p: &str) -> Vec<f32> { fs::read(p).unwrap().chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect() }
fn write(p: &str, v: &[f32]) { fs::write(p, v.iter().flat_map(|f| f.to_le_bytes()).collect::<Vec<u8>>()).unwrap() }
fn addr(v: f64) -> u32 { ((v / 32.0 + 40_000.0) * 16384.0) as u32 }

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let num = |k: usize| a[k].parse::<f64>().unwrap();
    if a[0] == "fields" {
        write(&a[6], &fields::check::grid(&read(&a[1]), num(2) as usize, num(3), num(4), &fs::read(&a[5]).unwrap()));
        return;
    }
    let (raw, weight) = forms::get(&a[1]);
    let n = num(3) as usize;
    let (x0, y0) = (num(4), num(5));
    let f = fields::check::load(&read(&a[2]), n, (x0 / 16.0) as i64 + 80_000, (y0 / 16.0) as i64 + 80_000);
    if a[0] == "weight" {
        let v: Vec<f32> = (0..n * n).map(|c| {
            let (x, y) = (x0 + (c % n) as f64 * 16.0 + 8.0, y0 + (c / n) as f64 * 16.0 + 8.0);
            let s = f.site(addr(x), addr(y));
            weight(&if a[1] == "benches" { fields::check::real(s, x + 440_000.0, y + 4_500_000.0) } else { s })
        }).collect();
        write(&a[6], &v);
        return;
    }
    // One window at a time, from the few cells around it.
    let seeds: Vec<[u32; 4]> = a[6].split(',').filter(|s| !s.is_empty()).map(|s| pcg4d([s.parse().unwrap(), 77, 5, 2026])).collect();
    let file = fs::File::open(&a[2]).unwrap();
    let t = std::time::Instant::now();
    let (mut out, mut calls) = (vec![], 0);
    for k in (8..a.len()).step_by(2) {
        let (x, y) = (num(k), num(k + 1));
        let (cx, cy) = (((x - x0) / 16.0) as usize - 4, ((y - y0) / 16.0) as usize - 4);
        let mut b = vec![0u8; 16 * 16 * 60];
        for r in 0..16 { file.read_exact_at(&mut b[r * 960..][..960], (((cy + r) * n + cx) * 60) as u64).unwrap(); }
        let v: Vec<f32> = b.chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
        let f = fields::check::load(&v, 16, ((x - 64.0) / 16.0) as i64 + 80_000, ((y - 64.0) / 16.0) as i64 + 80_000);
        let site = |c: usize, q: usize| {
            let (x, y) = (x + (c % 128) as f64 + 0.25 + 0.5 * (q % 2) as f64, y + (c / 128) as f64 + 0.25 + 0.5 * (q / 2) as f64);
            let s = f.site(addr(x), addr(y));
            if a[1] == "benches" { fields::check::real(s, x + 440_000.0, y + 4_500_000.0) } else { s }
        };
        for &seed in &seeds {
            calls += 65536;
            out.extend((0..128 * 128).map(|c| (0..4).map(|q| raw(&site(c, q), seed) / 4.0).sum::<f32>()));
        }
        out.extend((0..128 * 128).map(|c| weight(&site(c, 0))));
    }
    println!("{} {:.2} us per call", a[1], t.elapsed().as_secs_f64() * 1e6 / calls.max(1) as f64);
    write(&a[7], &out);
}
