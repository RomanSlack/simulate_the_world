//! Species and profile tables (grass-0002 v1). Numbers and sources: README "Species".
//!
//! A **profile** is a grass community type the layer draws: the four species slots of a
//! clump draw, the clump density and the interspace ground. Ecology's community field picks
//! the profile per point ([`profile_shares`]); the species mix per profile follows ecology's
//! ESD production shares (`layers/ecology/data/composition.csv`, `ssurgo_esd`) turned into
//! plant counts by plant size (README). Densities and ground colours are placeholders until
//! ecology publishes `class_t24` and the herb stratum (ecology-0006, -0008).

/// Matches `Species` in shaders/grass.slang (144 bytes). Grasses first, then the forbs of
/// `stw_flowers` (from index [`FORB_BASE`]).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SpeciesGpu {
    pub green: [f32; 4],
    pub cured: [f32; 4],
    pub head: [f32; 4],
    pub shape: [f32; 4],
    pub lean: [f32; 4],
    /// (leaves, culms or flowering stems, involute, kind: 0 grass, 1 forb | head code << 4)
    pub count: [u32; 4],
    /// Forbs: rgb petal reflectance, w share of stems in flower today.
    pub bloom: [f32; 4],
    /// Forbs: rgb disc (flower centre) reflectance, w head diameter or spike length (m).
    pub disc: [f32; 4],
    /// Forbs: rgb seed head reflectance, w share of stems gone to seed (the rest of the
    /// stems that are up are in bud); x of `shape`-like data: see shaders/grass.slang.
    pub seed: [f32; 4],
}

/// Index of the first forb in the GPU species table.
pub const FORB_BASE: usize = 8;

/// Matches `Profile` in shaders/grass.slang (112 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ProfileGpu {
    pub cum: [u32; 4],
    pub ids: [u32; 4],
    pub t24: [u32; 4],
    pub ground: [f32; 4],
    pub canopy: [f32; 4],
    pub geom: [f32; 4],
    /// rgb: change of `canopy` per unit change of every species' cured share (the canopy's
    /// cured vs green patches); w: 0.
    pub cure: [f32; 4],
    /// rgb: mean visible reflectance of the slot-0 (carpet-forming) species' clumps; w: its
    /// mean share of clumps (the patch field moves it between 0 and about 1).
    pub carpet: [f32; 4],
    /// Forbs: cumulative weights (1/65536) and GPU species ids of up to 4 forbs.
    pub forb_cum: [u32; 4],
    pub forb_ids: [u32; 4],
    /// rgb: mean visible forb plant reflectance (leaves and heads by area); w: flower head
    /// area per forb plant today (m^2, open and seed heads).
    pub forb: [f32; 4],
    /// rgb: mean head reflectance (open, seed and bud by area); w: forb share of clumps.
    pub forb_head: [f32; 4],
}

#[derive(Clone, Copy, Debug)]
pub struct Species {
    pub code: &'static str,
    pub name: &'static str,
    /// Green leaf reflectance (linear Rec.709) and transmittance scale.
    pub green: [f32; 3],
    pub green_t: f32,
    /// Cured leaf reflectance (this season's leaves once dry).
    pub cured: [f32; 3],
    /// Phenology at the reference elevation (`stw_flowers::REF_ELEV_M`, shifted with
    /// elevation like the forbs): green-up, curing start, fully cured (day of year).
    pub pheno: [f32; 3],
    /// Share of leaves that are standing dead from earlier seasons (weathered grey,
    /// [`WEATHERED`]) while the plant is green; all old and new leaves weather toward it
    /// over winter.
    pub old: f32,
    /// Colour of the curing phase (cheatgrass turns red-purple before straw), or `cured`.
    pub turning: [f32; 3],
    /// Culm and seed head reflectance.
    pub head: [f32; 3],
    /// Leaf length, culm length, blade width, basal (tuft) radius, metres.
    pub leaf_m: f32,
    pub culm_m: f32,
    pub width_m: f32,
    pub base_r_m: f32,
    /// Lean from vertical (rad, min and max), tip droop factor, crown radius (m).
    pub lean: [f32; 2],
    pub droop: f32,
    pub crown_r_m: f32,
    pub leaves: u32,
    pub culms: u32,
    /// Leaves rolled into threads (involute): shaded as cylinders.
    pub involute: bool,
}

