//! Hard rule 4 where the plants hand over to the far tint (34 to 58 m): the stand `place` puts on
//! a patch of ground, its coarsest meshes drawn into a depth buffer, against `drift_fs` of
//! `flowers.slang` on the same ground. The far side and the plants' shade are ports of the
//! shader; `the_port_is_the_shader` fails when a line they copy has changed.

use glam::{DVec2, Vec2, Vec3};
use stw_flowers::mesh::{LODS, Mesh, VARIANTS, build, projected};
use stw_flowers::place::{CELL, EDGE, WINDOW, WINDOW_LAYERS, WINDOW_SHIFT, Window, place, salt, threshold, unit_to_local};
use stw_flowers::species::{Form, Habitat, LEAF, SPECIES, STEM, bloom, elevation, smoothstep};
use stw_procgen_core::pcg4d;
use stw_terrain::Terrain;

const SRC: &str = include_str!("../shaders/flowers.slang");
/// Pixels per radian at 1080 lines and 50 degrees.
const PPR: f32 = 1158.0;
const GRASS_SIDE: f32 = 0.35;
const GRASS_TIP: f32 = 0.55;
const HERB_AREA: f32 = 0.30;

fn noise(u: f32, i: u32, j: u32, shift: u32, salt: u32) -> f32 {
    let _ = u;
    let (ci, cj, s, m) = (i >> shift, j >> shift, (1u32 << shift) as f32, (1u32 << shift) - 1);
    let (x, y) = ((i & m) as f32 / s, (j & m) as f32 / s);
    let c = |a: u32, b: u32| (pcg4d([ci.wrapping_add(a), cj.wrapping_add(b), salt, shift])[0] & 255) as f32;
    let (a, b) = (c(0, 0) + (c(1, 0) - c(0, 0)) * x, c(0, 1) + (c(1, 1) - c(0, 1)) * x);
    a + (b - a) * y
}

/// Projected flower and green area per plant at 10, 35 and 80 degrees, as `pass.rs` makes them.
fn table() -> Vec<[[f32; 2]; 3]> {
    (0..SPECIES.len())
        .map(|k| {
            [10f32, 35., 80.].map(|el| {
                (0..VARIANTS).fold([0.0; 2], |a, v| {
                    let p = projected(&build(k, v, LODS - 1), el.to_radians());
                    [a[0] + p[0] / VARIANTS as f32, a[1] + p[1] / VARIANTS as f32]
                })
            })
        })
        .collect()
}

/// Petal and green cover and their direct and sky colour.
#[derive(Clone, Copy, Debug, Default)]
struct Look {
    petal: f32,
    green: f32,
    direct: [Vec3; 2],
    sky: [Vec3; 2],
}

impl Look {
    fn add(&mut self, o: &Look, w: f32) {
        self.petal += o.petal * w;
        self.green += o.green * w;
        for k in 0..2 {
            self.direct[k] += o.direct[k] * w;
            self.sky[k] += o.sky[k] * w;
        }
    }
    /// Mean shade of part k (0 petals, 1 green) under a high clear sun.
    fn colour(&self, k: usize) -> Vec3 {
        let c = [self.petal, self.green][k].max(1e-6);
        (self.direct[k] + 0.2 * self.sky[k]) / c
    }
}

