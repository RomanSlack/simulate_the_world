//! Ground recipes: the measured particle-size distribution and colours one patch of
//! ground is generated from. Today one hard-coded recipe (S10's Broads Fork talus,
//! the ground under the end of The Dive); the `soil` layer will publish a recipe per
//! map cell (README, contract request 3).

/// Grain kind (same numbering as S10's `ground.wgsl`; leaves, twigs and crust are not
/// ported yet).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Kind {
    Rock = 0,
    Sand = 1,
    Crumb = 5,
}

/// One sieve-curve octave: grains of b-axis size in [d/2, d].
#[derive(Clone, Copy, Debug)]
pub struct Octave {
    pub d: f64,
    pub kind: Kind,
    /// Boolean-model area cover of this octave alone.
    pub cover: f64,
    /// Height over b-axis size.
    pub h_ratio: f64,
    /// 0 = dome, 1 = faceted convex block.
    pub angular: f64,
    /// Dome exponent.
    pub pe: f64,
    pub elong: [f64; 2],
    /// Burial, as a fraction of the grain height scale.
    pub bury: [f64; 2],
}

#[derive(Clone, Copy, Debug)]
pub struct Lithology {
    pub name: &'static str,
    /// Fresh-rock linear sRGB albedo from the Munsell notation.
    pub rgb: [f64; 3],
    pub p: f64,
}

#[derive(Clone, Debug)]
pub struct GroundRecipe {
    pub name: &'static str,
    /// Sorted coarse to fine.
    pub octaves: Vec<Octave>,
    pub lith: Vec<Lithology>,
    /// Weathered rock surface: saturation and value factors on the fresh colour, and
    /// the per-clast value spread (S10 s02 and defaults).
    pub rock_sat: f64,
    pub rock_val: f64,
    pub rock_var: f64,
    /// Crustose lichen cover on rock faces.
    pub lichen: f64,
    /// Fine-earth colour (Munsell, linear sRGB) the composite of matrix, crumbs and
    /// sand must reproduce.
    pub fine_earth_rgb: [f64; 3],
}

/// S10 `sand_alb`: 80% quartz and feldspar, 20% lithic grains (no coating).
pub const SAND_MEAN: [f64; 3] = [0.8 * 0.42 + 0.2 * 0.10, 0.8 * 0.38 + 0.2 * 0.09, 0.8 * 0.32 + 0.2 * 0.08];

impl GroundRecipe {
    /// Alpine talus under Twin Peaks, Broads Fork cirque (40.6050 N, 111.7215 W),
    /// from `spikes/s10-ground-surface/sites.json` (every number there carries its
    /// source): Weibull d50 0.20 m, k 1.3 (Verdian et al. 2021, ESurf 9:1073), 95%
    /// fragment cover (SSURGO map unit 508207, Rock outcrop 90%), Big Cottonwood Fm
    /// lithologies from Macrostrat, Starley A horizon 10YR 5/3 (OSD), crumbs from the
    /// OSD structure, sand octaves from the SoilGrids sand fraction (subclass split
    /// UNVERIFIED), lichen cover 0.18 (UNVERIFIED estimate).
    pub fn talus_broads_fork() -> Self {
        let rock = |d: f64, cover: f64| Octave {
            d,
            kind: Kind::Rock,
            cover,
            h_ratio: 0.3,
            angular: 0.9,
            pe: 0.3,
            elong: [0.55, 0.9],
            bury: [0.0, 0.35],
        };
        let crumb = |d: f64, cover: f64| Octave {
            d,
            kind: Kind::Crumb,
            cover,
            h_ratio: 0.35,
            angular: 0.2,
            pe: 0.5,
            elong: [0.6, 0.95],
            bury: [0.1, 0.5],
        };
        let sand = |d: f64, cover: f64| Octave {
            d,
            kind: Kind::Sand,
            cover,
            h_ratio: 0.25,
            angular: 0.5,
            pe: 0.5,
            elong: [0.6, 0.95],
            bury: [0.1, 0.4],
        };
        GroundRecipe {
            name: "talus_broads_fork",
            octaves: vec![
                rock(1.0, 0.0943),
                rock(0.5, 0.3106),
                rock(0.25, 0.4454),
                rock(0.125, 0.4752),
                rock(0.0625, 0.4296),
                rock(0.03125, 0.326),
                rock(0.015625, 0.2015),
                rock(0.0078125, 0.1036),
                crumb(0.003, 0.35),
                sand(0.0015, 0.0436),
                crumb(0.0015, 0.28),
                sand(0.00075, 0.0764),
                sand(0.000375, 0.1091),
                sand(0.00019, 0.18),
                sand(0.0001, 0.1364),
            ],
            lith: vec![
                Lithology { name: "grayish red siltstone (10R 4/2)", rgb: [0.1612, 0.1022, 0.0927], p: 0.3 },
                Lithology { name: "olive/greenish gray shale (5Y 5/2)", rgb: [0.207, 0.1875, 0.1361], p: 0.2 },
                Lithology { name: "blue gray siltstone (5B 5/1)", rgb: [0.1609, 0.1934, 0.2131], p: 0.2 },
                Lithology { name: "tan quartzite (10YR 7/2)", rgb: [0.4765, 0.398, 0.3236], p: 0.3 },
            ],
            rock_sat: 0.5,
            rock_val: 0.8,
            rock_var: 0.36,
            lichen: 0.18,
            fine_earth_rgb: [0.2458, 0.1779, 0.1162],
        }
    }

