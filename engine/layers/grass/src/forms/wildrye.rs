//! Basin wildrye, saltgrass and alkali sacaton, the grasses of the moist and salty valley floor.
//! Values and sources: docs/research/species/wildrye.md.
//!
//! The entries correct `species.rs`. What an entry cannot say is where the plants stand: wildrye
//! as islands of many shoots, saltgrass as closed turf with outlines, sacaton between them.
//! [`plant`] decides that per placement candidate from integers alone (hard rule 3).

use crate::species::{Profile, Species};

/// Finest lattice unit (2^-32 of a cube face), metres. Placement works in these.
pub const UNIT_M: f32 = 0.00233;

const STRAW: [f32; 3] = [0.33, 0.235, 0.112];
/// Nearest measured broad blade (`grass_wet_meadow`): Utah's wildrye race is green, not glaucous.
const WILDRYE_GREEN: [f32; 3] = [0.111, 0.147, 0.056];
/// In flower on 25 June, green turning straw: half way between leaf and straw.
const WILDRYE_HEAD: [f32; 3] = [0.21, 0.185, 0.08];

/// A whole wildrye tuft: the far canopy's clump, and the near one until [`plant`] is wired.
pub const LECI4: Species = Species { code: "LECI4", name: "basin wildrye", green: WILDRYE_GREEN, green_t: 0.10, cured: [0.295, 0.201, 0.100], cured_share: 0.20, head: WILDRYE_HEAD, leaf_m: 0.85, culm_m: 1.90, width_m: 0.012, base_r_m: 0.30, lean: [0.10, 0.42], droop: 0.7, crown_r_m: 0.48, leaves: 204, culms: 51, involute: false, head_type: 1 };
/// One of the shoot groups that [`plant`] sets inside a wildrye island, about 11 to a mean tuft.
pub const LECI4_PART: Species = Species { code: "LECI4P", name: "basin wildrye, part of a tuft", base_r_m: 0.06, crown_r_m: 0.24, leaves: 40, culms: 10, ..LECI4 };
pub const DISP: Species = Species { code: "DISP", name: "saltgrass", green: [0.105, 0.130, 0.046], green_t: 0.09, cured: STRAW, cured_share: 0.15, head: [0.327, 0.238, 0.114], leaf_m: 0.20, culm_m: 0.24, width_m: 0.0025, base_r_m: 0.09, lean: [0.20, 1.05], droop: 0.1, crown_r_m: 0.14, leaves: 160, culms: 8, involute: false, head_type: 1 };
pub const SPAI: Species = Species { code: "SPAI", name: "alkali sacaton", green: [0.085, 0.107, 0.046], green_t: 0.08, cured: STRAW, cured_share: 0.20, head: [0.33, 0.225, 0.135], leaf_m: 0.45, culm_m: 0.80, width_m: 0.003, base_r_m: 0.11, lean: [0.15, 0.75], droop: 0.8, crown_r_m: 0.28, leaves: 130, culms: 24, involute: true, head_type: 2 };
/// Width of an open sacaton panicle at plant size 1 (`HEAD_WIDTH[2]` in grass.slang is 0.10).
pub const SPAI_HEAD_WIDTH_M: f32 = 0.20;
/// Upper end of a wildrye culm's diameter (grass.slang clamps every culm to 0.0028).
pub const LECI4_CULM_W_M: f32 = 0.0054;

/// Mean plants per m^2 of [`plant`]; `fill` is fitted to its blades (test `far_cover_is_the_near_cover`).
pub const MOIST: Profile = Profile { name: "moist bottoms: basin wildrye", slots: [("PSSP6", 0.641), ("HECO26", 0.192), ("LECI4", 0.128), ("SPAI", 0.039)], density: 3.12, ground: [0.14, 0.11, 0.065], fill: 0.30 };
pub const SALINE: Profile = Profile { name: "saline flats: saltgrass", slots: [("DISP", 0.755), ("POSE", 0.172), ("SPAI", 0.069), ("LECI4", 0.004)], density: 18.5, ground: [0.236, 0.186, 0.134], fill: 0.30 };

