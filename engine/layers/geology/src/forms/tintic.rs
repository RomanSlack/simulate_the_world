#[path = "../formation.rs"] mod formation;
use formation::*;

// Tintic Quartzite (Cambrian): the pale slabs of Mount Olympus. Sources and what is measured,
// derived or estimated: docs/research/rocks/tintic.md.
//
// The row says what the rock is made of; the functions below say what a row cannot: where in the
// formation a point lies, the sequence of uneven beds, cross-beds, pebble beds and fallen blocks.
// Everything discrete comes from integers in units of 2^-8 m.

pub const FORMATION: Formation = Formation {
    name: "Tintic Quartzite",
    class: 2,
    beds: Some(range(0.12, 0.45, 1.3)),
    bed_dip: Some((47.0, 340.7)),
    joints: [
        // across the strike: clefts that run down the slabs
        Some(JointSet { spacing: range(0.2, 0.6, 1.8), dip_az: 70.7, dip: 90.0, open: range(0.001, 0.004, 0.03) }),
        // along the strike, square to the beds: the short risers between bed tops
        Some(JointSet { spacing: range(0.3, 0.9, 2.7), dip_az: 160.7, dip: 43.0, open: range(0.001, 0.003, 0.02) }),
    ],
    block: range(0.3, 0.8, 2.0),
    block_ratio: [0.63, 0.31],
    block_round: 0.2,
    fresh: [0.633, 0.564, 0.523],
    weathered: [0.400, 0.313, 0.231],
    stained: [0.388, 0.198, 0.083],
    share: Shares { fresh: 0.04, stained: 0.14, varnish: 0.15, lichen_dark: 0.26, lichen_green: 0.08 },
    clasts: None,
    rough: range(0.002, 0.004, 0.010),
};

/// Pebbles of the conglomerate beds (`Kind::Pebbly`): milky quartz, long axis 2 inches as a rule, 5 at most.
pub const PEBBLES: Clasts = Clasts { cover: 0.45, size: range(0.025, 0.05, 0.127), round: 0.7, rgb: [0.60, 0.56, 0.52] };

/// Units per metre along the bed normal.
const U: i64 = 256;
/// Thickness of a package, the root of the bed tree (8 m).
const PACK: i64 = 8 * U;
/// No bed is thicker than 6 ft (1.83 m); a bed under 22 cm is not split again.
const THICKEST: i64 = 468;
const SPLITS: u32 = 7;
/// Beds per metre across the bedding, for the far view; measured by `beds_match_the_table`.
pub const MEAN_BEDS_PER_M: f32 = 1.63;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Plain,
    Crossbedded,
    Pebbly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bed {
    /// First unit of the bed and its thickness (2^-8 m), along the bed normal from the base.
    pub lo: i64,
    pub thick: i64,
    pub kind: Kind,
    /// Dip of the cross-beds against the bed (tenths of a degree), toward the west before the tilt.
    pub foreset: u32,
    pub id: u32,
}

/// Same words as procgen-core's `pcg3d`.
fn pcg3d(v: [u32; 3]) -> [u32; 3] {
    let mut v = v.map(|x| x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223));
    v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[2]));
    v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
    v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
    v = v.map(|x| x ^ (x >> 16));
    v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[2]));
    v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
    v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
    v
}

/// Height over the base of the formation (m, along the bed normal) of a point given in metres east
/// and north of 40.6566 N, 111.7712 W and in NAVD88 height. Below 0 lies the Mutual Formation. The mapped
/// contact on Mount Olympus fits this plane with a median misfit of 3 m, from 900 m west to 600 m
/// east and 300 m south to 1200 m north of the anchor; do not use it outside.
pub fn height_over_base(east: f64, north: f64, navd88: f64) -> f64 {
    let (a, b, c) = (0.3884, -1.0354, 3067.4);
    (navd88 - (a * east + b * north + c)) / (1.0f64 + a * a + b * b).sqrt()
}

