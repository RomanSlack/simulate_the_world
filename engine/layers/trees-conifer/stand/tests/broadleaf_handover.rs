//! The drawn broadleaves against the forms that take over from them: the far shadow rings and the
//! stand. The splat and leaf geometry are ports of trees-broadleaf's far_shadow.slang and
//! leaves.slang (`splat_vs`, `leaves_vs`), with the constants read from its source. `--ignored
//! --nocapture` prints the tables and runs the tests that wait for a fix. Whoever changes `splat_vs`
//! changes `far_parts` here too.
use glam::{Vec2, Vec3};
use std::f32::consts::{PI, TAU};
use std::sync::OnceLock;
use stw_trees_broadleaf::crown::{Crown, TWIG, VARIANTS, frame, library, unoct};
use stw_trees_broadleaf::grow::Mesh;
use stw_trees_broadleaf::place;
use stw_trees_broadleaf::species::{QUAKING_ASPEN, SPECIES, Species, community_species};
use stw_trees_conifer_stand::pass::{FORM_STRIDE, forms_table};
use stw_trees_conifer_stand::{JuneCommunity, form_of};

const FAR_RS: &str = include_str!("../../../trees-broadleaf/src/far_shadow.rs");
const PASS_RS: &str = include_str!("../../../trees-broadleaf/src/pass.rs");

/// The numbers after `name` up to the end of its line.
fn numbers(text: &str, name: &str) -> Vec<f32> {
    let line = text.lines().find(|l| l.contains(name)).unwrap_or_else(|| panic!("no {name}"));
    let value = line.split_once(" = ").unwrap().1;
    value.split(|c: char| !(c.is_ascii_digit() || c == '.')).filter_map(|t| t.parse().ok()).collect()
}

fn crowns() -> &'static [Crown] {
    static L: OnceLock<Vec<Crown>> = OnceLock::new();
    L.get_or_init(library)
}

fn sun(elevation_deg: f32) -> Vec3 {
    let (s, c) = elevation_deg.to_radians().sin_cos();
    Vec3::new(c * 0.6, -c * 0.8, s)
}

/// Axes of the plane across `d`; the second points up the sky.
fn axes(d: Vec3) -> [Vec3; 2] {
    let right = d.cross(if d.z.abs() < 0.95 { Vec3::Z } else { Vec3::Y }).normalize();
    [right, right.cross(d) * if d.cross(right).z >= 0.0 { -1.0 } else { 1.0 }]
}

/// A picture of the plane across a direction: how much of it one tree hides.
struct Plane {
    ax: [Vec3; 2],
    texel: f32,
    n: usize,
    v: Vec<f32>,
}

impl Plane {
    fn new(d: Vec3, half: f32, texel: f32) -> Self {
        let n = (2.0 * half / texel) as usize;
        Plane { ax: axes(d), texel, n, v: vec![0.0; n * n] }
    }
    fn at(&self, p: Vec3) -> Vec2 {
        Vec2::new(p.dot(self.ax[0]), p.dot(self.ax[1])) / self.texel + 0.5 * self.n as f32
    }
    fn triangle(&mut self, p: [Vec3; 3]) {
        let q = p.map(|p| self.at(p));
        let area = (q[1] - q[0]).perp_dot(q[2] - q[0]);
        if area.abs() < 1e-9 {
            return;
        }
        let lo = q[0].min(q[1]).min(q[2]).max(Vec2::ZERO);
        let hi = q[0].max(q[1]).max(q[2]).min(Vec2::splat(self.n as f32));
        for y in (lo.y - 0.5).ceil().max(0.0) as usize..((hi.y + 0.5).floor().max(0.0) as usize).min(self.n) {
            for x in (lo.x - 0.5).ceil().max(0.0) as usize..((hi.x + 0.5).floor().max(0.0) as usize).min(self.n) {
                let c = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                let a = (q[1] - q[0]).perp_dot(c - q[0]) / area;
                let b = (c - q[0]).perp_dot(q[2] - q[0]) / area;
                if a >= 0.0 && b >= 0.0 && a + b <= 1.0 {
                    self.v[y * self.n + x] = 1.0;
                }
            }
        }
    }
    /// Optical depth to hidden share.
    fn hide(&mut self) {
        self.v.iter_mut().for_each(|t| *t = 1.0 - (-*t).exp());
    }
    fn area(&self) -> f32 {
        self.v.iter().sum::<f32>() * self.texel * self.texel
    }
    /// Highest row with a texel at least half hidden, over the tree's foot (m).
    fn top(&self) -> f32 {
        let y = (0..self.n).rev().find(|y| self.v[y * self.n..(y + 1) * self.n].iter().any(|&h| h >= 0.5));
        y.map_or(0.0, |y| (y as f32 + 1.0 - 0.5 * self.n as f32) * self.texel)
    }
}

