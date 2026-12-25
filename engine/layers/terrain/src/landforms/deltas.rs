//! Deltas, spits and bars of Lake Bonneville, wavelengths 32 m to 2 m (stream 27 x 256).
//! Law, sources, windows and misses: docs/research/landforms/deltas.md.
//!
//! The big shape (flat top, steep front, cut by the river as the lake fell) is in the survey. Missing
//! at 32 m: the finger gullies that cut fronts of silt and sand side by side from the lip down, and
//! the faint swells of the top. Fronts of clean gravel stay plane: they drain through, not over.
#[path = "site.rs"]
mod site;
use site::{COARSE, Ground, Relief, Site, hash, unit, zero_mean};

const STREAM: u32 = 27 * 256;
/// Gully spacing on the front and that of the smaller set on the walls, m.
const WAVE: [f32; 2] = [36.0, 18.0];
/// Reach of a stamp in cell widths; the jitter is +-0.25, so 3 x 3 cells hold every stamp.
const REACH: f32 = 1.25;
/// Depth of the gullies per slope of the 32 m surface, m, and the most they reach, m.
const DEPTH: f32 = 34.0;
const DEEPEST: f32 = 6.5;
/// Depth of the smaller set against the first.
const SMALL: f32 = 0.3;
/// Grain of a front: height of the noise at levels 18 to 22 (cells of 32 to 2 m), m. The 32 and 16 m
/// waves belong to silt; on clean gravel they made lumps that the survey does not have.
const GRAIN: [f32; 5] = [1.4, 0.40, 0.27, 0.15, 0.12];
/// Share of the grain left on the flat top.
const TOP: f32 = 0.22;

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Place on cube face 4, scaled so the lake basin lies within about -1.3 to 1.4 both ways.
fn basin(s: &Site) -> [f32; 2] {
    let q = |v: u32| { let t = v as f32 / 4_294_967_296.0;
        if t >= 0.5 { (4.0 * t * t - 1.0) / 3.0 } else { (1.0 - 4.0 * (1.0 - t) * (1.0 - t)) / 3.0 } };
    [(q(s.i) + 0.920_959_8) / 0.05, (q(s.j) + 0.423_445_3) / 0.035]
}

/// Rise of the Bonneville shore since, m. The fit is form-benches' (benches.rs `rebound`), copied so
/// that this file compiles alone; form-sum may point it there.
pub fn rebound(s: &Site) -> f32 {
    const C: [[f32; 6]; 6] = [
        [56.992, 9.002, -74.707, -21.303, 22.979, 10.623],
        [-28.439, 3.153, 42.722, 7.946, -21.072, 0.0],
        [-60.935, -43.325, 28.624, 45.658, 0.0, 0.0],
        [41.144, -3.272, -44.070, 0.0, 0.0, 0.0],
        [16.965, 21.725, 0.0, 0.0, 0.0, 0.0],
        [-13.723, 0.0, 0.0, 0.0, 0.0, 0.0],
    ];
    let [a, b] = basin(s);
    C.iter().rev().fold(0.0, |h, r| h * a + r.iter().rev().fold(0.0, |g, c| g * b + c))
}

/// 0 to 1: the lake stood here, its loose deposits lie here, and a river has since cut down beside them.
pub fn weight(s: &Site) -> f32 {
    if s.face != 4 { return 0.0; }
    let kind = match s.ground { Ground::LakeBeds => 1.0, Ground::Sand => 0.6, Ground::Alluvium => 0.4, _ => return 0.0 };
    let [a, b] = basin(s);
    let r = rebound(s);
    let inside = (1.0 - smooth(0.85, 1.0, (a / 1.4).powi(2) + (b / 1.3).powi(2))) * smooth(-3.0, 2.0, r);
    // Bonneville shore (1552 m) down to the front of the Provo deltas and the lower ones, which the
    // field guide puts 75 m below Provo (1445 m). Rebound shares as in benches.rs.
    let z = smooth(1360.0 + 0.4 * r, 1385.0 + 0.5 * r, s.elev) * (1.0 - smooth(1554.0 + r, 1566.0 + r, s.elev));
    // Tops and fronts stand above today's streams; the plain below them does not.
    kind * inside * z * smooth(4.0, 12.0, s.above_channel) * (1.0 - smooth(0.6, 0.9, s.slope())) * (1.0 - smooth(0.3, 0.7, s.rock))
}

/// Value noise of one level, -1 to 1: 4 hashes.
fn noise(s: &Site, seed: [u32; 4], level: u32) -> f32 {
    let (i, j) = s.cell(level);
    let [u, v] = s.uv(level).map(|t| t * t * t * (t * (6.0 * t - 15.0) + 10.0));
    let c = |a: u32, b: u32| unit(hash(seed, s.face, level, i.wrapping_add(a), j.wrapping_add(b), STREAM + 2)[0]) * 2.0 - 1.0;
    (c(0, 0) * (1.0 - u) + c(1, 0) * u) * (1.0 - v) + (c(0, 1) * (1.0 - u) + c(1, 1) * u) * v
}

