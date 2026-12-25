//! Aerosol as a layer with a day and a season (ADR 0184): the air stirred from the ground up
//! holds the haze, clean air lies above it, and the column stays the preset's (AOD), so the
//! view from orbit keeps its air.
//!
//! - Depth of the stirred layer and humidity at 2 m by month and local solar hour: medians of
//!   MERRA-2 hourly data at 40.6 N 111.95 W (NASA POWER, 2010, 2015 and 2020; PBLTOP through
//!   the hypsometric equation). June: 190 m at dawn, 2,740 m at 14 h.
//! - After sunset the day's deep layer stays aloft with its haze (residual layer). Only what
//!   the ground gives off since then gathers in the shallow night layer.
//! - Haze swells in humid air: IMPROVE f(RH) for small ammonium sulfate (Pitchford et al.
//!   2007, fRHRevisedIMPROVE.csv). A stirred layer has one mixing ratio of water, so its
//!   humidity climbs to its top, where the haze is densest just under the clean air.

use crate::params::{DensityProfile, PROFILE_NODES, column_nodes, node_km};
use glam::DVec3;

/// Depth of the stirred layer (m), month by local solar hour 0, 2, .. 22.
const DEPTH_M: [[f32; 12]; 12] = [
    [60., 60., 60., 60., 70., 270., 580., 740., 210., 60., 60., 60.],
    [70., 80., 90., 80., 250., 1060., 1360., 1410., 840., 180., 90., 90.],
    [190., 220., 140., 90., 610., 1420., 1780., 1820., 1430., 360., 160., 170.],
    [390., 370., 240., 310., 1080., 1860., 2210., 2240., 2100., 1110., 640., 460.],
    [380., 390., 340., 440., 1370., 2080., 2390., 2420., 2240., 1460., 550., 480.],
    [380., 250., 190., 240., 1450., 2150., 2610., 2740., 2780., 1990., 710., 490.],
    [300., 260., 200., 190., 1450., 2330., 2760., 2820., 2750., 2150., 630., 390.],
    [230., 200., 160., 200., 1230., 2310., 2900., 3150., 2930., 2190., 1230., 380.],
    [480., 400., 260., 190., 830., 1900., 2410., 2560., 2390., 1240., 790., 430.],
    [220., 100., 70., 80., 250., 1470., 1900., 2010., 1510., 370., 260., 200.],
    [180., 140., 90., 120., 240., 850., 1260., 1310., 730., 400., 280., 220.],
    [60., 60., 60., 60., 60., 250., 480., 600., 190., 80., 70., 60.],
];
/// The reanalysis cell's ground (1,745 m) above the valley floor (m): the day's layer reaches
/// one height over valley and slopes, so over the floor it is deeper by this.
const CELL_ABOVE_FLOOR_M: f64 = 445.0;
/// Relative humidity at 2 m (%), same axes.
const RH_PCT: [[f32; 12]; 12] = [
    [85., 87., 87., 88., 85., 78., 72., 70., 78., 81., 84., 84.],
    [77., 79., 80., 81., 74., 58., 51., 48., 60., 68., 74., 76.],
    [71., 73., 75., 77., 60., 50., 45., 42., 48., 64., 67., 69.],
    [66., 73., 76., 75., 50., 40., 37., 35., 36., 56., 60., 62.],
    [67., 72., 74., 72., 47., 39., 35., 34., 35., 49., 62., 64.],
    [58., 62., 63., 62., 33., 26., 24., 23., 24., 32., 51., 54.],
    [48., 51., 53., 50., 27., 21., 20., 19., 18., 24., 39., 42.],
    [42., 46., 48., 51., 28., 19., 18., 18., 18., 30., 39., 40.],
    [38., 42., 44., 46., 29., 18., 17., 16., 17., 30., 33., 36.],
    [57., 60., 61., 61., 52., 34., 30., 29., 33., 48., 53., 56.],
    [68., 72., 72., 74., 68., 51., 44., 44., 55., 62., 64., 66.],
    [88., 89., 88., 86., 84., 74., 66., 64., 73., 77., 84., 86.],
];
/// Air temperature at 2 m at 16 h (C), by month, same source.
const T_AFTERNOON_C: [f32; 12] = [0.4, 2.9, 8.2, 12.7, 16.1, 25.9, 30.1, 30.1, 26.2, 16.1, 2.7, -0.4];