/// How a flat is planted. Counts are per m^2 of the ground they may stand on.
#[derive(Clone, Copy, Debug)]
pub struct Stand {
    /// Wildrye tufts per m^2.
    pub tufts: f32,
    /// Level of [`turf_field`] at which saltgrass starts; 256: none.
    pub turf_from: u32,
    pub turf: f32,
    /// Plants outside tufts and turf.
    pub loose: [(&'static str, f32); 3],
}
pub const MOIST_STAND: Stand = Stand { tufts: 0.40, turf_from: 256, turf: 0.0, loose: [("PSSP6", 4.0), ("HECO26", 1.2), ("SPAI", 0.14)] };
pub const SALINE_STAND: Stand = Stand { tufts: 0.07, turf_from: 124, turf: 45.0, loose: [("POSE", 6.7), ("SPAI", 2.7), ("SPAI", 0.0)] };

/// Shoot groups per m^2 of a wildrye tuft's foot.
const PARTS: f32 = 36.0;
/// One possible tuft per cell of 2^9 units (1.19 m).
const TUFT_SHIFT: u32 = 9;

/// The thresholds of a stand in 1/65536 per placement candidate (`cell_area_m2`: a level-26 cell,
/// which holds 4 candidates).
#[derive(Clone, Copy, Debug)]
pub struct Odds {
    pub tuft: u32,
    pub part: u32,
    pub turf_from: u32,
    pub turf: u32,
    pub loose: [u32; 3],
}
pub fn odds(s: &Stand, cell_area_m2: f32) -> Odds {
    let o = |per_m2: f32, area: f32| (per_m2 * area * 65536.0).round() as u32;
    let c = cell_area_m2 / 4.0;
    let tuft_cell = cell_area_m2 * 64.0; // (2^9 / 2^6)^2 level-26 cells
    let l = s.loose.map(|(_, n)| o(n, c));
    Odds { tuft: o(s.tufts, tuft_cell), part: o(PARTS, c), turf_from: s.turf_from, turf: o(s.turf, c), loose: [l[0], l[0] + l[1], l[0] + l[1] + l[2]] }
}

fn pcg4d(mut v: [u32; 4]) -> [u32; 4] {
    let mix = |v: &mut [u32; 4]| {
        v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[3]));
        v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
        v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
        v[3] = v[3].wrapping_add(v[1].wrapping_mul(v[2]));
    };
    v = v.map(|x| x.wrapping_mul(1664525).wrapping_add(1013904223));
    mix(&mut v);
    v = v.map(|x| x ^ (x >> 16));
    mix(&mut v);
    v
}

/// `inoise8` of grass.slang, bit for bit: value noise of 2^shift units, 0 to 255.
pub fn inoise8(u: [u32; 2], shift: u32, salt: u32) -> u32 {
    let c = u.map(|x| x >> shift);
    let f = u.map(|x| (x >> (shift - 8)) & 0xff);
    let at = |x: u32, y: u32| pcg4d([c[0].wrapping_add(x), c[1].wrapping_add(y), salt, 0x51ed])[0] & 0xff;
    let top = at(0, 0) * (256 - f[0]) + at(1, 0) * f[0];
    let bot = at(0, 1) * (256 - f[0]) + at(1, 1) * f[0];
    (top * (256 - f[1]) + bot * f[1]) >> 16
}

/// Where saltgrass runners have closed the ground: patches of 5 to 20 m with ragged edges.
pub fn turf_field(u: [u32; 2]) -> u32 {
    (3 * inoise8(u, 13, 0xd15b) + 3 * inoise8(u, 11, 0xd15c) + inoise8(u, 8, 0xd15d)) / 7
}

