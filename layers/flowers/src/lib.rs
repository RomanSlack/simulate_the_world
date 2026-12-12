//! `stw-flowers`: forbs and wildflowers of the Salt Lake valley floor, the foothill benches
//! and the Wasatch meadows (flowers-0002). Spec and sources: `layers/flowers/README.md`.
//!
//! This crate owns **what a forb is**: the species table (sizes, leaf, petal, disc and seed
//! head reflectance), bloom and leaf drying by date and elevation, which forbs grow in which
//! herb habitat and in what share, and the forb part of the herb layer's aggregate
//! reflectance (the far field keeps the near field's mean, rule 4). It does not place or draw
//! anything: the grass layer's herb pass places forbs on the same clump lattice as the
//! grasses (one herb layer, forbs and grasses compete for the same ground) and draws them
//! with its blade machinery plus the head geometry and shading in `shaders/flowers.slang`.
//! That split is the contract (README "Outputs").

/// Flower head form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Head {
    /// A flat head facing up and east: composites (ray florets around a disc) and open cups
    /// (mallows). `rays`: ray florets (0: a cup, petals fused).
    Disc { rays: u32 },
    /// Flowers along the top of the stem (racemes and spikes: lupine, penstemon).
    Spike,
    /// A flat-topped cluster of small flowers (corymb: yarrow).
    Umbel,
}

