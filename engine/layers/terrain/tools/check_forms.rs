//! check-forms: lays landform generators on real coarse fields. Built by check_forms.sh, which puts the
//! generator modules, form-place's fields and `forms.rs` (the table FORMS) beside it.
//!   check fields H16.f32 N X0 Y0 MAP OUT           N x N heights (rows run north, 16 m), corner in m from 440000 4500000
//!   check run POOL FORM ...   takes windows from the shuffled pool where weight says so; FORM.list, FORM.bin (weight; test: weight, raw)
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
    // Pool lines: split, grid cells file, N, X0, Y0, share for area forms ("-"), east, north, square.
    let pool: Vec<Vec<String>> = fs::read_to_string(&a[1]).unwrap().lines().map(|l| l.split(' ').map(String::from).collect()).collect();
    for form in &a[2..] {
        let (raw, weight) = forms::get(form);
        let share = if ["crests", "washes", "faults", "falls", "debrisflows"].contains(&form.as_str()) { 10 } else { 32 };
        let (mut list, mut out) = (String::new(), vec![]);
        let (mut calls, mut spent) = (0, 0.0);
        for (split, want) in [("fit", 8), ("test", 8)] {
            let (mut used, mut tried) = (vec![], 0);
            for p in pool.iter().filter(|p| p[0] == split) {
                if used.len() == want { break; }
                if used.contains(&&p[7]) { continue; }
                tried += 1;
                let num = |k: usize| p[k].parse::<f64>().unwrap();
                let (n, x0, y0, x, y) = (num(2) as usize, num(3), num(4), num(5), num(6));
                let (cx, cy) = (((x - x0) / 16.0) as usize - 4, ((y - y0) / 16.0) as usize - 4);
                let file = fs::File::open(&p[1]).unwrap();
                let mut b = vec![0u8; 16 * 16 * 60];
                for r in 0..16 { file.read_exact_at(&mut b[r * 960..][..960], (((cy + r) * n + cx) * 60) as u64).unwrap(); }
                let v: Vec<f32> = b.chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
                let f = fields::check::load(&v, 16, ((x - 64.0) / 16.0) as i64 + 80_000, ((y - 64.0) / 16.0) as i64 + 80_000);
                let site = |dx: f64, dy: f64| {
                    let (x, y) = (x + dx, y + dy);
                    let s = f.site(addr(x), addr(y));
                    if form == "benches" { fields::check::real(s, x + 440_000.0, y + 4_500_000.0) } else { s }
                };
                let here = (0..64).filter(|c| weight(&site((c % 8) as f64 * 16.0 + 8.0, (c / 8) as f64 * 16.0 + 8.0)) > 0.5).count();
                if here < share { continue; }
                used.push(&p[7]);
                list += &format!("{split} {} {} {}\n", p[1], p[5], p[6]);
                let at = |c: usize, q: usize| site((c % 128) as f64 + 0.25 + 0.5 * (q % 2) as f64, (c / 128) as f64 + 0.25 + 0.5 * (q / 2) as f64);
                out.extend((0..128 * 128).map(|c| weight(&at(c, 0))));
                if split == "test" {
                    let t = std::time::Instant::now();
                    out.extend((0..128 * 128).map(|c| (0..4).map(|q| raw(&at(c, q), pcg4d([1, 77, 5, 2026])) / 4.0).sum::<f32>()));
                    calls += 65536;
                    spent += t.elapsed().as_secs_f64();
                }
            }
            list += &format!("tried {split} {tried} {}\n", used.len());
        }
        list += &format!("us {:.2}\n", spent * 1e6 / calls.max(1) as f64);
        write(&format!("{form}.bin"), &out);
        fs::write(format!("{form}.list"), list).unwrap();
    }
}