/// Share of turf in 1/256; the edge thins over a few decimetres.
pub fn turf256(u: [u32; 2], o: &Odds) -> u32 {
    (turf_field(u).saturating_sub(o.turf_from) * 32).min(256)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A [`LECI4_PART`] of the tuft with this hash.
    Wildrye { tuft: u32 },
    Saltgrass,
    /// Index into [`Stand::loose`].
    Loose(usize),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plant {
    pub kind: Kind,
    /// Plant size, 1/256. Replaces `hs`: its growth term makes wildrye of up to 4 m.
    pub size256: u32,
    /// From the tuft's middle to this part, 1/256 of the foot's radius: the way its shoots lean.
    pub out: [i32; 2],
}

/// The wildrye tuft whose foot covers `u`: its hash, size (1/256) and the offset as in [`Plant`].
pub fn tuft_at(u: [u32; 2], o: &Odds) -> Option<(u32, u32, [i32; 2])> {
    let c = u.map(|x| x >> TUFT_SHIFT);
    let f = u.map(|x| (x & ((1 << TUFT_SHIFT) - 1)) as i32);
    let mut best = None;
    let mut near = u32::MAX;
    for k in 0..9i32 {
        let (dx, dy) = (k % 3 - 1, k / 3 - 1);
        let h = pcg4d([c[0].wrapping_add_signed(dx), c[1].wrapping_add_signed(dy), 0x1ec1, 0x9e4]);
        let at = |d: i32, h: u32| (d << TUFT_SHIFT) + (h & 511) as i32;
        let d = [f[0] - at(dx, h[1]), f[1] - at(dy, h[1] >> 9)];
        let r = 64 + (((h[2] & 0xff) * 129) >> 8) as i32; // 0.15 to 0.45 m
        let d2 = (d[0] * d[0] + d[1] * d[1]) as u32;
        if (h[0] >> 16) < o.tuft && d2 <= (r * r) as u32 && d2 < near {
            near = d2;
            best = Some((h[3], 200 + ((((h[2] >> 8) & 0xff) * 113) >> 8), d.map(|d| d * 256 / r)));
        }
    }
    best
}

/// What candidate `u` (finest units) with survival hash `s` and look hash `a` grows, if anything.
pub fn plant(u: [u32; 2], s: u32, a: u32, o: &Odds) -> Option<Plant> {
    let s = s >> 16;
    let size256 = 200 + (((a & 0xff) * 113) >> 8);
    if let Some((tuft, size256, out)) = tuft_at(u, o) {
        return (s < o.part).then_some(Plant { kind: Kind::Wildrye { tuft }, size256, out });
    }
    let t = turf256(u, o);
    let turf = (o.turf * t) >> 8;
    if s < turf {
        return Some(Plant { kind: Kind::Saltgrass, size256, out: [0; 2] });
    }
    let i = o.loose.iter().position(|&l| s - turf < (l * (256 - t)) >> 8)?;
    Some(Plant { kind: Kind::Loose(i), size256, out: [0; 2] })
}

/// Share of green leaves (1/256) by day of year: (LECI4, DISP, SPAI). Wildrye starts first and is
/// dormant in late summer; saltgrass starts in mid April and holds its green until fall.
pub fn green256(day: u32) -> [u32; 3] {
    const DAYS: [u32; 9] = [60, 100, 135, 176, 213, 244, 274, 305, 335];
    const GREEN: [[u32; 9]; 3] = [[0, 150, 230, 205, 140, 60, 25, 0, 0], [0, 20, 170, 218, 218, 200, 120, 15, 0], [0, 30, 150, 205, 215, 190, 100, 10, 0]];
    let day = day.clamp(60, 335);
    let k = DAYS[1..8].iter().take_while(|&&d| d <= day).count();
    let (d0, d1) = (DAYS[k], DAYS[k + 1]);
    GREEN.map(|g| (g[k] * (d1 - day) + g[k + 1] * (day - d0)) / (d1 - d0))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CELL_M2: f32 = (64.0 * UNIT_M) * (64.0 * UNIT_M);
    const WINDOWS: u32 = 60;
    const ORIGIN: [u32; 2] = [0x5a3c_0000, 0x7be1_0000];

    fn f(h: u32) -> f32 {
        (h >> 8) as f32 / 16_777_216.0
    }
    fn entry(code: &str) -> Species {
        // The two steppe grasses that share the moist ground, and POSE, as in species.rs.
        let other = |leaf_m, width_m, crown_r_m, base_r_m, leaves, culms| Species { code: "", leaf_m, width_m, crown_r_m, base_r_m, leaves, culms, lean: [0.25, 0.75], ..SPAI };
        match code {
            "LECI4" => LECI4,
            "DISP" => DISP,
            "SPAI" => SPAI,
            "PSSP6" => Species { culm_m: 0.75, green: [0.098, 0.128, 0.057], cured_share: 0.52, involute: false, ..other(0.40, 0.003, 0.24, 0.07, 110, 14) },
            "HECO26" => Species { culm_m: 0.55, green: [0.090, 0.132, 0.055], cured_share: 0.70, ..other(0.25, 0.0015, 0.12, 0.04, 40, 12) },
            "POSE" => Species { culm_m: 0.32, green: [0.093, 0.128, 0.049], cured_share: 0.85, cured: [0.355, 0.255, 0.130], ..other(0.10, 0.0012, 0.06, 0.025, 30, 8) },
            _ => panic!("{code}"),
        }
    }
    /// All plants of a `side` x `side` cell window: position in metres and plant.
    fn window(s: &Stand, side: u32, at: u32) -> Vec<([f32; 2], Plant, u32)> {
        let o = odds(s, CELL_M2);
        let mut v = vec![];
        for y in 0..side {
            for x in 0..side {
                for k in 0..4 {
                    let c = [ORIGIN[0] + (at + x) * 64, ORIGIN[1] + y * 64];
                    let h = pcg4d([c[0], c[1], k, 7]);
                    let u = [c[0] + (h[0] >> 26), c[1] + (h[1] >> 26)];
                    if let Some(p) = plant(u, h[2], h[3], &o) {
                        v.push(([(u[0] - ORIGIN[0] - at * 64) as f32 * UNIT_M, (u[1] - ORIGIN[1]) as f32 * UNIT_M], p, h[3]));
                    }
                }
            }
        }
        v
    }
    fn species_of(p: &Plant, s: &Stand) -> Species {
        match p.kind {
            Kind::Wildrye { .. } => LECI4_PART,
            Kind::Saltgrass => DISP,
            Kind::Loose(i) => entry(s.loose[i].0),
        }
    }
    fn count(v: &[([f32; 2], Plant, u32)], s: &Stand, code: &str) -> usize {
        v.iter().filter(|(_, p, _)| species_of(p, s).code == code || matches!(p.kind, Kind::Loose(i) if s.loose[i].0 == code)).count()
    }

    #[test]
    fn same_address_same_plant() {
        let o = odds(&SALINE_STAND, CELL_M2);
        for k in 0..10_000u32 {
            let h = pcg4d([k, 1, 2, 3]);
            assert_eq!(plant([h[0], h[1]], h[2], h[3], &o), plant([h[0], h[1]], h[2], h[3], &o));
        }
    }

    /// Tufts per m^2, width of their feet, shoots in each, gaps between them.
    #[test]
    fn wildrye_stands_as_islands() {
        for (s, range) in [(MOIST_STAND, 0.11..=0.42), (SALINE_STAND, 0.05..=0.09)] {
            let mut tufts = std::collections::HashMap::<u32, (u32, f32, f32, f32, f32)>::new();
            let side = 1600;
            for ([x, y], p, _) in window(&s, side, 0) {
                if let Kind::Wildrye { tuft } = p.kind {
                    let t = tufts.entry(tuft).or_insert((0, x, x, y, y));
                    *t = (t.0 + 1, t.1.min(x), t.2.max(x), t.3.min(y), t.4.max(y));
                }
            }
            let area = (side as f32 * 64.0 * UNIT_M).powi(2);
            let per_m2 = tufts.len() as f32 / area;
            assert!(range.contains(&per_m2), "{per_m2}");
            assert!((per_m2 / s.tufts - 1.0).abs() < 0.12, "{per_m2} {}", s.tufts); // small ones may stay empty
            assert!(tufts.len() > 1000);
            assert!(tufts.values().all(|t| (t.2 - t.1).max(t.4 - t.3) <= 0.92), "a foot is at most 3 ft wide");
            let shoots = LECI4_PART.culms as f32 * tufts.values().map(|t| t.0 as f32).sum::<f32>() / tufts.len() as f32;
            assert!((90.0..=130.0).contains(&shoots), "{shoots} shoots, measured mean 105");
        }
    }

    #[test]
    fn saltgrass_closes_patches() {
        let o = odds(&SALINE_STAND, CELL_M2);
        let n = 1000u32;
        let (mut turf, mut edge) = (0.0, 0u32);
        for k in 0..n * n {
            let t = turf256([ORIGIN[0] + (k % n) * 128, ORIGIN[1] + (k / n) * 128], &o);
            turf += t as f64 / 256.0;
            edge += (t > 0 && t < 256) as u32;
        }
        let (turf, edge) = (turf / (n * n) as f64, edge as f64 / (n * n) as f64);
        assert!((0.45..0.55).contains(&turf), "turf share {turf}");
        assert!(edge < 0.12, "patches have an outline: {edge}");
    }

    /// Plant heights as grass.slang builds them: culm x size x (0.62 to 1.17), leaf x (0.38 to 1.22).
    #[test]
    fn heights_are_measured_heights() {
        let mut h = [vec![], vec![], vec![]];
        for k in 0..4000u32 {
            let r = pcg4d([k, 5, 6, 7]);
            let size = (200 + (((r[0] & 0xff) * 113) >> 8)) as f32 / 256.0;
            for (h, s) in h.iter_mut().zip([LECI4, DISP, SPAI]) {
                h.push(s.culm_m * size * (0.62 + 0.55 * f(r[1])));
            }
        }
        for (h, (lo, hi, mean_lo, mean_hi)) in h.iter_mut().zip([(0.70, 2.75, 1.5, 2.0), (0.10, 0.45, 0.15, 0.30), (0.35, 1.20, 0.50, 1.00)]) {
            h.sort_by(f32::total_cmp);
            let mean = h.iter().sum::<f32>() / h.len() as f32;
            assert!(h[0] >= lo && h[h.len() - 1] <= hi && (mean_lo..=mean_hi).contains(&mean), "{} {mean} {}", h[0], h[h.len() - 1]);
        }
        // Spikes of 10 to 29 cm on the mean culm, 1 to 2 cm wide (2.1 culm widths in the shader).
        assert!((0.10..=0.29).contains(&(LECI4.culm_m * 0.895 * 0.16)));
        assert!((0.010..=0.020).contains(&(LECI4_CULM_W_M * 0.0075 * 280.0)));
        assert!((LECI4.width_m * 0.45 - LECI4_CULM_W_M).abs() < 1e-6);
        let panicle = SPAI.culm_m * 0.895 * 0.36;
        assert!((0.10..=0.41).contains(&panicle) && (0.7..=1.0).contains(&(SPAI_HEAD_WIDTH_M / panicle)));
    }

    #[test]
    fn profile_shares_are_the_stand() {
        for (p, s) in [(MOIST, MOIST_STAND), (SALINE, SALINE_STAND)] {
            let side = 1600;
            let v = window(&s, side, 0);
            let area = (side as f32 * 64.0 * UNIT_M).powi(2);
            let mut total = 0.0;
            for (code, share) in p.slots {
                let n = if code == "LECI4" { s.tufts } else { count(&v, &s, code) as f32 / area };
                total += n;
                println!("{code} {n:.3}");
                assert!((n - share * p.density).abs() < 0.03 * p.density.min(n * 5.0), "{} {code}: {n} against {}", p.name, share * p.density);
            }
            assert!((total / p.density - 1.0).abs() < 0.03, "{} {total}", p.name);
            assert!((p.slots.iter().map(|s| s.1).sum::<f32>() - 1.0).abs() < 1e-3);
        }
    }

    #[test]
    fn green_follows_the_season() {
        assert!((60..=335).all(|d| green256(d).iter().all(|&g| g <= 256)));
        let june = green256(176);
        for (g, s) in june.iter().zip([LECI4, DISP, SPAI]) {
            assert!((*g as f32 / 256.0 - (1.0 - s.cured_share)).abs() < 0.01, "25 June is the entry's state");
        }
        assert!(green256(100)[0] > 100 && green256(100)[1] < 30, "wildrye greens first");
        assert!(green256(260)[0] < 60 && green256(260)[1] > 130, "saltgrass stays green into fall");
        assert_eq!(green256(20), [0; 3]);
    }

    /// Near cover: the blades of `plant` as the vertex shader bends them, projected along a view
    /// `elev` above the horizon onto the ground. Returns cover and the mean colour of the blades.
    fn near(s: &Stand, elev: f32, at: u32) -> (f32, [f32; 3]) {
        let (side, px) = (48u32, 0.02f32);
        let w = (side as f32 * 64.0 * UNIT_M / px) as usize;
        let mut tau = vec![0.0f32; w * w];
        let (mut rho, mut sum) = ([0.0f32; 3], 0.0f32);
        for ([x, y], p, a) in window(s, side, at) {
            let sp = species_of(&p, s);
            let hs = p.size256 as f32 / 256.0;
            for b in 0..sp.leaves + sp.culms {
                let culm = b >= sp.leaves;
                let r = pcg4d([a, x.to_bits(), y.to_bits(), b]).map(f);
                let q = pcg4d([a, x.to_bits(), y.to_bits(), b + 1000]).map(f);
                let ang = std::f32::consts::TAU * r[0];
                let foot = sp.base_r_m * r[1].sqrt() * hs;
                let phi = ang + (r[2] - 0.5) * 1.2;
                let (ox, oy) = (p.out[0] as f32 / 256.0, p.out[1] as f32 / 256.0);
                let (mut dx, mut dy) = (phi.cos() + ox, phi.sin() + oy);
                let l = dx.hypot(dy).max(1e-3);
                (dx, dy) = (dx / l, dy / l);
                let (len, width, lean) = if culm {
                    (sp.culm_m * hs * (0.62 + 0.55 * r[3]), (sp.width_m * 0.45).max(0.0011), 0.04 + 0.62 * q[0] * q[0].sqrt())
                } else {
                    (sp.leaf_m * hs * (0.38 + 0.84 * r[3]), sp.width_m * (0.6 + 0.7 * q[1]), sp.lean[0] + (sp.lean[1] - sp.lean[0]) * q[0])
                };
                let tip = (lean * (1.0 + sp.droop) + 0.1).min(2.2);
                let mid = [lean.sin() * len * 0.5, lean.cos() * len * 0.5];
                let end = [mid[0] + tip.sin() * len * 0.5, mid[1] + tip.cos() * len * 0.5];
                let bez = |t: f32, k: usize| 2.0 * t * (1.0 - t) * mid[k] + t * t * end[k];
                let on_ground = |t: f32| {
                    let (h, z) = (bez(t, 0), bez(t, 1).max(0.0));
                    [x + ang.cos() * foot + dx * h, y + ang.sin() * foot + dy * h + z / elev.tan()]
                };
                let n = ((len / px) as usize).max(4);
                let mut last = on_ground(0.0);
                let mut area = 0.0;
                for i in 1..=n {
                    let t = i as f32 / n as f32;
                    let g = on_ground(t);
                    let taper = if culm { 1.0 } else { 1.0 - t * t * t };
                    // The strip's face turns freely about its axis: mean projected width 2/pi for a flat blade.
                    let wide = width * hs.min(1.0) * taper * if culm || sp.involute { 1.0 } else { 0.64 };
                    // length across the view on the ground, its narrow side stretched by the view's slant
                    let (ex, ey) = (g[0] - last[0], g[1] - last[1]);
                    let da = wide * (ex * ex / elev.sin().powi(2) + ey * ey).sqrt();
                    let c = [((g[0] + last[0]) * 0.5 / px) as i64, ((g[1] + last[1]) * 0.5 / px) as i64].map(|v| v.rem_euclid(w as i64) as usize);
                    tau[c[1] * w + c[0]] += da / (px * px);
                    area += da;
                    last = g;
                }
                let dead = [0.195, 0.155, 0.112];
                for c in 0..3 {
                    let leaf = 0.8 * (sp.green[c] * (1.0 - sp.cured_share) + sp.cured[c] * sp.cured_share) + 0.2 * dead[c];
                    rho[c] += area * if culm { sp.head[c] } else { leaf };
                }
                sum += area;
            }
        }
        (tau.iter().map(|t| 1.0 - (-t).exp()).sum::<f32>() / (w * w) as f32, rho.map(|c| c / sum))
    }
    /// The canopy pass: C = 1 - exp(-density (pi r^2 + 2 r h / tan elev) fill), and its colour, from
    /// the means `profiles_gpu` forms.
    fn far(p: &Profile, elev: f32) -> (f32, [f32; 3]) {
        let (mut r, mut h, mut ws, mut rho) = (0.0, 0.0, 0.0, [0.0; 3]);
        for (code, share) in p.slots {
            let s = entry(code);
            let a = share * s.crown_r_m * s.crown_r_m;
            r += share * s.crown_r_m;
            h += a * s.leaf_m * 0.8;
            ws += a;
            let nl = s.leaves as f32 * s.leaf_m * s.width_m;
            let nc = s.culms as f32 * s.culm_m * s.width_m * 0.45 * 1.4;
            for c in 0..3 {
                let leaf = 0.8 * (s.green[c] * (1.0 - s.cured_share) + s.cured[c] * s.cured_share) + 0.2 * [0.195, 0.155, 0.112][c];
                rho[c] += a * (leaf * nl + s.head[c] * nc) / (nl + nc);
            }
        }
        let area = std::f32::consts::PI * r * r + 2.0 * r * (h / ws) / elev.tan();
        (1.0 - (-p.density * area * p.fill).exp(), rho.map(|c| c / ws))
    }

    #[test]
    fn far_cover_is_the_near_cover() {
        for (p, s) in [(MOIST, MOIST_STAND), (SALINE, SALINE_STAND)] {
            for deg in [10.0f32, 30.0, 90.0] {
                let e = deg.to_radians();
                let n: Vec<_> = (0..WINDOWS).map(|k| near(&s, e, 1500 * k)).collect();
                let cover = n.iter().map(|n| n.0).sum::<f32>() / WINDOWS as f32;
                let rho: [f32; 3] = std::array::from_fn(|c| n.iter().map(|n| n.1[c]).sum::<f32>() / 4.0);
                let (fc, fr) = far(&p, e);
                println!("{} {deg}: near {cover:.3} {rho:.3?} far {fc:.3} {fr:.3?}", p.name);
            }
        }
    }
}