/// `leaves_vs`: the first quads of a crown (scale 1), `want` of them if there are as many.
/// `edge`: 0 the camera's leaves, else the caster edge.
fn leaves(c: &Crown, sp: &Species, want: f32, mut out: impl FnMut([Vec3; 4])) {
    let full = c.leaves.len() as f32;
    let k = want.clamp(24f32.min(full), full);
    let band = (0.2 * k).min(full - k);
    let area = full / (k - band * 2.0 / 3.0);
    for (rank, l) in c.leaves.iter().enumerate().take_while(|(r, _)| (*r as f32) < k) {
        let r = l.0;
        let grow = ((k - rank as f32) / band.max(1e-3)).clamp(0.0, 1.0);
        let p = c.origin + c.extent * Vec3::new((r[0] & 65535) as f32, (r[0] >> 16) as f32, (r[1] & 65535) as f32) / 65535.0;
        let n = unoct(r[1] >> 16 & 255, r[1] >> 24);
        let (ta, bi) = frame(n);
        let (s, co) = ((r[2] & 255) as f32 * TAU / 256.0).sin_cos();
        let (along, across) = (ta * co + bi * s, n.cross(ta * co + bi * s));
        let size = r[2] >> 8 & 255;
        let q = if size >= TWIG {
            let half = |t: f32| grow * ((0.0036 - 0.00065 * ((size - TWIG) as f32 + t)) * area).min(0.06);
            [(-1.0, 0.0), (1.0, 0.0), (1.0, 1.0), (-1.0, 1.0)].map(|(side, t)| p + along * ((t - 0.5) * c.shoot_m) + across * (side * half(t)))
        } else {
            let len = sp.blade_m * size as f32 / 128.0 * area.sqrt() * grow;
            let half = 0.5 * sp.blade_w;
            [(0.0, 0.0), (1.0, sp.blade_at), (0.0, 1.0), (-1.0, sp.blade_at)].map(|(side, t): (f32, f32)| p + (along * (t - 0.4) + across * (side * half) + n * (side.abs() * half * 0.25 - 0.1 * t * t)) * len)
        };
        out(q);
    }
}

fn wood(m: &Mesh, plane: &mut Plane) {
    for t in m.indices.chunks_exact(3) {
        plane.triangle([0, 1, 2].map(|k| Vec3::from_array(m.vertices[t[k] as usize].pos)));
    }
}

/// The tree sun map: 25 cm texels, merged caster leaves, wood of the coarsest level.
fn near_shadow(c: &Crown, sun: Vec3, leafy: bool) -> Plane {
    let sp = &SPECIES[c.arch.species as usize];
    let mut p = Plane::new(sun, 40.0, 0.25);
    if leafy {
        let edge = numbers(PASS_RS, "const CASTER_LEAF_M")[0];
        leaves(c, sp, c.leaves.len() as f32 * (sp.blade_m / edge).powi(2), |q| {
            p.triangle([q[0], q[1], q[2]]);
            p.triangle([q[0], q[2], q[3]]);
        });
    }
    wood(&c.arch.bark[2], &mut p);
    p
}

/// `splat_vs` and `splat_fs` for one ring. `share`: leaf optical depth over the summer's.
fn far_shadow(c: &Crown, sun: Vec3, ring: usize, share: f32) -> Plane {
    far_parts(c, sun, ring, share, 1.0)
}

