//! snow-ice: measured snow cover for the world date, refined below data resolution
//! (layers/snow-ice/README.md; snow-ice-0001; world date: ADR 0020, proposed).
//!
//! - [`SnowField`]: the field built by `pipeline/snow/build.py` for one instant
//!   (`$STW_DATA/derived/snow-ice/field/v1/<YYYYMMDDTHHMM>/`): region texture (SNODAS-driven,
//!   1/120 deg) and global texture (IMS 4 km, Northern Hemisphere).
//! - [`SnowIce`]: the `snow_ice.cover` compute pass (reads `vis.depth`, writes
//!   `snow_ice.surface`: rgb = cover x albedo x terrain's Lambert weights, a = cover).
//! - CPU twins of the sub-data cover ([`cover_fine`], [`Octaves`]) and the albedo
//!   ([`albedo`]) for tests.

pub mod field;
pub mod pass;

pub use field::{FieldSample, SnowField, field_dir};
pub use pass::{Emergent, GROUND, PASS_NAME, SURFACE, SnowFrameInput, SnowIce};

use stw_procgen_core::LayerSeed;
use stw_procgen_core::noise3::{LatticePoint3, OctaveSeed3, gnoise3, octave_seed3};

/// ADR 0015 layer id.
pub const LAYER_ID: u16 = 13;
/// Generator version of the sub-data cover noise (bump when its look changes).
pub const GENERATOR_VERSION: u32 = 1;
/// Natural Present world seed (same constant as `stw-clouds`).
pub const NP_WORLD_SEED: u64 = 0x4e50_3139_3931_2030;

/// Fresh snow albedo, linear, at 630 / 550 / 445 nm (ADR 0016 channels). Pure snow is above
/// 0.98 from 400 to 600 nm and about 0.97 at 650 nm (Wiscombe and Warren 1980, grain radius
/// 50 to 100 um); a few tens of ppb of soot take 0.01 to 0.03 off in the blue first (Warren
/// and Wiscombe 1980). Mid-latitude new snow, visible broadband: 0.90 to 0.95 (Warren 1982).
pub const ALBEDO_FRESH: [f32; 3] = [0.94, 0.955, 0.96];
/// Albedo as the ageing factor F_age reaches 1: BATS takes the visible albedo down by 20%
/// (Dickinson et al. 1993, alpha_vis = alpha_0 (1 - 0.2 F_age)); impurities darken the blue
/// most, grain growth the red (near-infrared side) a little.
pub const ALBEDO_AGED: [f32; 3] = [0.76, 0.765, 0.75];
/// F_age = age / (age + TAU_DAYS): half of the ageing in 5 days (BATS non-dimensional age at
/// cold temperatures grows about 0.1 to 0.3 per day; tau 5 days is the middle; unfitted).
pub const AGE_TAU_DAYS: f32 = 5.0;

/// Snow albedo for an age in days (CPU twin of the shader).
pub fn albedo(age_days: f32) -> [f32; 3] {
    let f = age_days.max(0.0) / (age_days.max(0.0) + AGE_TAU_DAYS);
    std::array::from_fn(|c| ALBEDO_FRESH[c] + (ALBEDO_AGED[c] - ALBEDO_FRESH[c]) * f)
}