/// `drift_fs` at one ground point of level ground seen from `el`, `d` metres away.
fn far(tab: &[[[f32; 2]; 3]], share: &[f32], (i, j): (u32, u32), units_per_m: f32, el: f32, d: f32, sun: Vec3, grass: bool) -> Look {
    let sin_e = el.sin().max(0.03);
    let foot = (d / PPR * units_per_m).max(1.0) * (1.0 / sin_e.sqrt()).min(3.0);
    const DRIFT: [(u32, f32); 3] = [(15, 0.375), (13, 0.375), (11, 0.25)];
    let keep = DRIFT.map(|(s, _)| (((1u32 << s) as f32 / foot - 1.0) / 2.0).clamp(0.0, 1.0));
    let sd = 49.3 * (0..3).map(|k| DRIFT[k].1.powi(2) * (1.0 - keep[k] * keep[k])).sum::<f32>().sqrt();
    let near = |size: f32| ((size / foot - 1.0) / 2.0).clamp(0.0, 1.0);
    let (kc, kp) = (near(512.0), near(192.0));
    let clump = 1.0 + (0.25 + 1.5 * noise(0., i, j, 9, 0x636c) / 255.0 - 1.0) * kc;
    let (mut tf, mut tg, mut cf, mut cg) = (0.0f32, 0.0f32, Vec3::ZERO, Vec3::ZERO);
    for (k, s) in SPECIES.iter().enumerate().filter(|(k, _)| share[*k] > 0.004) {
        let x: f32 = (0..3).map(|o| DRIFT[o].1 * (127.5 + (if keep[o] > 0.0 { noise(0., i, j, DRIFT[o].0, salt(k)) } else { 127.5 } - 127.5) * keep[o])).sum();
        let (hw, t) = ((EDGE * EDGE + sd * sd * 4.5).sqrt(), threshold(s.drift_share));
        let q = noise(0., i, j, 7, salt(k) + 1) / 255.0;
        let lam = s.density * smoothstep(t - hw, t + hw, x) * share[k] * clump * (1.0 + (5.55 * q * q * q - 1.0) * kp);
        let e = el.sin();
        let at = |c: usize| {
            let v = tab[k].map(|a| a[c]);
            if e < 0.574 { v[0] + (v[1] - v[0]) * ((e - 0.174) / 0.4).clamp(0.0, 1.0) } else { v[1] + (v[2] - v[1]) * ((e - 0.574) / 0.411).clamp(0.0, 1.0) }
        };
        let seen = |h: f32| if grass { (-GRASS_SIDE * (1.0 - s.stem_m * h / GRASS_TIP).clamp(0.0, 1.0) * (1.0 - sin_e * sin_e).max(0.0).sqrt() / sin_e).exp() } else { 1.0 };
        let (a, g) = (at(0) * seen(1.0), at(1) * seen(0.6));
        let rgb = |c: usize| Vec3::from_slice(&s.rgbt[c]);
        let pet = match s.form {
            Form::Composite => rgb(1) * Vec3::new(0.90, 0.82, 0.8),
            Form::Lupine => rgb(1).lerp(rgb(4), 0.12),
            Form::Penstemon | Form::Columbine => 0.5 * (rgb(1) + rgb(4)),
            _ => rgb(1),
        };
        tf += lam * a;
        tg += lam * g;
        cf += lam * a * pet;
        cg += lam * g * rgb(0);
    }
    let all = tf + tg + if grass { HERB_AREA } else { 0.0 };
    let hit = 1.0 - (-all / sin_e).exp();
    let (vf, vg) = (hit * tf / all.max(1e-9), hit * tg / all.max(1e-9));
    let (cf, cg) = (cf / tf.max(1e-7), cg * Vec3::new(1.16, 1.09, 1.02) / tg.max(1e-7));
    let v = Vec3::new(0.0, -el.cos(), el.sin());
    let (mu, back) = (sun.z.max(0.0), 0.5 - 0.5 * v.dot(sun));
    let (sf, sg) = ((0.30 + 0.38 * mu) * (1.0 - 0.28 * back), (0.14 + 0.34 * mu) * (1.0 - 0.15 * back));
    Look { petal: vf, green: vg, direct: [vf * cf * sf, vg * cg * sg], sky: [vf * cf * 0.95, vg * cg * 0.62] }
}

