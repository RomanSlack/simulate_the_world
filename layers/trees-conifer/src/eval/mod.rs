//! Evaluation only: architecture statistics and orthographic side renders of
//! growth@2 trees, ported from spike S5c (`arch.rs`, `render.rs`) so the
//! S5b/S5c realism score (`layers/trees-conifer/eval/score.py`) runs on the
//! crate's own output. Nothing here feeds back into growth or is hashed.

pub mod arch;
pub mod render;

/// Needle model and shoot clumping used for leaf area and the render's shoot
/// widths (sources in the layer README).
#[derive(Clone, Copy, Debug)]
pub struct Optics {
    /// One-sided (projected) needle area per metre of foliated shoot, m^2:
    /// growth@3's measured value (Sanchez, Hughes and Smith 2016), used for
    /// leaf area, the render's shoot widths and growth@3's sapwood alike.
    pub needle_area_per_m: f64,
    /// Shoot silhouette (spherical mean) per unit one-sided needle area: 0.439
    /// for subalpine fir sun shoots, measured on the same shoots as
    /// `needle_area_per_m` (Sanchez, Hughes and Smith 2016, their "STAR"; it
    /// is relative to projected area, because a mean silhouette over
    /// all-sided area cannot exceed 0.25). Smith, Schoettle and Cui 1991
    /// (STAR 0.20 of total, total/projected 2.5) give 12% more.
    pub star_proj: f64,
    /// Capsule diameter per unit of mean silhouette width, 4 / pi: a capsule
    /// of diameter d seen from a random direction covers (pi / 4) d per metre
    /// of length, so d = (4 / pi) x silhouette per metre matches the shoot's
    /// spherical mean silhouette (trees-conifer-0010). 1.0 draws the bare
    /// silhouette width.
    pub capsule_per_silhouette: f64,
    /// S5c's ruler (all trees-conifer-0002 and 0009 scores): width = this
    /// STAR x one-sided area x `total_over_proj` (0.28 drew 3.0 cm per
    /// shoot). `None` uses the measured ruler above (1.87 cm).
    pub legacy_star_total: Option<f64>,
    /// Total / projected needle area (Kaufmann et al. 1982).
    pub total_over_proj: f64,
    /// Pipe-model tip radius used for the sapwood diagnostic, m.
    pub tip_radius_m: f64,
}

impl Optics {
    /// Drawn width (capsule diameter) of a foliated shoot, m.
    pub fn shoot_width_m(&self) -> f64 {
        match self.legacy_star_total {
            Some(star) => star * self.needle_area_per_m * self.total_over_proj,
            None => self.capsule_per_silhouette * self.star_proj * self.needle_area_per_m,
        }
    }
}

impl Default for Optics {
    fn default() -> Optics {
        Optics {
            needle_area_per_m: crate::growth::v3::NEEDLE_AREA_PER_M,
            star_proj: 0.439,
            capsule_per_silhouette: 4.0 / std::f64::consts::PI,
            legacy_star_total: None,
            total_over_proj: 3.21,
            tip_radius_m: 0.0012,
        }
    }
}