/// IMPROVE f(RH), small ammonium sulfate: (RH %, factor).
const F_RH: [(f64, f64); 11] = [
    (36., 1.), (40., 1.44), (50., 1.64), (60., 1.89), (65., 2.06), (70., 2.26), (75., 2.54), (80., 2.93), (85., 3.58), (90., 4.9), (95., 9.34),
];
/// Share of the dry extinction that takes up water. Assumed: sulfate and nitrate are about a
/// third of the haze in the dry interior West, organics, soil and coarse mass do not swell.
const SWELLING_SHARE: f64 = 0.35;
/// Humidity cap (%): above it the air holds cloud, which is not this layer's.
const RH_MAX: f64 = 90.0;
/// Haze given off at the ground per hour as a share of the column: half of the sources at the
/// ground (assumed) and a lifetime of 5 days (4 to 6 in global models, Textor et al. 2006).
const GROUND_SOURCE_PER_H: f64 = 0.5 / 120.0;
/// From this height (km) up the preset's own profile holds (free troposphere, stratosphere). The
/// clean summer preset is stirred to 3 km (ADR 0301), so its free air starts at the next node.
const FREE_AIR_KM: f64 = 4.0;

/// The state of the layer. Rounded, so a running clock rebuilds the LUTs in small steps and
/// not every frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MixedLayer {
    /// Depth stirred now (m above the valley floor).
    pub depth_m: f32,
    /// Top of the haze: the deepest the layer has been in the last day (m).
    pub top_m: f32,
    /// Relative humidity at the ground now and in the afternoon (%).
    pub rh_pct: f32,
    pub rh_day_pct: f32,
    pub t_day_c: f32,
    /// Share of the column given off at the ground since the layer was deepest.
    pub fresh: f32,
}

fn lerp(a: f64, b: f64, f: f64) -> f64 {
    a + (b - a) * f
}

impl MixedLayer {
    /// The layer on `day_of_year` (1 to 366) at local solar hour `hour` (0 to 24).
    pub fn at(day_of_year: f64, hour: f64) -> Self {
        let m = (day_of_year / 30.44 - 0.5).rem_euclid(12.0);
        let (m0, fm) = (m as usize % 12, m.fract());
        let m1 = (m0 + 1) % 12;
        let hour = hour.rem_euclid(24.0);
        let (h0, fh) = ((hour * 0.5) as usize % 12, (hour * 0.5).fract());
        let h1 = (h0 + 1) % 12;
        let month = |t: &[[f32; 12]; 12], h: usize| lerp(t[m0][h] as f64, t[m1][h] as f64, fm);
        let now = |t| lerp(month(t, h0), month(t, h1), fh);
        let (deepest, top) = (0..12).map(|h| (h, month(&DEPTH_M, h))).fold((0, 0.0), |a, b| if b.1 > a.1 { b } else { a });
        let deeper = 1.0 + CELL_ABOVE_FLOOR_M / top;
        let round = |x: f64, step: f64| ((x / step).round() * step) as f32;
        // 120 m at least: the table's grid cell has no valley in which cold air pools.
        let depth = (now(&DEPTH_M) * deeper).max(120.0);
        Self {
            depth_m: round(depth.ln(), 0.01).exp(),
            top_m: round((top * deeper).max(120.0).ln(), 0.01).exp(),
            rh_pct: round(now(&RH_PCT), 0.25),
            rh_day_pct: round(month(&RH_PCT, 7), 1.0),
            t_day_c: round(lerp(T_AFTERNOON_C[m0] as f64, T_AFTERNOON_C[m1] as f64, fm), 0.5),
            fresh: round(GROUND_SOURCE_PER_H * (hour - 2.0 * deepest as f64).rem_euclid(24.0), 0.0005),
        }
    }

    /// The layer for a sun direction and an up (both unit, Earth-fixed): the local solar hour
    /// is the sun's hour angle.
    pub fn for_sun(day_of_year: f64, up: DVec3, sun: DVec3) -> Self {
        let angle = up.y.atan2(up.x) - sun.y.atan2(sun.x);
        Self::at(day_of_year, 12.0 + angle * 12.0 / std::f64::consts::PI)
    }