/// `trunk_x`: factor on the trunk splats.
fn far_parts(c: &Crown, sun: Vec3, ring: usize, share: f32, trunk_x: f32) -> Plane {
    let splats = numbers(FAR_RS, "const SPLATS")[ring];
    let half_m = numbers(FAR_RS, "const HALF_M")[ring];
    let trunk = if FAR_RS.contains("const TRUNK") { numbers(FAR_RS, "const TRUNK")[0] } else { SPECIES[c.arch.species as usize].dbh_over_h };
    let clump = if FAR_RS.contains(" / 0.7") { 0.7 } else { 1.0 };
    let floor = 0.7 * 2.0 * half_m / 2048.0;
    let a = &c.arch;
    let r = a.crown_r;
    let mass = a.k_ext * 4.18879 * r.x * r.y * r.z * share / clump;
    let mut p = Plane::new(sun, 40.0, 0.25);
    let mut splat = |w: Vec3, sigma: f32, tau: f32| {
        let q = p.at(w);
        let reach = (3.7 * sigma / p.texel).ceil();
        let span = |c: f32| (c - reach).max(0.0) as usize..((c + reach + 1.0).max(0.0) as usize).min(p.n);
        for y in span(q.y) {
            for x in span(q.x) {
                let d2 = (Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - q).length_squared() * p.texel * p.texel / (sigma * sigma);
                if d2 < 2.0 * 2.6 * 2.6 {
                    p.v[y * p.n + x] += tau * (-0.5 * d2).exp();
                }
            }
        }
    };
    let sigma = (0.5 * r.x * splats.powf(-1.0 / 3.0)).max(floor);
    for l in c.leaves.iter().take(splats as usize) {
        let w = c.origin + c.extent * Vec3::new((l.0[0] & 65535) as f32, (l.0[0] >> 16) as f32, (l.0[1] & 65535) as f32) / 65535.0;
        splat(w, sigma, mass / (splats * TAU * sigma * sigma));
    }
    let top = (a.crown_c.z - 0.5 * r.z).max(0.3 * a.height_m);
    let sigma = (top / 7.0).max(floor);
    for k in 0..3 {
        splat(Vec3::Z * (top * (k as f32 + 0.5) / 3.0), sigma, trunk_x * trunk * a.height_m * top / (TAU * sigma * sigma));
    }
    p.hide();
    p
}

fn variants(species: u8) -> &'static [Crown] {
    let i = species as usize * VARIANTS as usize;
    &crowns()[i..i + VARIANTS as usize]
}

