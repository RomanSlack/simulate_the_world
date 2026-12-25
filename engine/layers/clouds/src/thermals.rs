//! Cumulus as rising air (ADR 0169). Thermals sit at hashed places in planet-fixed cells of the
//! moving air. Each lives 18 to 43 minutes on the cloud clock: it rises, matures and dries out.
//!
//! ```text
//! m   = 8 + 4 km coverage octaves - quantile          moisture of the group (> 0 in a group)
//! D   = sum over plumes of r (1 - 0.36 q^2)^2          r: radius, q: distance over the plume's width,
//!                                                      which grows with height (entrainment)
//! s   = D (1 + 0.4 g) + base layer(m, z) - dry air(m, z) + lobes(x)
//! sigma = sigma_1 (z / 1 km)^(2/3), where s > 0 and z is above the condensation level
//! ```
//!
//! Plumes add before the threshold, so neighbours merge and a lone weak one evaporates. The
//! lobes bulge outward between sharp creases on young plumes and turn inside out (torn, over
//! 170 m instead of 22 m) on old ones. `cl_thermal_sigma` in clouds_common.slang is the same.

use stw_procgen_core::pcg4d;

use crate::density::{CU_LWC1_KG_M3, RHO_WATER, smoothstep};
use crate::noise::{CU_BILLOW_LAMBDA_M, CloudNoise, interp, octave_weight};

/// One population of plumes.
pub struct Size {
    pub cell_m: f64,
    pub radius_m: [f64; 2],
    pub seed: u32,
}

/// A plume reaches 1.9 radii (at the wide top) and must stay within 0.75 cells of its centre.
pub const SIZES: [Size; 2] = [
    Size { cell_m: 1900.0, radius_m: [330.0, 750.0], seed: 11 },
    Size { cell_m: 820.0, radius_m: [120.0, 323.0], seed: 12 },
];
/// Shape numbers under test (STW_TH=a,b,...): size exponent, group tallness, plume gain, base layer
/// (m), its extra depth (m), threshold in a group (m), lobe bias, crease depth.
pub fn tune() -> &'static [f64; 8] {
    static T: std::sync::OnceLock<[f64; 8]> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        let mut t = [1.0, 1.3, 1.6, 280.0, 1500.0, 80.0, 0.95, 0.9];
        for (a, b) in t.iter_mut().zip(std::env::var("STW_TH").unwrap_or_default().split(',')) {
            *a = b.parse().unwrap_or(*a);
        }
        t
    })
}
/// Groups cover 1 - (1 - cover)^GROUP of the sky; the plumes fill the snapshot's cover inside them.
pub const GROUP: f64 = 2.4;

/// Sample position in the moving air: column point, air point, height above the layer base (m).
pub struct Point {
    pub column: [f64; 3],
    pub air: [f64; 3],
    pub z: f64,
}

/// Column position in cells of size `k` (the rotation of coverage octave k, from the layer seed).
pub fn cells(noise: &CloudNoise, k: usize, size: &Size, x: [f64; 3]) -> [f64; 3] {
    let r = &noise.cover[0][k].rot;
    std::array::from_fn(|i| (r[i][0] * x[0] + r[i][1] * x[1] + r[i][2] * x[2]) / size.cell_m)
}

/// Strength (m), strength of ageing plumes (m) and strength x top height (m^2) at a point.
fn plumes(noise: &CloudNoise, k: usize, l: usize, p: &Point, t: f64, moist: f64) -> [f64; 3] {
    let size = &SIZES[k];
    let y = cells(noise, k, size, p.column);
    let lo = y.map(|v| (v - 0.5).floor());
    let growth = (size.radius_m[1] / size.radius_m[0]).log2();
    let mut acc = [0.0; 3];
    for i in 0..8i64 {
        let q = [i & 1, (i >> 1) & 1, i >> 2];
        let c: [u32; 3] = std::array::from_fn(|a| (lo[a] as i64 + q[a]) as u32);
        let h = pcg4d([c[0], c[1], c[2], size.seed + 16 * l as u32]);
        let u = h.map(|x| f64::from(x & 0xffff) / 65536.0);
        let v = h.map(|x| f64::from(x >> 16) / 65536.0);
        let age = (t / (1100.0 + 1500.0 * u[3]) + v[3]).rem_euclid(1.0);
        let r = size.radius_m[0] * (growth * v[0].powf(tune()[0])).exp2() * smoothstep(0.0, 0.3, age) * (1.0 - smoothstep(0.72, 1.0, age));
        if r < 20.0 {
            continue;
        }
        let d2: f64 = (0..3).map(|a| ((y[a] - lo[a] - q[a] as f64 - 0.25 - 0.5 * u[a]) * size.cell_m).powi(2)).sum();
        let top = (120.0 + r * (0.7 + 1.5 * v[1] * v[1]) * moist) * (0.55 + 0.45 * smoothstep(0.0, 0.45, age));
        let wide = r * (0.92 + 0.22 * (p.z / top).clamp(0.0, 1.0));
        let up = (p.z - (top - 0.8 * r)).max(0.0) / (0.8 * r);
        let g = r * (1.0 - 0.36 * (d2 / (wide * wide) + up * up)).max(0.0).powi(2);
        acc[0] += g;
        acc[1] += g * smoothstep(0.55, 0.95, age);
        acc[2] += g * top;
    }
    acc
}

