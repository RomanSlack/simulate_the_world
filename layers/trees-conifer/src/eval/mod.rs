//! Evaluation only: architecture statistics and orthographic side renders of
//! growth@2 trees, ported from spike S5c (`arch.rs`, `render.rs`) so the
//! S5b/S5c realism score (`layers/trees-conifer/eval/score.py`) runs on the
//! crate's own output. Nothing here feeds back into growth or is hashed.

pub mod arch;
pub mod render;

/// Needle model and shoot clumping used for leaf area and the render's shoot
/// widths (S5c values; sources in the layer README).
#[derive(Clone, Copy, Debug)]
pub struct Optics {
    /// One-sided (projected) needle area per metre of foliated shoot, m^2:
    /// growth@3's measured value (Sanchez, Hughes and Smith 2016), used for
    /// leaf area, the render's shoot widths and growth@3's sapwood alike.
    pub needle_area_per_m: f64,
    /// Shoot silhouette to total needle area ratio (STAR), sun and shade shoots.
    pub star_sun: f64,
    pub star_shade: f64,
    /// Total / projected needle area (Kaufmann et al. 1982).
    pub total_over_proj: f64,
    /// Pipe-model tip radius used for the sapwood diagnostic, m.
    pub tip_radius_m: f64,
}

impl Default for Optics {
    fn default() -> Optics {
        Optics {
            needle_area_per_m: crate::growth::v3::NEEDLE_AREA_PER_M,
            star_sun: 0.28,
            star_shade: 0.28,
            total_over_proj: 3.21,
            tip_radius_m: 0.0012,
        }
    }
}
