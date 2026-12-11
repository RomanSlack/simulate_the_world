//! `trees-conifer/growth@4` (trees-conifer-0011): growth@2's engine with a
//! new subalpine fir table and four engine switches that are off in growth@1
//! to growth@3 (a test pins that). The state encoding (`TCG2` layout) and the
//! determinism rules are growth@2's; the `SimId` (`growth@4`) keeps the
//! states apart. Once merged this table is FROZEN like v1 to v3: a behaviour
//! change is `v5`.
//!
//! Changes against growth@3 (climb and sources in the layer README and
//! `experiments.jsonl`, tags `c*`, `p*`, `q*`, `n*`):
//! - light extinction from the measured needle area: [`TAU_STEP_MM`];
//! - lateral shoot caps fall with depth below the leader tip
//!   ([`CAP_TOP_PM`], [`CAP_DEEP_PM`], [`CAP_DEPTH_MM`]);
//! - the new-shoot minimum radius thickens only that twig
//!   (`tip_floor_local`), so stems are sized from foliage alone at
//!   Kaufmann et al. 1982's basal-area ratio, as growth@3 intended;
//! - shoot direction noise 2.5x growth@1's on lateral orders ([`JITTER`]);
//! - leader potential x1.1 ([`LEADER_PM`]), up to 6 internodal branches and
//!   3 to 6 whorl buds;
//! - captured neighbours as trees-conifer-0010's candidate `k09`, refitted on
//!   growth@4 trees (foliage from crown-outline area, open-grown radius back
//!   in time, receding crown base, 1.2x spread).

use super::v2::{self, Member, Neighbor, Species, Stand};

/// Light model step, mm of foliated shoot per voxel column per table step.
/// growth@1's 64 mm was derived from 0.05 m^2 of needle area per m of shoot
/// (one step = tau 0.0237 with a 0.04 m^2 voxel footprint and k x clumping
/// 0.3); with the measured 0.0334 the same optical depth takes
/// 64 x 0.05 / 0.0334 = 95.8 mm (`d02`, `p01`, `c01`).
pub const TAU_STEP_MM: u64 = 96;

/// Lateral cap multiplier at the leader tip, per mille (90 mm/yr for a
/// first-order shoot), falling linearly to [`CAP_DEEP_PM`] (36 mm/yr) at
/// [`CAP_DEPTH_MM`] below it and flat deeper. Judgment fitted on the climb
/// set (`c15` to `c23`, `c58`): lateral extension falling with depth in the
/// crown is the general conifer pattern, but no subalpine fir numbers were
/// retrieved (UNVERIFIED magnitudes).
pub const CAP_TOP_PM: i64 = 1500;
pub const CAP_DEEP_PM: i64 = 600;
pub const CAP_DEPTH_MM: i64 = 7000;

/// Shoot direction noise per order (growth@1: 0.03, 0.06, 0.10, 0.12; S5
/// judgment). 2.5x on the lateral orders spreads foliage out of each
/// branch's plane (`c06` to `c08`, `c79` to `c84`); judgment, no source.
pub const JITTER: [f64; 4] = [0.03, 0.15, 0.25, 0.30];

/// Leader potential, per mille of S5's curve (a calibrated estimate, not a
/// published site curve): height/FVS 0.71 -> 0.75 with this table (`c58`).
pub const LEADER_PM: i64 = 1100;

/// Captured neighbour foliage per m^2 of crown-outline area, mm of shoot
/// (the deposit rule): growth@4 trees carry 0.87 to 1.01 mm per mm^2 of r^2
/// from age 30 to 80, open grown and in 2.5 m and 3.5 m stands alike
/// (`conifer-eval nbprofile --base growth@4`), about 0.95 / pi = 0.30 mm per
/// mm^2 of crown area (growth@3: 0.20, trees-conifer-0010).
pub const NEIGHBOR_MASS_MM_PER_M2: u64 = 300_000;

/// Open-grown crown-outline radius by age, (years, mm): mean of 4 growth@4
/// open-grown firs (`conifer-eval nbprofile --base growth@4 --n 1`). Flat
/// past 80 years (not measured beyond).
pub const NEIGHBOR_R_OPEN: &[(i64, i64)] = &[(0, 0), (10, 109), (20, 350), (30, 818), (40, 1396), (50, 1852), (60, 2175), (70, 2454), (80, 2707)];

/// Captured crown base, per mille of height: clamp(this - 1000 r / r_open(age),
/// 100, 600). Read off growth@4 grow-stands (not fitted on segments): with
/// the crown base taken as the height below which 5% of the foliage sits,
/// base / height + r / r_open is 1.00 to 1.03 at 2.5 m and 3.5 m spacing
/// from 40 to 80 years (mean 1.008). trees-conifer-0010 read 800 on growth@3
/// from the lowest foliated shoot.
pub const NEIGHBOR_BASE_C0_PM: i64 = 1000;

/// Captured foliage spread over a cone this many per mille of the outline
/// radius: growth@4 farthest node over outline radius is 1.10 open grown and
/// 1.15 to 1.25 in 2.5 m stands (growth@3: 1.11 and 1.20).
pub const NEIGHBOR_SPREAD_PM: i64 = 1200;

/// growth@4's pinned subalpine fir table.
pub fn subalpine_fir() -> Species {
    Species {
        tau_step_mm: TAU_STEP_MM,
        cap_top_pm: CAP_TOP_PM,
        cap_deep_pm: CAP_DEEP_PM,
        cap_depth_mm: CAP_DEPTH_MM,
        tip_floor_local: true,
        jitter: JITTER,
        leader_pm: LEADER_PM,
        internodal_max: 6,
        whorl_extra: 3,
        neighbor_mass_mm_per_m2: NEIGHBOR_MASS_MM_PER_M2,
        neighbor_r_open: NEIGHBOR_R_OPEN,
        neighbor_base_c0_pm: NEIGHBOR_BASE_C0_PM,
        neighbor_spread_pm: NEIGHBOR_SPREAD_PM,
        ..super::v3::subalpine_fir()
    }
}

/// A stand grown with growth@4's table.
pub fn stand(members: &[Member], neighbors: Vec<Neighbor>, years_total: u16) -> Stand {
    Stand::with_species(members, neighbors, years_total, subalpine_fir())
}

/// Decode a growth@4 state: growth@2's encoding, then growth@4's table. The
/// light grid depends only on the voxel size, roots and neighbours, which
/// growth@4 does not change, so the rebuilt grid is the same.
pub fn decode_state(b: &[u8]) -> Result<Stand, String> {
    let mut st = v2::decode_state(b)?;
    let sp = subalpine_fir();
    if sp.voxel_um != st.sp.voxel_um {
        return Err("growth@4 must keep growth@2's voxel".into());
    }
    st.sp = sp;
    Ok(st)
}