    /// Matrix (fine earth between grains) albedo, solved so that the composite of
    /// matrix, crumbs and sand equals the measured fine-earth colour (S10 `load_site`).
    pub fn matrix_rgb(&self) -> [f64; 3] {
        let mut ab = [(1.0f64, 0.0f64); 3];
        for o in self.octaves.iter().rev() {
            let f = o.cover;
            for c in 0..3 {
                ab[c] = match o.kind {
                    Kind::Sand => ((1.0 - f) * ab[c].0, (1.0 - f) * ab[c].1 + f * SAND_MEAN[c]),
                    Kind::Crumb => ((1.0 - f) * ab[c].0 + f, (1.0 - f) * ab[c].1),
                    Kind::Rock => ab[c],
                };
            }
        }
        std::array::from_fn(|c| ((self.fine_earth_rgb[c] - ab[c].1) / ab[c].0).max(0.005))
    }

    /// Cumulative lithology probabilities.
    pub fn lith_cum(&self) -> Vec<f64> {
        let mut acc = 0.0;
        self.lith.iter().map(|l| {
            acc += l.p;
            acc
        })
        .collect()
    }
}

/// GPU and CPU per-octave constants, derived once from a recipe (S10 `load_site`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OctaveConst {
    pub d: f32,
    pub cell: f32,
    /// Occupancy per slot.
    pub occ: f32,
    pub h_ratio: f32,
    pub angular: f32,
    pub pe: f32,
    pub kind: u32,
    pub slots: u32,
    pub elong: [f32; 2],
    pub bury: [f32; 2],
    /// Upper bound of this octave's grain heights (m, before the footprint weight).
    pub hmax: f32,
}

/// Bound on a grain's shape height in units of its height scale: domes and blocks
/// reach at most 1.25 (`grain_shape`), crumbs' tilt adds up to 1.27x.
pub const SHAPE_MAX: f64 = 1.6;

pub fn octave_consts(r: &GroundRecipe) -> Vec<OctaveConst> {
    r.octaves
        .iter()
        .map(|o| {
            let f = o.cover.min(0.95);
            let em = 0.5 * (o.elong[0] + o.elong[1]);
            // outline area of a grain of nominal size d (ellipse of axes d/2 and e d/2,
            // log-uniform size in [d/2, d] gives a mean d^2 of 0.541 d^2)
            let area = std::f64::consts::FRAC_PI_4 * em * 0.9 * 0.541 * o.d * o.d;
            let cell = o.d;
            let per_cell = -(1.0 - f).ln() / area * cell * cell;
            let slots = (per_cell / 0.95).ceil().clamp(1.0, 4.0);
            let occ = (per_cell / slots).min(1.0);
            OctaveConst {
                d: o.d as f32,
                cell: cell as f32,
                occ: occ as f32,
                h_ratio: o.h_ratio as f32,
                angular: o.angular as f32,
                pe: o.pe as f32,
                kind: o.kind as u32,
                slots: slots as u32,
                elong: [o.elong[0] as f32, o.elong[1] as f32],
                bury: [o.bury[0] as f32, o.bury[1] as f32],
                hmax: (o.h_ratio * o.d * SHAPE_MAX) as f32,
            }
        })
        .collect()
}
