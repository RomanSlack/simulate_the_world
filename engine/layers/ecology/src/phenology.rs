//! Autumn of the Wasatch's plants (proposed ADR 0130): CPU twin of `shaders/autumn.slang`, the
//! one shared phenology function. Turn days and colours are fitted to HLS v2.0 at 30 m
//! (`tools/autumn_phenology.py`, `tools/autumn_curves.py`, `data/autumn_curves.csv`).

/// Plant groups with an autumn of their own (the shader's `AUT_*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Kind {
    /// Evergreen, bare or water.
    None = 0,
    Aspen = 1,
    /// Bigtooth maple.
    Maple = 2,
    /// Gambel oak.
    Oak = 3,
    /// Mountain streams: birch, alder, willow, dogwood.
    Riparian = 4,
    /// Valley streams: cottonwood, box elder.
    Valley = 5,
    /// Grass, forbs and low shrubs.
    Herb = 6,
}

pub const KINDS: [Kind; 7] = [Kind::None, Kind::Aspen, Kind::Maple, Kind::Oak, Kind::Riparian, Kind::Valley, Kind::Herb];

/// World days (day of year) drawn as summer's albedo with this module's autumn on it; before
/// them nothing has turned, after them the winter path (`leaf_off`) takes over.
pub const AUTUMN: std::ops::RangeInclusive<u32> = 234..=335;

const DAY: [[f32; 4]; 7] = [
    [0.0; 4],
    [268.5, 3.7, 1.3, -1.7],
    [268.6, -9.0, 4.2, -4.0],
    [272.3, -8.1, 1.0, -1.9],
    [270.5, -5.1, 2.2, -4.1],
    [273.9, -14.0, 9.5, -2.1],
    [273.6, -10.0, 3.4, -1.6],
];
const GREEN: [[f32; 3]; 7] = [
    [1.0; 3],
    [0.0424, 0.0433, 0.0218],
    [0.0417, 0.0440, 0.0236],
    [0.0571, 0.0554, 0.0302],
    [0.0384, 0.0403, 0.0197],
    [0.0509, 0.0505, 0.0303],
    [0.0773, 0.0653, 0.0384],
];
const HUE0: [[f32; 3]; 7] = [
    [1.0; 3],
    [0.0870, 0.0420, 0.0130],
    [0.0730, 0.0200, 0.0075],
    [0.1150, 0.0550, 0.0240],
    [0.0620, 0.0330, 0.0080],
    [0.0500, 0.0370, 0.0060],
    [0.1013, 0.0690, 0.0338],
];
const HUE1: [[f32; 3]; 7] = [
    [1.0; 3],
    [0.0745, 0.0525, 0.0165],
    [0.0660, 0.0520, 0.0078],
    [0.0870, 0.0770, 0.0316],
    [0.0510, 0.0428, 0.0080],
    [0.0470, 0.0430, 0.0060],
    [0.1013, 0.0690, 0.0338],
];
const BARE: [[f32; 3]; 7] = [
    [1.0; 3],
    [0.0985, 0.0665, 0.0418],
    [0.0487, 0.0326, 0.0221],
    [0.1327, 0.0883, 0.0555],
    [0.0588, 0.0408, 0.0240],
    [0.0690, 0.0530, 0.0340],
    [0.1164, 0.0793, 0.0506],
];
const FALL: [[f32; 2]; 7] = [[1e6, 2e6], [8.0, 42.0], [0.0, 38.0], [8.0, 42.0], [0.0, 34.0], [2.0, 26.0], [4.0, 42.0]];

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// One plant (or the mean of several).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plant {
    /// 0 green, 1 full colour.
    pub turned: f32,
    /// Share of the leaves on the plant.
    pub keep: f32,
    /// Canopy colour from above over its summer colour.
    pub canopy: [f32; 3],
}

/// Day of year the plants of `kind` turn at a place; `south`, `east`: parts of the slope's normal.
pub fn turn_day(kind: Kind, elevation_m: f32, south: f32, east: f32) -> f32 {
    let c = DAY[kind as usize];
    c[0] + c[1] * (elevation_m.clamp(1200.0, 3300.0) * 0.001 - 2.1) + c[2] * south.clamp(-0.6, 0.6) + c[3] * east.clamp(-0.6, 0.6)
}