/// Extinction (1/m) of liquid cumulus at `p`, for snapshot cover `fc`, threshold offset `off`,
/// cloud time `t` (s), footprint `fp` (m) and droplet radius `r_liq` (m).
#[allow(clippy::too_many_arguments)]
pub fn thermal_sigma(l: usize, p: &Point, fc: f64, off: [f64; 2], t: f64, fp: f64, r_liq: f64, noise: &CloudNoise) -> f64 {
    let z = p.z;
    if z <= 0.0 || fc <= 0.0 {
        return 0.0;
    }
    let area = 1.0 - (1.0 - fc.min(0.999)).powf(GROUP);
    let octave = |k: usize| {
        let o = &noise.cover[l][k];
        o.amp * noise.sample(o.channel, o.apply(p.column))
    };
    let m = octave(0) + octave(1) - (interp(&noise.inv_cdf_group, 1.0 - area) + off[1]);
    if m < -0.25 {
        return 0.0;
    }
    let moist = 1.0 + tune()[1] * smoothstep(0.1, 0.8, m);
    let (big, small) = (plumes(noise, 0, l, p, t, moist), plumes(noise, 1, l, p, t, moist));
    let acc: [f64; 3] = std::array::from_fn(|i| big[i] + small[i]);
    let old = acc[1] / (acc[0] + 60.0);
    let g = smoothstep(-0.12, 0.3, m);
    let mut s = acc[0] * tune()[2] * (0.7 + 0.3 * g) + tune()[3] * g * (1.0 - smoothstep(0.0, 700.0 + tune()[4] * smoothstep(0.1, 1.0, m), z))
        - (620.0 + (tune()[5] - 620.0) * g - 260.0 * smoothstep(0.25, 1.1, m) + 0.07 * z);
    if s <= -60.0 {
        return 0.0;
    }
    let mut warp = [0.0; 3];
    let mut n = 0.0;
    for (j, &lam) in CU_BILLOW_LAMBDA_M.iter().enumerate().take(7).skip(1) {
        let w = octave_weight(lam, fp);
        if w <= 0.0 {
            continue;
        }
        let y = noise.billow_octave(l, j).apply(std::array::from_fn(|a| p.air[a] + warp[a]));
        let c = noise.sample(0, y).abs() / 0.3;
        let amp = lam * if j == 1 { 0.17 } else if j < 4 { 0.25 } else { 0.22 };
        let (young, torn) = (c.min(2.2) - tune()[6], 0.9 * (0.35 - c));
        n += w * amp * (young + (torn - young) * if j > 1 { old } else { 0.0 });
        for (a, x) in warp.iter_mut().enumerate() {
            *x += 0.28 * lam * w * noise.sample(a + 1, y);
        }
    }
    n *= 0.45 + 0.55 * smoothstep(0.0, 350.0, z);
    // Creases cut the skin, never through a body: no loose crumbs.
    s += if n > 0.0 { n * smoothstep(-60.0, 200.0, s) } else { n.max(-tune()[7] * s.max(0.0) - 150.0) };
    if s <= 0.0 {
        return 0.0;
    }
    let lcl = 40.0 + 50.0 * m.clamp(-0.5, 1.0);
    let edge = smoothstep(0.0, (22.0 + 148.0 * old * old).max(1.5 * fp), s)
        * smoothstep(lcl - 25.0, lcl + 45.0, z - 0.35 * (120.0 - s).max(0.0));
    1.5 * CU_LWC1_KG_M3 / (RHO_WATER * r_liq) * (z.max(20.0) / 1000.0).powf(2.0 / 3.0) * edge
}