/// Half width of the cover threshold transition (in units of the cell's ground fraction).
pub const THRESHOLD_HALF_WIDTH: f32 = 0.04;
/// Shedding (snow-ice-0002): on slopes from `SLOPE_START_DEG` to `SLOPE_FULL_DEG` the expected
/// cover falls from F to F (1 - `SHED`), at any F. Slopes above about 50 to 60 degrees release
/// new snow as sluffs and rarely carry a continuous cover (McClung and Schaerer 2006, The
/// Avalanche Handbook: most slab avalanches start on 30 to 45 degrees, steeper slopes sluff
/// continuously); ledges and cracks keep some, so not all of it (0.8, unfitted: bench/snow
/// `dark_share` on steep faces is the check). Before snow-ice-0002 this was a shift of the
/// noise threshold that never acted on fully covered cells, so cliffs stayed white.
pub const SHED: f32 = 0.8;
pub const SLOPE_START_DEG: f32 = 40.0;
pub const SLOPE_FULL_DEG: f32 = 60.0;
/// Depth-difference span for the shading normal (px).
pub const NORMAL_SPAN_PX: f32 = 2.0;
/// Snow surface micro-relief (snow-ice-0002): height h = sum over octaves of
/// `RELIEF_A_M` lambda^`RELIEF_H` gnoise3, wavelengths 0.25 m (w = 6) to 2^(`RELIEF_W_MAX` - 8) m
/// (16 m). Fresh wind-affected snow: ripples and small sastrugi of centimetres over decimetres,
/// drift undulations of decimetres over metres (Filhol and Sturm 2015, Snow bedforms: a review,
/// J. Geophys. Res. Earth Surf. 120: ripples decimetres long and centimetres high, dunes and
/// sastrugi metres long and decimetres high).
/// 0.02 m at 1 m with H = 0.8 gives about 2 to 3 degrees of slope per octave and 5 to 6
/// degrees RMS over the band: a first cut, unfitted (bench/snow `snow_texture` is the check).
pub const RELIEF_A_M: f32 = 0.02;
pub const RELIEF_H: f32 = 0.8;
pub const RELIEF_W_MAX: u32 = 12;
/// Offset of the relief lattice from the cover noise's (2^-8 m units), so they are independent.
/// About 400 km: ECEF in these units stays under 1.75e9, inside i32.
pub const RELIEF_LATTICE_OFFSET: [i32; 4] = [100_003_007, 73_000_133, -91_000_211, 0];

/// Drift tails behind emergent grass tufts (ADR 0038 amendment 1), as multiples of the tuft's
/// height above the snow H. Range from the snow-fence literature: equilibrium lee drifts of
/// about 30 H for 50% porous fences 0.8 to 3.8 m tall (Tabler, J. Glaciol., Wyoming fences)
/// and the 35 H design rule (Tabler 2003, Controlling Blowing and Drifting Snow). A 20 cm
/// tuft can reach equilibrium in one storm: storage capacity Qc / H^2.2 = 3 + 4P + 44P^2 -
/// 60P^3 t/m (Tabler; 8.5 at porosity P 0.5, about 5.4 at a tuft's P 0.75) gives about 0.16
/// t/m, a small share of a storm's drift transport. But a tuft is a narrow 3-D porous body:
/// flow diverts round it, which fences do not allow, and no measured tuft drift was found. So
/// the length is taken from the low part of the 0 to 35 H range: 12 H, capped at TAIL_MAX_M.
/// An assumption to climb against references.
pub const TAIL_K: f32 = 12.0;
pub const TAIL_MAX_M: f32 = 3.0;
/// Peak tail depth over H: equilibrium fence drifts reach about 1.2 H (Tabler, Wyoming data);
/// a porous tuft's narrow tail is taken at a third of that (assumption).
pub const TAIL_DEPTH: f32 = 0.4;
/// Mound around the tuft's base, over H (assumption).
pub const MOUND_DEPTH: f32 = 0.3;
/// The drift height map baked once per grass anchor: DRIFT_N^2 cells of DRIFT_CELL_M (about
/// 41 m each side of the anchor), Rgba16Float (height in r).
pub const DRIFT_N: u32 = 1024;
pub const DRIFT_CELL_M: f32 = 0.08;
/// Drift shading fades with distance like the drawn tufts (grass.slang SNOW_R0_M, SNOW_R1_M).
pub const DRIFT_FADE_M: [f32; 2] = [5.0, 40.0];

/// Sparkle (snow-ice-0007): specular ice facets that mirror the sun.
/// - Facet density per m^2 of snow surface. UNVERIFIED estimate: fresh snow grains of about
///   0.5 to 1 mm (precipitation particles and decomposing forms, Fierz et al. 2009, The
///   International Classification for Seasonal Snow on the Ground) give about 1e6 grains per
///   m^2 in the top layer; a few flat faces each. To climb against close-up references.
/// - Facet normals: GGX around the snow normal, alpha 0.6 (broad: grains lie every way;
///   assumption).
/// - Fresnel F0 of ice (n = 1.31): ((n - 1) / (n + 1))^2 = 0.0184.
/// - Half-vector bin: the sun's angular diameter, 0.0093 rad: a facet glints while the sun's
///   disc reflects into the eye.
pub const SPARKLE_FACETS_PER_M2: f32 = 3.0e6;
pub const SPARKLE_ALPHA: f32 = 0.6;
pub const ICE_F0: f32 = 0.0184;
pub const SPARKLE_BIN_RAD: f32 = 0.0093;
/// Crowns hold intercepted snow for this many days after the last snowfall of at least
/// `pipeline/snow` FRESH_MM (3 mm SWE), unloading linearly (ADR 0038; Hedstrom and Pomeroy
/// 1998 measured unloading over days; 2 days is a first cut).
pub const INTERCEPT_DAYS: f32 = 2.0;
/// RMS of `gnoise3` values (measured by `tests/cover.rs::gnoise3_rms`).
pub const GNOISE3_RMS: f32 = 0.3046;