/// Mean over the variants of hidden area across the sun (m2) and top of the half shadow (m).
fn mean(species: u8, f: impl Fn(&Crown) -> Plane + Sync) -> (f32, f32) {
    use std::thread::scope;
    let v: Vec<(f32, f32)> = scope(|s| {
        let h: Vec<_> = variants(species).iter().map(|c| s.spawn(|| { let p = f(c); (p.area(), p.top()) })).collect();
        h.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let n = v.len() as f32;
    (v.iter().map(|x| x.0).sum::<f32>() / n, v.iter().map(|x| x.1).sum::<f32>() / n)
}

const DRAWN: [u8; 10] = [0, 1, 2, 3, 5, 6, 7, 8, 9, 10];

#[test]
#[ignore = "prints a table"]
fn shadow_of_one_tree() {
    for el in [25.0f32, 45.0, 65.0] {
        let s = sun(el);
        println!("sun {el} deg: hidden area across the sun (m2), and shadow length on level ground (m)");
        println!("{:24}{:>8}{:>8}{:>8} | {:>7}{:>7}{:>7} | bare {:>6}{:>7}{:>7}", "species", "map", "inner", "outer", "map", "inner", "outer", "map", "inner", "outer");
        for sp in DRAWN {
            let map = mean(sp, |c| near_shadow(c, s, true));
            let ring = [0, 1].map(|r| mean(sp, |c| far_shadow(c, s, r, 1.0)));
            let bare = mean(sp, |c| near_shadow(c, s, false));
            let bare_ring = [0, 1].map(|r| mean(sp, |c| far_shadow(c, s, r, 0.15)));
            let len = |t: f32| t / s.z;
            println!("{:24}{:8.1}{:8.1}{:8.1} | {:7.1}{:7.1}{:7.1} | {:11.1}{:7.1}{:7.1}", SPECIES[sp as usize].name, map.0, ring[0].0, ring[1].0, len(map.1), len(ring[0].1), len(ring[1].1), bare.0, bare_ring[0].0, bare_ring[1].0);
        }
    }
}

/// Mean stems per m2 of ground for a crown cover (place.rs, Poisson inversion).
fn stems(species: &[(u8, u32)], cover: f64) -> f64 {
    let total: u32 = species.iter().map(|m| m.1).sum();
    let ea = species.iter().map(|&(s, w)| SPECIES[s as usize].mean_crown_area() as f64 * w as f64).sum::<f64>() / total as f64;
    -(1.0 - cover).ln() / ea
}

#[test]
#[ignore = "prints a table"]
fn shadow_of_an_aspen_grove() {
    let s = sun(45.0);
    // The library's crowns are 12.5 m trees, the mean of the height range the inversion uses.
    let lambda = stems(&[(QUAKING_ASPEN, 1)], place::ASPEN_COVER) as f32 / s.z;
    let live = mean(QUAKING_ASPEN, |c| near_shadow(c, s, true)).0;
    let bare = mean(QUAKING_ASPEN, |c| near_shadow(c, s, false)).0;
    println!("aspen grove, sun 45 deg: sun that reaches the ground");
    println!("  tree sun map, all stems, 21% dead: {:.3}", (-lambda * (0.79 * live + 0.21 * bare)).exp());
    for d in [250.0f64, 460.0, 690.0, 800.0, 1200.0, 2000.0, 2600.0] {
        let ring = (d > 800.0) as usize;
        let far = mean(QUAKING_ASPEN, |c| far_shadow(c, s, ring, 1.0)).0;
        let keep = place::clone_keep(d - place::ANCHOR_REACH_M);
        println!("  ring {ring} at {d} m from the anchor, {:.2} of the stems: {:.3}", keep, (-lambda * keep * far).exp());
    }
    println!("  bare stems, map {:.3}, inner ring with its summer leaves {:.3}, with the winter share {:.3}", (-lambda * bare).exp(), (-lambda * mean(QUAKING_ASPEN, |c| far_shadow(c, s, 0, 1.0)).0).exp(), (-lambda * mean(QUAKING_ASPEN, |c| far_shadow(c, s, 0, 0.15)).0).exp());
}

fn june() -> Option<(Vec<JuneCommunity>, f32)> {
    let dir = std::env::var("STW_DATA").unwrap_or_else(|_| "/data/stw".into());
    let text = std::fs::read_to_string(format!("{dir}/derived/terrain/albedo/v3-june/index.json")).ok()?;
    let idx: serde_json::Value = serde_json::from_str(&text).unwrap();
    let rows = idx["metrics"]["community_june_hls"].as_array()?;
    let f = |v: &serde_json::Value| v.as_f64().unwrap() as f32;
    Some((rows.iter().map(|r| JuneCommunity { id: r["id"].as_u64().unwrap() as u16, ndvi_p50: f(&r["ndvi_p10_p50_p90"][1]), median_rgb: [0, 1, 2].map(|k| f(&r["median_rgb"][k])) }).collect(), idx["centre_doy"].as_f64().unwrap() as f32))
}

/// Seen from above: the share of a crown's nominal disc its leaves and wood hide.
fn plan(c: &Crown) -> Plane {
    let mut p = Plane::new(Vec3::Z, 16.0, 0.05);
    leaves(c, &SPECIES[c.arch.species as usize], f32::MAX, |q| {
        p.triangle([q[0], q[1], q[2]]);
        p.triangle([q[0], q[2], q[3]]);
    });
    wood(&c.arch.bark[0], &mut p);
    p
}

#[test]
#[ignore = "prints a table"]
fn stand_where_the_drawn_trees_end() {
    let groves = stw_ecology::clones::groves_on();
    println!("groves {groves}");
    let Some((june, doy)) = june() else { println!("SKIPPED: no June table"); return };
    let near = |n: &str| community_species(n).is_some();
    let t = forms_table(&near, &june, doy, true);
    let open: Vec<f32> = (0..SPECIES.len() as u8).map(|s| mean(s, plan).0 / (PI * (0.25 * SPECIES[s as usize].crown_w_over_h * (SPECIES[s as usize].height_m.0 + SPECIES[s as usize].height_m.1)).powi(2))).collect();
    println!("hidden share of the nominal crown disc, from above: {open:.2?}");
    for c in stw_ecology::table::communities().iter().filter(|c| near(&c.name)) {
        let mix = community_species(&c.name).unwrap();
        let i = c.id as usize * FORM_STRIDE;
        let (f, _) = form_of(&c.name);
        // Means over the crown area, as a view from above weighs them.
        let (mut w, mut r, mut top, mut half) = (0.0, 0.0, 0.0, 0.0);
        for &(s, share) in mix {
            let sp = &SPECIES[s as usize];
            for k in 0..=20 {
                let h = sp.height_m.0 + (sp.height_m.1 - sp.height_m.0) * k as f32 / 20.0;
                let a = share as f32 * sp.crown_radius(h).powi(2);
                w += a;
                r += a * sp.crown_radius(h);
                top += a * h;
                half += a * 0.5 * h * (1.0 - sp.crown_base);
            }
        }
        let j = june.iter().find(|j| j.id == c.id);
        println!("{:3} {:60} drawn: r {:.1} half {:.1} top {:.1} | stand: r {:.1} half {:.1} top {:.1} cover {:.3} per pixel {} | ndvi {:?} rgb {:?} | crowns {:.3?}", c.id, c.name, r / w, half / w, top / w, t[i][0], t[i][1], t[i][1] + t[i][2], t[i][3], t[i + 2][3], j.map(|j| j.ndvi_p50), j.map(|j| j.median_rgb), &t[i + 1][..3]);
        assert_eq!(f.r, t[i][0]);
    }
}

/// Area of a near leaf's cut outline (`leaves_near_fs`) over the kite it grows from.
#[test]
#[ignore = "prints a table"]
fn blade_outline_against_the_kite() {
    const CUT_W: f32 = 1.34;
    for sp in &SPECIES {
        let at = sp.blade_at;
        let area = |cut: f32| {
            (0..2000).map(|k| {
                let t = (k as f32 + 0.5) / 2000.0;
                let kite = if t < at { t / at } else { (1.0 - t) / (1.0 - at) };
                let b = ((t - 0.15) / 0.85).clamp(0.0, 1.0);
                let w = (at - 0.15) / 0.85;
                let blade = if b < w { (b * (2.0 * w - b)).max(0.0).sqrt() / w } else { 1.0 - ((b - w) / (1.0 - w)).powf(1.6) };
                let outline = blade.max(if t < 0.2 { 0.03 } else { 0.0 }) / CUT_W;
                let edge = if cut > 0.0 { kite.min(kite + 0.02 + (outline - kite - 0.02) * cut) } else { kite };
                edge * (1.0 + (CUT_W - 1.0) * cut) / 2000.0
            }).sum::<f32>()
        };
        println!("{:24} kite {:.3} half cut {:.3} cut {:.3}: x {:.2}", sp.name, area(0.0), area(0.5), area(1.0), area(1.0) / area(0.0));
    }
}

/// Which part of the ring is wrong: every leaf at 5 cm against the map, the trunk term, and the
/// factor on the leaves' optical depth that would give the true hidden area.
#[test]
#[ignore = "prints a table"]
fn where_the_ring_error_comes_from() {
    let s = sun(45.0);
    println!("{:24}{:>8}{:>8}{:>9}{:>9}{:>9} | factor {:>6}{:>7} | at the mean factor {:>6}{:>7}", "hidden m2, sun 45", "true", "map", "in leaf", "in trunk", "dbh", "inner", "outer", "inner", "outer");
    for sp in DRAWN {
        let d = &SPECIES[sp as usize];
        let truth = mean(sp, |c| {
            let mut p = Plane::new(s, 28.0, 0.05);
            leaves(c, d, f32::MAX, |q| {
                p.triangle([q[0], q[1], q[2]]);
                p.triangle([q[0], q[2], q[3]]);
            });
            wood(&c.arch.bark[0], &mut p);
            p
        }).0;
        let map = mean(sp, |c| near_shadow(c, s, true)).0;
        let thin = if FAR_RS.contains("const TRUNK") { d.dbh_over_h / numbers(FAR_RS, "const TRUNK")[0] / 3.0 } else { 1.0 / 3.0 };
        let ring = |r: usize, share: f32, trunk: f32| mean(sp, |c| far_parts(c, s, r, share, trunk)).0;
        let fit = [0, 1].map(|r| {
            let (mut lo, mut hi) = (0.0f32, 2.0f32);
            for _ in 0..9 {
                let m = 0.5 * (lo + hi);
                if ring(r, m, thin) > truth { hi = m } else { lo = m }
            }
            lo
        });
        println!("{:24}{:8.1}{:8.1}{:9.1}{:9.1}{:9.1} | {:13.2}{:7.2} | {:25.1}{:7.1}", d.name, truth, map, ring(0, 1.0, 0.0), ring(0, 0.0, 1.0), ring(0, 0.0, thin), fit[0], fit[1], ring(0, 0.75, thin), ring(1, 0.54, thin));
    }
}

/// The map is the truth the rings are held to: it hides what every single leaf hides.
#[test]
fn sun_map_hides_what_the_leaves_hide() {
    let s = sun(45.0);
    for sp in DRAWN {
        let truth = mean(sp, |c| {
            let mut p = Plane::new(s, 28.0, 0.05);
            leaves(c, &SPECIES[sp as usize], f32::MAX, |q| {
                p.triangle([q[0], q[1], q[2]]);
                p.triangle([q[0], q[2], q[3]]);
            });
            wood(&c.arch.bark[0], &mut p);
            p
        }).0;
        let map = mean(sp, |c| near_shadow(c, s, true)).0;
        assert!((map / truth - 1.0).abs() < 0.12, "{}: map {map:.1}, leaves {truth:.1} m2", SPECIES[sp as usize].name);
    }
}

/// Past the map one tree's shadow keeps its area: the inner ring within 25%, the outer within 35%.
#[test]
#[ignore = "bug: trunks three times too dense and 5% of the height wide, leaves over 0.7 (far_shadow.slang, far_shadow.rs foliage)"]
fn rings_hide_what_the_sun_map_hides() {
    let s = sun(45.0);
    let mut wrong = Vec::new();
    for sp in DRAWN {
        let map = mean(sp, |c| near_shadow(c, s, true)).0;
        for (r, limit) in [(0, 0.25), (1, 0.35)] {
            let ring = mean(sp, |c| far_shadow(c, s, r, 1.0)).0;
            if (ring / map - 1.0).abs() > limit {
                wrong.push(format!("{} ring {r}: {ring:.1} against {map:.1} m2", SPECIES[sp as usize].name));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Where drawn trees fade out the stand must have trees too.
#[test]
#[ignore = "bug: community 12 (valley riparian) has stand cover 0, so its cottonwoods end at 2.8 to 3 km"]
fn stand_has_cover_where_drawn_trees_end() {
    let Some((june, doy)) = june() else { return };
    let t = forms_table(&|n: &str| community_species(n).is_some(), &june, doy, true);
    for c in stw_ecology::table::communities().iter().filter(|c| community_species(&c.name).is_some() && !c.name.contains("Gambel Oak")) {
        assert!(t[c.id as usize * FORM_STRIDE][3] > 0.1, "{} {}", c.id, c.name);
    }
}
