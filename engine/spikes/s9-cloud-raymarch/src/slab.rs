//! Slab accuracy check (CPU only): plane-parallel homogeneous conservative
//! slab, HG g = 0.85, Monte Carlo reference vs the marcher's lighting model
//! (sun transmittance from the 6-sample exponential light march, Wrenninge
//! octaves). Reports bidirectional reflectance factor (BRF) and the
//! transmitted equivalent at nadir and 60 deg view, sun zenith 0 and 60 deg.
use std::io::Write;
use std::path::Path;

const G: f64 = 0.85;
const SIGMA: f64 = 0.045; // 1/m (LWC 0.3 g/m3, r_eff 10 um)
const TAUS: [f64; 4] = [1.0, 4.0, 16.0, 64.0];
const SZA: [f64; 2] = [0.0, 60.0];
const CONE_DEG: f64 = 10.0;
const PHOTONS: u64 = 200_000;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f64 {
        // splitmix64
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^= z >> 31;
        ((z >> 11) as f64 + 0.5) / (1u64 << 53) as f64
    }
}

/// View exit directions: reflected nadir, reflected 60 (forward side),
/// transmitted nadir, transmitted 60 (forward side).
fn views() -> [[f64; 3]; 4] {
    let s = 60f64.to_radians().sin();
    let c = 60f64.to_radians().cos();
    [[0.0, 0.0, 1.0], [-s, 0.0, c], [0.0, 0.0, -1.0], [-s, 0.0, -c]]
}

fn hg(c: f64, g: f64) -> f64 {
    (1.0 - g * g) / (4.0 * std::f64::consts::PI * (1.0 + g * g - 2.0 * g * c).max(1e-9).powf(1.5))
}