#[test]
fn the_port_is_the_shader() {
    for line in [
        "static const float HERB_AREA = 0.30;",
        "static const float GRASS_SIDE = 0.35;",
        "static const float GRASS_TIP = 0.55;",
        "static const float FLOWER_TOP = 1.0;",
        "static const float DRIFT_AMP[3] = { 0.375, 0.375, 0.25 };",
        "float hw = sqrt(S.drift.z * S.drift.z + sd * sd * 4.5);",
        "float lam = S.drift.x * m * b * clump;",
        "lam *= lerp(1.0, 5.55 * q * q * q, kp);",
        "float hit = 1.0 - exp(-all_t / sin_e);",
        "float sunf = (0.30 + 0.38 * mu) * lerp(1.0, 0.72, back);",
        "float sung = (0.14 + 0.34 * mu) * lerp(1.0, 0.85, back);",
        "(vf * cf * 0.95 + vg * cg * 0.62) / cover",
        "cg *= float3(1.16, 1.09, 1.02)",
        "if (form == COMPOSITE) pet *= float3(0.90, 0.82, 0.8);",
        "if (form == LUPINE) pet = lerp(pet, S.rgbt[4].rgb, 0.12);",
        "float3 direct = (max(ndl, 0.0) * R + max(-ndl, 0.0) * Tc + 0.12 * Tc) * in_sun;",
        "float3 sky = open * (R * (0.6 + 0.4 * nu) + Tc * (0.45 - 0.35 * nu));",
    ] {
        assert!(SRC.contains(line), "flowers.slang no longer says `{line}`: bring this port up to date");
    }
}

/// `plant_fs` without what no pixel resolves at 34 m: ribs and veins at their mean.
#[allow(clippy::too_many_arguments)]
fn shade(k: usize, slot: usize, uv: Vec2, r0: f32, hp: f32, n: Vec3, open: f32, z: f32, v: Vec3, l: Vec3, green_top: f32) -> (Vec3, Vec3) {
    let s = &SPECIES[k];
    let rgb = |c: usize| Vec3::from_slice(&s.rgbt[c]);
    let (mut r, mut t, a, au, y) = (rgb(slot), s.rgbt[slot][3], rgb(4), uv.x.abs(), uv.y);
    let ss = smoothstep;
    if slot == LEAF as usize {
        let mid = 1.0 - ss(0.03, 1.09, au);
        r *= 1.02;
        r = r.lerp(r * 1.45 + 0.02, 0.7 * mid + 0.28 * 0.12 * (1.0 - mid));
        r = r.lerp(Vec3::new(0.26, 0.20, 0.075), ss(0.80, 1.05, y) * f32::from(r0 >= 0.62) * 0.8);
        r *= Vec3::new(0.78, 0.88, 1.04).lerp(Vec3::new(1.24, 1.12, 0.86), hp) * (0.78 + 0.44 * r0);
        t *= 1.0 - 0.5 * mid;
    } else if slot == STEM as usize {
        r *= Vec3::new(1.35, 0.85, 0.85).lerp(Vec3::ONE, ss(0.0, 0.5, y + hp * 0.4));
    } else {
        r = r.powf(0.86 + 0.30 * hp) * (0.86 + 0.28 * r0);
        match (s.form, slot) {
            (Form::Composite, 1) => r *= Vec3::new(0.86, 0.58, 0.5).lerp(Vec3::ONE, ss(0.0, 0.45, y)) * 0.98 * (1.0 - 0.16 * 0.16),
            (Form::Composite, 2) => r = r * 0.805 * Vec3::new(0.55, 0.62, 1.2).lerp(Vec3::new(1.15, 1.0, 0.9), (1.0 - ss(0.35, 0.85, (y - 0.25).abs() + 0.2) + 0.35).min(1.0)),
            (Form::Lupine, _) => {
                r = if slot == 4 { r.lerp(rgb(1), ss(0.15, 0.75, au.max((y - 0.45).abs() * 1.7))) } else { r * (1.25 - 0.53 * y) };
                r = r.lerp(r * Vec3::new(1.35, 0.95, 0.90), hp * 0.6);
            }
            (Form::Paintbrush, 1) => r = Vec3::new(0.10, 0.13, 0.035).lerp(r, ss(0.10, 0.50, y)).lerp(a, 0.55 * hp),
            (Form::Penstemon, _) => {
                r *= Vec3::ONE.lerp(Vec3::new(1.5, 1.0, 0.9), hp * 0.5);
                if slot == 1 {
                    r *= 1.0 - 0.45 * 0.14 * (1.0 - y);
                }
            }
            (Form::Sego, 1) => {
                let arc = y + 0.10 * au * au;
                r = (rgb(2) * 1.05).lerp(r * 0.975, ss(0.27, 0.36, arc));
                r = r.lerp(a, 0.92 * ss(0.24, 0.28, arc) * (1.0 - ss(0.33, 0.375, arc)) * (1.0 - ss(0.62, 0.86, au)));
            }
            (Form::Columbine, 4) => r = r.lerp(rgb(1) * Vec3::new(0.86, 0.88, 1.0), 0.35 * (1.0 - ss(0.1, 0.6, y)) + 0.30 * hp) * 0.98,
            (Form::Geranium, 1) => r = r.lerp(Vec3::new(0.72, 0.62, 0.68), (1.0 - ss(0.02, 0.30, y)) * 0.7).lerp(a, 0.75 * 0.11 * (1.0 - 0.6 * y)) * 0.99,
            (Form::Mallow, 1) => r = Vec3::new(0.52, 0.46, 0.09).lerp(r, ss(0.04, 0.26, y)).lerp(a, 0.22 * 0.12) * 0.99,
            _ => {}
        }
    }
    let n = if n.dot(v) < 0.0 { -n } else { n };
    let (ndl, m) = (n.dot(l), r.max_element().max(1e-3));
    let tc = if slot == LEAF as usize { t * r * Vec3::new(1.25, 1.25, 0.12) } else { t * r * (r / m).lerp(Vec3::ONE, 0.35) };
    let lai = s.density * green_top * (1.0 - (z / s.stem_m).clamp(0.0, 1.0)) + 0.4 * (1.0 - (z / 0.45).clamp(0.0, 1.0));
    let in_sun = (0.35 + 0.65 * ss(0.25, 0.85, open)) * (-0.80 * lai / l.z.max(0.25)).exp();
    let open = open * (-lai).exp();
    let direct = (ndl.max(0.0) * r + (-ndl).max(0.0) * tc + 0.12 * tc) * in_sun
        + Vec3::splat(0.028 * n.dot((v + l).normalize()).clamp(0.0, 1.0).powi(18) * f32::from(ndl >= 0.0) * in_sun);
    (direct, open * (r * (0.6 + 0.4 * n.z) + tc * (0.45 - 0.35 * n.z)))
}

