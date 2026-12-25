//! Species of the broadleaf layer: form and optics, with sources.
//!
//! Heights, crown proportions and leaf shapes are from the USDA Silvics of North America
//! (Burns and Honkala 1990, vol. 2: Hardwoods) and the USDA PLANTS fact sheets for each
//! species; Wasatch Front values are the lower half of the published ranges (semi-arid,
//! valley floor). Leaf optics are estimates from leaf spectra of temperate broadleaves
//! (LOPEX93, Hosgood et al. 1994; PROSPECT-5 runs at Cab 35 to 50 ug cm^-2): at the
//! render channels 630 / 550 / 445 nm (ADR 0016) a summer leaf reflects about
//! 0.05 / 0.12 / 0.04 and transmits about 0.04 / 0.10 / 0.02. Species differences
//! (yellow-green cottonwood, glaucous willow, dark glossy oak) are judged from field
//! guide descriptions and are PLACEHOLDERS until measured spectra or reference photos fit
//! them (trees-broadleaf README, Metrics).

/// Leaf blade shape drawn on the leaf cards (shader `leaf_mask`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum LeafShape {
    /// Broad triangular (deltoid) blade: Fremont cottonwood.
    Deltoid = 0,
    /// Narrow lance blade: narrowleaf cottonwood, willow.
    Lance = 1,
    /// Ovate leaflets of a pinnate leaf: box elder.
    Leaflet = 2,
    /// Deeply lobed blade: Gambel oak.
    Lobed = 3,
    /// Flat needle spray (a shoot with needles on both sides): conifer archetypes added
    /// through `ExtraTrees` (ADR 0026).
    Needles = 4,
}

impl LeafShape {
    /// Bare stalk below the drawn blade, over the blade's length. Cottonwood petioles are
    /// about as long as the blade, willow leaves nearly sit on the twig.
    pub fn petiole(self) -> f32 {
        match self {
            LeafShape::Deltoid => 0.6,
            LeafShape::Leaflet => 0.35,
            _ => 0.1,
        }
    }
}

/// One species' growth form and optics.
#[derive(Clone, Copy, Debug)]
pub struct Species {
    pub name: &'static str,
    /// USDA PLANTS symbol.
    pub symbol: &'static str,
    /// Mature height range on the valley floor (m).
    pub height_m: (f32, f32),
    /// Crown width over tree height.
    pub crown_w_over_h: f32,
    /// Height of the crown base (lowest live foliage) over tree height.
    pub crown_base: f32,
    /// Exponent of the crown envelope's vertical profile: 2 is an ellipsoid, higher is
    /// flatter topped and fuller sided.
    pub crown_top_exp: f32,
    /// Height of the first fork over tree height.
    pub fork: f32,
    /// Stems from the ground (min, max): multi-stemmed willow and box elder.
    pub stems: (u32, u32),
    /// Radius over which stems rise, over the crown radius (clonal ramets spread through
    /// the clump); 0: stems share one root collar.
    pub stem_spread: f32,
    /// Scaffold limbs at the fork (min, max).
    pub scaffolds: (u32, u32),
    /// Scaffold angle from vertical (deg).
    pub scaffold_deg: f32,
    /// Child branch angle from its parent (deg).
    pub child_deg: f32,
    /// Children per branch at each level.
    pub children: u32,
    /// Branching levels below the scaffolds.
    pub levels: u32,
    /// Bend of branch tips per metre (positive droops, negative turns up).
    pub droop: f32,
    /// Trunk diameter at breast height over tree height.
    pub dbh_over_h: f32,
    /// Leaf area index of the crown (leaf area over crown projected area).
    pub crown_lai: f32,
    pub leaf: LeafShape,
    /// Leaf length over the card edge.
    pub leaf_len: f32,
    /// Leaf reflectance and transmittance, linear Rec.709: medians of measured leaves
    /// (docs/research/measured-optics.md), the reflectance less 0.02 of cuticle gloss,
    /// which the shader adds itself.
    pub leaf_refl: [f32; 3],
    pub leaf_trans: [f32; 3],
    /// Lower side reflectance.
    pub leaf_under: [f32; 3],
    /// Blade length (m), width over length, and widest point along the blade.
    pub blade_m: f32,
    pub blade_w: f32,
    pub blade_at: f32,
    /// Bark albedo, linear.
    pub bark: [f32; 3],
    /// Depth of the bark furrows (0 smooth, 1 deeply furrowed).
    pub furrow: f32,
}

