//! What each plant drops: shape, size and colour of its litter, its dead wood, its cones.
//! Colours are linear Rec.709 reflectances from measured spectra (`measured-optics.md`,
//! swarm/optics, ids in the comments) unless a line says otherwise.

use crate::loads::*;

pub type Rgb = [f32; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Form {
    Needle = 0,
    /// Round with a short point (aspen, cottonwood, birch).
    Round = 1,
    /// Deep rounded lobes (Gambel oak).
    Lobed = 2,
    /// Three to five pointed lobes (maples, box elder leaflets).
    Palmate = 3,
    /// Narrow (willow, narrowleaf cottonwood, mahogany, sagebrush).
    Lance = 4,
}

#[derive(Clone, Copy, Debug)]
pub struct Shed {
    /// USDA PLANTS symbol.
    pub symbol: &'static str,
    pub form: Form,
    /// Leaf or needle length (mm).
    pub len_mm: f32,
    /// This year's fall, then the weathered surface most of the ground shows.
    pub fresh: Rgb,
    pub old: Rgb,
    /// Row of [`LOADS`].
    pub load: usize,
    /// Whole cones on the ground: length and thickness (mm). Firs drop theirs scale by scale.
    pub cone_mm: Option<(f32, f32)>,
    pub bark: Rgb,
}

const FIR: Rgb = [0.199, 0.131, 0.079]; // litter_fir
const PINE: Rgb = [0.240, 0.140, 0.077]; // litter_pine
const RED: Rgb = [0.202, 0.110, 0.049]; // dead_pine_needles
const YELLOW: Rgb = [0.510, 0.327, 0.013]; // autumn_aspen_yellow
const TURNING: Rgb = [0.326, 0.280, 0.031]; // autumn_aspen_yellowgreen
const BROAD: Rgb = [0.227, 0.157, 0.096]; // litter_broadleaf
const OAK: Rgb = [0.370, 0.273, 0.167]; // litter_oak
const OAK_FRESH: Rgb = [0.161, 0.178, 0.084]; // dry_oak_leaf
const OLD_GRASS: Rgb = [0.153, 0.115, 0.078]; // litter_grass_old
/// Old needles: midway between dry fir needles and dry mountain soil (0.089 / 0.059 / 0.036),
/// since nobody measured a rotting needle bed. Reasoned, not measured.
const OLD_NEEDLES: Rgb = [0.144, 0.095, 0.058];
/// Maple turns red; no measured spectrum, set by eye between dead_pine_needles and yellow.
const MAPLE_RED: Rgb = [0.300, 0.110, 0.030];

const BARK_FIR: Rgb = [0.129, 0.102, 0.074]; // bark_fir
const BARK_PINE: Rgb = [0.116, 0.090, 0.069]; // bark_pine
const BARK_ASPEN: Rgb = [0.400, 0.370, 0.300]; // below bark_birch, the measured upper bound
const BARK_OAK: Rgb = [0.098, 0.085, 0.058]; // bark_oak
const BARK_MAPLE: Rgb = [0.179, 0.156, 0.111]; // bark_maple

#[allow(clippy::too_many_arguments)]
const fn s(symbol: &'static str, form: Form, len_mm: f32, fresh: Rgb, old: Rgb, load: usize, cone_mm: Option<(f32, f32)>, bark: Rgb) -> Shed {
    Shed { symbol, form, len_mm, fresh, old, load, cone_mm, bark }
}

/// Append only: [`crate::field::Plant::shed`] is the index.
pub const SHEDS: [Shed; 22] = [
    s("PIEN", Form::Needle, 22., FIR, OLD_NEEDLES, SPRUCE_FIR, Some((50., 25.)), BARK_PINE),
    s("ABLA", Form::Needle, 28., FIR, OLD_NEEDLES, SPRUCE_FIR, None, BARK_FIR),
    s("PSME", Form::Needle, 25., FIR, OLD_NEEDLES, DOUGLAS_FIR, Some((70., 32.)), BARK_PINE),
    s("ABCO", Form::Needle, 50., FIR, OLD_NEEDLES, WHITE_FIR, None, BARK_FIR),
    s("PICO", Form::Needle, 50., RED, OLD_NEEDLES, LODGEPOLE, Some((40., 28.)), BARK_PINE),
    s("PIFL2", Form::Needle, 50., PINE, OLD_NEEDLES, LODGEPOLE, Some((110., 55.)), BARK_PINE),
    s("POTR5", Form::Round, 48., YELLOW, BROAD, ASPEN, None, BARK_ASPEN),
    s("POFR2", Form::Round, 65., YELLOW, BROAD, COTTONWOOD, None, BARK_MAPLE),
    s("POAN3", Form::Lance, 85., YELLOW, BROAD, COTTONWOOD, None, BARK_MAPLE),
    s("ACNE2", Form::Palmate, 70., TURNING, BROAD, COTTONWOOD, None, BARK_MAPLE),
    s("SAAM2", Form::Lance, 80., TURNING, BROAD, COTTONWOOD, None, BARK_OAK),
    s("SAEX", Form::Lance, 70., TURNING, BROAD, COTTONWOOD, None, BARK_OAK),
    s("QUGA", Form::Lobed, 95., OAK_FRESH, OAK, GAMBEL_OAK, None, BARK_OAK),
    s("ACGR3", Form::Palmate, 80., MAPLE_RED, BROAD, MAPLE, None, BARK_MAPLE),
    s("JUOS", Form::Needle, 8., FIR, OLD_NEEDLES, PINYON_JUNIPER, None, BARK_FIR),
    s("PIED", Form::Needle, 35., PINE, OLD_NEEDLES, PINYON_JUNIPER, Some((40., 40.)), BARK_PINE),
    s("CELE3", Form::Lance, 22., OAK, BROAD, MAHOGANY, None, BARK_OAK),
    s("ARTR2", Form::Lance, 14., OLD_GRASS, OLD_GRASS, MAHOGANY, None, BARK_OAK),
    s("ALIN2", Form::Round, 60., OAK_FRESH, BROAD, COTTONWOOD, None, BARK_MAPLE),
    s("BEOC2", Form::Round, 35., YELLOW, BROAD, COTTONWOOD, None, BARK_OAK),
    s("PIPU", Form::Needle, 25., FIR, OLD_NEEDLES, SPRUCE_FIR, Some((80., 30.)), BARK_PINE),
    s("PRVI", Form::Round, 60., TURNING, BROAD, MAPLE, None, BARK_OAK),
];

/// Row of a USDA PLANTS symbol. Varieties carry extra letters (PSMEG is Rocky Mountain
/// Douglas-fir) and shed what the species sheds.
pub fn shed_of(symbol: &str) -> Option<u8> {
    let row = |x: &str| SHEDS.iter().position(|s| s.symbol == x).map(|k| k as u8);
    row(symbol).or_else(|| row(symbol.get(..4)?))
}

/// Colour of the top of the litter on a day of the year. Broadleaves drop from about day 270
/// to 305 (leaf-off in `trees-broadleaf`) and lie bright for some weeks; under snow and by
/// spring they are brown. Needles fall all year: a quarter of what shows is this year's.
pub fn colour(s: &Shed, doy: u32) -> Rgb {
    let new = if s.form == Form::Needle {
        0.25
    } else {
        let d = (doy as f32 + 366.0 - 268.0) % 366.0; // days since the first leaves fell
        (d / 25.0).min(1.0) * (1.0 - (d - 45.0) / 60.0).clamp(0.0, 1.0)
    };
    std::array::from_fn(|c| s.old[c] + (s.fresh[c] - s.old[c]) * new)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_stay_physical_and_seasonal() {
        for s in &SHEDS {
            for doy in 1..=366 {
                assert!(colour(s, doy).iter().all(|&c| c > 0.0 && c < 0.6), "{} {doy}", s.symbol);
            }
            // continuous over the year's end and from day to day
            for doy in 1..=366 {
                let (a, b) = (colour(s, doy), colour(s, doy % 366 + 1));
                assert!((a[0] - b[0]).abs() < 0.02, "{} {doy}", s.symbol);
            }
        }
        assert_eq!(shed_of("PSMEG"), shed_of("PSME"));
        assert_eq!(shed_of("SNAG"), None);
        let aspen = &SHEDS[shed_of("POTR5").unwrap() as usize];
        assert!(colour(aspen, 295)[0] > 0.45 && colour(aspen, 180) == aspen.old);
    }
}