struct Site {
    name: &'static str,
    habitat: Habitat,
    doy: f32,
    elev: f32,
}
const SITES: [Site; 3] = [
    Site { name: "Albion meadow, 20 July, 2,750 m", habitat: Habitat::Meadow, doy: 201., elev: 2750. },
    Site { name: "bench steppe, 15 May, 1,500 m", habitat: Habitat::Steppe, doy: 136., elev: 1500. },
    Site { name: "aspen, 1 July, 2,400 m", habitat: Habitat::Aspen, doy: 182., elev: 2400. },
];
fn share(s: &Site) -> Vec<f32> {
    SPECIES.iter().map(|p| (255.0 * p.habitat[s.habitat as usize] * elevation(p, s.elev) * bloom(p, s.doy, s.elev)).round().min(255.0) / 255.0).collect()
}

const AT: [(f64, f64); 4] = [(40.58, -111.615), (40.62, -111.70), (40.701, -111.79), (40.55, -111.65)];
fn anchor((lat, lon): (f64, f64)) -> (u8, u64, u64) {
    let (k, _) = stw_planet_shape::cube::normal_to_key(stw_planet_shape::normal_from_geodetic(lat.to_radians(), lon.to_radians()), 32);
    (k.face, k.i as u64 / 4096 * 4096 + 2048, k.j as u64 / 4096 * 4096 + 2048)
}
fn window((face, i, j): (u8, u64, u64), share: &[f32]) -> Window {
    let c = |x: u64| (x as i64 >> WINDOW_SHIFT) - i64::from(WINDOW) / 2;
    let b = |k: usize| share.get(k).map_or(0, |w| (w * 255.0).round() as u8);
    let texels = (0..WINDOW_LAYERS).flat_map(|l| std::iter::repeat_n([b(4 * l), b(4 * l + 1), b(4 * l + 2), b(4 * l + 3)], (WINDOW * WINDOW) as usize)).collect();
    Window { face, ci: c(i), cj: c(j), texels }
}