impl Species {
    /// Crown radius (m) of a tree `h` metres tall.
    pub fn crown_radius(&self, h: f32) -> f32 {
        0.5 * self.crown_w_over_h * h
    }

    /// Mean crown projected area (m^2) over the height range (uniform heights).
    pub fn mean_crown_area(&self) -> f32 {
        let (a, b) = self.height_m;
        // E[(k h)^2] for h uniform on [a, b].
        let k = 0.5 * self.crown_w_over_h;
        std::f32::consts::PI * k * k * (a * a + a * b + b * b) / 3.0
    }
}

/// Species ids (index into [`SPECIES`]).
pub const FREMONT_COTTONWOOD: u8 = 0;
pub const NARROWLEAF_COTTONWOOD: u8 = 1;
pub const BOX_ELDER: u8 = 2;
pub const PEACHLEAF_WILLOW: u8 = 3;
pub const GAMBEL_OAK: u8 = 4;

pub const COYOTE_WILLOW: u8 = 5;

/// Mountain species (proposed ADR 0113).
pub const QUAKING_ASPEN: u8 = 6;
pub const BIGTOOTH_MAPLE: u8 = 7;
pub const WATER_BIRCH: u8 = 8;
pub const CHOKECHERRY: u8 = 9;

/// Streamside species (proposed ADR 0129).
pub const REDOSIER_DOGWOOD: u8 = 10;
pub const THINLEAF_ALDER: u8 = 11;
/// Subalpine shores and wet meadows (`shore`, ADR 0107).
pub const DRUMMOND_WILLOW: u8 = 12;
/// Herbs from here on, nothing else may follow: fronds and palmate leaves from the ground (crown.rs
/// `grow_herb`; `SP_FERN` in aspen.slang is the same number).
pub const LADY_FERN: u8 = 13;
pub const THIMBLEBERRY: u8 = 14;
pub const COW_PARSNIP: u8 = 15;