/// One plant `days` after its own turn day; `u` in 0..1 picks its hue.
pub fn plant(kind: Kind, days: f32, u: f32) -> Plant {
    let k = kind as usize;
    let turned = if kind == Kind::None { 0.0 } else { smoothstep(-8.0, 8.0, days) };
    let keep = 1.0 - smoothstep(FALL[k][0], FALL[k][1], days);
    let hue = if kind == Kind::Aspen { 1.0 - smoothstep(0.78, 0.98, u) } else { u };
    let canopy = std::array::from_fn(|c| {
        let leaf = lerp(GREEN[k][c], lerp(HUE0[k][c], HUE1[k][c], hue), turned);
        lerp(BARE[k][c], leaf, keep) / GREEN[k][c]
    });
    Plant { turned, keep, canopy }
}

/// Mean over a place: plants turn up to 12 days either side of its turn day (`autumn_mean`).
pub fn mean(kind: Kind, days: f32) -> Plant {
    let mut m = Plant { turned: 0.0, keep: 0.0, canopy: [0.0; 3] };
    for (d, u) in [(-0.8, 0.3), (-0.4, 0.9), (0.0, 0.5), (0.4, 0.1), (0.8, 0.7)] {
        let p = plant(kind, days + d * 12.0, u);
        m.turned += 0.2 * p.turned;
        m.keep += 0.2 * p.keep;
        for c in 0..3 {
            m.canopy[c] += 0.2 * p.canopy[c];
        }
    }
    m
}

/// How dry the grass is (0 all green, 1 all straw) on day of year `doy` at `elevation_m`: the one
/// curve for near blades, canopy tint, far steppe and shrub openings (twin: `shaders/grass_year.slang`).
///
/// Curing: greenness of 113 perennial grass plots at 1,300 to 2,000 m. Greening: a quarter of the
/// yearly rise by day 90 at Onaqui, 80% in April. Higher ground is 2.7 days later per 100 m, measured
/// from 1,340 to 1,780 m (docs/research/grass-year.md). Above that no plots: up to `GRASS_UPSLOPE_DAYS`
/// more before they cure keep the mountain meadows green in late June, as they were tuned.
pub fn grass_dry(doy: f32, elevation_m: f32) -> f32 {
    let z = elevation_m.clamp(GRASS_RANGE_M[0], GRASS_RANGE_M[1]);
    let d = doy - GRASS_DAYS_PER_M * (z - GRASS_LEVEL_M);
    let late = GRASS_UPSLOPE_DAYS * smoothstep(GRASS_UPSLOPE_M[0], GRASS_UPSLOPE_M[1], z);
    1.0 - smoothstep(GRASS_GREENING[0], GRASS_GREENING[1], d) * (1.0 - smoothstep(GRASS_CURING[0], GRASS_CURING[1], d - late))
}

/// `dry` against the owner's bench on 25 June, for which the layers' colours were tuned: the share
/// of what is straw there that is still green, the share of what is green there that is straw.
pub fn grass_since_june(dry: f32) -> [f32; 2] {
    [(1.0 - dry / GRASS_JUNE).clamp(0.0, 1.0), ((dry - GRASS_JUNE) / (1.0 - GRASS_JUNE)).clamp(0.0, 1.0)]
}

pub const GRASS_GREENING: [f32; 2] = [78.0, 115.0];
pub const GRASS_CURING: [f32; 2] = [98.0, 230.0];
pub const GRASS_LEVEL_M: f32 = 1600.0;
pub const GRASS_DAYS_PER_M: f32 = 0.027;
pub const GRASS_RANGE_M: [f32; 2] = [1200.0, 3300.0];
pub const GRASS_UPSLOPE_M: [f32; 2] = [1750.0, 2700.0];
/// An estimate, see `grass_dry`.
pub const GRASS_UPSLOPE_DAYS: f32 = 35.0;
/// `grass_dry` at the owner's bench (1,290 m) on 25 June 2012, day 177.
pub const GRASS_JUNE: f32 = 0.7342;