/// Plants per species, and the look of the drawn stand from each elevation, on level ground.
struct Stand {
    plants: Vec<stw_flowers::place::Plant>,
    units: glam::DMat2,
    units_per_m: f32,
    at: (u8, u64, u64),
}
fn stand(t: &Terrain, at: (u8, u64, u64), share: &[f32], radius: f64) -> Stand {
    let (off, plants) = place(t, &window(at, share), None, at, radius);
    let m = unit_to_local(&off);
    Stand { plants, units: m.inverse(), units_per_m: (1.0 / m.determinant().abs().sqrt()) as f32, at }
}

const DISC: f32 = 15.0;
fn near(st: &Stand, meshes: &[Mesh], tab: &[[[f32; 2]; 3]], el: f32, sun: Vec3, grass: bool) -> Look {
    const PX: f32 = 0.012;
    let (ce, se) = (el.cos(), el.sin());
    let v = Vec3::new(0.0, -ce, se);
    let (w, h) = ((2.0 * DISC / PX) as usize, (2.0 * DISC * se / PX) as usize);
    let mut z = vec![(0.0f32, [0u32; 2]); w * h]; // depth toward the eye, plant + 1, triangle
    let mut verts: Vec<Vec<Vec3>> = Vec::with_capacity(st.plants.len());
    for (pi, p) in st.plants.iter().enumerate() {
        let m = &meshes[p.info[0] as usize * VARIANTS + p.info[1] as usize];
        let (sy, cy) = p.pose[0].sin_cos();
        let lean = Vec2::new(p.pose[1], p.pose[2]);
        let vs: Vec<Vec3> = m
            .vtx
            .iter()
            .map(|q| {
                let q = Vec3::from(q.pos) * p.pos[3];
                let mut q = Vec3::new(cy * q.x - sy * q.y, sy * q.x + cy * q.y, q.z);
                let up = q.z.max(0.0);
                let k = up * up / (0.45 * p.pos[3] + up).max(1e-6);
                q.x += lean.x * k;
                q.y += lean.y * k;
                q.z -= 0.5 * lean.length_squared() * k;
                q + Vec3::new(p.pos[0], p.pos[1], -0.012)
            })
            .collect();
        for (ti, t) in m.idx.chunks_exact(3).enumerate() {
            let s = [t[0], t[1], t[2]].map(|i| {
                let q = vs[i as usize];
                Vec3::new((q.x + DISC) / PX, ((q.y + DISC) * se + q.z * ce) / PX, q.dot(v))
            });
            let (a, b, c) = (s[0], s[1], s[2]);
            let area = (b.x - a.x) * (c.y - a.y) - (c.x - a.x) * (b.y - a.y);
            if area.abs() < 1e-9 {
                continue;
            }
            let (lo, hi) = (a.min(b).min(c), a.max(b).max(c));
            for y in lo.y.max(0.0).floor() as usize..(hi.y.max(0.0).ceil() as usize).min(h) {
                for x in lo.x.max(0.0).floor() as usize..(hi.x.max(0.0).ceil() as usize).min(w) {
                    let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                    let w0 = ((b.x - fx) * (c.y - fy) - (c.x - fx) * (b.y - fy)) / area;
                    let w1 = ((c.x - fx) * (a.y - fy) - (a.x - fx) * (c.y - fy)) / area;
                    let w2 = 1.0 - w0 - w1;
                    if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                        continue;
                    }
                    let d = w0 * a.z + w1 * b.z + w2 * c.z;
                    // the ground's own depth on this ray
                    let gy = fy * PX / se - DISC;
                    let o = &mut z[y * w + x];
                    if d > -gy * ce && (o.1[0] == 0 || d > o.0) {
                        *o = (d, [pi as u32 + 1, ti as u32]);
                    }
                }
            }
        }
        verts.push(vs);
    }
    let (mut out, mut n) = (Look::default(), 0.0f32);
    for y in 0..h {
        for x in 0..w {
            let gnd = Vec2::new((x as f32 + 0.5) * PX - DISC, (y as f32 + 0.5) * PX / se - DISC);
            if gnd.length() > DISC {
                continue;
            }
            n += 1.0;
            let (d, [p, t]) = z[y * w + x];
            if p == 0 {
                continue;
            }
            let pl = &st.plants[p as usize - 1];
            let (k, vs) = (pl.info[0] as usize, &verts[p as usize - 1]);
            let m = &meshes[k * VARIANTS + pl.info[1] as usize];
            let tri = &m.idx[3 * t as usize..][..3];
            let pos = Vec3::new(gnd.x, 0.0, 0.0) + {
                // point on the ray at depth d: up the image by (y sin + z cos), toward the eye by d
                let up = (gnd.y + DISC) * se - DISC * se;
                Vec3::new(0.0, up * se - d * ce, up * ce + d * se)
            };
            let q = [0, 1, 2].map(|i| vs[tri[i] as usize]);
            let nn = (q[1] - q[0]).cross(q[2] - q[0]);
            let b0 = (q[1] - pos).cross(q[2] - pos).dot(nn) / nn.length_squared().max(1e-20);
            let b1 = (q[2] - pos).cross(q[0] - pos).dot(nn) / nn.length_squared().max(1e-20);
            let bw = [b0, b1, 1.0 - b0 - b1];
            let vx = [0, 1, 2].map(|i| &m.vtx[tri[i] as usize]);
            let mix = |f: &dyn Fn(usize) -> f32| (0..3).map(|i| bw[i] * f(i)).sum::<f32>();
            let nr = Vec3::new(mix(&|i| f32::from(vx[i].nrm[0])), mix(&|i| f32::from(vx[i].nrm[1])), mix(&|i| f32::from(vx[i].nrm[2]))).normalize_or(Vec3::Z);
            let (sy, cy) = pl.pose[0].sin_cos();
            let nr = Vec3::new(cy * nr.x - sy * nr.y, sy * nr.x + cy * nr.y, nr.z);
            let uv = Vec2::new(mix(&|i| vx[i].uv[0]), mix(&|i| vx[i].uv[1]));
            let open = mix(&|i| f32::from(vx[i].nrm[3]) / 127.0);
            let slot = (vx[0].mat & 255) as usize;
            let r0 = ((vx[0].mat >> 8) & 255) as f32 / 255.0;
            let hp = (pl.info[2].wrapping_mul(747_796_405) >> 8) as f32 / 16_777_216.0;
            let through = if grass { (-GRASS_SIDE * (1.0 - pos.z / GRASS_TIP).clamp(0.0, 1.0) * ce / se).exp() } else { 1.0 };
            let (dir, sky) = shade(k, slot, uv, r0, hp, nr, open, pos.z.max(0.0), v, sun, tab[k][2][1]);
            let part = usize::from(slot == LEAF as usize || slot == STEM as usize);
            *[&mut out.petal, &mut out.green][part] += through;
            out.direct[part] += dir * through;
            out.sky[part] += sky * through;
        }
    }
    let mut o = Look::default();
    o.add(&out, 1.0 / n);
    o
}

