//! Band 3 m to 1 m (docs/research/bands/band-3-1.md): the ground stays on one line of roughness where the
//! survey ends (level 23) and the noise takes over. Reference: 0.5 m lidar (UGRC 2013) in windows of 128 m
//! that no choice was made on (a gravel quarry left out). Needs the level 23 pages; prints "skipped" without them.
use glam::DVec2;
use stw_planet_shape::{normal_from_geodetic, normal_to_key};
use stw_terrain::Terrain;
use stw_terrain::height::SURVEY_FILL;

/// Lags of the fourth difference, m. It answers to waves of about two lags: 2, 3, 4 and 8 m.
const LAGS: [f64; 4] = [1.0, 1.5, 2.0, 4.0];
/// (ground, lat, lon, RMS fourth difference / 16 of the lidar at each lag, m): `tools/band_handover.py` windows.
#[rustfmt::skip]
const LIDAR: &[(&str, f64, f64, [f64; 4])] = &[
    ("soil", 40.6465328, -111.7903081, [0.0223, 0.0315, 0.0387, 0.0648]),
    ("mixed", 40.6465586, -111.7865236, [0.0324, 0.0497, 0.0668, 0.1285]),
    ("rock", 40.6465843, -111.7827392, [0.0807, 0.1369, 0.1975, 0.4508]),
    ("soil", 40.6436502, -111.7902741, [0.0294, 0.0478, 0.0662, 0.1277]),
    ("rock", 40.6436761, -111.7864898, [0.1048, 0.1759, 0.2586, 0.5920]),
    ("soil", 40.6437018, -111.7827055, [0.0415, 0.0677, 0.0960, 0.2134]),
    ("soil", 40.6407677, -111.7902401, [0.0358, 0.0602, 0.0860, 0.1783]),
    ("soil", 40.6407935, -111.7864560, [0.0319, 0.0516, 0.0717, 0.1351]),
    ("soil", 40.6408192, -111.7826719, [0.0268, 0.0408, 0.0542, 0.1074]),
    ("soil", 40.8328138, -111.7925159, [0.0382, 0.0624, 0.0874, 0.2082]),
    ("soil", 40.8328398, -111.7887209, [0.0262, 0.0391, 0.0516, 0.1002]),
    ("mixed", 40.8328657, -111.7849260, [0.0431, 0.0690, 0.0952, 0.2140]),
    ("soil", 40.8299313, -111.7924816, [0.0296, 0.0473, 0.0666, 0.1655]),
    ("soil", 40.8299573, -111.7886868, [0.0310, 0.0479, 0.0652, 0.1485]),
    ("soil", 40.8299832, -111.7848920, [0.0288, 0.0445, 0.0589, 0.1248]),
];

fn height(t: &Terrain, lat: f64, lon: f64, level: u8) -> f64 {
    let (k, sub) = normal_to_key(normal_from_geodetic(lat.to_radians(), lon.to_radians()), 32);
    t.height_at_key(k.face, k.i as u64, k.j as u64, DVec2::new(sub.x, sub.y), level).0
}

/// RMS fourth difference / 16 at each lag over a 128 m window.
fn rough(t: &Terrain, lat: f64, lon: f64) -> [f64; 4] {
    let (m_lat, m_lon) = (111_050.0, 111_320.0 * lat.to_radians().cos());
    LAGS.map(|lag| {
        let (mut sum, mut n) = (0.0, 0.0);
        for q in 0..900u32 {
            // R2 sequence: even cover without a grid
            let u = |a: f64| (0.5 + a * f64::from(q)).fract() - 0.5;
            let (x, y) = (u(0.754_877_67) * (128.0 - 4.0 * lag), u(0.569_840_29) * (128.0 - 4.0 * lag));
            for (dx, dy) in [(lag, 0.0), (0.0, lag)] {
                let d: f64 = [1.0, -4.0, 6.0, -4.0, 1.0].iter().enumerate().map(|(k, c)| {
                    let s = k as f64 - 2.0;
                    c * height(t, lat + (y + s * dy) / m_lat, lon + (x + s * dx) / m_lon, 26)
                }).sum();
                sum += d * d;
                n += 1.0;
            }
        }
        (sum / n).sqrt() / 16.0
    })
}