impl Head {
    /// Packed for the GPU: kind (0 disc, 1 spike, 2 umbel) | rays << 8.
    pub fn code(self) -> u32 {
        match self {
            Head::Disc { rays } => rays << 8,
            Head::Spike => 1,
            Head::Umbel => 2,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Forb {
    pub code: &'static str,
    pub name: &'static str,
    /// Basal or stem leaves per plant, leaf length and width (m), leaf lean from vertical
    /// (rad, min and max).
    pub leaves: u32,
    pub leaf_m: f32,
    pub leaf_w_m: f32,
    pub lean: [f32; 2],
    /// Flowering stems per plant, stem height (m), head diameter (or spike length) (m).
    pub stems: u32,
    pub stem_m: f32,
    pub head_m: f32,
    pub head: Head,
    /// Plant crown radius (m).
    pub crown_m: f32,
    /// Linear Rec.709 reflectance: green leaf, dry leaf, petal (open flower), disc or
    /// flower centre, seed head (after bloom), bud.
    pub leaf: [f32; 3],
    pub leaf_dry: [f32; 3],
    pub petal: [f32; 3],
    pub disc: [f32; 3],
    pub seed: [f32; 3],
    /// Share of the head's projected area that is the disc (centre), 0 to 1.
    pub disc_share: f32,
    /// Bloom at the reference elevation (`REF_ELEV_M`): first flowers, peak start, peak end,
    /// last flowers (day of year).
    pub bloom: [f32; 4],
    /// Leaves drying: start and end (day of year, reference elevation); 400 = stay green.
    pub leaf_cure: [f32; 2],
}

/// Reference elevation of the bloom dates (Salt Lake foothill bench, Bonneville Shoreline
/// Trail level).
pub const REF_ELEV_M: f32 = 1500.0;
/// Phenology delay with elevation: Hopkins' bioclimatic law, about 4 days per 400 ft
/// (122 m) of elevation in temperate North America (Hopkins 1918, USDA Misc. Pub. 280);
/// 3.3 days per 100 m.
pub const DAYS_PER_100M: f32 = 3.3;

// Reflectance band values (linear Rec.709, about 450 / 550 / 650 nm read as B / G / R).
// Sources and the derivation of each are in README "Colour".
const LEAF_SILVER: [f32; 3] = [0.105, 0.140, 0.095];
const LEAF_DRY: [f32; 3] = [0.300, 0.240, 0.130];
const YELLOW_RAY: [f32; 3] = [0.680, 0.500, 0.040];

pub const FORBS: &[Forb] = &[
    Forb {
        code: "BASA3",
        name: "arrowleaf balsamroot",
        leaves: 12,
        leaf_m: 0.30,
        leaf_w_m: 0.11,
        lean: [0.25, 0.75],
        stems: 10,
        stem_m: 0.45,
        head_m: 0.08,
        head: Head::Disc { rays: 13 },
        crown_m: 0.30,
        leaf: LEAF_SILVER,
        leaf_dry: [0.290, 0.250, 0.150],
        petal: YELLOW_RAY,
        disc: [0.560, 0.360, 0.030],
        seed: [0.120, 0.100, 0.060],
        disc_share: 0.30,
        bloom: [110.0, 122.0, 148.0, 165.0],
        leaf_cure: [170.0, 205.0],
    },
    Forb {
        code: "WYAM",
        name: "mule's ears",
        leaves: 10,
        leaf_m: 0.35,
        leaf_w_m: 0.10,
        lean: [0.15, 0.55],
        stems: 6,
        stem_m: 0.55,
        head_m: 0.09,
        head: Head::Disc { rays: 15 },
        crown_m: 0.30,
        leaf: [0.055, 0.115, 0.045],
        leaf_dry: LEAF_DRY,
        petal: YELLOW_RAY,
        disc: [0.500, 0.340, 0.030],
        seed: [0.110, 0.090, 0.050],
        disc_share: 0.30,
        bloom: [140.0, 152.0, 175.0, 190.0],
        leaf_cure: [200.0, 235.0],
    },
    Forb {
        code: "LUAR3",
        name: "silvery lupine",
        leaves: 24,
        leaf_m: 0.08,
        leaf_w_m: 0.035,
        lean: [0.5, 1.1],
        stems: 8,
        stem_m: 0.50,
        head_m: 0.14,
        head: Head::Spike,
        crown_m: 0.25,
        leaf: LEAF_SILVER,
        leaf_dry: LEAF_DRY,
        petal: [0.170, 0.090, 0.380],
        disc: [0.170, 0.090, 0.380],
        seed: [0.200, 0.180, 0.100],
        disc_share: 0.0,
        bloom: [150.0, 162.0, 185.0, 205.0],
        leaf_cure: [215.0, 250.0],
    },
    Forb {
        code: "SPMU2",
        name: "Munro's globemallow",
        leaves: 22,
        leaf_m: 0.05,
        leaf_w_m: 0.035,
        lean: [0.6, 1.2],
        stems: 8,
        stem_m: 0.45,
        head_m: 0.12,
        head: Head::Spike,
        crown_m: 0.22,
        leaf: [0.110, 0.140, 0.100],
        leaf_dry: LEAF_DRY,
        petal: [0.620, 0.190, 0.045],
        disc: [0.620, 0.190, 0.045],
        seed: [0.250, 0.180, 0.100],
        disc_share: 0.0,
        bloom: [130.0, 145.0, 185.0, 215.0],
        leaf_cure: [230.0, 260.0],
    },
    Forb {
        code: "TRDU",
        name: "yellow salsify",
        leaves: 8,
        leaf_m: 0.25,
        leaf_w_m: 0.012,
        lean: [0.2, 0.6],
        stems: 3,
        stem_m: 0.60,
        head_m: 0.08,
        head: Head::Disc { rays: 0 },
        crown_m: 0.12,
        leaf: [0.070, 0.120, 0.075],
        leaf_dry: LEAF_DRY,
        petal: [0.620, 0.470, 0.040],
        disc: [0.620, 0.470, 0.040],
        // the seed head: a pale globe of pappus bristles, 7 to 10 cm, very visible in June
        seed: [0.520, 0.500, 0.430],
        disc_share: 1.0,
        bloom: [130.0, 140.0, 165.0, 190.0],
        leaf_cure: [185.0, 215.0],
    },
    Forb {
        code: "ACMI2",
        name: "western yarrow",
        leaves: 14,
        leaf_m: 0.12,
        leaf_w_m: 0.02,
        lean: [0.3, 0.9],
        stems: 4,
        stem_m: 0.45,
        head_m: 0.07,
        head: Head::Umbel,
        crown_m: 0.15,
        leaf: [0.075, 0.120, 0.065],
        leaf_dry: LEAF_DRY,
        petal: [0.680, 0.670, 0.600],
        disc: [0.600, 0.580, 0.480],
        seed: [0.300, 0.250, 0.170],
        disc_share: 0.0,
        bloom: [150.0, 165.0, 210.0, 240.0],
        leaf_cure: [240.0, 275.0],
    },
    Forb {
        code: "HEAN3",
        name: "common sunflower",
        leaves: 14,
        leaf_m: 0.18,
        leaf_w_m: 0.12,
        lean: [0.6, 1.0],
        stems: 4,
        stem_m: 1.20,
        head_m: 0.11,
        head: Head::Disc { rays: 17 },
        crown_m: 0.25,
        leaf: [0.055, 0.110, 0.045],
        leaf_dry: LEAF_DRY,
        petal: YELLOW_RAY,
        disc: [0.060, 0.040, 0.020],
        seed: [0.080, 0.070, 0.050],
        disc_share: 0.40,
        bloom: [175.0, 195.0, 245.0, 275.0],
        leaf_cure: [270.0, 295.0],
    },
    Forb {
        code: "GEVI2",
        name: "sticky geranium",
        leaves: 16,
        leaf_m: 0.12,
        leaf_w_m: 0.09,
        lean: [0.4, 1.0],
        stems: 8,
        stem_m: 0.45,
        head_m: 0.035,
        head: Head::Disc { rays: 0 },
        crown_m: 0.22,
        leaf: [0.055, 0.110, 0.045],
        leaf_dry: [0.200, 0.110, 0.070],
        petal: [0.430, 0.160, 0.360],
        disc: [0.430, 0.160, 0.360],
        seed: [0.150, 0.120, 0.070],
        disc_share: 1.0,
        bloom: [150.0, 165.0, 200.0, 225.0],
        leaf_cure: [250.0, 280.0],
    },
];

/// Herb habitats the grass layer maps its profiles to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Habitat {
    /// Valley floor and foothill benches: sagebrush steppe and bunchgrass (1,300-1,900 m).
    SteppeBench,
    /// Moist bottoms and riparian edges.
    WetBottom,
    /// Saline flats.
    SalineFlat,
    /// Openings in Gambel oak and mountain shrubland (1,500-2,300 m).
    OakUnderstory,
    /// Subalpine and montane meadows (above about 2,100 m).
    MontaneMeadow,
}

/// Forb set of a habitat: share of herb plants that are forbs, and up to 4 forbs with their
/// share of forb plants. Shares from the ESD production shares in
/// `layers/ecology/data/composition.csv` (forb stratum 0.08 to 0.15 of herb production,
/// balsamroot the largest named forb on the benches), turned into plant counts; the split
/// among the named forbs beyond balsamroot is UNVERIFIED (README "Composition").
pub fn forb_set(h: Habitat) -> (f32, [(&'static str, f32); 4]) {
    match h {
        Habitat::SteppeBench => (0.10, [("BASA3", 0.35), ("SPMU2", 0.25), ("TRDU", 0.20), ("ACMI2", 0.20)]),
        Habitat::WetBottom => (0.08, [("HEAN3", 0.35), ("ACMI2", 0.35), ("TRDU", 0.15), ("SPMU2", 0.15)]),
        Habitat::SalineFlat => (0.04, [("SPMU2", 0.45), ("HEAN3", 0.35), ("TRDU", 0.10), ("ACMI2", 0.10)]),
        Habitat::OakUnderstory => (0.13, [("BASA3", 0.30), ("WYAM", 0.25), ("LUAR3", 0.25), ("ACMI2", 0.20)]),
        Habitat::MontaneMeadow => (0.25, [("WYAM", 0.25), ("LUAR3", 0.30), ("GEVI2", 0.25), ("ACMI2", 0.20)]),
    }
}

pub fn forb_index(code: &str) -> usize {
    FORBS.iter().position(|f| f.code == code).unwrap_or_else(|| panic!("unknown forb {code}"))
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// State of a forb population on a date at an elevation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct State {
    /// Share of flowering stems that are up (0 in winter).
    pub up: f32,
    /// Share of heads open (flowering), gone to seed, and still in bud; they sum to the share
    /// of stems that are up (0 in winter).
    pub bloom: f32,
    pub seed: f32,
    pub bud: f32,
    /// Share of leaves dried.
    pub leaf_dry: f32,
    /// Leaf reflectance today (green and dry mixed by `leaf_dry`).
    pub leaf: [f32; 3],
}

/// Bloom state on day of year `doy` at elevation `elev_m`. Dates shift by
/// [`DAYS_PER_100M`] per 100 m above [`REF_ELEV_M`] (earlier below).
pub fn state(f: &Forb, doy: f32, elev_m: f32) -> State {
    let d = doy - (elev_m - REF_ELEV_M) / 100.0 * DAYS_PER_100M;
    let [b0, b1, b2, b3] = f.bloom;
    let open = smoothstep(b0, b1, d) * (1.0 - smoothstep(b2, b3, d));
    // stems are up from two weeks before the first flowers; seed heads stand until the
    // leaves have dried and fall over a month later
    let up = smoothstep(b0 - 14.0, b0, d) * (1.0 - smoothstep(f.leaf_cure[1] + 20.0, f.leaf_cure[1] + 50.0, d));
    let past = smoothstep(b1, b3, d);
    let bloom = open * up;
    let seed = (up - bloom).max(0.0) * past;
    let bud = (up - bloom - seed).max(0.0);
    // leaves: dormant (dry) before green-up a month before bloom, dry again after leaf_cure
    let green = smoothstep(b0 - 40.0, b0 - 20.0, d) * (1.0 - smoothstep(f.leaf_cure[0], f.leaf_cure[1], d));
    let leaf_dry = 1.0 - green;
    let leaf = std::array::from_fn(|c| f.leaf[c] * green + f.leaf_dry[c] * leaf_dry);
    State { up, bloom, seed, bud, leaf_dry, leaf }
}

/// Mean reflectance of a forb's visible head area today (open flowers, seed heads and
/// buds by their shares; buds are green and small), and the head area per plant (m^2,
/// projected on a plane facing the head, open heads full size, seed heads 0.6, buds 0.2).
pub fn head_mean(f: &Forb, s: &State) -> ([f32; 3], f32) {
    let a1 = match f.head {
        Head::Spike => f.head_m * f.head_m * 0.25,
        _ => std::f32::consts::FRAC_PI_4 * f.head_m * f.head_m,
    } * f.stems as f32;
    let open: [f32; 3] = std::array::from_fn(|c| f.petal[c] * (1.0 - f.disc_share) + f.disc[c] * f.disc_share);
    let (wo, ws, wb) = (s.bloom, s.seed * 0.6, s.bud * 0.2);
    let w = wo + ws + wb;
    if w <= 1e-6 {
        return ([0.0; 3], 0.0);
    }
    let rgb = std::array::from_fn(|c| (open[c] * wo + f.seed[c] * ws + f.leaf[c] * wb) / w);
    (rgb, a1 * w)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn balsamroot_has_gone_to_seed_by_late_june_at_the_bench() {
        let f = &FORBS[forb_index("BASA3")];
        let may = state(f, 130.0, 1500.0);
        let june = state(f, 176.0, 1500.0);
        assert!(may.bloom > 0.9, "{may:?}");
        assert!(june.bloom < 0.05 && june.seed > 0.5, "{june:?}");
        // higher up it blooms later
        let high = state(f, 160.0, 2300.0);
        assert!(high.bloom > state(f, 160.0, 1500.0).bloom);
    }

    #[test]
    fn shares_sum_to_one() {
        for h in [Habitat::SteppeBench, Habitat::WetBottom, Habitat::SalineFlat, Habitat::OakUnderstory, Habitat::MontaneMeadow] {
            let (_, set) = forb_set(h);
            let s: f32 = set.iter().map(|x| x.1).sum();
            assert!((s - 1.0).abs() < 1e-4, "{h:?} {s}");
            for (c, _) in set {
                forb_index(c);
            }
        }
    }

    #[test]
    fn winter_is_dormant() {
        for f in FORBS {
            let s = state(f, 15.0, 1500.0);
            assert!(s.bloom + s.seed + s.bud < 0.01 && s.leaf_dry > 0.99, "{} {s:?}", f.code);
        }
    }
}