/// Monte Carlo BRF for the four views.
fn mc(tau: f64, sza: f64, seed: u64) -> [f64; 4] {
    let mut rng = Rng(seed);
    let th = sza.to_radians();
    let vs = views();
    let cc = CONE_DEG.to_radians().cos();
    let mut counts = [0f64; 4];
    for _ in 0..PHOTONS {
        let mut d = [-th.sin(), 0.0, -th.cos()];
        let mut z = tau; // optical height above the bottom
        let mut scattered = false;
        loop {
            let s = -rng.next().ln();
            z += d[2] * s;
            if z >= tau || z <= 0.0 {
                if scattered {
                    for (k, v) in vs.iter().enumerate() {
                        if d[0] * v[0] + d[1] * v[1] + d[2] * v[2] > cc {
                            counts[k] += 1.0 / d[2].abs();
                        }
                    }
                }
                break;
            }
            scattered = true;
            // HG sample
            let xi = rng.next();
            let t = (1.0 - G * G) / (1.0 - G + 2.0 * G * xi);
            let ct = ((1.0 + G * G - t * t) / (2.0 * G)).clamp(-1.0, 1.0);
            let st = (1.0 - ct * ct).sqrt();
            let ph = 2.0 * std::f64::consts::PI * rng.next();
            let (sp, cp) = ph.sin_cos();
            // orthonormal basis around d
            let a = if d[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
            let mut u = [d[1] * a[2] - d[2] * a[1], d[2] * a[0] - d[0] * a[2], d[0] * a[1] - d[1] * a[0]];
            let ul = (u[0] * u[0] + u[1] * u[1] + u[2] * u[2]).sqrt();
            for x in u.iter_mut() {
                *x /= ul;
            }
            let w = [d[1] * u[2] - d[2] * u[1], d[2] * u[0] - d[0] * u[2], d[0] * u[1] - d[1] * u[0]];
            for i in 0..3 {
                d[i] = ct * d[i] + st * (cp * u[i] + sp * w[i]);
            }
        }
    }
    let dom = 2.0 * std::f64::consts::PI * (1.0 - cc);
    let mut out = [0.0; 4];
    for k in 0..4 {
        out[k] = std::f64::consts::PI * counts[k] / (PHOTONS as f64 * dom);
    }
    out
}

/// The marcher's lighting model for the same slab and views (no ambient,
/// black ground, direct beam excluded). `exact` replaces the 6-sample light
/// march with the exact sun optical depth.
/// Directions inside the cone around v (centre + two rings), equal-area weights.
fn cone_dirs(v: [f64; 3]) -> Vec<[f64; 3]> {
    let a = if v[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
    let mut u = [v[1] * a[2] - v[2] * a[1], v[2] * a[0] - v[0] * a[2], v[0] * a[1] - v[1] * a[0]];
    let ul = (u[0] * u[0] + u[1] * u[1] + u[2] * u[2]).sqrt();
    for x in u.iter_mut() {
        *x /= ul;
    }
    let w = [v[1] * u[2] - v[2] * u[1], v[2] * u[0] - v[0] * u[2], v[0] * u[1] - v[1] * u[0]];
    let mut out = vec![v];
    // ring radii at area fractions 1/3 and 2/3 of the cap: 6 + 12 points plus centre (approx. equal area)
    for (ring, np) in [(0.45f64, 6), (0.85f64, 12)] {
        let th = (CONE_DEG * ring).to_radians();
        for k in 0..np {
            let ph = 2.0 * std::f64::consts::PI * (k as f64 + 0.5 * (np == 12) as i32 as f64) / np as f64;
            let (st, ct) = (th.sin(), th.cos());
            out.push([0, 1, 2].map(|i| ct * v[i] + st * (ph.cos() * u[i] + ph.sin() * w[i])));
        }
    }
    out
}

fn model_n(tau: f64, sza: f64, abc: [f64; 3], exact: bool, n_oct: usize, steps: usize) -> [f64; 4] {
    let th = sza.to_radians();
    let mu0 = th.cos();
    let sun = [th.sin(), 0.0, th.cos()];
    let thick = tau / SIGMA;
    let mut out = [0.0; 4];
    for (k, ev) in views().iter().enumerate() {
      let dirs = cone_dirs(*ev);
      for e in dirs.iter() {
        let d = [-e[0], -e[1], -e[2]]; // camera ray
        let cos_s = d[0] * sun[0] + d[1] * sun[1] + d[2] * sun[2];
        let path = thick / d[2].abs();
        let n = steps;
        let ds = path / n as f64;
        let mut l = 0.0;
        let mut tv = 1.0;
        for i in 0..n {
            let s = (i as f64 + 0.5) * ds;
            // depth below the slab top of this sample
            let depth = if d[2] < 0.0 { s * -d[2] } else { thick - s * d[2] };
            let tau_sun = if exact {
                SIGMA * depth / mu0
            } else {
                let mut t = 0.0;
                let (mut dist, mut step) = (0.0, 30.0);
                for _ in 0..6 {
                    if (dist + 0.5 * step) * mu0 < depth {
                        t += SIGMA * step;
                    }
                    dist += step;
                    step *= 2.0;
                }
                t
            };
            let (mut a, mut b, mut c, mut ms) = (1.0, 1.0, 1.0, 0.0);
            for _ in 0..n_oct {
                ms += a * hg(cos_s, G * c) * (-b * tau_sun).exp();
                a *= abc[0];
                b *= abc[1];
                c *= abc[2];
            }
            let tr = (-SIGMA * ds).exp();
            l += tv * ms * (1.0 - tr);
            tv *= tr;
        }
        out[k] += std::f64::consts::PI * l / mu0 / dirs.len() as f64;
      }
    }
    out
}

pub fn run(out: &Path) {
    let t0 = std::time::Instant::now();
    let mut refs = vec![[0.0; 4]; TAUS.len() * SZA.len()];
    std::thread::scope(|s| {
        let hs: Vec<_> = (0..refs.len())
            .map(|i| {
                let (tau, sza) = (TAUS[i / 2], SZA[i % 2]);
                s.spawn(move || mc(tau, sza, 0x51AB_0000 + i as u64))
            })
            .collect();
        for (i, h) in hs.into_iter().enumerate() {
            refs[i] = h.join().unwrap();
        }
    });
    eprintln!("slab Monte Carlo: {:.1} s", t0.elapsed().as_secs_f64());
    let err_n = |abc: [f64; 3], exact: bool, n: usize, steps: usize| -> Vec<[f64; 4]> {
        (0..refs.len())
            .map(|i| {
                let m = model_n(TAUS[i / 2], SZA[i % 2], abc, exact, n, steps);
                let mut e = [0.0; 4];
                for k in 0..4 {
                    e[k] = m[k] / refs[i][k] - 1.0;
                }
                e
            })
            .collect()
    };
    let cost = |e: &[[f64; 4]]| e.iter().flat_map(|x| x.iter()).map(|r| (1.0 + r).max(1e-6).ln().powi(2)).sum::<f64>();
    let grid: Vec<f64> = (1..=19).map(|i| i as f64 * 0.05).collect();
    let fit = |n: usize, constrained: bool| -> [f64; 3] {
        let results: Vec<(f64, [f64; 3])> = std::thread::scope(|s| {
            let hs: Vec<_> = grid
                .iter()
                .map(|&a| {
                    let grid = &grid;
                    let err_n = &err_n;
                    let cost = &cost;
                    s.spawn(move || {
                        let mut best = (f64::MAX, [0.5, 0.5, 0.5]);
                        for &b in grid.iter().filter(|&&b| !constrained || b >= a) {
                            for &c in grid {
                                let k = cost(&err_n([a, b, c], false, n, 60));
                                if k < best.0 {
                                    best = (k, [a, b, c]);
                                }
                            }
                        }
                        best
                    })
                })
                .collect();
            hs.into_iter().map(|h| h.join().unwrap()).collect()
        });
        results.into_iter().fold((f64::MAX, [0.5; 3]), |a, b| if b.0 < a.0 { b } else { a }).1
    };
    let t1 = std::time::Instant::now();
    let f3c = fit(3, true);
    let f3u = fit(3, false);
    let f8u = fit(8, false);
    eprintln!("fits: {:.1} s", t1.elapsed().as_secs_f64());
    let default = [0.5, 0.5, 0.5];
    let configs = [
        ("default_lightmarch_N3", default, false, 3usize),
        ("default_exact_sun_N3", default, true, 3),
        ("fitted_a_le_b_N3", f3c, false, 3),
        ("fitted_unconstrained_N3", f3u, false, 3),
        ("fitted_unconstrained_N8", f8u, false, 8),
    ];
    let mut res = serde_json::Map::new();
    let mut txt = std::fs::File::create(out.join("slab.txt")).unwrap();
    writeln!(txt, "views: R0 = reflected nadir, R60 = reflected 60 deg, T0 / T60 = transmitted (diffuse only); BRF units").unwrap();
    for (i, r) in refs.iter().enumerate() {
        writeln!(txt, "MC tau {:4} sza {:2}: R0 {:.4} R60 {:.4} T0 {:.4} T60 {:.4}", TAUS[i / 2], SZA[i % 2], r[0], r[1], r[2], r[3]).unwrap();
    }
    for (name, abc, exact, n) in configs {
        let e = err_n(abc, exact, n, 400);
        let all: Vec<f64> = e.iter().flat_map(|x| x.iter().map(|v| v.abs())).collect();
        let mean = all.iter().sum::<f64>() / all.len() as f64;
        let max = all.iter().cloned().fold(0.0, f64::max);
        let within10 = all.iter().filter(|&&v| v <= 0.10).count();
        writeln!(txt, "\n{name} (a,b,c) = {abc:?}: mean |rel err| {:.1}%, max {:.1}%, cases within 10%: {within10}/{}", mean * 100.0, max * 100.0, all.len()).unwrap();
        for (i, x) in e.iter().enumerate() {
            writeln!(
                txt,
                "  tau {:4} sza {:2}: R0 {:+6.1}% R60 {:+6.1}% T0 {:+6.1}% T60 {:+6.1}%",
                TAUS[i / 2],
                SZA[i % 2],
                x[0] * 100.0,
                x[1] * 100.0,
                x[2] * 100.0,
                x[3] * 100.0
            )
            .unwrap();
        }
        res.insert(
            name.into(),
            serde_json::json!({"abc": abc, "octaves": n, "exact_sun": exact, "mean_abs_rel_err": mean, "max_abs_rel_err": max, "within_10pct": within10, "cases": all.len(), "rel_err": e}),
        );
    }
    res.insert("mc_brf".into(), serde_json::json!(refs));
    res.insert("photons_per_case".into(), serde_json::json!(PHOTONS));
    std::fs::write(out.join("slab.json"), serde_json::to_string_pretty(&serde_json::Value::Object(res)).unwrap()).unwrap();
    print!("{}", std::fs::read_to_string(out.join("slab.txt")).unwrap());
}
