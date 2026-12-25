//! The promises of ADR 0094 (single-leaf crowns) and ADR 0046 (tree grounding) about crowns.
mod common;

use std::sync::OnceLock;

use common::{function, run};
use glam::{IVec3, Vec3};
use stw_trees_broadleaf::crown::{self, Crown, Leaf, TWIG, frame, unoct};
use stw_trees_broadleaf::species::SPECIES;

const LEAVES: &str = include_str!("../shaders/leaves.slang");

fn library() -> &'static [Crown] {
    static L: OnceLock<Vec<Crown>> = OnceLock::new();
    L.get_or_init(crown::library)
}

fn name(c: &Crown) -> String {
    format!("{} v{}", SPECIES[c.arch.species as usize].name, c.arch.variant)
}

struct Decoded {
    p: Vec3,
    n: Vec3,
    along: Vec3,
    /// Over the species' blade; `None`: a twig.
    size: Option<f32>,
    /// Optical depth along +x -x +y -y +z -z.
    depth: [f32; 6],
}

fn decode(c: &Crown, l: &Leaf) -> Decoded {
    let r = l.0;
    let p = c.origin + c.extent * Vec3::new((r[0] & 0xffff) as f32, (r[0] >> 16) as f32, (r[1] & 0xffff) as f32) / 65535.0;
    let n = unoct(r[1] >> 16 & 255, r[1] >> 24);
    let (t, b) = frame(n);
    let a = (r[2] & 255) as f32 * std::f32::consts::TAU / 256.0;
    let s = r[2] >> 8 & 255;
    let d = [r[2] >> 16, r[2] >> 24, r[3], r[3] >> 8, r[3] >> 16, r[3] >> 24].map(|v| (v & 255) as f32 * crown::TAU_STEP);
    Decoded { p, n, along: t * a.cos() + b * a.sin(), size: (s != TWIG).then_some(s as f32 / 128.0), depth: d }
}