/// Side-by-side gullies `wave` metres apart, down the fall `g`: about 0.1 in the bed, 1 on the spur,
/// 0.64 where neighbouring sets disagree. `bend` 1 turns them with the 32 m surface. 9 hashes.
fn fingers(s: &Site, seed: [u32; 4], g: [f32; 2], bend: f32, level: u32, wave: f32, stream: u32) -> f32 {
    let size = s.width(level);
    let l = g[0].hypot(g[1]).max(1e-6);
    let down = [-g[0] / l, -g[1] / l];
    let (mut c, mut q, mut w) = (0.0, 0.0, 0.0);
    for (ci, cj) in s.around(level) {
        let r = hash(seed, s.face, level, ci, cj, stream);
        let d = s.from_cell(level, ci, cj);
        let d = [d[0] + (unit(r[0]) - 0.5) * 0.5 * size, d[1] + (unit(r[1]) - 0.5) * 0.5 * size];
        let t = 1.0 - (d[0] * d[0] + d[1] * d[1]) / (REACH * REACH * size * size);
        if t <= 0.0 { continue; }
        // The fall half way to the stamp's middle.
        let (u, v) = (d[0] * down[0] + d[1] * down[1], d[1] * down[0] - d[0] * down[1]);
        let (gu, gv) = (0.5 * bend * (s.curv[0] * u + s.twist * v), 0.5 * bend * (s.curv[1] * v + s.twist * u));
        let m = [g[0] - gu * down[0] + gv * down[1], g[1] - gu * down[1] - gv * down[0]];
        let across = (d[1] * m[0] - d[0] * m[1]) / m[0].hypot(m[1]).max(0.04);
        let (sn, cs) = ((across * (0.8 + 0.4 * unit(r[2])) / wave + unit(r[3])) * std::f32::consts::TAU).sin_cos();
        c += t * t * cs;
        q += t * t * sn;
        w += t * t;
    }
    let m = c.hypot(q);
    // |sin| of half the phase: a V bed between round spurs, the bed a little worn.
    let v = ((0.5 - 0.5 * c / m.max(1e-6)) + 0.01).sqrt();
    // In a sharp hollow the local fall turns within one gully: a spur there would dam it.
    let room = 1.0 - smooth(0.6, 1.8, bend * s.curv[1].abs() * wave / l);
    0.64 + (v - 0.64) * smooth(0.0, 0.45, m / w.max(1e-6)) * room
}

/// Before the cell mean is taken out, m. `wide` is the uphill gradient of the ground smoothed over
/// about 100 m (Gaussian, sigma 30 m): the lidar's gullies follow that, not the fall of the 32 m
/// surface, which already turns into the larger gullies. At most 38 hashes, 5 square roots, 18 sin_cos.
pub fn raw_along(s: &Site, seed: [u32; 4], wide: [f32; 2]) -> f32 { cut(s, seed, wide, 0.0) }

/// As [`raw_along`] where only the 32 m surface is known: right heights, wilder directions.
pub fn raw(s: &Site, seed: [u32; 4]) -> f32 { cut(s, seed, s.grad, 1.0) }

fn cut(s: &Site, seed: [u32; 4], wide: [f32; 2], bend: f32) -> f32 {
    // Zero where either is level: the top stays whole right up to the lip.
    let slope = (s.slope() * wide[0].hypot(wide[1])).sqrt();
    // Silt and sand shed water and are cut; clean gravel stands plane and steep over a whole cell.
    let silt = match s.ground { Ground::LakeBeds => 1.0, Ground::Sand | Ground::Alluvium => 0.06, _ => 0.6 };
    let mut h = 0.0;
    // A front that gullies have eaten back lies gently at 32 m. One that still stands at 20 degrees or
    // more over a whole cell is plane: drained through, or held by brush (west wall of Dimple Dell).
    // Judged on the wide fall, or gullies would come back in a band at the lip and foot of such a front.
    let far = wide[0].hypot(wide[1]);
    let eaten = silt * (1.0 - 0.9 * smooth(0.14, 0.25, far));
    let depth = eaten * smooth(0.03, 0.09, slope) * smooth(0.04, 0.12, far) * (DEPTH * slope / (1.0 + (DEPTH * slope / DEEPEST).powi(2)).sqrt());
    if depth > 0.0 {
        let v = fingers(s, seed, wide, bend, COARSE, WAVE[0], STREAM);
        let f = fingers(s, seed, wide, bend, COARSE + 1, WAVE[1], STREAM + 1);
        // The small set cuts the walls and spurs, not the bed.
        h += depth * (v - 0.64 + SMALL * v * (f - 0.64));
    }
    let front = smooth(0.02, 0.15, slope);
    for (k, a) in GRAIN.into_iter().enumerate() {
        let a = a * (TOP + (1.0 - TOP) * front) * if k < 2 { 0.3 + 0.7 * eaten * front } else { 1.0 - 0.6 * eaten * front };
        h += a * noise(s, seed, COARSE + k as u32);
    }
    h
}