pub const SPECIES: [Species; 16] = [
    // Populus fremontii: 12 to 25 m (Silvics: 40 to 80 ft; mature trees on Wasatch creeks
    // 15 to 25 m), broad open flat-topped crown,
    // a short massive trunk forking low into a few spreading limbs; deltoid coarse-toothed
    // leaves 5 to 7 cm, bright yellow-green, glossy; bark thick, deeply furrowed, grey.
    Species {
        name: "Fremont cottonwood",
        symbol: "POFR2",
        height_m: (15.0, 25.0),
        crown_w_over_h: 0.88,
        crown_base: 0.17,
        crown_top_exp: 3.0,
        fork: 0.17,
        stems: (1, 1),
        stem_spread: 0.0,
        scaffolds: (3, 5),
        scaffold_deg: 40.0,
        child_deg: 42.0,
        children: 4,
        levels: 3,
        droop: 0.025,
        // Old open-grown trees: FIA Utah (forest plots) median 0.017, 90th percentile 0.037
        // (n = 153); the lone tree of our reference photo has about 0.05.
        dbh_over_h: 0.055,
        crown_lai: 4.0,
        leaf: LeafShape::Deltoid,
        leaf_len: 0.16,
        leaf_refl: [0.067, 0.101, 0.033],
        leaf_trans: [0.072, 0.098, 0.008],
        leaf_under: [0.160, 0.195, 0.140],
        blade_m: 0.085,
        blade_w: 0.9,
        blade_at: 0.3,
        bark: [0.125, 0.104, 0.082],
        furrow: 1.0,
    },
    // Populus angustifolia: 10 to 18 m, narrow crown of slender ascending branches;
    // lanceolate leaves 5 to 10 cm x 1 to 2.5 cm, yellow-green; bark smooth grey-green,
    // furrowed at the base only.
    Species {
        name: "narrowleaf cottonwood",
        symbol: "POAN3",
        height_m: (10.0, 17.0),
        crown_w_over_h: 0.55,
        // FIA Utah medians (n = 146): crown ratio 65%, diameter 0.022 of height.
        crown_base: 0.38,
        crown_top_exp: 2.0,
        fork: 0.35,
        stems: (1, 1),
        stem_spread: 0.0,
        scaffolds: (3, 5),
        scaffold_deg: 24.0,
        child_deg: 35.0,
        children: 4,
        levels: 3,
        droop: -0.01,
        dbh_over_h: 0.023,
        crown_lai: 3.6,
        leaf: LeafShape::Lance,
        leaf_len: 0.17,
        leaf_refl: [0.044, 0.062, 0.023],
        leaf_trans: [0.052, 0.065, 0.001],
        leaf_under: [0.170, 0.200, 0.155],
        blade_m: 0.095,
        blade_w: 0.3,
        blade_at: 0.35,
        bark: [0.20, 0.19, 0.155],
        furrow: 0.35,
    },
    // Acer negundo: 8 to 15 m, short trunk often divided near the ground, broad irregular
    // rounded crown; pinnate leaves of 3 to 7 ovate leaflets, light green; bark light
    // grey-brown, shallow furrows.
    Species {
        name: "box elder",
        symbol: "ACNE2",
        height_m: (7.0, 13.0),
        crown_w_over_h: 0.9,
        // FIA Utah medians (n = 29): crown ratio 67%, stems 0.0185 of height each (this is over
        // sqrt(stems)).
        crown_base: 0.28,
        crown_top_exp: 2.2,
        fork: 0.15,
        stems: (1, 3),
        stem_spread: 0.0,
        scaffolds: (3, 4),
        scaffold_deg: 44.0,
        child_deg: 45.0,
        children: 4,
        levels: 3,
        droop: 0.03,
        dbh_over_h: 0.027,
        crown_lai: 4.2,
        leaf: LeafShape::Leaflet,
        leaf_len: 0.15,
        leaf_refl: [0.059, 0.091, 0.019],
        leaf_trans: [0.105, 0.133, 0.015],
        leaf_under: [0.120, 0.160, 0.095],
        blade_m: 0.08,
        blade_w: 0.52,
        blade_at: 0.38,
        bark: [0.165, 0.145, 0.115],
        furrow: 0.5,
    },
    // Salix amygdaloides: 6 to 12 m, one to several leaning trunks, irregular rounded
    // crown with drooping twigs; lanceolate leaves 5 to 12 cm, yellow-green above, pale
    // glaucous below; bark brown-grey, furrowed.
    Species {
        name: "peachleaf willow",
        symbol: "SAAM2",
        height_m: (6.0, 11.0),
        crown_w_over_h: 0.85,
        crown_base: 0.2,
        crown_top_exp: 2.0,
        fork: 0.12,
        stems: (2, 4),
        stem_spread: 0.0,
        scaffolds: (2, 3),
        scaffold_deg: 30.0,
        child_deg: 38.0,
        children: 4,
        levels: 3,
        droop: 0.06,
        dbh_over_h: 0.035,
        crown_lai: 3.6,
        leaf: LeafShape::Lance,
        leaf_len: 0.2,
        leaf_refl: [0.071, 0.098, 0.026],
        leaf_trans: [0.064, 0.085, 0.000],
        leaf_under: [0.185, 0.210, 0.175],
        blade_m: 0.105,
        blade_w: 0.24,
        blade_at: 0.35,
        bark: [0.135, 0.110, 0.088],
        furrow: 0.8,
    },
    // Quercus gambelii on the Wasatch Front: clonal thickets (mottes) of many crooked
    // ramets, 2 to 5 m on foothill sites (to 10 m in ravines), foliage from near the
    // ground, dense rounded tops; open grass between the mottes. Leaves deeply lobed, 7
    // to 15 cm, dark glossy green; bark grey, rough and scaly. One archetype is a piece
    // of a motte (a few metres across); genets in place.rs clump them.
    // Sources: Harper et al. 1985 (Gambel oak ecology, USDA FS GTR INT-179); Fire
    // Effects Information System, Quercus gambelii (Simonin 2000).
    Species {
        name: "Gambel oak",
        symbol: "QUGA",
        height_m: (2.0, 5.0),
        crown_w_over_h: 1.3,
        crown_base: 0.03,
        crown_top_exp: 2.6,
        fork: 0.35,
        stems: (5, 12),
        stem_spread: 0.55,
        scaffolds: (1, 3),
        scaffold_deg: 30.0,
        child_deg: 45.0,
        children: 4,
        levels: 2,
        droop: 0.0,
        dbh_over_h: 0.05,
        crown_lai: 4.0,
        leaf: LeafShape::Lobed,
        leaf_len: 0.24,
        leaf_refl: [0.048, 0.077, 0.020],
        leaf_trans: [0.059, 0.084, 0.002],
        leaf_under: [0.125, 0.150, 0.100],
        blade_m: 0.105,
        blade_w: 0.55,
        blade_at: 0.6,
        bark: [0.20, 0.19, 0.17],
        furrow: 0.6,
    },
    // Salix exigua: thickets of slender upright stems on stream margins, 1.5 to 4 m, linear
    // grey-green leaves (USDA PLANTS fact sheet; Padgett et al. 1989).
    Species {
        name: "coyote willow",
        symbol: "SAEX",
        height_m: (1.6, 4.0),
        crown_w_over_h: 1.1,
        crown_base: 0.05,
        crown_top_exp: 2.4,
        fork: 0.3,
        stems: (9, 16),
        stem_spread: 0.6,
        scaffolds: (1, 3),
        scaffold_deg: 20.0,
        child_deg: 30.0,
        children: 4,
        levels: 2,
        droop: 0.0,
        dbh_over_h: 0.03,
        crown_lai: 2.6,
        leaf: LeafShape::Lance,
        leaf_len: 0.2,
        leaf_refl: [0.071, 0.098, 0.026],
        leaf_trans: [0.064, 0.085, 0.000],
        leaf_under: [0.165, 0.185, 0.150],
        blade_m: 0.09,
        blade_w: 0.13,
        blade_at: 0.4,
        bark: [0.20, 0.16, 0.11],
        furrow: 0.2,
    },
    // Populus tremuloides at 2,000 to 2,900 m in the Wasatch: closed even-aged stems 9 to 16 m,
    // long clean boles, small domed crowns in the top 35% (median of 8,746 Wasatch stems,
    // docs/research/crown-allometry.md); round 3 to 5 cm blades on flat
    // petioles, paler below (Silvics vol. 2, Perala 1990; Shepperd et al. 2006, USDA FS
    // RMRS-GTR-178). Leaf optics measured (docs/research/measured-optics.md). `bark` is the grey-olive twig colour, the white bole is
    // shaders/aspen.slang (negative furrow).
    Species {
        name: "quaking aspen",
        symbol: "POTR5",
        height_m: (9.0, 16.0),
        crown_w_over_h: 0.29,
        crown_base: 0.62,
        crown_top_exp: 2.2,
        fork: 0.84,
        stems: (1, 1),
        stem_spread: 0.0,
        scaffolds: (0, 0),
        scaffold_deg: 40.0,
        child_deg: 45.0,
        children: 4,
        levels: 2,
        droop: 0.0,
        dbh_over_h: 0.0145,
        crown_lai: 3.0,
        leaf: LeafShape::Deltoid,
        leaf_len: 0.12,
        leaf_refl: [0.050, 0.074, 0.033],
        leaf_trans: [0.053, 0.076, 0.004],
        leaf_under: [0.230, 0.260, 0.149],
        blade_m: 0.048,
        blade_w: 0.95,
        blade_at: 0.42,
        bark: [0.20, 0.185, 0.13],
        furrow: -1.0,
    },
    // Acer grandidentatum: 4 to 10 m on canyon slopes and in ravines, one to four stems, a
    // dense rounded crown to near the ground; blades 5 to 11 cm with three blunt lobes; bark
    // grey-brown, thin, scaly (FEIS, Tollefson 2006). Leaf optics: measured sugar maple, its sister species.
    Species {
        name: "bigtooth maple",
        symbol: "ACGR3",
        height_m: (4.5, 9.5),
        crown_w_over_h: 0.72,
        crown_base: 0.25,
        crown_top_exp: 2.3,
        fork: 0.16,
        stems: (1, 4),
        stem_spread: 0.0,
        scaffolds: (2, 4),
        scaffold_deg: 34.0,
        child_deg: 45.0,
        children: 4,
        levels: 3,
        droop: 0.0,
        dbh_over_h: 0.026,
        crown_lai: 4.0,
        leaf: LeafShape::Lobed,
        leaf_len: 0.16,
        leaf_refl: [0.068, 0.098, 0.035],
        leaf_trans: [0.088, 0.117, 0.000],
        leaf_under: [0.130, 0.165, 0.095],
        blade_m: 0.09,
        blade_w: 1.0,
        blade_at: 0.5,
        bark: [0.17, 0.15, 0.125],
        furrow: 0.4,
    },
    // Betula occidentalis: clumps of slender stems on canyon streams, 4 to 9 m, open crowns of
    // fine drooping twigs; ovate 2.5 to 5 cm blades; bark smooth, dark red-bronze with pale
    // lenticels, not peeling (USDA PLANTS fact sheet; Padgett et al. 1989). Leaf optics: estimate, not measured.
    Species {
        name: "water birch",
        symbol: "BEOC2",
        height_m: (4.0, 9.0),
        crown_w_over_h: 0.62,
        crown_base: 0.18,
        crown_top_exp: 2.0,
        fork: 0.22,
        stems: (4, 8),
        stem_spread: 0.0,
        scaffolds: (1, 3),
        scaffold_deg: 20.0,
        child_deg: 35.0,
        children: 4,
        levels: 3,
        droop: 0.04,
        dbh_over_h: 0.022,
        crown_lai: 2.8,
        leaf: LeafShape::Leaflet,
        leaf_len: 0.12,
        leaf_refl: [0.052, 0.086, 0.034],
        leaf_trans: [0.062, 0.100, 0.005],
        leaf_under: [0.110, 0.150, 0.080],
        blade_m: 0.048,
        blade_w: 0.72,
        blade_at: 0.35,
        bark: [0.115, 0.058, 0.040],
        furrow: 0.05,
    },
    // Prunus virginiana: suckering thickets 1.5 to 5 m under aspen and on draws; elliptic 5 to
    // 9 cm blades, dark above; bark smooth grey-brown (FEIS, Johnson 2000). Leaf optics: estimate, not measured.
    Species {
        name: "chokecherry",
        symbol: "PRVI",
        height_m: (1.6, 4.5),
        crown_w_over_h: 0.75,
        crown_base: 0.12,
        crown_top_exp: 2.3,
        fork: 0.2,
        stems: (3, 7),
        stem_spread: 0.0,
        scaffolds: (1, 3),
        scaffold_deg: 24.0,
        child_deg: 35.0,
        children: 4,
        levels: 2,
        droop: 0.0,
        dbh_over_h: 0.022,
        crown_lai: 3.0,
        leaf: LeafShape::Leaflet,
        leaf_len: 0.16,
        leaf_refl: [0.046, 0.076, 0.030],
        leaf_trans: [0.056, 0.092, 0.004],
        leaf_under: [0.115, 0.150, 0.090],
        blade_m: 0.075,
        blade_w: 0.5,
        blade_at: 0.52,
        bark: [0.12, 0.10, 0.085],
        furrow: 0.1,
    },
    // Cornus sericea: thickets at the water line, 1 to 3 m, many arching red stems that root where
    // they touch; ovate 5 to 10 cm blades in pairs (FEIS, Gucker 2012). Leaf optics measured.
    Species {
        name: "redosier dogwood",
        symbol: "COSE16",
        height_m: (1.0, 2.6),
        crown_w_over_h: 1.35,
        crown_base: 0.04,
        crown_top_exp: 2.4,
        fork: 0.25,
        stems: (8, 14),
        stem_spread: 0.45,
        scaffolds: (1, 3),
        scaffold_deg: 30.0,
        child_deg: 40.0,
        children: 4,
        levels: 2,
        droop: 0.03,
        dbh_over_h: 0.028,
        crown_lai: 3.4,
        leaf: LeafShape::Leaflet,
        leaf_len: 0.2,
        leaf_refl: [0.091, 0.126, 0.039],
        leaf_trans: [0.079, 0.107, 0.000],
        leaf_under: [0.160, 0.190, 0.125],
        blade_m: 0.08,
        blade_w: 0.55,
        blade_at: 0.42,
        bark: [0.135, 0.040, 0.030],
        furrow: 0.0,
    },
    // Alnus incana ssp. tenuifolia: clumps of leaning stems on wet banks, 2 to 9 m, open irregular
    // crowns; ovate doubly toothed 4 to 8 cm blades, dull dark green; bark smooth grey-brown
    // (FEIS, Fryer 2011). Leaf optics: estimate between measured birch-like and maple leaves.
    Species {
        name: "thinleaf alder",
        symbol: "ALINT",
        height_m: (3.0, 7.0),
        crown_w_over_h: 0.85,
        crown_base: 0.1,
        crown_top_exp: 2.2,
        fork: 0.2,
        stems: (4, 9),
        stem_spread: 0.25,
        scaffolds: (1, 3),
        scaffold_deg: 28.0,
        child_deg: 40.0,
        children: 4,
        levels: 3,
        droop: 0.02,
        dbh_over_h: 0.026,
        crown_lai: 3.2,
        leaf: LeafShape::Leaflet,
        leaf_len: 0.16,
        leaf_refl: [0.055, 0.082, 0.034],
        leaf_trans: [0.062, 0.092, 0.003],
        leaf_under: [0.110, 0.145, 0.080],
        blade_m: 0.068,
        blade_w: 0.68,
        blade_at: 0.42,
        bark: [0.120, 0.105, 0.085],
        furrow: 0.1,
    },
    // Salix drummondiana, the common subalpine shore willow of the Wasatch (with S. boothii):
    // many-stemmed rounded shrubs 1.5 to 4 m; elliptic 4 to 8 cm blades, dark green above,
    // silvery below; twigs dark red-brown (Flora of North America 7; FEIS). Leaf optics:
    // estimate, not measured.
    Species {
        name: "Drummond willow",
        symbol: "SADR",
        height_m: (1.4, 3.6),
        crown_w_over_h: 1.05,
        crown_base: 0.03,
        crown_top_exp: 2.2,
        fork: 0.2,
        stems: (8, 14),
        stem_spread: 0.35,
        scaffolds: (2, 3),
        scaffold_deg: 30.0,
        child_deg: 34.0,
        children: 4,
        levels: 2,
        droop: 0.0,
        dbh_over_h: 0.022,
        crown_lai: 3.4,
        leaf: LeafShape::Leaflet,
        leaf_len: 0.15,
        leaf_refl: [0.050, 0.082, 0.032],
        leaf_trans: [0.062, 0.104, 0.008],
        leaf_under: [0.125, 0.155, 0.105],
        blade_m: 0.062,
        blade_w: 0.34,
        blade_at: 0.48,
        bark: [0.11, 0.07, 0.05],
        furrow: 0.05,
    },
    // Athyrium filix-femina: shuttlecocks of 9 to 16 lacy arching fronds on wet shaded banks, 0.5 to
    // 1 m (FEIS, Snyder 1993). A blade is one pinnule. Optics: an estimate inside the range of the
    // measured broadleaves.
    Species {
        name: "lady fern",
        symbol: "ATFI",
        height_m: (0.45, 1.0),
        crown_w_over_h: 1.7,
        crown_base: 0.0,
        crown_top_exp: 2.0,
        fork: 0.1,
        stems: (9, 16),
        stem_spread: 1.0,
        scaffolds: (0, 0),
        scaffold_deg: 0.0,
        child_deg: 0.0,
        children: 0,
        levels: 0,
        droop: 0.0,
        dbh_over_h: 0.01,
        crown_lai: 1.1,
        leaf: LeafShape::Leaflet,
        leaf_len: 0.1,
        leaf_refl: [0.066, 0.094, 0.036],
        leaf_trans: [0.056, 0.080, 0.004],
        leaf_under: [0.080, 0.112, 0.048],
        blade_m: 0.021,
        blade_w: 0.48,
        blade_at: 0.35,
        bark: [0.110, 0.095, 0.045],
        furrow: 0.0,
    },
    // Rubus parviflorus: knee to hip high patches of upright canes, each with a few level maple-like
    // leaves 10 to 20 cm across (FEIS, Gucker 2012). A blade is one lobe. Leaf optics: measured maple.
    Species {
        name: "thimbleberry",
        symbol: "RUPA",
        height_m: (0.5, 1.2),
        crown_w_over_h: 1.35,
        crown_base: 0.0,
        crown_top_exp: 2.0,
        fork: 0.1,
        stems: (8, 14),
        stem_spread: 1.0,
        scaffolds: (0, 0),
        scaffold_deg: 0.0,
        child_deg: 0.0,
        children: 0,
        levels: 0,
        droop: 0.0,
        dbh_over_h: 0.01,
        crown_lai: 1.9,
        leaf: LeafShape::Lobed,
        leaf_len: 0.1,
        leaf_refl: [0.069, 0.098, 0.035],
        leaf_trans: [0.088, 0.116, 0.000],
        leaf_under: [0.120, 0.155, 0.085],
        blade_m: 0.082,
        blade_w: 0.8,
        blade_at: 0.5,
        bark: [0.150, 0.125, 0.070],
        furrow: 0.0,
    },
    // Heracleum maximum: a few stout stems 1 to 2 m tall with leaves of three broad lobed leaflets,
    // 30 to 50 cm across (FEIS, Esser 1995). A blade is one lobe. Leaf optics: estimate from measured herbs.
    Species {
        name: "cow parsnip",
        symbol: "HEMA80",
        height_m: (0.9, 1.8),
        crown_w_over_h: 1.05,
        crown_base: 0.0,
        crown_top_exp: 2.0,
        fork: 0.1,
        stems: (3, 6),
        stem_spread: 1.0,
        scaffolds: (0, 0),
        scaffold_deg: 0.0,
        child_deg: 0.0,
        children: 0,
        levels: 0,
        droop: 0.0,
        dbh_over_h: 0.01,
        crown_lai: 1.5,
        leaf: LeafShape::Lobed,
        leaf_len: 0.1,
        leaf_refl: [0.075, 0.108, 0.040],
        leaf_trans: [0.080, 0.115, 0.004],
        leaf_under: [0.120, 0.155, 0.085],
        blade_m: 0.15,
        blade_w: 0.6,
        blade_at: 0.45,
        bark: [0.115, 0.140, 0.060],
        furrow: 0.0,
    },
];

