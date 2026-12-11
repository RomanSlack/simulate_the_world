//! `trees-conifer/growth@3` (trees-conifer-0009): growth@2's frozen engine
//! with a new subalpine fir table. Only table values change, so the engine,
//! the state encoding (`TCG2` layout) and the determinism rules are
//! growth@2's; the `SimId` (`growth@3`) keeps the states apart. Once merged
//! this table is FROZEN like v1 and v2: a behaviour change is `v4`.
//!
//! Changes against growth@2 (sources in the layer README):
//! - one measured needle area per metre of shoot, [`NEEDLE_AREA_PER_M`],
//!   used by growth (stem area) and by evaluation (leaf area, render widths);
//! - stem and branch cross-sections from the foliage they carry at
//!   Kaufmann et al. 1982's subalpine fir basal-area ratio
//!   ([`LEAF_AREA_PER_STEM_AREA`], growth@2's `la_sa` path) instead of
//!   growth@1's fixed area per shoot tip (`d01-ba437`, kept on both seed
//!   sets). New shoots keep growth@1's 1.2 mm minimum radius;
//! - captured-neighbour foliage 306 -> 918 mm per voxel
//!   ([`NEIGHBOR_FOLIAGE_MM`], refitted on growth@3 grow-stands).

use super::v2::{self, Member, Neighbor, Species, Stand};

/// One-sided (projected) needle area per metre of foliated shoot, m^2.
/// Sanchez, Hughes and Smith 2016 (J. Plant Ecol. 9:762), sun shoots of
/// subalpine fir at treeline, Snowy Range WY: 16.7 cm^2 projected on about
/// 5 cm of current-year shoot carrying 101 needles (20.2 needles/cm).
/// Brodersen, Germino and Smith 2006 (Arct. Antarct. Alp. Res. 38:34): 34.0
/// cm^2 per 10 cm of 1-year shoot on mature sun shoots, same range, agrees.
pub const NEEDLE_AREA_PER_M: f64 = 0.0334;

/// Stem cross-section from the foliage it carries, m^2 of one-sided needle
/// area per cm^2: Kaufmann, Edminster and Troendle 1982 (USDA FS RM-238,
/// table 2) measured total needle area = 0.437 x basal area (cm^2) for
/// subalpine fir at Fraser EF, Colorado (n = 12, R^2 0.975), with total /
/// projected needle area 3.21: 0.437 / 3.21 = 0.1361, used as 0.136 (the
/// value tested in `d01-ba437`). It is basal area, heartwood included, not
/// sapwood (AF sapwood carries 1.88 m^2 total needle area per cm^2,
/// Kaufmann and Troendle 1981), so it sizes the trunk, not the sapwood.
pub const LEAF_AREA_PER_STEM_AREA: f64 = 0.136;

/// Captured neighbour foliage, mm of shoot per 0.2 m voxel inside each
/// neighbour's crown cone (radius = its farthest node). Fitted with
/// `conifer-eval compare` (centre tree of a 5x5 growth@3 grow-stand, 80
/// years) on two stands: segments error +6.4% at 2.5 m spacing, -34.6% at
/// 3.5 m (mean |error| 21%; growth@2's 306 gives +57.9% and -16.4%, mean 37%).
/// Height within 1.5% at every value tested. No single density fits both
/// spacings: the uniform cone is the limit, not the constant (README).
pub const NEIGHBOR_FOLIAGE_MM: u32 = 918;

/// growth@3's pinned subalpine fir table.
pub fn subalpine_fir() -> Species {
    Species {
        needle_area_per_m: NEEDLE_AREA_PER_M,
        la_sa: LEAF_AREA_PER_STEM_AREA,
        neighbor_foliage_mm: NEIGHBOR_FOLIAGE_MM,
        ..v2::subalpine_fir()
    }
}

/// A stand grown with growth@3's table.
pub fn stand(members: &[Member], neighbors: Vec<Neighbor>, years_total: u16) -> Stand {
    Stand::with_species(members, neighbors, years_total, subalpine_fir())
}

/// Decode a growth@3 state: growth@2's encoding, then growth@3's table. The
/// light grid depends only on the voxel size, roots and neighbours, which
/// growth@3 does not change, so the rebuilt grid is the same.
pub fn decode_state(b: &[u8]) -> Result<Stand, String> {
    let mut st = v2::decode_state(b)?;
    let sp = subalpine_fir();
    if sp.voxel_um != st.sp.voxel_um {
        return Err("growth@3 must keep growth@2's voxel".into());
    }
    st.sp = sp;
    Ok(st)
}