/// The bed that holds unit `z` over the base: a package is split in uneven parts, each part again,
/// until a hash says it is one bed. A fixed number of splits, so a shader can unroll it.
pub fn bed(z: i64, seed: u32) -> Bed {
    let k = z.div_euclid(PACK);
    let (mut lo, mut size) = (k * PACK, PACK);
    let root = pcg3d([k as u32, (k >> 32) as u32, seed ^ 0x7131]);
    // one package in three is thin-bedded, the others are massive
    let keep = if root[0] % 3 == 0 { 110 } else { 180 };
    let mut id = root[1];
    for _ in 0..SPLITS {
        let h = pcg3d([id, seed, 0x51ab]);
        if size < 56 || (size <= THICKEST && (h[0] & 255) < keep) {
            break;
        }
        let cut = (size * (77 + (h[1] % 103) as i64)) >> 8;
        if z - lo < cut {
            size = cut;
            id = h[2];
        } else {
            lo += cut;
            size -= cut;
            id = !h[2];
        }
    }
    let h = pcg3d([id, seed, 0x6b2d]);
    // pebbles: the lowest 3 m, most of the next 9 m, lenses up to 100 m, rare above
    let pebbly = match lo.div_euclid(U) {
        ..0 => 0,
        0..3 => 256,
        3..12 => 128,
        12..100 => 26,
        _ => 5,
    };
    let kind = if (h[0] & 255) < pebbly {
        Kind::Pebbly
    } else if size >= 38 && (h[1] & 255) < 102 {
        Kind::Crossbedded
    } else {
        Kind::Plain
    };
    Bed { lo, thick: size, kind, foreset: 80 + h[2] % 141, id }
}

/// Bare colour of a patch of a natural face, from its hash: the shares of `FORMATION`, so its mean
/// is `FORMATION.mean_rgb()`.
pub fn patch_rgb(hash: u32) -> [f32; 3] {
    let f = &FORMATION;
    let s = f.share;
    let mut at = (hash >> 16) as f32 / 65536.0;
    for (share, rgb) in [(s.fresh, f.fresh), (s.stained, f.stained), (s.varnish, VARNISH), (s.lichen_dark, LICHEN_DARK), (s.lichen_green, LICHEN_GREEN)] {
        if at < share {
            return rgb;
        }
        at -= share;
    }
    f.weathered
}

