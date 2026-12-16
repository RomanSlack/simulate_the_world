//! `trees-conifer/growth@5` (trees-conifer-0014): growth@4's table plus two
//! lateral-extension rules that are off in growth@1 to growth@4 (a test pins
//! that), toward the measured bullet-shaped subalpine fir crown (Ferrarese,
//! Affleck and Seielstad 2015; the 6 whole clean AF crown photos). The state
//! encoding (`TCG2` layout) and the determinism rules are growth@2's; the
//! `SimId` (`growth@5`) keeps the states apart. Once merged this table is
//! FROZEN like v1 to v4: a behaviour change is `v6`.
//!
//! Changes against growth@4 (climb and sources in the layer README and
//! `experiments.jsonl`, tags `u*` to `e*`, `n2-*`, `s1-*`, `s2-*`):
//! - first-order limb axes follow their own depth rule ([`LIMB_CAP_BY_DEPTH`]):
//!   extension rises from the leader tip to a peak 4 m down and falls to a
//!   near stop 8 m down, while their side shoots (orders 2 and 3) keep
//!   growth@4's linear depth rule and go on filling the limb. Shaded limbs
//!   lose apical control (the limb stops lengthening, its laterals do not);
//!   capping every order instead starves the lower crown of foliage (`u03`:
//!   lower-third gap 0.30 to 0.47);
//! - lateral extension falls once a shoot is far from the stem
//!   ([`CAP_BY_REACH`]): a limiting branch length, so the lower crown
//!   converges to one width instead of widening with branch age (cone).
//!
//! Magnitudes are judgment fitted on the 16-tree climb set and checked on a
//! second 16-tree set and on seed sets 1 and 2; no subalpine fir measurements
//! of lateral extension by depth or of a limiting branch length were found
//! (UNVERIFIED).

use super::v2::{self, Member, Neighbor, Species, Stand};

/// First-order limb axis cap multiplier by depth below the leader tip, (depth
/// mm, per mille), piecewise linear and flat outside (growth@4: x1.5 at the tip
/// falling linearly to x0.6 at 7 m, every lateral order). Climb `d02`.
pub const LIMB_CAP_BY_DEPTH: &[(i64, i64)] = &[(0, 1300), (4000, 1800), (8000, 300)];

/// Lateral cap multiplier (every lateral order) by horizontal distance of the
/// bud from the stem base, (mm, per mille): full extension to 2.2 m, x0.1 from
/// 2.7 m. growth@4's open-grown firs reach 2.2 to 2.5 m (95th percentile of
/// foliated shoots, 80 years). Climb `c01`, `d02`.
pub const CAP_BY_REACH: &[(i64, i64)] = &[(0, 1000), (2200, 1000), (2700, 100)];

/// growth@5's pinned subalpine fir table.
pub fn subalpine_fir() -> Species {
    Species { cap_table: LIMB_CAP_BY_DEPTH, cap_table_order1: true, reach_table: CAP_BY_REACH, ..super::v4::subalpine_fir() }
}

/// A stand grown with growth@5's table.
pub fn stand(members: &[Member], neighbors: Vec<Neighbor>, years_total: u16) -> Stand {
    Stand::with_species(members, neighbors, years_total, subalpine_fir())
}

/// Decode a growth@5 state: growth@2's encoding, then growth@5's table. The
/// light grid depends only on the voxel size, roots and neighbours, which
/// growth@5 does not change, so the rebuilt grid is the same.
pub fn decode_state(b: &[u8]) -> Result<Stand, String> {
    let mut st = v2::decode_state(b)?;
    let sp = subalpine_fir();
    if sp.voxel_um != st.sp.voxel_um {
        return Err("growth@5 must keep growth@2's voxel".into());
    }
    st.sp = sp;
    Ok(st)
}