    /// Haze extinction at `z` km relative to the dry haze of the stirred air at the ground.
    fn extinction(&self, z: f64) -> f64 {
        let (depth, top) = (self.depth_m as f64 * 1e-3, self.top_m as f64 * 1e-3);
        // Share of the air at z that still belongs to a layer of this height: the change
        // from haze to clean air takes a tenth of its depth.
        let below = |h: f64| 1.0 / (1.0 + ((z - h) / (0.05 * h).max(0.03)).exp());
        // Water vapour at one mixing ratio in dry adiabatic air.
        let t0 = self.t_day_c as f64;
        let es = |t: f64| (17.67 * t / (t + 243.5)).exp();
        let lift = (-z / 8.4).exp() * es(t0) / es(t0 - 9.8 * z.min(FREE_AIR_KM));
        let swell = |rh0: f32| {
            let rh = (rh0 as f64 * lift).min(RH_MAX);
            let i = F_RH.partition_point(|p| p.0 <= rh).min(F_RH.len() - 1);
            let f = if i == 0 { 1.0 } else { lerp(F_RH[i - 1].1, F_RH[i].1, (rh - F_RH[i - 1].0) / (F_RH[i].0 - F_RH[i - 1].0)) };
            1.0 + SWELLING_SHARE * (f - 1.0)
        };
        let stirred = below(depth);
        // What the ground gave off is an excess only while the layer is shallower than the air it was
        // last stirred through; zero when it is deepest, so the count restarts without a step.
        let fresh = self.fresh as f64 * (top / depth - 1.0).max(0.0);
        (-z / 9.5).exp() * below(top) * lerp(swell(self.rh_day_pct), (1.0 + fresh) * swell(self.rh_pct), stirred)
    }