/// Sub-data noise octaves: wavelengths 2^(w - 8) m, w = 6 (0.25 m, rocks and tussocks through
/// thin cover) to 17 (512 m, drifts and scoured ridges). Amplitude grows as lambda^0.35: snow
/// depth is fractal with dimension 2.3 to 2.5 below a break at 15 to 40 m (Deems et al. 2006,
/// lidar, Colorado), i.e. weaker growth above it; one exponent is a first cut, unfitted.
pub const OCT_W: std::ops::RangeInclusive<u32> = 6..=17;
pub const OCT_EXPONENT: f32 = 0.35;

/// Octave seeds and amplitudes of the sub-data cover noise.
#[derive(Clone, Debug)]
pub struct Octaves {
    pub w: Vec<u32>,
    pub amp: Vec<f32>,
    pub seed: Vec<OctaveSeed3>,
}

impl Octaves {
    pub fn new() -> Self {
        let ls = LayerSeed::new(NP_WORLD_SEED, LAYER_ID, GENERATOR_VERSION, 3);
        // Coarse to fine: the shader stops once the coarse octaves have decided a pixel.
        let w: Vec<u32> = OCT_W.rev().collect();
        let amp = w.iter().map(|&w| 2f32.powf((w as f32 - 8.0) * OCT_EXPONENT)).collect();
        let seed = w.iter().map(|&w| octave_seed3(&ls, w, 0)).collect();
        Octaves { w, amp, seed }
    }

    /// Normalized noise z (unit variance over the kept octaves) and the share of the
    /// standard deviation the footprint keeps (CPU twin of the shader loop).
    pub fn z(&self, p: &LatticePoint3, foot_m: f32) -> (f32, f32) {
        let (mut z, mut kept, mut all) = (0.0f32, 0.0f32, 0.0f32);
        for i in 0..self.w.len() {
            let lambda = 2f32.powf(self.w[i] as f32 - 8.0);
            let m = ((lambda / foot_m - 2.0) * 0.5).clamp(0.0, 1.0);
            all += self.amp[i] * self.amp[i];
            if m > 0.0 {
                z += self.amp[i] * m * gnoise3(p, self.w[i], &self.seed[i]).v;
                kept += (self.amp[i] * m).powi(2);
            }
        }
        if kept <= 0.0 {
            return (0.0, 0.0);
        }
        (z / GNOISE3_RMS / kept.sqrt(), (kept / all).sqrt())
    }
}

impl Default for Octaves {
    fn default() -> Self {
        Self::new()
    }
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Logistic approximation of the normal CDF (shader `phi`).
pub fn phi(z: f32) -> f32 {
    0.5 + 0.5 * (0.851 * z).tanh()
}

/// Cover of one point from the cell's ground fraction `f`, the normalized noise `zn`, the
/// kept share `keep` and the cosine of the slope (CPU twin of the shader). On steep ground the
/// expected cover is f (1 - SHED steep), and the footprint mean is that (rule 4 per slope).
pub fn cover_fine(f: f32, zn: f32, keep: f32, cos_slope: f32) -> f32 {
    let (c0, c1) = (SLOPE_START_DEG.to_radians().cos(), SLOPE_FULL_DEG.to_radians().cos());
    let steep = ((c0 - cos_slope) / (c0 - c1)).clamp(0.0, 1.0);
    let f = f.clamp(0.0, 1.0) * (1.0 - SHED * steep);
    if f <= 0.0 || f >= 1.0 || keep <= 1e-3 {
        return f;
    }
    let t = phi(zn);
    let fine = smoothstep(t - THRESHOLD_HALF_WIDTH, t + THRESHOLD_HALF_WIDTH, f);
    f + (fine - f) * keep
}
