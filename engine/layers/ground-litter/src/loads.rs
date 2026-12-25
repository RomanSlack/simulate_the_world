//! What lies on the ground in each Wasatch forest type, measured. US Forest Inventory and
//! Analysis plots of Utah (DataMart CSV, read 2026-12-24), reduced by `tools/fia_loads.py`;
//! Wasatch counties, statewide for cottonwood. Plot counts are in the README table.

/// One forest type. Volumes in m3 per hectare, counts per hectare.
#[derive(Clone, Copy, Debug)]
pub struct Load {
    pub name: &'static str,
    /// Down wood over 7.6 cm: volume, and metres of log per hectare.
    pub cwd_m3: f32,
    pub log_m: f32,
    /// Logs per hectare by large-end diameter class ([`CLASS_CM`]).
    pub logs: [f32; 5],
    /// Share of log length in decay classes 1 (fresh) to 5 (a soft mound).
    pub decay: [f32; 5],
    /// Twigs under 6 mm, 6 to 25 mm, branches 25 to 76 mm.
    pub fine_m3: [f32; 3],
    pub litter_cm: f32,
    pub duff_cm: f32,
    /// Trees under 2.5 cm thick, at least 15 cm (conifer) or 30 cm (broadleaf) tall.
    pub seedlings: f32,
    /// Share of those that are conifers.
    pub seedling_conifer: f32,
}

/// Large-end diameter classes of FIA logs (cm).
pub const CLASS_CM: [(f32, f32); 5] = [(7.6, 12.7), (12.7, 22.9), (22.9, 38.1), (38.1, 53.3), (53.3, 76.0)];
/// Log length by class, m, at probabilities 0, 0.25, 0.5, 0.75 and 1, one log one vote: the
/// 637 logs measured end to end (2002 to 2006). The last value is set so the mean is the
/// measured one (1.8, 2.8, 4.0, 5.7, 10.9 m) when the last quarter rises as a cube.
pub const LENGTH_M: [[f32; 5]; 5] = [
    [0.9, 0.9, 1.2, 2.1, 8.1],
    [0.9, 1.2, 1.8, 3.4, 14.0],
    [0.9, 1.5, 2.4, 4.0, 26.6],
    [0.9, 1.8, 3.7, 6.7, 33.9],
    [1.2, 4.0, 8.5, 18.3, 30.5],
];
/// Small end over large end, but never thinner than 7.6 cm, where the inventory stops measuring.
/// Of 0.50 to 0.70, one half fits the measured volumes best: 0.85 to 1.26 of them over the ten
/// forest types, 1.05 on average.
pub const SMALL_END: f32 = 0.5;

pub const SPRUCE_FIR: usize = 0;
pub const DOUGLAS_FIR: usize = 1;
pub const WHITE_FIR: usize = 2;
pub const LODGEPOLE: usize = 3;
pub const ASPEN: usize = 4;
pub const COTTONWOOD: usize = 5;
pub const GAMBEL_OAK: usize = 6;
pub const MAPLE: usize = 7;
pub const PINYON_JUNIPER: usize = 8;
pub const MAHOGANY: usize = 9;

pub const LOADS: [Load; 10] = [
    Load { name: "spruce-fir", cwd_m3: 88.7, log_m: 2695., logs: [239., 454., 197., 28., 6.], decay: [0.016, 0.138, 0.422, 0.332, 0.092], fine_m3: [0.56, 4.59, 12.86], litter_cm: 2.1, duff_cm: 1.5, seedlings: 3044., seedling_conifer: 0.86 },
    Load { name: "Douglas-fir", cwd_m3: 61.8, log_m: 1855., logs: [267., 289., 103., 20., 5.], decay: [0.015, 0.217, 0.345, 0.360, 0.064], fine_m3: [0.63, 5.04, 17.12], litter_cm: 2.8, duff_cm: 1.8, seedlings: 1866., seedling_conifer: 0.65 },
    Load { name: "white fir", cwd_m3: 41.8, log_m: 1284., logs: [182., 200., 70., 9., 7.], decay: [0.048, 0.220, 0.477, 0.175, 0.080], fine_m3: [0.60, 3.82, 11.19], litter_cm: 2.7, duff_cm: 1.5, seedlings: 3679., seedling_conifer: 0.20 },
    Load { name: "lodgepole", cwd_m3: 84.6, log_m: 2481., logs: [217., 365., 217., 37., 1.], decay: [0.050, 0.176, 0.370, 0.269, 0.135], fine_m3: [0.45, 3.13, 8.65], litter_cm: 1.8, duff_cm: 1.3, seedlings: 4126., seedling_conifer: 0.82 },
    Load { name: "aspen", cwd_m3: 48.7, log_m: 2321., logs: [250., 458., 128., 15., 1.], decay: [0.022, 0.163, 0.468, 0.306, 0.041], fine_m3: [0.27, 2.56, 9.31], litter_cm: 1.8, duff_cm: 1.0, seedlings: 3285., seedling_conifer: 0.18 },
    Load { name: "cottonwood", cwd_m3: 21.9, log_m: 1013., logs: [113., 220., 40., 8., 0.], decay: [0.029, 0.336, 0.509, 0.105, 0.021], fine_m3: [0.33, 2.29, 7.13], litter_cm: 1.9, duff_cm: 0.5, seedlings: 2136., seedling_conifer: 0.05 },
    Load { name: "Gambel oak", cwd_m3: 2.8, log_m: 239., logs: [64., 35., 7., 0., 0.], decay: [0.013, 0.300, 0.385, 0.287, 0.015], fine_m3: [0.29, 2.61, 5.92], litter_cm: 2.8, duff_cm: 0.9, seedlings: 14124., seedling_conifer: 0.0 },
    Load { name: "bigtooth maple", cwd_m3: 16.4, log_m: 1096., logs: [194., 181., 60., 1., 0.], decay: [0.026, 0.126, 0.599, 0.234, 0.015], fine_m3: [0.30, 2.45, 8.61], litter_cm: 2.6, duff_cm: 1.1, seedlings: 9514., seedling_conifer: 0.0 },
    Load { name: "pinyon-juniper", cwd_m3: 5.2, log_m: 279., logs: [48., 43., 13., 3., 0.], decay: [0.055, 0.274, 0.454, 0.200, 0.018], fine_m3: [0.22, 1.55, 3.18], litter_cm: 0.9, duff_cm: 0.2, seedlings: 1286., seedling_conifer: 0.20 },
    Load { name: "mountain mahogany", cwd_m3: 6.2, log_m: 266., logs: [43., 35., 20., 1., 1.], decay: [0.022, 0.142, 0.583, 0.233, 0.021], fine_m3: [0.29, 1.78, 2.51], litter_cm: 1.7, duff_cm: 0.8, seedlings: 3885., seedling_conifer: 0.10 },
];

/// Representative diameters (m) of the three fine classes, to turn volume into length: the
/// class middles, by area (3, 14 and 45 mm).
pub const FINE_D: [f32; 3] = [0.003, 0.014, 0.045];

impl Load {
    /// Metres of fine wood of class `k` on a square metre.
    pub fn fine_m(&self, k: usize) -> f32 {
        self.fine_m3[k] * 1e-4 / (std::f32::consts::FRAC_PI_4 * FINE_D[k] * FINE_D[k])
    }
    /// Share of the ground hidden by the two twig classes lying side by side.
    pub fn twig_cover(&self) -> f32 {
        self.fine_m(0) * FINE_D[0] + self.fine_m(1) * FINE_D[1]
    }
}