fn far_mean(st: &Stand, tab: &[[[f32; 2]; 3]], share: &[f32], el: f32, d: f32, sun: Vec3, grass: bool) -> Look {
    let (mut o, n) = (Look::default(), 40_000u32);
    for q in 0..n {
        let r = DISC * ((q as f32 + 0.5) / n as f32).sqrt();
        let a = q as f32 * 2.399_963;
        let u = st.units * DVec2::new(f64::from(r * a.cos()), f64::from(r * a.sin()));
        let ij = ((st.at.1 as i64 + u.x.round() as i64) as u32, (st.at.2 as i64 + u.y.round() as i64) as u32);
        o.add(&far(tab, share, ij, st.units_per_m, el, d, sun, grass), 1.0 / n as f32);
    }
    o
}

fn pc(a: Vec3, b: Vec3) -> String {
    let r = (a / b.max(Vec3::splat(1e-6)) - 1.0) * 100.0;
    format!("{:+.0}/{:+.0}/{:+.0} %", r.x, r.y, r.z)
}

/// Prints both sides of the hand-over for every site and view; the numbers go to the lanes.
#[test]
#[ignore = "report, run with --ignored --nocapture"]
fn report() {
    let Ok(t) = Terrain::open_default() else { panic!("no terrain pages") };
    let tab = table();
    let sun = Vec3::new(0.35, -0.45, 0.82).normalize();
    let meshes: Vec<Mesh> = (0..SPECIES.len()).flat_map(|k| (0..VARIANTS).map(move |v| build(k, v, LODS - 1))).collect();
    for s in &SITES {
        let share = share(s);
        let stands: Vec<Stand> = AT.iter().map(|&a| stand(&t, anchor(a), &share, 26.0)).collect();
        println!("== {}", s.name);
        // plants per m^2 in the disc: placed, and what the far tint counts
        let mut row = vec![[0.0f32; 2]; SPECIES.len()];
        for st in &stands {
            for p in st.plants.iter().filter(|p| p.pos[0].hypot(p.pos[1]) < 25.0) {
                row[p.info[0] as usize][0] += p.pos[3] * p.pos[3] / 0.9921 / (std::f32::consts::PI * 625.0) / 4.0;
            }
            for q in 0..20_000u32 {
                let (r, a) = (25.0 * ((q as f32 + 0.5) / 20_000.0).sqrt(), q as f32 * 2.399_963);
                let u = st.units * DVec2::new(f64::from(r * a.cos()), f64::from(r * a.sin()));
                let (i, j) = ((st.at.1 as i64 + u.x.round() as i64) as u32, (st.at.2 as i64 + u.y.round() as i64) as u32);
                let clump = 0.25 + 1.5 * noise(0., i, j, 9, 0x636c) / 255.0;
                for (k, p) in SPECIES.iter().enumerate() {
                    row[k][1] += p.density * share[k] * clump * stw_flowers::place::drift(k, i, j, threshold(p.drift_share)) / 80_000.0;
                }
            }
        }
        for (k, r) in row.iter().enumerate().filter(|(_, r)| r[1] > 0.01) {
            println!("  {:6} plants/m2 near {:.3} far {:.3} ({:+.0} %)", SPECIES[k].code, r[0], r[1], (r[0] / r[1] - 1.0) * 100.0);
        }
        let sum = row.iter().fold([0.0; 2], |a, r| [a[0] + r[0], a[1] + r[1]]);
        println!("  all    plants/m2 near {:.3} far {:.3} ({:+.0} %), cell {:.4} m2", sum[0], sum[1], (sum[0] / sum[1] - 1.0) * 100.0, (CELL as f32 / stands[0].units_per_m).powi(2));
        for el in [5f32, 10., 20., 35., 60.] {
            for grass in [false, true] {
                let (mut n, mut f) = (Look::default(), Look::default());
                for st in &stands {
                    n.add(&near(st, &meshes, &tab, el.to_radians(), sun, grass), 0.25);
                    f.add(&far_mean(st, &tab, &share, el.to_radians(), 46.0, sun, grass), 0.25);
                }
                println!(
                    "  el {el:2} grass {}: petals {:.3} -> {:.3}, green {:.3} -> {:.3}; petal colour {:.3?} -> {:.3?} ({}), green colour {:.3?} -> {:.3?} ({})",
                    u8::from(grass), n.petal, f.petal, n.green, f.green,
                    n.colour(0).to_array(), f.colour(0).to_array(), pc(f.colour(0), n.colour(0)),
                    n.colour(1).to_array(), f.colour(1).to_array(), pc(f.colour(1), n.colour(1))
                );
            }
        }
        // the tint's own mean with distance, over 3 km of drifts
        let (_, i0, j0) = anchor(AT[0]);
        for d in [46f32, 150., 500., 1500., 3000.] {
            let (mut o, n) = (Look::default(), 60_000u32);
            for q in 0..n {
                let h = pcg4d([q, 9, 9, 1]);
                let ij = ((i0 as u32).wrapping_add(h[0] % 1_400_000), (j0 as u32).wrapping_add(h[1] % 1_400_000));
                o.add(&far(&tab, &share, ij, stands[0].units_per_m, 0.35, d, sun, true), 1.0 / n as f32);
            }
            println!("  tint at {d:4} m, 20 deg: petals {:.4}, green {:.4}", o.petal, o.green);
        }
    }
}
