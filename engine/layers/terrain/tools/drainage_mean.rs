
// Appended to site.rs by drainage.py in place of its zero_mean: the same bump, or a trial (MEAN), with the
// numbers of a cell taken once from the window's real fields instead of 64 times per place.
pub static FIELDS: std::sync::OnceLock<Box<dyn Fn(u32, u32) -> Site + Send + Sync>> = std::sync::OnceLock::new();
thread_local!(static CELLS: std::cell::RefCell<std::collections::HashMap<(usize, u32, u32), [f32; 4]>> = Default::default());

fn window(t: f32) -> f32 { let e = |x: f32| { let x = (x / 0.2).min(1.0); x * x * (3.0 - 2.0 * x) }; e(t) * e(1.0 - t) }
fn split(h: f32, e: f32) -> (f32, f32) { let r = h.hypot(e); (0.5 * (r + h), 0.5 * (r - h)) }

/// Mean, softness, and how much to scale what stands above (first) and what is cut below (second).
fn cell_numbers<F: Fn(&Site) -> f32>(s: &Site, f: &F) -> [f32; 4] {
    let low = (1u32 << SHIFT) - 1;
    let v: [(f32, f32); 64] = std::array::from_fn(|k| {
        let k = k as u32;
        let (a, b) = (k << 8 | (k * 27 & 63) << 2 | 2, (k * 19 & 63) << 8 | (k * 45 & 63) << 2 | 2);
        let p = FIELDS.get().unwrap()(s.i & !low | a, s.j & !low | b);
        let [x, y] = p.uv(COARSE);
        (f(&p), window(x) * window(y))
    });
    let m = v.iter().map(|x| x.0).sum::<f32>() / 64.0;
    let e = 0.5 * v.iter().map(|x| x.0.abs()).sum::<f32>() / 64.0;
    if e < 1e-6 { return [0.0; 4]; }
    let (mut p, mut q) = (1e-9, 1e-9);
    for (h, w) in v { let (a, b) = split(h, e); p += w * a / 64.0; q += w * b / 64.0; }
    // Heights become (1 + up w) above and (1 - down w) below, with up p + down q = -m.
    // Too low: raise the banks up to twice, then make the cuts shallower. Too high: lower the banks, then cut deeper.
    let up = (-m / p).clamp(-0.9, 1.0);
    let down = ((-m - up * p) / q).clamp(-1.0, 0.95);
    [m, e, up, down]
}

pub fn zero_mean<F: Fn(&Site) -> f32>(s: &Site, f: F) -> f32 {
    let h = f(s);
    if MEAN == 0 { return h; }
    let (ci, cj) = s.cell(COARSE);
    let n = CELLS.with(|c| *c.borrow_mut().entry((std::any::type_name::<F>().as_ptr() as usize, ci, cj)).or_insert_with(|| [f32::NAN; 4]));
    let n = if n[0].is_nan() {
        let n = cell_numbers(s, &f);
        CELLS.with(|c| c.borrow_mut().insert((std::any::type_name::<F>().as_ptr() as usize, ci, cj), n));
        n
    } else { n };
    let [u, v] = s.uv(COARSE);
    if MEAN == 1 {
        let k = |t: f32| 30.0 * t * t * (1.0 - t) * (1.0 - t);
        return h - n[0] * k(u) * k(v);
    }
    let (a, b) = split(h, n[1]);
    let w = window(u) * window(v);
    h + w * (n[2] * a + n[3] * b)
}