/// Shares of the seven kinds in community `id` (`data/community_ids.csv`); kind 0 is the rest.
pub fn community_kinds(id: u16) -> [f32; 7] {
    let s: &[(Kind, f32)] = match id {
        4 | 19 => &[(Kind::Aspen, 1.0)],
        5 | 14 | 18 => &[(Kind::Aspen, 0.8)],
        3 | 11 => &[(Kind::Maple, 0.75), (Kind::Oak, 0.25)],
        2 | 8 | 17 => &[(Kind::Oak, 0.8), (Kind::Maple, 0.15)],
        16 | 24 | 35 => &[(Kind::Riparian, 0.75), (Kind::Maple, 0.15)],
        12 => &[(Kind::Valley, 0.85)],
        7 | 15 | 21 => &[(Kind::Maple, 0.08), (Kind::Aspen, 0.08), (Kind::Herb, 0.15)],
        33 => &[(Kind::Oak, 0.4), (Kind::Herb, 0.4)],
        0 | 1 | 6 | 13 | 23 | 28 | 29 | 34 | 36 | 38..=41 | 43 | 45 | 47 | 55 | 56 => &[(Kind::Herb, 1.0)],
        10 | 25 | 31 => &[(Kind::Herb, 0.2)],
        _ => &[],
    };
    let mut w = [0.0; 7];
    for &(k, x) in s {
        w[k as usize] = x;
    }
    w[0] = 1.0 - w.iter().sum::<f32>();
    w
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(k: Kind, z: f32, doy: f32) -> f32 {
        doy - turn_day(k, z, 0.0, 0.0)
    }

    /// The model against the satellite's curves: every 4-day bin from 3 weeks before the turn to
    /// 5 weeks after it.
    #[test]
    fn stand_mean_follows_hls() {
        let mut err = [(0.0f32, 0u32); 7];
        for l in include_str!("../data/autumn_curves.csv").lines().skip(1) {
            let f: Vec<&str> = l.split(',').collect();
            let k = match f[0] {
                "aspen" => Kind::Aspen,
                "maple" => Kind::Maple,
                "oak" => Kind::Oak,
                "riparian_montane" => Kind::Riparian,
                "riparian_valley" => Kind::Valley,
                _ => Kind::Herb,
            };
            let x: Vec<f32> = f[1..].iter().map(|v| v.parse().unwrap()).collect();
            let m = mean(k, x[0]);
            // the "maple" pixels hold a quarter of oak (community_kinds 3 and 11), 3.5 days later
            let oak = mean(Kind::Oak, x[0] + turn_day(Kind::Maple, 1900.0, 0.0, 0.0) - turn_day(Kind::Oak, 1900.0, 0.0, 0.0));
            for c in 0..3 {
                let canopy = if k == Kind::Maple { 0.75 * m.canopy[c] + 0.25 * oak.canopy[c] } else { m.canopy[c] };
                let e = canopy - x[1 + c] / x[4 + c];
                err[k as usize].0 += e * e;
                err[k as usize].1 += 1;
            }
        }
        for k in &KINDS[1..] {
            let (s, n) = err[*k as usize];
            let rms = (s / n as f32).sqrt();
            println!("{k:?} rms {rms:.3} of summer reflectance");
            assert!(n > 40 && rms < 0.18, "{k:?} {rms}");
        }
    }

    #[test]
    fn two_dates() {
        // 25 September (day 268): foothill maples are turning, oak barely, valley cottonwoods green.
        let maple = mean(Kind::Maple, day(Kind::Maple, 1900.0, 268.0));
        let oak = mean(Kind::Oak, day(Kind::Oak, 1700.0, 268.0));
        let cotton = mean(Kind::Valley, day(Kind::Valley, 1300.0, 268.0));
        assert!(maple.turned > oak.turned && oak.turned > cotton.turned && cotton.turned < 0.1, "{maple:?} {oak:?} {cotton:?}");
        // 20 October (day 293): cottonwood in colour with its leaves, high maple mostly bare.
        let maple = mean(Kind::Maple, day(Kind::Maple, 2300.0, 293.0));
        let cotton = mean(Kind::Valley, day(Kind::Valley, 1300.0, 293.0));
        assert!(cotton.turned > 0.7 && cotton.keep > 0.6 && maple.keep < 0.4, "{maple:?} {cotton:?}");
        // Summer is untouched.
        for k in KINDS {
            let m = mean(k, day(k, 1800.0, 234.0));
            assert!(m.canopy.iter().all(|c| (c - 1.0).abs() < 1e-3) && m.keep > 0.999, "{k:?}");
        }
    }

    /// (day, elevation, measured dry share, tolerance), docs/research/grass-year.md (scout-grassyear):
    /// 113 BLM perennial grass plots seen by satellite at 1,300 to 2,000 m (medians of 2022 and 2023),
    /// and the monthly greenness of the Onaqui PhenoCam at 1,655 m (its months are normalised to May).
    const MEASURED: [(f32, f32, f32, f32); 11] = [
        (90.0, 1655.0, 0.75, 0.10),
        (105.0, 1655.0, 0.20, 0.10),
        (121.0, 1600.0, 0.08, 0.05),
        (135.0, 1655.0, 0.00, 0.20),
        (162.0, 1600.0, 0.50, 0.05),
        (166.0, 1600.0, 0.50, 0.05),
        (176.0, 1600.0, 0.63, 0.05),
        (190.0, 1600.0, 0.80, 0.05),
        (194.0, 1600.0, 0.80, 0.05),
        (213.0, 1600.0, 0.95, 0.05),
        (274.0, 1600.0, 1.00, 0.02),
    ];

    #[test]
    fn grass_follows_the_plots_all_year() {
        for (day, z, dry, tol) in MEASURED {
            let e = grass_dry(day, z);
            assert!((e - dry).abs() <= tol, "day {day} at {z} m: {e:.2}, measured {dry:.2}");
        }
        for z in [1200.0, 1290.0, 1600.0, 2000.0, 2700.0, 3300.0] {
            for day in 1..=366 {
                let next = if day == 366 { 1 } else { day + 1 };
                let step = (grass_dry(next as f32, z) - grass_dry(day as f32, z)).abs();
                assert!(step < 0.045, "{step:.3} from day {day} to {next} at {z} m");
            }
            assert_eq!((grass_dry(366.0, z), grass_dry(1.0, z)), (1.0, 1.0));
        }
        // 2.7 days later per 100 m where it was measured; mountain meadows green on 25 June, straw in October
        assert!((grass_dry(164.0, 1600.0) - grass_dry(166.7, 1700.0)).abs() < 1e-3);
        assert!(grass_dry(177.0, 2700.0) < 0.05 && grass_dry(290.0, 2700.0) > 0.95);
        assert!((grass_dry(177.0, 1290.0) - GRASS_JUNE).abs() < 1e-3);
        assert!(grass_since_june(GRASS_JUNE) == [0.0, 0.0] && grass_since_june(1.0) == [0.0, 1.0] && grass_since_june(0.0) == [1.0, 0.0]);
    }

    /// The shader's twin has these constants and this formula, and every place that shows grass calls it.
    #[test]
    fn grass_year_shader_matches() {
        let src = include_str!("../shaders/grass_year.slang");
        let get = |name: &str| -> Vec<f32> {
            let line = src.lines().find(|l| l.starts_with("static const") && l.contains(&format!(" {name} = "))).unwrap_or_else(|| panic!("{name} not in grass_year.slang"));
            let v = line.split_once('=').unwrap().1.split(';').next().unwrap();
            v.replace("float2(", "").replace(')', "").split(',').map(|x| x.trim().parse().unwrap()).collect()
        };
        assert_eq!(get("GRASS_GREENING"), GRASS_GREENING);
        assert_eq!(get("GRASS_CURING"), GRASS_CURING);
        assert_eq!(get("GRASS_RANGE_M"), GRASS_RANGE_M);
        assert_eq!((get("GRASS_UPSLOPE_M"), get("GRASS_UPSLOPE_DAYS")), (GRASS_UPSLOPE_M.to_vec(), vec![GRASS_UPSLOPE_DAYS]));
        assert_eq!((get("GRASS_LEVEL_M"), get("GRASS_DAYS_PER_M"), get("GRASS_JUNE")), (vec![GRASS_LEVEL_M], vec![GRASS_DAYS_PER_M], vec![GRASS_JUNE]));
        for line in [
            "float z = clamp(elevation_m, GRASS_RANGE_M.x, GRASS_RANGE_M.y);",
            "doy - GRASS_DAYS_PER_M * (z - GRASS_LEVEL_M);",
            "GRASS_UPSLOPE_DAYS * smoothstep(GRASS_UPSLOPE_M.x, GRASS_UPSLOPE_M.y, z);",
            "1.0 - smoothstep(GRASS_GREENING.x, GRASS_GREENING.y, d) * (1.0 - smoothstep(GRASS_CURING.x, GRASS_CURING.y, d - late))",
            "saturate(float2(1.0 - dry / GRASS_JUNE, (dry - GRASS_JUNE) / (1.0 - GRASS_JUNE)))",
        ] {
            assert!(src.contains(line), "{line}");
        }
        for (name, user, call, calls) in [
            ("grass.slang: blades, far tufts, canopy", include_str!("../../grass/shaders/grass.slang"), "= grass_year(", 3),
            ("shrubs.slang: openings", include_str!("../../shrubs/shaders/shrubs.slang"), "grass_dry(F.season.x, hh)", 1),
            ("steppe.slang: far steppe", include_str!("../../materials/shaders/include/steppe.slang"), "grass_dry(F.steppe_sage.z, ", 1),
        ] {
            assert!(user.contains("ecology/shaders/grass_year.slang\"") && user.matches("grass_dry(").count() == 1 && user.matches(call).count() == calls, "{name}");
        }
    }

    #[test]
    fn shares_sum_to_one() {
        for c in crate::communities() {
            let w = community_kinds(c.id);
            assert!((w.iter().sum::<f32>() - 1.0).abs() < 1e-5 && w.iter().all(|x| *x >= -1e-6), "{} {w:?}", c.id);
        }
    }
}