/// Every normal and angle a record can hold gives a right-handed orthonormal leaf frame, on the
/// CPU and in the text of the vertex shader, and both decode the same one.
#[test]
fn leaf_frames_are_orthonormal_for_every_record() {
    let body = LEAVES.split_once("float3 n = unoct(").expect("leaf normal").1;
    let body = body.split_once("float3 across = cross(n, along);").expect("leaf frame").0;
    let code = format!(
        "{}\nstruct F {{ float3 n, along, across; }};\nF decode(uint4 rec) {{ float3 n = unoct({body}float3 across = cross(n, along); return {{n, along, across}}; }}\n",
        function(LEAVES, "unoct")
    );
    let v = run(
        "leaf-frame",
        &code,
        "float worst = 0; uint bad = 0; for (uint o = 0; o < 65536u; o++) for (uint a = 0; a < 256u; a += 5u) { F f = decode(uint4{0u, o << 16u, a, 0u});
         float e = 0; for (float v : {dot(f.n, f.n) - 1, dot(f.along, f.along) - 1, dot(f.across, f.across) - 1, dot(f.n, f.along), dot(f.n, f.across), dot(f.along, f.across), dot(cross(f.along, f.across), f.n) - 1}) { if (!std::isfinite(v)) bad++; e = max(e, fabsf(v)); }
         worst = max(worst, e); if (a == 85u) printf(\"%.7g %.7g %.7g %.7g %.7g %.7g\\n\", f.n.x, f.n.y, f.n.z, f.along.x, f.along.y, f.along.z); }
         printf(\"%g %u\\n\", worst, bad);",
        &[],
    );
    let (tail, frames) = v.split_last_chunk::<2>().map(|(a, b)| (b, a)).unwrap();
    assert_eq!(frames.len(), 65536 * 6);
    assert!(tail[0] < 2e-6 && tail[1] == 0.0, "shader frames: worst error {}, not finite {}", tail[0], tail[1]);
    for (o, g) in frames.chunks(6).enumerate() {
        let n = unoct(o as u32 & 255, o as u32 >> 8);
        let (t, b) = frame(n);
        for e in [n.length_squared() - 1.0, t.length_squared() - 1.0, b.length_squared() - 1.0, n.dot(t), n.dot(b), t.dot(b), t.cross(b).dot(n) - 1.0] {
            assert!(e.abs() < 2e-6, "record {o:#x}: {e}");
        }
        let a = 85.0 * std::f32::consts::TAU / 256.0;
        let along = t * a.cos() + b * a.sin();
        let gpu = |k: usize| Vec3::new(g[k] as f32, g[k + 1] as f32, g[k + 2] as f32);
        assert!(n.distance(gpu(0)) < 1e-5 && along.distance(gpu(3)) < 1e-5, "record {o:#x}: {n} {along} against {} {}", gpu(0), gpu(3));
    }
}

/// The upper side is turned up and out to the light, and the blade hangs from its stalk.
#[test]
fn leaves_turn_their_upper_side_to_the_light() {
    for c in library() {
        let (mut up, mut out, mut hang, mut n) = (0.0, 0.0, 0.0, 0.0);
        for l in &c.leaves {
            let d = decode(c, l);
            if d.size.is_none() {
                continue;
            }
            n += 1.0;
            up += (d.n.z > 0.0) as u32 as f32;
            out += d.n.dot((d.p - c.arch.crown_c).normalize_or_zero());
            hang -= d.along.z;
        }
        assert!(up / n > 0.75 && out / n > 0.1 && hang / n > 0.1, "{}: {:.2} face up, outward {:.2}, hanging {:.2}", name(c), up / n, out / n, hang / n);
    }
}

/// Drawing the first k leaves, larger, keeps the crown's leaf area for every k the shader can ask
/// for, with the real leaf sizes and through the shader's own `leaf_lod`. A sum over k random
/// leaves scatters by about 0.5 / sqrt(k), so few leaves get a wider margin.
#[test]
fn leaf_area_of_every_crown_holds_at_any_distance() {
    let mut input = Vec::new();
    for c in library() {
        input.extend((c.leaves.len() as u32).to_le_bytes());
        input.extend(c.leaves.iter().map(|l| (l.0[2] >> 8 & 255) as u8));
    }
    let v = run(
        "leaf-area",
        function(LEAVES, "leaf_lod"),
        "uint n; while (fread(&n, 4, 1, stdin) == 1) { std::vector<unsigned char> s(n); fread(s.data(), 1, n, stdin);
         double all = 0; for (uint i = 0; i < n; i++) if (s[i] != 255) all += double(s[i]) * s[i];
         double near = 0, far = 0; for (float k = 24; ; k = min(k * 1.19f, float(n))) { double a = 0;
         for (uint r = 0; r < n && float(r) < k; r++) if (s[r] != 255) { float2 l = leaf_lod(float(r), k, float(n)); a += double(s[r]) * s[r] * l.y * l.x * l.x; }
         double e = fabs(a / all - 1); near = std::max(near, k > 3000 ? e : 0); far = std::max(far, e * sqrt(k)); if (k >= float(n)) break; }
         printf(\"%g %g\\n\", near, far); }",
        &input,
    );
    assert_eq!(v.len(), 2 * library().len());
    for (c, e) in library().iter().zip(v.chunks(2)) {
        assert!(e[0] < 0.03 && e[1] < 3.0, "{}: leaf area off by {:.3} above 3000 leaves, {:.2} / sqrt(k) below", name(c), e[0], e[1]);
    }
}

#[test]
fn leaf_records_stay_inside_the_promised_size() {
    assert_eq!(std::mem::size_of::<Leaf>(), 16);
    let mut bytes = 0;
    for c in library() {
        let n = c.leaves.len();
        eprintln!("{:26} {n} records", name(c));
        assert!((5_000..=420_000).contains(&n), "{}: {n} records", name(c));
        bytes += 16 * n + c.arch.bark.iter().map(|m| 36 * m.vertices.len() + 4 * m.indices.len()).sum::<usize>();
    }
    eprintln!("{} crowns, {} MB", library().len(), bytes >> 20);
    // ADR 0094: about 70 MB for 30 crowns.
    assert!(bytes / library().len() < 70_000_000 / 30 * 3 / 2);
}

/// The stored optical depth is least on the side a leaf looks out of the crown, on all six axes.
#[test]
fn outer_leaves_see_out_along_each_axis() {
    for c in library() {
        let all: Vec<Decoded> = c.leaves.iter().map(|l| decode(c, l)).filter(|d| d.size.is_some()).collect();
        for k in 0..6 {
            let at = |d: &Decoded| d.p[k / 2] * if k % 2 == 0 { 1.0 } else { -1.0 };
            let mut order: Vec<&Decoded> = all.iter().collect();
            order.sort_unstable_by(|a, b| at(b).total_cmp(&at(a)));
            let mean = |s: &[&Decoded]| s.iter().map(|d| d.depth[k]).sum::<f32>() / s.len() as f32;
            let (rim, whole) = (mean(&order[..order.len() / 20]), mean(&order));
            assert!(rim < 0.75 * whole, "{} axis {k}: depth {rim:.2} at the rim, {whole:.2} in the crown", name(c));
        }
    }
}

/// Reflectance of the lower side is above the upper side's, and no leaf gives back more than it gets.
#[test]
fn leaf_sides_differ_and_keep_the_energy() {
    for s in &SPECIES {
        for k in 0..3 {
            assert!(s.leaf_under[k] > s.leaf_refl[k], "{}: channel {k}", s.name);
            assert!(s.leaf_under[k].max(s.leaf_refl[k]) + s.leaf_trans[k] <= 0.95, "{}: channel {k}", s.name);
        }
    }
}

/// The thickest stem has the species' diameter (pipe model); its lowest ring is the buttress, 1.6
/// times as wide.
#[test]
fn trunks_have_the_diameter_of_their_species() {
    for c in library() {
        let (a, sp) = (&c.arch, &SPECIES[c.arch.species as usize]);
        let feet: Vec<f32> = a.bark[0].vertices.iter().filter(|v| v.uv == [0.0, 0.0] && v.pos[2] < 0.0).map(|v| v.meta as f32 / 1000.0).collect();
        assert!((sp.stems.0 as usize..=sp.stems.1 as usize).contains(&feet.len()), "{}: {} stems", name(c), feet.len());
        let got = feet.iter().copied().fold(0.0, f32::max) / 1.6;
        let want = 0.5 * sp.dbh_over_h * a.height_m / (feet.len() as f32).sqrt();
        assert!((got / want - 1.0).abs() < 0.08, "{}: radius {got:.3} m, the species has {want:.3} m", name(c));
    }
}

/// Points on a line, for a nearest search.
struct Near {
    cell: f32,
    grid: std::collections::HashMap<IVec3, Vec<Vec3>>,
}

impl Near {
    fn new(cell: f32) -> Self {
        Near { cell, grid: Default::default() }
    }
    fn add(&mut self, a: Vec3, b: Vec3) {
        let n = (a.distance(b) / 0.02).ceil().max(1.0);
        for k in 0..=n as u32 {
            let p = a.lerp(b, k as f32 / n);
            self.grid.entry((p / self.cell).floor().as_ivec3()).or_default().push(p);
        }
    }
    /// Distance to the nearest point, `cell` if there is none that near.
    fn distance(&self, p: Vec3) -> f32 {
        let c = (p / self.cell).floor().as_ivec3();
        let mut best = self.cell * self.cell;
        for k in 0..27 {
            for q in self.grid.get(&(c + IVec3::new(k % 3 - 1, k / 3 % 3 - 1, k / 9 - 1))).into_iter().flatten() {
                best = best.min(p.distance_squared(*q));
            }
        }
        best.sqrt()
    }
}

/// Every twig starts at drawn wood and every leaf sits on a twig: nothing hangs in the air.
#[test]
fn every_leaf_is_attached_to_wood() {
    for c in library().iter().filter(|c| c.arch.variant < 2) {
        let mut wood = Near::new(0.5);
        let v = &c.arch.bark[0].vertices;
        // Rings of a tube: `uv.x` runs from 0 to 1.
        let mut last: Option<Vec3> = None;
        let mut at = 0;
        while at < v.len() {
            let n = 1 + v[at..].iter().position(|w| w.uv[0] == 1.0).unwrap();
            let ring = &v[at..at + n - 1];
            let centre = ring.iter().map(|w| Vec3::from(w.pos)).sum::<Vec3>() / ring.len() as f32;
            wood.add(if v[at].uv[1] == 0.0 { centre } else { last.unwrap() }, centre);
            last = Some(centre);
            at += n;
        }
        let mut twigs = Near::new(0.25);
        let (mut gaps, mut leaf) = (Vec::new(), Vec::new());
        let all: Vec<Decoded> = c.leaves.iter().map(|l| decode(c, l)).collect();
        for d in all.iter().filter(|d| d.size.is_none()) {
            let (a, b) = (d.p - 0.5 * c.shoot_m * d.along, d.p + 0.5 * c.shoot_m * d.along);
            twigs.add(a, b);
            gaps.push((0..=20).map(|k| wood.distance(a.lerp(b, k as f32 / 20.0))).fold(f32::MAX, f32::min));
        }
        for d in all.iter().filter(|d| d.size.is_some()).step_by(7) {
            leaf.push(twigs.distance(d.p).min(wood.distance(d.p)));
        }
        let q = |v: &mut Vec<f32>, f: f32| {
            v.sort_unstable_by(f32::total_cmp);
            v[((v.len() - 1) as f32 * f) as usize]
        };
        let (g, l) = ([0.5, 0.99, 1.0].map(|f| q(&mut gaps, f)), [0.5, 0.99, 1.0].map(|f| q(&mut leaf, f)));
        eprintln!("{:26} twig to wood {:.3} {:.3} {:.3} m, leaf to twig {:.3} {:.3} {:.3} m (p50, p99, max), shoot {:.2}", name(c), g[0], g[1], g[2], l[0], l[1], l[2], c.shoot_m);
        assert!(g[2] < 0.08, "{}: a twig floats {:.2} m from the wood", name(c), g[2]);
        assert!(l[2] < 0.24, "{}: a leaf floats {:.2} m from the nearest twig", name(c), l[2]);
    }
}