/// Long, middle and short axis (m) of a fallen block: its size class comes from the address, the
/// shape is that of talus under jointed cliffs.
pub fn block(address: [u32; 2], seed: u32) -> [f32; 3] {
    let h = pcg3d([address[0], address[1], seed ^ 0xb10c]);
    let h2 = pcg3d(h);
    let u = |x: u32| (x >> 16) as f32 / 65536.0;
    // log-normal from the sum of four uniforms; 1.28 sigma each way is p10 and p90
    let g = (u(h[0]) + u(h[1]) + u(h[2]) + u(h2[0]) - 2.0) * 1.732;
    let b = FORMATION.block;
    let step = if g < 0.0 { b.mid / b.lo } else { b.hi / b.mid };
    let a = b.mid * (step.ln() * g / 1.2816).exp();
    let [m, s] = FORMATION.block_ratio;
    let m = m + 0.24 * (u(h2[1]) - 0.5);
    [a, a * m, a * (s + 0.16 * (u(h2[2]) - 0.5))]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quantiles(mut v: Vec<f32>) -> [f32; 3] {
        v.sort_by(f32::total_cmp);
        [0.1, 0.5, 0.9].map(|q| v[(q * (v.len() - 1) as f32) as usize])
    }

    fn near(what: &str, got: f32, want: f32, tol: f32) {
        assert!((got / want - 1.0).abs() <= tol, "{what}: {got} against {want}");
    }

    #[test]
    fn row_is_sound_and_keeps_the_satellite_colour() {
        FORMATION.check().unwrap();
        // quartzite end member in linear Rec.709 (measured-optics.md); joints and hollows take 7 %
        for (got, want) in FORMATION.mean_rgb().map(|x| 0.93 * x).into_iter().zip([0.241, 0.198, 0.138]) {
            near("mean colour", got, want, 0.10);
        }
    }

    #[test]
    fn beds_match_the_table() {
        let (mut t, mut length, mut kinds) = (vec![], 0, [0i64; 3]);
        for seed in 0..1000 {
            let mut z = 200 * U; // above the pebbly part
            while z < 216 * U {
                let b = bed(z, seed);
                assert!(b.lo <= z && z < b.lo + b.thick && b.thick <= THICKEST, "{b:?} at {z}");
                assert_eq!(b, bed(b.lo + b.thick - 1, seed), "one bed, one answer");
                assert!((80..=220).contains(&b.foreset));
                t.push(b.thick as f32 / U as f32);
                kinds[b.kind as usize] += b.thick;
                length += b.thick;
                z = b.lo + b.thick;
            }
            assert_eq!(z, 216 * U, "beds fill the package exactly");
        }
        let per_m = t.len() as f32 / (length as f32 / U as f32);
        let q = quantiles(t);
        println!("bed p10 {:.3} median {:.3} p90 {:.3} m, {per_m:.3} per m, cross-bedded {:.2}", q[0], q[1], q[2], kinds[1] as f32 / length as f32);
        let r = FORMATION.beds.unwrap();
        near("p10", q[0], r.lo, 0.25);
        near("median", q[1], r.mid, 0.15);
        near("p90", q[2], r.hi, 0.15);
        near("beds per m", per_m, MEAN_BEDS_PER_M, 0.03);
    }

    #[test]
    fn pebbles_lie_low() {
        let share = |a: i64, b: i64| {
            let (mut p, mut n) = (0, 0);
            for seed in 0..1000 {
                for z in (a * U..b * U).step_by(97) {
                    p += (bed(z, seed).kind == Kind::Pebbly) as u32;
                    n += 1;
                }
            }
            p as f32 / n as f32
        };
        let s = [share(0, 2), share(4, 11), share(20, 90), share(150, 300)];
        println!("pebbly share {s:?}");
        assert!(s[0] > 0.95 && (0.4..0.6).contains(&s[1]) && (0.05..0.15).contains(&s[2]) && s[3] < 0.05);
    }

    #[test]
    fn base_plane_has_the_mapped_dip() {
        // straight down the dip the height over the base does not change
        let (dip, az) = (47.9f64.to_radians(), 339.4f64.to_radians());
        let h = |d: f64| height_over_base(d * az.sin(), d * az.cos(), 3067.4 - d * dip.tan());
        assert!(h(0.0).abs() < 1e-9 && h(500.0).abs() < 2.0, "{}", h(500.0));
        assert!((height_over_base(0.0, 0.0, 3068.4) - dip.cos()).abs() < 0.01);
        // the engine's old 52.7 deg leaves the bed by tens of metres
        let old = height_over_base(500.0 * az.sin(), 500.0 * az.cos(), 3067.4 - 500.0 * 52.7f64.to_radians().tan());
        assert!(old < -60.0, "{old}");
        let (d, a) = FORMATION.bed_dip.unwrap();
        assert!((d - 47.9).abs() < 1.0 && (a - 339.4).abs() < 3.0);
    }

    #[test]
    fn joints_are_square_to_the_beds() {
        let pole = |az: f32, dip: f32| {
            let (a, d) = (az.to_radians(), dip.to_radians());
            [a.sin() * d.sin(), a.cos() * d.sin(), d.cos()]
        };
        let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let (dip, az) = FORMATION.bed_dip.unwrap();
        let [a, b] = FORMATION.joints.map(|j| j.map(|j| pole(j.dip_az, j.dip)).unwrap());
        let n = pole(az, dip);
        for c in [dot(a, b), dot(a, n), dot(b, n)] {
            assert!(c.abs() < 0.02, "{c}");
        }
    }

    #[test]
    fn far_colour_is_the_mean_of_the_near_one() {
        let n = 100_000u32;
        let mut sum = [0.0f64; 3];
        for i in 0..n {
            let c = patch_rgb(pcg3d([i, 5, 9])[0]);
            for k in 0..3 {
                sum[k] += c[k] as f64;
            }
        }
        for k in 0..3 {
            near("far colour", FORMATION.mean_rgb()[k], (sum[k] / n as f64) as f32, 0.03);
        }
    }

    #[test]
    fn blocks_match_the_table() {
        let v: Vec<_> = (0..20_000).map(|i| block([i, 77], 3)).collect();
        assert_eq!(v[123], block([123, 77], 3));
        let q = quantiles(v.iter().map(|x| x[0]).collect());
        println!("block p10 {:.2} median {:.2} p90 {:.2} m", q[0], q[1], q[2]);
        let b = FORMATION.block;
        near("p10", q[0], b.lo, 0.1);
        near("median", q[1], b.mid, 0.05);
        near("p90", q[2], b.hi, 0.1);
        for i in 0..2 {
            let r = v.iter().map(|x| x[i + 1] / x[0]).sum::<f32>() / v.len() as f32;
            near("axis ratio", r, FORMATION.block_ratio[i], 0.03);
        }
        assert!(v.iter().all(|x| x[0] >= x[1] && x[1] >= x[2] && x[2] > 0.0));
    }
}