fn open() -> Option<Terrain> {
    let t = Terrain::open_default().ok();
    if t.as_ref().is_none_or(|t| !t.store.levels.contains_key(&23)) {
        eprintln!("level 23 pages missing, skipped");
        return None;
    }
    t
}

/// Geometric mean over the windows of a ground of drawn / lidar, per lag.
fn ratio(t: &Terrain, ground: &str) -> [f64; 4] {
    let (mut s, mut n) = ([0.0; 4], 0.0);
    for &(_, lat, lon, lidar) in LIDAR.iter().filter(|w| w.0 == ground) {
        let r = rough(t, lat, lon);
        for k in 0..4 { s[k] += (r[k] / lidar[k]).ln(); }
        n += 1.0;
    }
    s.map(|v| (v / n).exp())
}

/// Waves of 2 and 3 m are this band's: within 25% of the lidar (margin set before the first run). Waves of 4 and 8 m
/// belong to the pages, which are a later survey than the reference and rougher than it here (printed, not asserted): there
/// the fill must stay out of the way. One survey on both sides: `tools/band_handover_fit.py`.
#[test]
fn roughness_stays_on_one_line_at_the_end_of_the_survey() {
    let Some(mut t) = open() else { return };
    for ground in ["soil", "mixed", "rock"] {
        t.survey_fill = 0.0;
        let off = ratio(&t, ground);
        t.survey_fill = SURVEY_FILL;
        let on = ratio(&t, ground);
        println!("{ground:>5} drawn / lidar at waves of 2, 3, 4, 8 m: {off:.2?} without the fill, {on:.2?} with it");
        if ground == "soil" {
            assert!(on[..2].iter().all(|r| (0.8..=1.25).contains(r)), "soil: {on:.2?}");
            assert!(on[0] > 1.05 * off[0] && on[1] > 1.05 * off[1], "the fill does nothing: {off:.2?} to {on:.2?}");
            assert!(on[2] < 1.1 * off[2] && on[3] < 1.03 * off[3], "the fill reaches into the survey's band: {off:.2?} to {on:.2?}");
        }
    }
}

/// Rule 4: a level 18 cell (about 38 m) keeps its mean height.
#[test]
fn fill_keeps_the_mean_height() {
    let Some(mut t) = open() else { return };
    let (mut worst, mut rms) = (0.0f64, 0.0);
    for &(_, lat, lon, _) in LIDAR {
        let (k, _) = normal_to_key(normal_from_geodetic(lat.to_radians(), lon.to_radians()), 18);
        let mut at = |fill: f64| -> Vec<f64> {
            t.survey_fill = fill;
            (0..64u64 * 64).map(|c| {
                let p = |k: u32, c: u64| ((k as u64) << 14) + c * 256 + 128;
                t.height_at_key(k.face, p(k.i, c % 64), p(k.j, c / 64), DVec2::ZERO, 23).0
            }).collect()
        };
        let (a, b) = (at(0.0), at(SURVEY_FILL));
        let d: Vec<f64> = a.iter().zip(&b).map(|(a, b)| b - a).collect();
        worst = worst.max((d.iter().sum::<f64>() / 4096.0).abs());
        rms += d.iter().map(|v| v * v).sum::<f64>() / 4096.0 / LIDAR.len() as f64;
    }
    println!("fill: {:.1} mm RMS, worst cell mean {:.1} mm", rms.sqrt() * 1e3, worst * 1e3);
    assert!(rms.sqrt() > 0.01 && worst < 0.005, "worst cell mean {worst} m");
}