    /// ln aerosol density at the table's nodes, with the column of `base`: haze from the
    /// ground to the layer's top, the free air of `base` over all of it.
    pub fn ln_density(&self, base: &DensityProfile) -> [f64; PROFILE_NODES] {
        let column = |ln: &dyn Fn(usize) -> f64| {
            let nodes = std::array::from_fn(|k| [0.0, ln(k) as f32, 0.0, 0.0]);
            column_nodes(&nodes)[PROFILE_NODES - 1][1] as f64
        };
        let haze: [f64; PROFILE_NODES] = std::array::from_fn(|k| self.extinction(node_km(k)));
        let free: [f64; PROFILE_NODES] = std::array::from_fn(|k| base.eval(node_km(k).max(FREE_AIR_KM), 1).exp());
        let want = column(&|k| base.eval(node_km(k), 1));
        let at = |a: f64, k: usize| (a * haze[k] + free[k]).ln();
        // The column is all but linear in the amount of haze: a few secant steps.
        let (free_column, mut a) = (column(&|k| at(0.0, k)), 1.0);
        for _ in 0..4 {
            a *= (want - free_column) / (column(&|k| at(a, k)) - free_column);
        }
        std::array::from_fn(|k| at(a, k))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::AtmosphereParams;

    fn aerosol(p: &AtmosphereParams) -> (f64, impl Fn(f64) -> f64 + use<>) {
        let n = p.density_nodes();
        let column = column_nodes(&n)[PROFILE_NODES - 1][1] as f64;
        (column, move |km: f64| (n[(km * 16.0).round() as usize][1] as f64).exp())
    }

    #[test]
    fn every_hour_keeps_the_column() {
        let base = AtmosphereParams::natural_present_slc_clean_summer();
        let want = aerosol(&base).0;
        for day in [15.0, 100.0, 172.0, 280.0, 365.0] {
            for hour in 0..24 {
                let p = AtmosphereParams { mixed_layer: Some(MixedLayer::at(day, hour as f64)), ..base };
                let got = aerosol(&p).0;
                assert!((got / want - 1.0).abs() < 1e-4, "day {day} hour {hour}: {got} for {want}");
            }
        }
    }

    /// The 62.5 m nodes below 8 km describe the same air as the 1 km nodes they replace, so
    /// pictures without a layer keep their air: every 16th node is an old node.
    #[test]
    fn finer_table_is_the_same_air() {
        let n = AtmosphereParams::natural_present_slc_clean_summer().density_nodes();
        let mut worst = [0.0f64; 3];
        for (k, node) in n.iter().enumerate().take(128) {
            let (i, f) = (k / 16 * 16, (k % 16) as f64 / 16.0);
            for c in 0..3 {
                worst[c] = worst[c].max((lerp(n[i][c] as f64, n[i + 16][c] as f64, f) - node[c] as f64).abs());
            }
        }
        println!("largest change of ln Rayleigh, ln aerosol, ozone: {worst:.6?}");
        assert!(worst.iter().all(|w| *w < 0.002), "{worst:?}");
    }

    /// The haze follows the clock without a step (reviewer 3: it fell at 18 h by 13% in June and by
    /// over 40% in December when the night's haze was dropped at once).
    #[test]
    fn no_step_from_minute_to_minute() {
        let base = AtmosphereParams::natural_present_slc_clean_summer();
        for day in [15.0, 100.0, 172.0, 280.0, 350.0] {
            let at = |minute: usize| MixedLayer::at(day, minute as f64 / 60.0).ln_density(base.density_profile.unwrap());
            let (mut last, mut ground, mut any) = (at(0), (0.0f64, 0), (0.0f64, 0));
            for minute in 1..=1440 {
                let n = at(minute);
                let d = n.iter().zip(&last).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
                if (n[0] - last[0]).abs() > ground.0 { ground = ((n[0] - last[0]).abs(), minute) }
                if d > any.0 { any = (d, minute) }
                last = n;
            }
            println!("day {day}: largest change in a minute of ln haze, ground {ground:.4?}, any height {any:.4?}");
            assert!(ground.0 < 0.03 && any.0 < 0.15, "day {day}: ground {ground:?}, any height {any:?}");
        }
    }

    #[test]
    fn june_day_has_the_layers_it_should() {
        let base = AtmosphereParams::natural_present_slc_clean_summer();
        let at = |hour| aerosol(&AtmosphereParams { mixed_layer: Some(MixedLayer::at(172.0, hour)), ..base }).1;
        let (dawn, afternoon) = (at(5.0), at(15.0));
        println!("km dawn afternoon before");
        for i in 0..18 {
            let km = i as f64 * 0.25;
            println!("{km:.2} {:.3} {:.3} {:.3}", dawn(km), afternoon(km), base.density_profile.unwrap().eval(km, 1).exp());
        }
        // Haze in the valley at dawn, thinner by day, clean above the layer.
        assert!(dawn(0.0) > 1.4 * dawn(0.75) && dawn(0.0) > 1.4 * afternoon(0.0));
        // The humid top of the stirred air is its densest part.
        assert!(afternoon(2.25) > 1.1 * afternoon(1.0));
        // Above it the preset's own free air, less than half as hazy.
        let free = base.density_profile.unwrap().eval(4.0, 1).exp();
        assert!((afternoon(4.0) / free - 1.0).abs() < 0.05 && afternoon(4.0) < 0.5 * afternoon(1.0));
    }

    /// Haze at the ground against IMPROVE stations in the dry interior West on days with this
    /// column at NEON_ONAQ (AERONET): June and July, AOD 0.050, site medians 9 to 13 per Mm.
    /// (air-distance's measurement; 24 h means, so night and day are averaged here.)
    #[test]
    fn ground_haze_as_measured() {
        let base = AtmosphereParams::natural_present_slc_clean_summer();
        let at = |day, hour| aerosol(&AtmosphereParams { mixed_layer: Some(MixedLayer::at(day, hour)), ..base }).1(0.0) * base.mie_extinction[1] as f64 * 1e6;
        for day in [15.0, 182.0] {
            println!("day {day}: {:?}", [0.0, 5.0, 8.0, 10.0, 12.0, 15.0, 19.0, 22.0].map(|h| (at(day, h) * 10.0).round() / 10.0));
        }
        let afternoon = at(182.0, 15.0);
        assert!((9.0..13.0).contains(&afternoon), "{afternoon} per Mm at the ground");
        let mean = (0..24).map(|h| at(182.0, h as f64)).sum::<f64>() / 24.0;
        assert!((9.0..16.5).contains(&mean), "{mean} per Mm over the day");
    }

    #[test]
    fn solar_hour_from_the_sun() {
        let up = DVec3::new(-0.28, -0.70, 0.65).normalize();
        let noon = DVec3::new(up.x, up.y, 0.3).normalize();
        assert_eq!(MixedLayer::for_sun(172.0, up, noon), MixedLayer::at(172.0, 12.0));
        // The sun moves west: three hours later it stands 45 deg clockwise from above.
        let later = DVec3::from_array((glam::DQuat::from_rotation_z(-std::f64::consts::FRAC_PI_4) * noon).to_array());
        assert_eq!(MixedLayer::for_sun(172.0, up, later), MixedLayer::at(172.0, 15.0));
    }
}
