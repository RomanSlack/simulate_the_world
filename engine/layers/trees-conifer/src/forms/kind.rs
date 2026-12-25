//! The one record a conifer species study hands to its collector: every number the live engine
//! holds about a conifer kind, in one place, on `std` alone, so that a form file tests with
//! `rustc --test` (swarm rules, 2026-12-24). The collector copies the numbers to near.rs
//! `CONIFERS`, shoots.rs `habit`, `specs` and `HEIGHTS`, and the shaders' tables; the stand's
//! test `forms_match` holds the engine to them.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConiferKind {
    pub name: &'static str,
    /// USDA PLANTS symbol.
    pub symbol: &'static str,
    // ---- where and how big (map.rs) ----
    /// Height of trees over 12.7 cm DBH in the Wasatch, 10th, 50th and 90th percentile (m).
    pub height_m: (f32, f32, f32),
    /// Elevation belt (m): lower limit, core from, core to, upper limit.
    pub belt_m: (f32, f32, f32, f32),
    // ---- crown (near.rs) ----
    /// Median crown radius of a tree h m tall: width.0 h^width.1 (m).
    pub width: (f32, f32),
    /// Outline z^a (1 - z)^b, z from the crown base (0) to the top (1): (a, b).
    pub profile: (f32, f32),
    /// Largest crown radius gained per metre below the tip: 0.4 for spires, 1 to 2 for round tops.
    pub tip_slope: f32,
    /// Height of the lowest live boughs over tree height: slim forest tree, stand tree,
    /// open-grown tree, bushy young or stunted tree.
    pub base: [f32; 4],
    /// Whorl spacing (m) of a grown tree; branches per whorl (min, max).
    pub whorl_m: f32,
    pub per_whorl: (u32, u32),
    /// Branch angle above horizontal at the top and at the base of the crown (deg).
    pub angle_top: f32,
    pub angle_base: f32,
    /// Chance that a branch is missing, at the crown base and at the top.
    pub missing: (f32, f32),
    /// Dead stubs below the live crown: 0 clean bole, 1 stubs to the ground.
    pub stubs: f32,
    /// Stem diameter at breast height over tree height.
    pub dbh_over_h: f32,
    /// Stems from the ground (min, max). The grower makes one today; junipers need more.
    pub stems: (u32, u32),
    // ---- boughs (shoots.rs `habit`) ----
    /// Extra sag toward the tip and upturn of the last third (rad, at the crown base).
    pub sag: f32,
    pub lift: f32,
    /// Spacing of side twigs along a bough (m).
    pub spacing: f32,
    /// Share of side twigs that hang (spruce curtains).
    pub hang: f32,
    /// Length of a bough's outer end that carries needles (m).
    pub live_m: f32,
    // ---- needles (shoots.rs `specs`) ----
    /// Needle length and width (m). Juniper: length and width of one scale leaf spray element.
    pub needle_m: f32,
    pub needle_w_m: f32,
    /// Needles per metre of twig.
    pub needles_per_m: f32,
    /// Angle between needle and twig (deg).
    pub needle_deg: f32,
    /// How strongly needles comb to the upper side: 0 all round, 1 flat.
    pub comb: f32,
    /// 1 round or four-sided needle, 0 flat.
    pub round: f32,
    // ---- optics, linear Rec.709 ----
    /// Needle reflectance above and below (without gloss), transmittance.
    pub needle_refl: [f32; 3],
    pub needle_under: [f32; 3],
    pub needle_trans: [f32; 3],
    /// Bark of old wood, the inner bark that shows in cracks and flakes, young twigs, cones.
    pub bark: [f32; 3],
    pub bark_inner: [f32; 3],
    pub twig: [f32; 3],
    pub cone: [f32; 3],
    /// Depth of the bark's furrows (m) on a stem of 30 cm.
    pub furrow_m: f32,
    /// Cone length (m), 0 where cones do not show from outside; 1 stands on the bough, 0 hangs.
    pub cone_m: f32,
    pub cone_up: f32,
}

impl ConiferKind {
    /// Median crown radius (m) of a tree `h` m tall.
    pub fn radius_m(&self, h: f32) -> f32 {
        self.width.0 * h.powf(self.width.1)
    }
}
