//! What a crown of the shrub lattice can be (ADR 0251). `std` only, so that `forms/<subject>.rs`
//! can include this file with `#[path]` and be tested with plain rustc.

/// Communities a mix is given for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Comm {
    /// Gambel oak shrubland, and the foothill zone's canopy in every other community.
    Oak = 0,
    /// Bigtooth maple ravine woodland.
    Maple = 1,
    /// Curl-leaf mountain mahogany.
    Mahogany = 2,
    /// Sagebrush and other shrublands above the valley floor (the sagebrush itself is not ours).
    Sage = 3,
    /// Riparian systems.
    Riparian = 4,
    /// Low shrubs of every other community (aspen, conifer, meadow, rock).
    Other = 5,
}
pub const COMMS: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leaf {
    /// Cut into rounded lobes (oak, maple).
    Lobed = 0,
    /// Elliptic to round, entire or toothed (serviceberry, chokecherry, snowberry, dogwood).
    Oval = 1,
    /// Narrow, 4 times as long as wide or more (mahogany, willow, rabbitbrush).
    Narrow = 2,
    /// Leaflets in rows along a stalk (elderberry, sumac, rose, Oregon grape); size of the whole leaf.
    Pinnate = 3,
}

/// One kind of crown. Numbers are for mature plants on the Wasatch Front; reflectance and
/// transmittance are linear Rec.709 of a single leaf, days are days of the year at 1,700 m.
#[derive(Clone, Copy, Debug)]
pub struct ShrubKind {
    pub name: &'static str,
    /// Plant height (m): 10th percentile, mean, 90th percentile.
    pub height_m: [f32; 3],
    /// Crown width over height, mean.
    pub width: f32,
    /// Where the foliage starts, as a share of the height.
    pub foot: f32,
    /// Leaf masses of the crown: count, radius over the crown radius, height over width.
    pub lobes: u32,
    pub lobe_r: f32,
    pub lobe_flat: f32,
    /// Stems that leave the ground, radius at the base over plant height, radius of the circle they
    /// rise from over the crown radius, and crookedness (0 straight, 1 as Gambel oak).
    pub stems: u32,
    pub stem_r: f32,
    pub spread: f32,
    pub crook: f32,
    pub bark: [f32; 3],
    pub leaf: Leaf,
    /// Length and width (m) of a leaf (pinnate: the whole leaf).
    pub leaf_m: [f32; 2],
    /// Leaf direction: -1 hangs, 0 any way, 1 stands up along the shoot.
    pub leaf_up: f32,
    /// Leaf area index of a whole crown.
    pub lai: f32,
    pub refl: [f32; 3],
    pub trans: [f32; 3],
    /// First leaves, full leaf, half turned, half fallen. Evergreen: `EVERGREEN`.
    pub days: [f32; 4],
    pub autumn: [f32; 3],
    /// Flowers or fruit that change the colour of the crown from afar: colour, share of the crown
    /// seen, first and last day. Share 0: none.
    pub accent: [f32; 3],
    pub accent_share: f32,
    pub accent_days: [f32; 2],
    /// Spreads by root or layer: whole patches of one kind. Otherwise single plants.
    pub clonal: bool,
    /// Share of the shrub canopy cover (0 to 1) in each `Comm`, sagebrush left out.
    pub share: [f32; COMMS],
    /// Elevation (m): none below, full from, full to, none above.
    pub elev_m: [f32; 4],
    /// -1 only on south faces, 0 anywhere, 1 only on north faces.
    pub north: f32,
}

pub const EVERGREEN: [f32; 4] = [-1.0, 0.0, 400.0, 401.0];
