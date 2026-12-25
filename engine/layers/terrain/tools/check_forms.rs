//! check-forms: lays landform generators on real coarse fields. Built by check_forms.sh, which puts the
//! generator modules, form-place's fields and `forms.rs` (the table FORMS) beside it.
//!   check fields H16.f32 N X0 Y0 LITH OUT           N x N heights (rows run north, 16 m), corner in m from 440000 4500000
//!   check weight FORM CELLS N X0 Y0 OUT             weight at every cell
//!   check raw FORM CELLS N X0 Y0 SEED OUT x y ...   per window 128 x 128 raw then weight, corner x y in m
mod fields;
mod forms;
mod site;
use site::*;
use std::fs;

fn read(p: &str) -> Vec<f32> { fs::read(p).unwrap().chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect() }
fn write(p: &str, v: &[f32]) { fs::write(p, v.iter().flat_map(|f| f.to_le_bytes()).collect::<Vec<u8>>()).unwrap() }
fn addr(v: f64) -> u32 { ((v / 32.0 + 40_000.0) * 16384.0) as u32 }

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let num = |k: usize| a[k].parse::<f64>().unwrap();
    if a[0] == "fields" {
        write(&a[6], &fields::check::grid(&read(&a[1]), num(2) as usize, num(5) as u8));
        return;
    }
    let (raw, weight) = forms::get(&a[1]);
    let n = num(3) as usize;
    let (x0, y0) = (num(4), num(5));
    let f = fields::check::load(&read(&a[2]), n, (x0 / 16.0) as i64 + 80_000, (y0 / 16.0) as i64 + 80_000);
    if a[0] == "weight" {
        let v: Vec<f32> = (0..n * n).map(|c| weight(&f.site(addr(x0 + (c % n) as f64 * 16.0 + 8.0), addr(y0 + (c / n) as f64 * 16.0 + 8.0)))).collect();
        write(&a[6], &v);
        return;
    }
    let seed = pcg4d([num(6) as u32, 77, 5, 2026]);
    let wins: Vec<(f64, f64)> = (8..a.len()).step_by(2).map(|k| (num(k), num(k + 1))).collect();
    let t = std::time::Instant::now();
    let mut out = vec![];
    for &(x, y) in &wins {
        let (mut h, mut w) = (vec![], vec![]);
        for c in 0..128 * 128 {
            let (mut m, mut v) = (0.0, 0.0);
            for q in 0..4 {
                let s = f.site(addr(x + (c % 128) as f64 + 0.25 + 0.5 * (q % 2) as f64), addr(y + (c / 128) as f64 + 0.25 + 0.5 * (q / 2) as f64));
                m += raw(&s, seed) / 4.0;
                v += weight(&s) / 4.0;
            }
            h.push(m);
            w.push(v);
        }
        out.extend(h);
        out.extend(w);
    }
    println!("{} {:.2} us per call", a[1], t.elapsed().as_secs_f64() * 1e6 / (wins.len() * 65536) as f64);
    write(&a[7], &out);
}