const GREEN: [f32; 3] = [0.060, 0.105, 0.050];
const GLAUCOUS: [f32; 3] = [0.075, 0.115, 0.055];
// Cured grass, linear sRGB albedo. Dry grass spectra (USGS splib07, ECOSTRESS) rise steeply
// from blue to red with low blue (about 0.1 at 450 nm); 0.36, 0.28, 0.10 is a hand
// band-average of those published curves, NOT yet integrated from the library files (open
// task). v6-v7 used 0.42, 0.35, 0.21 (b* 19): half the chroma of the reference fields.
const STRAW: [f32; 3] = [0.36, 0.28, 0.10];
/// Standing dead leaves and culms of earlier seasons: weathered to a near-neutral grey
/// (CIELAB about 55 / 1 / 6). grass-0004: the dated Salt Lake bench photos have ground-band
/// chroma C* 4 to 19 (median per band) against 22 to 31 in the engine; bunchgrasses carry
/// much standing dead (FEIS PSSP6: "large amounts of standing dead material").
pub const WEATHERED: [f32; 3] = [0.254, 0.226, 0.192];

pub const SPECIES: &[Species] = &[
    Species { code: "PSSP6", name: "bluebunch wheatgrass", green: GLAUCOUS, green_t: 0.09, cured: STRAW, pheno: [75.0, 170.0, 205.0], old: 0.35, turning: STRAW, head: [0.327, 0.260, 0.093], leaf_m: 0.40, culm_m: 0.75, width_m: 0.003, base_r_m: 0.07, lean: [0.25, 0.70], droop: 0.9, crown_r_m: 0.24, leaves: 110, culms: 14, involute: false },
    Species { code: "POSE", name: "Sandberg bluegrass", green: GREEN, green_t: 0.08, cured: [0.392, 0.310, 0.115], pheno: [60.0, 140.0, 165.0], old: 0.25, turning: [0.392, 0.310, 0.115], head: [0.370, 0.290, 0.104], leaf_m: 0.10, culm_m: 0.32, width_m: 0.0012, base_r_m: 0.025, lean: [0.30, 0.90], droop: 0.8, crown_r_m: 0.06, leaves: 30, culms: 8, involute: true },
    Species { code: "ACHY", name: "Indian ricegrass", green: GREEN, green_t: 0.08, cured: [0.370, 0.290, 0.104], pheno: [70.0, 160.0, 190.0], old: 0.30, turning: [0.370, 0.290, 0.104], head: [0.414, 0.330, 0.131], leaf_m: 0.28, culm_m: 0.45, width_m: 0.0015, base_r_m: 0.05, lean: [0.15, 0.50], droop: 0.6, crown_r_m: 0.15, leaves: 60, culms: 20, involute: true },
    Species { code: "HECO26", name: "needle-and-thread", green: [0.065, 0.105, 0.055], green_t: 0.08, cured: STRAW, pheno: [70.0, 160.0, 190.0], old: 0.30, turning: STRAW, head: [0.381, 0.300, 0.110], leaf_m: 0.25, culm_m: 0.55, width_m: 0.0015, base_r_m: 0.04, lean: [0.20, 0.60], droop: 0.9, crown_r_m: 0.12, leaves: 40, culms: 12, involute: true },
    Species { code: "LECI4", name: "basin wildrye", green: [0.080, 0.120, 0.085], green_t: 0.10, cured: [0.327, 0.260, 0.093], pheno: [80.0, 200.0, 240.0], old: 0.30, turning: [0.327, 0.260, 0.093], head: [0.305, 0.250, 0.088], leaf_m: 0.75, culm_m: 1.60, width_m: 0.009, base_r_m: 0.18, lean: [0.15, 0.45], droop: 0.7, crown_r_m: 0.45, leaves: 66, culms: 30, involute: false },
    Species { code: "DISP", name: "saltgrass", green: GREEN, green_t: 0.09, cured: STRAW, pheno: [100.0, 240.0, 280.0], old: 0.15, turning: STRAW, head: [0.327, 0.270, 0.099], leaf_m: 0.14, culm_m: 0.20, width_m: 0.0025, base_r_m: 0.12, lean: [0.10, 0.60], droop: 0.3, crown_r_m: 0.15, leaves: 70, culms: 4, involute: false },
    Species { code: "SPAI", name: "alkali sacaton", green: GREEN, green_t: 0.08, cured: STRAW, pheno: [100.0, 210.0, 260.0], old: 0.30, turning: STRAW, head: [0.348, 0.280, 0.104], leaf_m: 0.35, culm_m: 0.75, width_m: 0.003, base_r_m: 0.08, lean: [0.20, 0.60], droop: 0.7, crown_r_m: 0.20, leaves: 60, culms: 16, involute: true },
    // Cheatgrass (annual, introduced; dominant in the current state of the Salt Lake
    // benches): germinates in autumn, green March to May, heads in May, turns red-purple
    // late May to early June, straw by mid June (FEIS Bromus tectorum; USDA PLANTS BRTE).
    // Many fine tillers, drooping open panicles: drawn as small dense tufts.
    Species { code: "BRTE", name: "cheatgrass", green: [0.070, 0.115, 0.055], green_t: 0.09, cured: [0.400, 0.330, 0.200], pheno: [55.0, 140.0, 170.0], old: 0.10, turning: [0.300, 0.160, 0.150], head: [0.400, 0.330, 0.210], leaf_m: 0.10, culm_m: 0.32, width_m: 0.0028, base_r_m: 0.08, lean: [0.25, 0.80], droop: 0.6, crown_r_m: 0.16, leaves: 24, culms: 32, involute: false },
];