pub fn relief(s: &Site, seed: [u32; 4]) -> Relief {
    Relief { dh: zero_mean(s, |p| raw(p, seed)), loose: 0.0, d50: 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use site::stats;
    const SEED: [u32; 4] = [7, 11, 13, 17];

    /// 192 m of 1 m lidar (USGS 3DEP). Middle in UTM 12 N; slope quantiles 10 to 99 % in degrees; relief
    /// per octave from 2 m to 32 m left after the smooth surface through the 32 m means is taken off;
    /// the slopes of that surface; the means, cm above `base`, 10 x 10 cells from the north-west.
    struct W { name: &'static str, at: [u32; 2], test: bool, slopes: [f32; 6], octaves: [f32; 5], coarse: [f32; 6], base: f32, cm: [i32; 100] }
    #[rustfmt::skip]
    const WINDOWS: [W; 12] = [
W { name: "dellW", at: [431170, 4490680], test: false, slopes: [8.0, 11.4, 17.8, 26.9, 32.7, 41.4], octaves: [0.071, 0.124, 0.195, 0.278, 0.369], coarse: [8.5, 11.3, 17.8, 27.3, 31.0, 34.0], base: 1475.0, cm: [7459, 7344, 7368, 6769, 5042, 3409, 2260, 1489, 887, 606, 7421, 7398, 7600, 6702, 4755, 3055, 2230, 1470, 699, 505, 7338, 7253, 7477, 6769, 5024, 3138, 2060, 1522, 914, 386, 7372, 7093, 7196, 6735, 5489, 3594, 2067, 1351, 832, 342, 7456, 7038, 7092, 6599, 5494, 3752, 2105, 1306, 687, 244, 7398, 7378, 7168, 6392, 5064, 3484, 2172, 1223, 591, 215, 7289, 7417, 7024, 5879, 4346, 2871, 1897, 1219, 579, 136, 7198, 7205, 6609, 5028, 3405, 2397, 1751, 1136, 686, 132, 7181, 7160, 6413, 4595, 2963, 2125, 1581, 1145, 726, 100, 7122, 7085, 6390, 4560, 2883, 2025, 1514, 1087, 697, 246] },
W { name: "dellE", at: [431340, 4490700], test: false, slopes: [1.8, 4.6, 11.0, 21.2, 30.4, 40.3], octaves: [0.106, 0.196, 0.336, 0.497, 0.773], coarse: [2.6, 6.9, 11.9, 17.4, 23.2, 29.1], base: 1475.0, cm: [3098, 1944, 1324, 824, 726, 1467, 2729, 3276, 3368, 3449, 2983, 1982, 1242, 632, 608, 1319, 2733, 3231, 3307, 3379, 2651, 1946, 1317, 571, 506, 1512, 2844, 3201, 3240, 3297, 2838, 1820, 1304, 695, 414, 1548, 2951, 3110, 3175, 3228, 3073, 1792, 1144, 595, 350, 1564, 2860, 3044, 3111, 3149, 3209, 1822, 1086, 448, 319, 1468, 2421, 2966, 3015, 3050, 2845, 1800, 1001, 327, 354, 1287, 2268, 2849, 2926, 2959, 2388, 1619, 1032, 416, 204, 1035, 2086, 2827, 2889, 2901, 2065, 1488, 980, 527, 75, 862, 2102, 2751, 2785, 2811, 1901, 1431, 1017, 548, 18, 334, 1434, 2570, 2708, 2754] },
W { name: "gulA", at: [387950, 4379000], test: false, slopes: [6.9, 10.1, 15.3, 21.4, 27.0, 34.3], octaves: [0.138, 0.258, 0.447, 0.697, 0.735], coarse: [5.3, 7.5, 9.8, 12.9, 16.1, 19.0], base: 1461.0, cm: [3026, 3064, 3100, 3136, 3173, 3190, 2865, 2663, 3070, 3013, 3019, 3045, 3091, 3066, 3076, 2997, 2323, 2827, 2820, 2737, 2931, 2716, 2885, 2664, 2865, 2585, 2014, 2593, 2393, 2221, 2507, 2246, 2664, 2330, 2557, 2171, 1576, 2012, 1790, 1679, 1947, 2107, 2264, 1851, 2144, 1681, 1307, 1418, 1322, 1794, 1485, 1570, 1520, 1354, 1628, 1269, 989, 1063, 1667, 2226, 1024, 1127, 1044, 906, 1020, 874, 771, 1344, 1596, 1526, 579, 645, 633, 605, 569, 510, 735, 865, 910, 1011, 300, 311, 282, 271, 415, 556, 602, 775, 848, 988, 47, 37, 270, 640, 942, 1090, 1209, 1277, 1377, 1635] },
W { name: "gulC", at: [385966, 4378500], test: false, slopes: [2.7, 4.6, 7.5, 11.8, 17.3, 28.6], octaves: [0.074, 0.134, 0.246, 0.386, 0.63], coarse: [2.1, 3.3, 5.9, 9.5, 12.2, 15.8], base: 1450.0, cm: [1789, 1883, 2037, 2098, 2167, 2223, 2283, 2399, 2456, 2592, 1699, 1765, 1865, 1957, 2032, 2079, 2167, 2265, 2431, 2576, 1578, 1656, 1794, 1853, 1907, 1993, 2122, 2258, 2378, 2519, 1520, 1621, 1704, 1830, 1946, 2045, 2125, 2307, 2366, 2359, 1729, 1886, 1914, 1920, 1893, 1587, 1867, 1964, 1915, 1728, 1811, 1661, 1723, 1539, 1308, 1183, 1673, 1401, 1324, 1226, 1395, 1131, 1249, 998, 829, 901, 1054, 854, 900, 821, 821, 766, 774, 625, 536, 707, 648, 579, 616, 569, 567, 482, 420, 398, 323, 328, 332, 399, 329, 312, 275, 227, 165, 140, 95, 56, 95, 106, 81, 61] },
W { name: "scarp", at: [387650, 4376160], test: false, slopes: [2.3, 4.2, 8.4, 14.7, 17.9, 22.7], octaves: [0.081, 0.151, 0.28, 0.493, 0.787], coarse: [2.2, 3.3, 5.5, 8.9, 10.7, 15.6], base: 1441.0, cm: [127, 39, 184, 247, 253, 313, 315, 334, 428, 761, 809, 632, 543, 518, 525, 560, 686, 848, 1006, 1432, 1818, 1616, 1067, 1064, 1016, 1043, 1169, 1428, 1646, 1845, 1976, 1675, 1455, 1338, 1529, 1492, 1324, 1895, 2009, 1959, 1971, 1752, 1800, 1553, 1875, 1749, 1475, 2001, 2057, 2003, 2036, 1868, 1893, 1796, 2013, 1867, 1738, 1964, 2065, 2008, 2142, 2122, 2139, 2075, 2078, 1975, 1931, 2046, 2074, 1990, 2196, 2259, 2301, 2301, 2191, 2093, 2077, 2120, 2068, 2045, 2249, 2302, 2330, 2329, 2291, 2289, 2285, 2267, 2193, 2126, 2296, 2316, 2329, 2319, 2319, 2321, 2318, 2299, 2276, 2244] },
W { name: "gulB", at: [388200, 4379100], test: true, slopes: [5.8, 8.7, 12.7, 17.7, 22.4, 29.9], octaves: [0.101, 0.19, 0.343, 0.568, 0.75], coarse: [3.8, 6.0, 8.9, 12.7, 16.2, 19.5], base: 1473.0, cm: [2176, 2209, 2240, 2270, 2302, 2335, 2350, 2393, 2427, 2389, 2119, 2169, 2213, 2239, 2224, 2187, 2228, 2369, 2249, 1990, 1922, 2135, 2161, 2083, 1893, 1830, 2081, 2239, 1975, 1649, 1833, 1849, 1966, 1761, 1447, 1615, 1837, 2025, 1623, 1366, 1683, 1578, 1675, 1452, 1180, 1691, 1516, 1838, 1415, 1289, 1297, 1096, 1271, 897, 1386, 1468, 1263, 1514, 1053, 1011, 709, 553, 647, 1009, 1514, 1093, 794, 831, 645, 773, 138, 403, 990, 1478, 1344, 702, 385, 554, 826, 1289, 305, 956, 1065, 810, 506, 220, 534, 1226, 1561, 1697, 452, 426, 312, 214, 63, 355, 801, 1256, 1149, 1025] },
W { name: "gulD", at: [386579, 4378770], test: true, slopes: [4.9, 9.1, 14.1, 20.9, 26.7, 34.5], octaves: [0.14, 0.263, 0.478, 0.779, 1.043], coarse: [3.9, 6.6, 8.9, 11.4, 13.2, 17.3], base: 1450.0, cm: [2827, 2848, 2874, 2926, 2939, 2967, 2964, 2981, 3030, 3055, 2823, 2847, 2923, 3032, 3024, 3047, 2801, 2725, 2859, 3046, 2848, 2893, 2992, 2997, 2922, 2772, 2371, 2464, 2627, 2982, 2905, 2871, 2809, 2608, 2504, 2301, 1859, 2147, 2425, 2775, 2612, 2422, 2273, 2092, 2199, 1850, 1512, 1728, 2153, 2353, 2319, 1885, 2009, 1784, 1836, 1396, 1097, 1431, 1911, 2120, 1830, 1429, 1621, 1587, 1548, 886, 926, 1481, 1306, 1584, 1514, 1011, 1036, 1178, 1018, 658, 845, 1026, 808, 778, 1033, 778, 718, 779, 604, 487, 524, 531, 462, 352, 654, 544, 496, 459, 351, 291, 242, 197, 181, 76] },
W { name: "dell", at: [430180, 4490400], test: true, slopes: [4.2, 8.5, 14.3, 21.5, 28.1, 36.9], octaves: [0.085, 0.155, 0.26, 0.39, 0.528], coarse: [3.3, 7.9, 13.4, 20.8, 24.6, 26.7], base: 1464.0, cm: [4572, 4580, 4595, 4604, 4604, 4632, 4672, 4779, 5016, 5235, 4700, 4627, 4649, 4649, 4677, 4670, 4708, 4824, 4984, 5201, 4447, 4215, 4256, 4550, 4708, 4698, 4797, 4974, 5075, 5216, 3578, 3131, 3088, 3766, 4547, 4828, 4967, 5024, 4989, 4958, 2623, 2043, 2111, 2698, 3761, 4585, 4533, 4318, 4138, 3962, 2000, 1352, 1438, 1804, 2842, 3637, 3314, 2916, 2665, 2478, 1467, 954, 959, 1317, 1952, 2353, 2186, 1860, 1723, 1707, 1116, 690, 587, 1074, 1247, 1553, 1402, 1210, 1156, 1258, 986, 424, 341, 755, 779, 902, 883, 734, 753, 880, 1015, 91, 61, 419, 313, 510, 525, 388, 402, 704] },
W { name: "spitW", at: [384363, 4479600], test: true, slopes: [1.3, 2.6, 5.1, 21.0, 26.3, 31.2], octaves: [0.05, 0.078, 0.125, 0.166, 0.263], coarse: [1.1, 2.1, 4.4, 18.5, 26.0, 28.5], base: 1547.0, cm: [868, 978, 1159, 1448, 2085, 3271, 3738, 3901, 3989, 4020, 809, 933, 1110, 1418, 2311, 3464, 3792, 3924, 3999, 4028, 761, 890, 1053, 1408, 2608, 3599, 3851, 3967, 4028, 4040, 688, 804, 963, 1563, 2944, 3693, 3910, 4021, 4093, 4069, 613, 705, 861, 1796, 3224, 3751, 3958, 4048, 4114, 4080, 528, 585, 876, 2166, 3456, 3827, 3984, 4042, 4114, 4078, 400, 449, 1119, 2596, 3606, 3903, 4017, 4059, 4093, 4025, 241, 456, 1572, 2993, 3739, 3949, 4032, 4067, 4080, 3926, 130, 656, 2038, 3327, 3831, 3972, 4049, 4077, 4059, 3817, 84, 978, 2422, 3556, 3886, 3984, 4050, 4071, 4058, 3713] },
W { name: "spitE", at: [384590, 4479640], test: true, slopes: [1.1, 2.1, 9.8, 19.3, 21.9, 24.7], octaves: [0.035, 0.056, 0.101, 0.171, 0.323], coarse: [0.7, 1.4, 10.3, 18.5, 21.1, 23.4], base: 1555.0, cm: [3063, 3147, 3199, 3265, 3290, 3259, 2705, 1653, 740, 534, 3108, 3189, 3223, 3276, 3269, 3111, 2348, 1387, 583, 359, 3125, 3197, 3231, 3259, 3225, 2731, 1866, 990, 386, 328, 3163, 3220, 3240, 3233, 3094, 2235, 1324, 474, 284, 295, 3216, 3279, 3261, 3221, 2680, 1607, 691, 259, 253, 264, 3253, 3312, 3274, 3043, 2084, 1002, 291, 197, 225, 245, 3251, 3320, 3269, 2619, 1492, 564, 151, 164, 204, 248, 3253, 3298, 3221, 2321, 1157, 316, 105, 139, 180, 232, 3268, 3284, 3105, 2014, 653, 79, 71, 113, 144, 196, 3277, 3258, 2985, 1716, 392, 13, 27, 82, 123, 238] },
W { name: "barN", at: [383800, 4480335], test: true, slopes: [2.9, 12.8, 25.9, 33.0, 36.0, 39.9], octaves: [0.058, 0.086, 0.138, 0.206, 0.295], coarse: [3.7, 12.5, 26.7, 32.4, 35.6, 37.0], base: 1488.0, cm: [1581, 1611, 1543, 1480, 1238, 746, 504, 191, 137, 60, 1651, 1644, 1642, 1586, 1247, 655, 359, 241, 151, 140, 1642, 1727, 1617, 1183, 603, 366, 280, 238, 406, 768, 1155, 1298, 949, 527, 396, 354, 460, 866, 1464, 2158, 836, 702, 581, 652, 860, 1169, 1651, 2189, 3018, 3937, 744, 984, 1396, 1920, 2337, 2715, 3291, 4014, 5048, 5984, 1589, 2324, 3019, 3780, 4324, 4649, 5236, 6069, 7062, 7693, 3316, 4030, 4870, 5875, 6558, 6826, 7307, 7928, 8381, 8649, 5357, 5951, 6891, 7715, 8094, 8394, 8641, 8835, 8965, 9004, 7442, 7952, 8463, 8689, 8854, 8960, 8989, 8993, 9001, 9026] },
W { name: "barS", at: [383400, 4479980], test: false, slopes: [1.2, 2.1, 3.4, 8.2, 19.1, 23.1], octaves: [0.034, 0.051, 0.088, 0.16, 0.327], coarse: [0.9, 1.9, 3.1, 9.7, 17.7, 20.7], base: 1559.0, cm: [153, 1155, 1152, 614, 1200, 1442, 1623, 1706, 1764, 1814, 1153, 1977, 1958, 1873, 1875, 1842, 1824, 1838, 1880, 1902, 1992, 2150, 2110, 2057, 2005, 1968, 1964, 1965, 1975, 1992, 2312, 2259, 2197, 2148, 2113, 2088, 2074, 2060, 2029, 1986, 2376, 2323, 2251, 2168, 2059, 1928, 1766, 1566, 1354, 1171, 1991, 2020, 1717, 1381, 1151, 986, 852, 746, 695, 677, 935, 948, 761, 649, 606, 588, 581, 572, 564, 560, 568, 558, 523, 519, 503, 482, 462, 449, 427, 423, 408, 383, 274, 322, 354, 340, 319, 306, 280, 262, 219, 214, 176, 178, 175, 162, 143, 124, 91, 61] },
    ];
    const N: usize = 320;

    /// Uniform cubic B-spline through the means of 10 x 10 cells of 32 m, on 1 m cells.
    fn weave(means: &[f32]) -> Vec<f32> {
        let basis = |x: usize| { let p = (x as f32 + 0.5) / 32.0 - 0.5; let k = p.floor(); let t = p - k;
            (k as i32 - 1, [(1.0 - t).powi(3) / 6.0, (3.0 * t * t * t - 6.0 * t * t + 4.0) / 6.0, (-3.0 * t * t * t + 3.0 * t * t + 3.0 * t + 1.0) / 6.0, t * t * t / 6.0]) };
        let b: Vec<_> = (0..N).map(basis).collect();
        let at = |c: &[f32]| -> Vec<f32> {
            let rows: Vec<f32> = (0..10 * N).map(|k| { let (r, x) = (k / N, k % N); let (o, w) = b[x];
                (0..4).map(|q| w[q] * c[r * 10 + (o + q as i32).clamp(0, 9) as usize]).sum() }).collect();
            (0..N * N).map(|k| { let (o, w) = b[k / N]; (0..4).map(|q| w[q] * rows[(o + q as i32).clamp(0, 9) as usize * N + k % N]).sum() }).collect() };
        let mut c = means.to_vec();
        for _ in 0..30 { let m = cells(&at(&c)); for k in 0..100 { c[k] += means[k] - m[k]; } }
        at(&c)
    }
    fn cells(h: &[f32]) -> Vec<f32> {
        let mut m = vec![0.0f64; 100];
        for (k, v) in h.iter().enumerate() { m[k / N / 32 * 10 + k % N / 32] += f64::from(*v) / 1024.0; }
        m.into_iter().map(|v| v as f32).collect()
    }
    fn middle(h: &[f32]) -> Vec<f32> { (0..192 * 192).map(|k| h[(k / 192 + 64) * N + k % 192 + 64]).collect() }

    /// Ours on the smooth surface of a window, and that surface, both 320 m wide. North is up.
    fn lay(w: &W, seed: [u32; 4], with_wide: bool) -> (Vec<f32>, Vec<f32>) {
        let c = weave(&w.cm.map(|v| v as f32 / 100.0));
        let ground = if w.name.starts_with("gul") || w.name == "scarp" || w.name.starts_with("dell") { Ground::LakeBeds } else { Ground::Alluvium };
        let p = |x: i32, y: i32| c[y.clamp(0, 319) as usize * N + x.clamp(0, 319) as usize];
        // Gaussian, sigma 30 m, along rows and then columns.
        let blur = |h: &[f32]| -> Vec<f32> { let w: Vec<f32> = (-75..=75).map(|d| (-(d * d) as f32 / 1800.0).exp()).collect(); let t: f32 = w.iter().step_by(5).sum();
            (0..N * N).map(|k| (0..=150).step_by(5).map(|d| w[d] * h[k % N * N + (k / N + d).saturating_sub(75).min(N - 1)]).sum::<f32>() / t).collect() };
        let b = blur(&blur(&c));
        let q = |x: i32, y: i32| b[y.clamp(0, 319) as usize * N + x.clamp(0, 319) as usize];
        let r: Vec<f32> = (0..N * N).map(|k| {
            let (x, y) = ((k % N) as i32, (k / N) as i32);
            // The outermost ring of cells is margin.
            if x.min(y) < 32 || x.max(y) >= 288 { return 0.0; }
            let g = [(p(x + 2, y) - p(x - 2, y)) / 4.0, (p(x, y - 2) - p(x, y + 2)) / 4.0];
            let (xx, yy) = ((p(x + 4, y) + p(x - 4, y) - 2.0 * p(x, y)) / 16.0, (p(x, y + 4) + p(x, y - 4) - 2.0 * p(x, y)) / 16.0);
            let xy = (p(x + 4, y - 4) + p(x - 4, y + 4) - p(x + 4, y + 4) - p(x - 4, y - 4)) / 64.0;
            let mut s = Site::flat(f64::from(x) + 0.5, 320.0 - f64::from(y) - 0.5, g, ground);
            let d = s.down();
            s.curv = [xx * d[0] * d[0] + 2.0 * xy * d[0] * d[1] + yy * d[1] * d[1], xx * d[1] * d[1] - 2.0 * xy * d[0] * d[1] + yy * d[0] * d[0]];
            s.elev = w.base + c[k];
            s.twist = (yy - xx) * d[0] * d[1] + xy * (d[0] * d[0] - d[1] * d[1]);
            if with_wide { raw_along(&s, seed, [(q(x + 2, y) - q(x - 2, y)) / 4.0, (q(x, y - 2) - q(x, y + 2)) / 4.0]) } else { raw(&s, seed) }
        }).collect();
        // The mean leaves as form-sum takes it out: with a smooth surface, not a hump per cell.
        let m = weave(&cells(&r));
        (c.iter().zip(&r).zip(&m).map(|((c, r), m)| c + r - m).collect(), c)
    }
    fn numbers(h: &[f32], c: &[f32]) -> ([f32; 6], Vec<f32>) {
        let (h, c) = (middle(h), middle(c));
        let r: Vec<f32> = h.iter().zip(&c).map(|(a, b)| a - b).collect();
        let mut o = stats::octaves(&r, 192); o.truncate(5);
        (stats::slopes(&h, 192, 1.0), o)
    }

    /// Misses that stay, written down in deltas.md: (window, what, which octave or quantile).
    #[rustfmt::skip]
    const KNOWN: [(&str, &str, usize); 15] = [
        // Longest octave: the survey's 32 m means are taken as given, big gullies between them are not redrawn.
        ("dellE", "octave", 4), ("dellE", "slope", 4), ("dellE", "slope", 5), ("gulB", "octave", 4), ("dell", "octave", 4),
        // Plane gravel fronts: what is left there is the lip, which 32 m means round off, not lumps.
        ("spitW", "octave", 1), ("spitW", "octave", 2), ("spitW", "octave", 3), ("spitW", "octave", 4), ("spitE", "octave", 3), ("spitE", "octave", 4),
        ("barN", "octave", 3), ("barN", "octave", 4), ("barS", "octave", 3), ("barS", "octave", 4),
    ];

    /// Margins fixed before the first run: a window is one draw of few gullies, and the fit windows alone
    /// differ from one another by a factor 1.9 at equal slope. So octaves may miss by a factor 1.6, slope
    /// quantiles 25 to 90 % by 4 degrees, 99 % by 8.
    #[test]
    fn windows() {
        let mut miss = vec![];
        for w in WINDOWS.iter().filter(|w| std::env::var("FD_FIT").is_err() || !w.test) {
            let (h, c) = lay(w, SEED, std::env::var("FD_LOCAL").is_err());
            let (sl, oc) = numbers(&h, &c);
            println!("{:6} {} {:?}\n   slopes  lidar {:5.1?}\n           ours  {sl:5.1?}\n           32 m  {:5.1?}\n   octaves lidar {:.3?}\n           ours  {oc:.3?}",
                w.name, if w.test { "test" } else { "fit " }, w.at, w.slopes, w.coarse, w.octaves);
            for (k, (a, b)) in w.octaves.iter().zip(&oc).enumerate() { if a / b > 1.6 || b / a > 1.6 { miss.push((w.name, w.test, "octave", k, *a, *b)); } }
            for (k, m) in [(1, 4.0), (2, 4.0), (3, 4.0), (4, 4.0), (5, 8.0)] { if (w.slopes[k] - sl[k]).abs() > m { miss.push((w.name, w.test, "slope", k, w.slopes[k], sl[k])); } }
            if let Ok(d) = std::env::var("FD_OUT") {
                let b: Vec<u8> = h.iter().chain(&c).flat_map(|v| v.to_le_bytes()).collect();
                std::fs::write(format!("{d}/{}.bin", w.name), b).unwrap();
            }
        }
        let t = std::time::Instant::now();
        let c = Site::flat(0.0, 0.0, [0.12, 0.0], Ground::LakeBeds);
        let sum: f32 = (0..20_000).map(|k| raw_along(&Site { i: c.i + k * 97, ..c }, SEED, [0.12, 0.0])).sum();
        println!("{:.2} us a call ({sum:.0})", t.elapsed().as_secs_f64() * 1e6 / 20_000.0);
        for m in &miss { println!("MISS {m:?}"); }
        let new: Vec<_> = miss.iter().filter(|m| !KNOWN.contains(&(m.0, m.2, m.3))).collect();
        assert!(new.is_empty(), "misses not written down: {new:?}");
    }

    /// Swells of the untouched top, relief per octave from 2 m, m: spit top at Stockton (384440, 4479600, test),
    /// Leamington tops (385900, 4378880 and 387900, 4379190, fit). Ours must lie within their range times 1.6.
    #[test]
    fn tops_are_nearly_level() {
        let lidar = [[0.026, 0.033, 0.052, 0.093], [0.019, 0.025, 0.034, 0.044], [0.012, 0.018, 0.025, 0.035]];
        let h: Vec<f32> = (0..96 * 96).map(|k| relief(&Site::flat((k % 96) as f64 + 0.5, (k / 96) as f64 + 0.5, [0.015, 0.0], Ground::LakeBeds), SEED).dh).collect();
        let o = stats::octaves(&h, 96);
        println!("top, ours {o:.3?}");
        for k in 0..4 {
            let v = lidar.map(|l| l[k]);
            assert!(o[k] < 1.6 * v[0] && o[k] > v[2] / 1.6, "octave {k}: {}", o[k]);
        }
    }

    /// Address of a longitude and latitude, degrees (S2 quadratic projection, face 4), as in benches.rs.
    fn at(lon: f64, lat: f64, elev: f32, slope: f32, ground: Ground) -> Site {
        let (lo, la) = (lon.to_radians(), lat.to_radians());
        let (x, y, z) = (la.cos() * lo.cos(), la.cos() * lo.sin(), la.sin());
        let st = |u: f64| if u >= 0.0 { 0.5 * (1.0 + 3.0 * u).sqrt() } else { 1.0 - 0.5 * (1.0 - 3.0 * u).sqrt() };
        Site { i: (st(z / y) * 4_294_967_296.0) as u32, j: (st(-x / y) * 4_294_967_296.0) as u32, elev, above_channel: 30.0, ..Site::flat(0.0, 0.0, [slope, 0.0], ground) }
    }
    #[test]
    fn belongs_where_the_deltas_are() {
        // Real tops and fronts: Leamington, Dimple Dell, Big Cottonwood, Stockton (lidar heights).
        for (lon, lat, z) in [(-112.30, 39.55, 1475.0), (-111.82, 40.565, 1510.0), (-111.82, 40.62, 1460.0), (-112.365, 40.465, 1585.0)] {
            for slope in [0.01, 0.2, 0.45] { let w = weight(&at(lon, lat, z, slope, Ground::LakeBeds)); assert!(w > 0.7, "{lon} {lat} {z}: {w}"); }
        }
        let s = at(-111.82, 40.62, 1460.0, 0.1, Ground::LakeBeds);
        assert_eq!(weight(&Site { elev: 1700.0, ..s }), 0.0);
        assert_eq!(weight(&Site { elev: 1300.0, ..s }), 0.0);
        assert_eq!(weight(&Site { above_channel: 0.0, ..s }), 0.0);
        assert_eq!(weight(&Site { ground: Ground::Granite, ..s }), 0.0);
        assert_eq!(weight(&at(-105.0, 40.0, 1460.0, 0.1, Ground::LakeBeds)), 0.0);
    }

    #[test]
    fn mean_edges_bits() {
        let f = |x: f64, y: f64| relief(&Site::flat(x, y, [0.12, 0.05], Ground::LakeBeds), SEED).dh;
        let mut rms = 0.0;
        for c in 0..12 {
            let x0 = f64::from(c) * 32.0;
            let v: Vec<f32> = (0..1024).map(|k| f(x0 + (k % 32) as f64 + 0.5, (k / 32) as f64 + 0.5)).collect();
            let m = v.iter().sum::<f32>() / 1024.0;
            rms += v.iter().map(|v| v * v).sum::<f32>() / 1024.0 / 12.0;
            assert!(m.abs() < 0.05, "mean {m}");
            for y in 0..8 { let y = f64::from(y) * 4.0 + 0.3; assert!((f(x0 + 31.999, y) - f(x0 + 32.001, y)).abs() < 0.01); }
        }
        assert!(rms.sqrt() > 0.5, "nothing drawn: rms {}", rms.sqrt());
        assert_eq!(f(3.0, 4.0).to_bits(), f(3.0, 4.0).to_bits());
    }
}