/// Broadleaf species weights (per mille) of the ecology communities this layer draws trees
/// in, by community name. ecology's composition table lists only genera for riparian
/// trees (POPUL, SALIX, ALNUS, ACER), so the riparian split is a PLACEHOLDER from the
/// Utah riparian community types (Padgett, Youngblood and Winward 1989, Riparian
/// community type classification of Utah and southeastern Idaho, USDA FS R4-Ecol-89-01:
/// Fremont and narrowleaf cottonwood types on low valley streams with box elder and
/// willow), until ecology publishes species weights (ecology-0006).
pub fn community_species(name: &str) -> Option<&'static [(u8, u32)]> {
    const RIPARIAN: &[(u8, u32)] = &[(FREMONT_COTTONWOOD, 350), (NARROWLEAF_COTTONWOOD, 200), (BOX_ELDER, 250), (PEACHLEAF_WILLOW, 200)];
    // FIA plots in the Gambel oak BpS: Quercus gambelii is 100% of tree density and basal
    // area (layers/ecology/data/composition.csv, fia_trees).
    const OAK: &[(u8, u32)] = &[(GAMBEL_OAK, 1000)];
    // Subalpine riparian (above about 2,500 m) is willow, alder and spruce: not drawn here.
    const ASPEN: &[(u8, u32)] = &[(QUAKING_ASPEN, 1000)];
    let groves = stw_ecology::clones::groves_on();
    if groves && name.contains("Aspen Forest") {
        return Some(ASPEN);
    }
    // Single maples over the thicket the shrub layer draws.
    const MAPLE: &[(u8, u32)] = &[(BIGTOOTH_MAPLE, 1000)];
    if groves && name.contains("Bigtooth Maple") {
        return Some(MAPLE);
    }
    // Canyon streams: water birch joins the narrowleaf cottonwood (Padgett et al. 1989).
    const CANYON: &[(u8, u32)] = &[(NARROWLEAF_COTTONWOOD, 380), (WATER_BIRCH, 340), (BOX_ELDER, 130), (CHOKECHERRY, 150)];
    if groves && name.contains("Rocky Mountain Montane Riparian") {
        return Some(CANYON);
    }
    if name.contains("Riparian") && !name.contains("Subalpine") {
        Some(RIPARIAN)
    } else if name.contains("Gambel Oak") {
        Some(OAK)
    } else {
        None
    }
}