#[derive(Clone, Copy, Debug)]
pub struct Profile {
    pub name: &'static str,
    /// (species code, share of clumps) for up to 4 slots. Slot 0 is the carpet former: its
    /// share follows a planet-fixed patch field (patches of it, not an even sprinkle).
    pub slots: [(&'static str, f32); 4],
    /// Clumps per m^2.
    pub density: f32,
    /// Interspace ground reflectance (soil, crust, litter).
    pub ground: [f32; 3],
    /// Share of the ground in bare openings (no clumps), 0.5 to 10 m across.
    pub gap: f32,
    /// Forb habitat (`stw_flowers`).
    pub habitat: stw_flowers::Habitat,
}

pub const NUM_PROFILES: usize = 4;

/// Dry surface of the bench loams: 10YR 5/2 (greyish brown; CIELAB 51 / 2 / 8; v1 of
/// grass-0004 used 10YR 6/2, which rendered near white in the sun next to the grass),
/// the usual dry colour of Wasatch Front bench soil surfaces in NRCS official series
/// descriptions (series not checked one by one: UNVERIFIED). v13 used 10YR 5/3 (0.22,
/// 0.18, 0.125), browner than every bare patch in the dated photos.
const BENCH_SOIL: [f32; 3] = [0.240, 0.192, 0.150];

pub const PROFILES: [Profile; NUM_PROFILES] = [
    Profile { name: "drained flats and benches: cheatgrass and bunchgrass steppe", slots: [("BRTE", 0.45), ("PSSP6", 0.30), ("POSE", 0.17), ("HECO26", 0.08)], density: 16.0, ground: BENCH_SOIL, gap: 0.12, habitat: stw_flowers::Habitat::SteppeBench },
    Profile { name: "moist bottoms: basin wildrye", slots: [("LECI4", 0.45), ("DISP", 0.25), ("SPAI", 0.20), ("POSE", 0.10)], density: 6.0, ground: [0.14, 0.11, 0.065], gap: 0.05, habitat: stw_flowers::Habitat::WetBottom },
    Profile { name: "saline flats: saltgrass", slots: [("DISP", 0.50), ("SPAI", 0.30), ("LECI4", 0.10), ("POSE", 0.10)], density: 8.0, ground: [0.25, 0.22, 0.15], gap: 0.30, habitat: stw_flowers::Habitat::SalineFlat },
    Profile { name: "oak and shrub understory", slots: [("BRTE", 0.35), ("PSSP6", 0.35), ("POSE", 0.18), ("HECO26", 0.12)], density: 12.0, ground: [0.22, 0.18, 0.14], gap: 0.08, habitat: stw_flowers::Habitat::OakUnderstory },
];

/// Profile shares (0..255) of an ecology community, by its BpS name. Communities the layer
/// does not draw (forest, barren, water) get none.
pub fn community_profile(name: &str) -> Option<(usize, u8)> {
    let n = name.to_ascii_lowercase();
    if n.contains("riparian") {
        Some((1, 255))
    } else if n.contains("greasewood") || n.contains("salt desert") {
        Some((2, 255))
    } else if n.contains("sagebrush") || n.contains("semi-desert grassland") || n.contains("shrub-steppe") || n.contains("meadow") || n.contains("grassland") {
        Some((0, 255))
    } else if n.contains("gambel oak") || n.contains("foothill shrubland") || n.contains("mountain mahogany") {
        Some((3, 255))
    } else {
        None
    }
}

pub fn species_index(code: &str) -> usize {
    SPECIES.iter().position(|s| s.code == code).unwrap_or_else(|| panic!("unknown species {code}"))
}

/// Standard deviation of the integer patch field `field8` in grass.slang: four value-noise
/// octaves of uniform corner bytes (sd 255 / sqrt(12) = 73.6), bilinear (mean squared weight
/// (2/3)^2), weighted 2, 2, 2, 1 over 7: 73.6 x 2/3 x sqrt(13) / 7 = 25.3. Checked by
/// `field_sd_matches` below.
pub const FIELD_SD: f32 = 25.3;

/// Inverse of the standard normal CDF (Acklam's rational approximation, |error| < 1.2e-9
/// over (0, 1); plenty for a threshold in 1/256 steps).
pub fn probit(p: f32) -> f32 {
    let p = (p as f64).clamp(1e-6, 1.0 - 1e-6);
    let a = [-3.969683028665376e1, 2.209460984245205e2, -2.759285104469687e2, 1.383577518672690e2, -3.066479806614716e1, 2.506628277459239];
    let b = [-5.447609879822406e1, 1.615858368580409e2, -1.556989798598866e2, 6.680131188771972e1, -1.328068155288572e1];
    let c = [-7.784894002430293e-3, -3.223964580411365e-1, -2.400758277161838, -2.549732539343734, 4.374664141464968, 2.938163982698783];
    let d = [7.784695709041462e-3, 3.224671290700398e-1, 2.445134137142996, 3.754408661907416];
    let q = if p < 0.02425 {
        let q = (-2.0 * p.ln()).sqrt();
        (((((c[0] * q + c[1]) * q + c[2]) * q + c[3]) * q + c[4]) * q + c[5]) / ((((d[0] * q + d[1]) * q + d[2]) * q + d[3]) * q + 1.0)
    } else if p > 1.0 - 0.02425 {
        let q = (-2.0 * (1.0 - p).ln()).sqrt();
        -(((((c[0] * q + c[1]) * q + c[2]) * q + c[3]) * q + c[4]) * q + c[5]) / ((((d[0] * q + d[1]) * q + d[2]) * q + d[3]) * q + 1.0)
    } else {
        let q = p - 0.5;
        let r = q * q;
        (((((a[0] * r + a[1]) * r + a[2]) * r + a[3]) * r + a[4]) * r + a[5]) * q / (((((b[0] * r + b[1]) * r + b[2]) * r + b[3]) * r + b[4]) * r + 1.0)
    };
    q as f32
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// What a grass's leaves look like on day `doy` at `elev_m`: (share of leaves not green,
/// their mean reflectance). Before green-up and after curing every leaf is dry; dry leaves
/// are this season's cured colour (through the turning colour while curing) mixed with the
/// weathered standing dead, which takes over through winter.
pub fn leaf_state(s: &Species, doy: f32, elev_m: f32) -> (f32, [f32; 3]) {
    let d = doy - (elev_m - stw_flowers::REF_ELEV_M) / 100.0 * stw_flowers::DAYS_PER_100M;
    let [g0, c0, c1] = s.pheno;
    let green_up = smoothstep(g0 - 10.0, g0 + 25.0, d);
    let curing = smoothstep(c0, c1, d);
    // growing season: new leaves green except the old share; curing turns them
    let green = green_up * (1.0 - curing) * (1.0 - s.old);
    let dry = 1.0 - green;
    // the dry part: old (weathered) leaves, plus this season's leaves as they cure; after
    // about 90 days past full curing this season's leaves weather too
    let new_cured = green_up * curing * (1.0 - s.old) * (1.0 - smoothstep(c1 + 30.0, c1 + 120.0, d));
    let turn = smoothstep(c0, c0 + 0.5 * (c1 - c0), d) * (1.0 - smoothstep(c0 + 0.5 * (c1 - c0), c1 + 5.0, d));
    let cured_now: [f32; 3] = std::array::from_fn(|c| s.cured[c] + (s.turning[c] - s.cured[c]) * turn);
    let rgb = std::array::from_fn(|c| {
        if dry <= 1e-6 {
            WEATHERED[c]
        } else {
            (cured_now[c] * new_cured + WEATHERED[c] * (dry - new_cured).max(0.0)) / dry
        }
    });
    (dry, rgb)
}

/// GPU species: the grasses on `doy` at `elev_m`, then the forbs of `stw_flowers`.
pub fn species_gpu(doy: f32, elev_m: f32) -> Vec<SpeciesGpu> {
    assert!(SPECIES.len() <= FORB_BASE);
    let mut v: Vec<SpeciesGpu> = SPECIES
        .iter()
        .map(|s| {
            let (dry, rgb) = leaf_state(s, doy, elev_m);
            SpeciesGpu {
                green: [s.green[0], s.green[1], s.green[2], s.green_t],
                cured: [rgb[0], rgb[1], rgb[2], dry],
                head: [s.head[0], s.head[1], s.head[2], 0.0],
                shape: [s.leaf_m, s.culm_m, s.width_m, s.base_r_m],
                lean: [s.lean[0], s.lean[1], s.droop, s.crown_r_m],
                count: [s.leaves, s.culms, s.involute as u32, 0],
                ..Default::default()
            }
        })
        .collect();
    v.resize(FORB_BASE, SpeciesGpu::default());
    for f in stw_flowers::FORBS {
        let st = stw_flowers::state(f, doy, elev_m);
        v.push(SpeciesGpu {
            green: [st.leaf[0], st.leaf[1], st.leaf[2], 0.08],
            cured: [st.leaf[0], st.leaf[1], st.leaf[2], 0.0],
            head: [f.leaf[0], f.leaf[1], f.leaf[2], f.disc_share],
            shape: [f.leaf_m, f.stem_m, f.leaf_w_m, f.crown_m * 0.4],
            lean: [f.lean[0], f.lean[1], 0.2, f.crown_m],
            count: [f.leaves, f.stems, (st.up * 1000.0).round() as u32, 1 | (f.head.code() << 4)],
            bloom: [f.petal[0], f.petal[1], f.petal[2], st.bloom],
            disc: [f.disc[0], f.disc[1], f.disc[2], f.head_m],
            seed: [f.seed[0], f.seed[1], f.seed[2], st.seed],
        });
    }
    v
}

/// Mean leaf reflectance a clump shows: leaves (green and dry) and culms by their counts.
fn clump_parts(s: &Species, doy: f32, elev_m: f32) -> ([f32; 3], [f32; 3]) {
    let (dry, rgb) = leaf_state(s, doy, elev_m);
    let nl = s.leaves as f32 * s.leaf_m * s.width_m;
    let nc = s.culms as f32 * s.culm_m * s.width_m * 0.45 * 1.4;
    let refl = std::array::from_fn(|c| {
        let leaf = s.green[c] * (1.0 - dry) + rgb[c] * dry;
        (leaf * nl + s.head[c] * nc) / (nl + nc)
    });
    // d(clump_reflectance) / d(dry share)
    let slope = std::array::from_fn(|c| (rgb[c] - s.green[c]) * nl / (nl + nc));
    (refl, slope)
}

/// Mean visible reflectance of a forb plant today: leaves and heads by area (heads stand on
/// top and count double: they are what a grazing view sees first).
fn forb_parts(f: &stw_flowers::Forb, doy: f32, elev_m: f32) -> ([f32; 3], f32, [f32; 3]) {
    let st = stw_flowers::state(f, doy, elev_m);
    let (head, ha) = stw_flowers::head_mean(f, &st);
    let la = f.leaves as f32 * f.leaf_m * f.leaf_w_m * 0.6;
    let w = la + 2.0 * ha;
    (std::array::from_fn(|c| (st.leaf[c] * la + head[c] * 2.0 * ha) / w), ha, head)
}

/// GPU profiles; `cell_area_m2` is the level-26 placement cell area near the camera.
pub fn profiles_gpu(cell_area_m2: f64, doy: f32, elev_m: f32) -> Vec<ProfileGpu> {
    PROFILES
        .iter()
        .map(|p| {
            let mut cum = [0u32; 4];
            let mut ids = [0u32; 4];
            let total: f32 = p.slots.iter().map(|s| s.1).sum();
            let mut acc = 0.0f32;
            let (mut r, mut h, mut t, mut lean, mut round) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
            let mut refl = [0.0f32; 3];
            let mut cure = [0.0f32; 3];
            let mut wsum = 0.0f32;
            let mut carpet = [0.0f32; 4];
            for (k, (code, share)) in p.slots.iter().enumerate() {
                acc += share / total;
                cum[k] = ((acc * 65536.0).round() as u32).min(65536);
                let i = species_index(code);
                ids[k] = i as u32;
                let s = &SPECIES[i];
                let wk = share / total;
                // area-weighted means: a big clump covers more ground
                let a = s.crown_r_m * s.crown_r_m;
                r += wk * s.crown_r_m;
                h += wk * a * s.leaf_m * 0.8;
                t += wk * s.green_t;
                lean += wk * 0.5 * (s.lean[0] + s.lean[1]) * (1.0 + 0.5 * s.droop);
                round += wk * s.involute as u32 as f32;
                let (cr, cs) = clump_parts(s, doy, elev_m);
                if k == 0 {
                    carpet = [cr[0], cr[1], cr[2], wk];
                }
                for c in 0..3 {
                    refl[c] += wk * a * cr[c];
                    cure[c] += wk * a * cs[c];
                }
                wsum += wk * a;
            }
            cum[3] = 65536;
            // the forbs of the profile's habitat
            let (fshare, fset) = stw_flowers::forb_set(p.habitat);
            let mut forb_cum = [0u32; 4];
            let mut forb_ids = [0u32; 4];
            let (mut fr, mut fha, mut fhd) = ([0.0f32; 3], 0.0f32, [0.0f32; 3]);
            let mut facc = 0.0f32;
            for (k, (code, share)) in fset.iter().enumerate() {
                facc += share;
                forb_cum[k] = ((facc * 65536.0).round() as u32).min(65536);
                let i = stw_flowers::forb_index(code);
                forb_ids[k] = (FORB_BASE + i) as u32;
                let (rgb, ha, head) = forb_parts(&stw_flowers::FORBS[i], doy, elev_m);
                for c in 0..3 {
                    fr[c] += share * rgb[c];
                    fhd[c] += share * ha * head[c];
                }
                fha += share * ha;
            }
            forb_cum[3] = 65536;
            let fhd = fhd.map(|v| if fha > 1e-6 { v / fha } else { 0.0 });
            let p24 = (p.density as f64 * cell_area_m2 / 4.0 * 16_777_216.0).round() as u32;
            // carpet: the slot-0 colour relative to the profile mean, so the canopy can move
            // between the two with the patch field
            ProfileGpu {
                cum,
                ids,
                // gap threshold on the patch field: below it no clump grows (share p.gap of
                // the ground, before the soft 8-unit ramp)
                t24: [p24, (round >= 0.5) as u32, (fshare * 65536.0).round() as u32, (127.5 + FIELD_SD * probit(p.gap)).round().clamp(0.0, 255.0) as u32],
                ground: [p.ground[0], p.ground[1], p.ground[2], p.density],
                canopy: [refl[0] / wsum, refl[1] / wsum, refl[2] / wsum, 0.5],
                geom: [r, h / wsum, t, lean],
                cure: [cure[0] / wsum, cure[1] / wsum, cure[2] / wsum, 0.0],
                // w: carpet threshold: slot 0 where the carpet field is above it (share wk)
                carpet: [carpet[0], carpet[1], carpet[2], 127.5 + FIELD_SD * probit(1.0 - carpet[3])],
                forb_cum,
                forb_ids,
                forb: [fr[0], fr[1], fr[2], fha],
                forb_head: [fhd[0], fhd[1], fhd[2], fshare],
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cheatgrass_is_cured_by_late_june_and_green_in_april() {
        let s = &SPECIES[species_index("BRTE")];
        assert!(leaf_state(s, 176.0, 1400.0).0 > 0.95);
        assert!(leaf_state(s, 110.0, 1400.0).0 < 0.2);
        // red-purple around 1 June
        let (_, rgb) = leaf_state(s, 155.0, 1400.0);
        assert!(rgb[2] / rgb[1] > 0.6, "{rgb:?}");
    }

    #[test]
    fn bluebunch_is_partly_green_in_late_june() {
        let s = &SPECIES[species_index("PSSP6")];
        let (dry, _) = leaf_state(s, 176.0, 1400.0);
        assert!(dry > 0.35 && dry < 0.8, "{dry}");
    }

    /// Monte Carlo of the shader's integer field (value noise of uniform bytes, 4 octaves
    /// weighted 2, 2, 2, 1): its standard deviation is FIELD_SD.
    #[test]
    fn field_sd_matches() {
        let mut x = 0x1234_5678_9abc_def0u64;
        let mut rnd = || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        let n = 200_000;
        let (mut s1, mut s2) = (0.0f64, 0.0f64);
        for _ in 0..n {
            let mut v = 0.0;
            for w in [2.0, 2.0, 2.0, 1.0] {
                let t = [(rnd() % 256) as f64 / 256.0, (rnd() % 256) as f64 / 256.0];
                let c: Vec<f64> = (0..4).map(|_| (rnd() % 256) as f64).collect();
                let top = c[0] * (1.0 - t[0]) + c[1] * t[0];
                let bot = c[2] * (1.0 - t[0]) + c[3] * t[0];
                v += w * (top * (1.0 - t[1]) + bot * t[1]);
            }
            v /= 7.0;
            s1 += v;
            s2 += v * v;
        }
        let sd = (s2 / n as f64 - (s1 / n as f64).powi(2)).sqrt();
        assert!((sd as f32 - FIELD_SD).abs() < 0.6, "{sd}");
    }

    #[test]
    fn tables_fit_the_gpu() {
        let v = species_gpu(176.0, 1400.0);
        assert!(v.len() <= 16, "MAX_SPECIES in grass.slang");
        assert_eq!(std::mem::size_of::<SpeciesGpu>(), 144);
        assert_eq!(std::mem::size_of::<ProfileGpu>(), 192);
        let p = profiles_gpu(0.016, 176.0, 1400.0);
        assert!(p.iter().all(|p| p.forb_ids.iter().all(|&i| (i as usize) < v.len())));
    }
}
