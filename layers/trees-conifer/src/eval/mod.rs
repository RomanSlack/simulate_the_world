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
    /// One-sided needle area per metre of foliated shoot, m^2 (S5 assumption).
    pub needle_area_per_m: f64,
    pub needle_len_m: f64,
    pub needle_w_m: f64,
    pub needles_per_m: f64,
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
            needle_area_per_m: 0.05,
            needle_len_m: 0.020,
            needle_w_m: 0.0014,
            needles_per_m: 1200.0,
            star_sun: 0.28,
            star_shade: 0.28,
            total_over_proj: 3.21,
            tip_radius_m: 0.0012,
        }
    }
}
