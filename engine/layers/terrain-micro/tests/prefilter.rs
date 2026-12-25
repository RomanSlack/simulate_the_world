//! ADR 0010 and rules 4 and 9 on the grain ground, through the CPU twin (`ground.rs`, `tables.rs`;
//! `gpu_parity.rs` holds it to `micro.slang`): what a pixel of footprint f shows, composed as
//! `micro_main` does: levels l and l + 1 mixed by the cross-fade, each over its table's means.

use stw_terrain_micro::GroundRecipe;
use stw_terrain_micro::ground::{Consts, GEOM_PX, OctCam, Schedule, grain_normal, point_sample};
use stw_terrain_micro::tables::{Tables, luma, sample_points};

const SEED: u32 = 0x5eed;

struct Ground {
    sch: Schedule,
    /// Per level, per point: sky-lit colour over the far ground's, 1 on average.
    drawn: Vec<Vec<[f64; 3]>>,
}

/// Points and grains the tables were not built from.
fn ground() -> Ground {
    let k = Consts::new(&GroundRecipe::talus_broads_fork());
    let sch = Schedule::new(&k);
    let t = Tables::build(&k, stw_terrain_micro::pass::TABLE_SAMPLES);
    let cams = vec![OctCam::default(); k.oct.len()];
    let pts = sample_points(16_384, 4242);
    let drawn = t
        .levels
        .iter()
        .enumerate()
        .map(|(l, tl)| {
            let w = sch.weights_upto(sch.geom_end(l));
            pts.iter()
                .map(|&p| {
                    let s = point_sample(&k, SEED, &cams, &w, p);
                    let (a, sky) = match s.top {
                        Some((o, g)) => (s.albedo, 0.6 + 0.4 * grain_normal(&k.oct[o], &g, p, 1e-3 * k.oct[o].d as f64)[2]),
                        None => (tl.e_f, tl.k_sky_f),
                    };
                    std::array::from_fn(|c| a[c] * sky / (tl.mean_albedo[c] * tl.sky))
                })
                .collect()
        })
        .collect();
    Ground { sch, drawn }
}

impl Ground {
    fn pixel(&self, i: usize, f: f64) -> [f64; 3] {
        let (l, g) = self.sch.level(f);
        let (a, b) = (self.drawn[l][i], self.drawn[(l + 1).min(self.drawn.len() - 1)][i]);
        std::array::from_fn(|c| a[c] + g * (b[c] - a[c]))
    }
}

#[test]
fn ground_keeps_its_mean_and_loses_contrast_smoothly() {
    let g = ground();
    let n = g.drawn[0].len();
    let mut last = f64::MAX;
    // 1 mm to 100 m, eight per decade
    for k in 0..=40 {
        let f = 10f64.powf(-3.0 + 0.125 * k as f64);
        let px: Vec<[f64; 3]> = (0..n).map(|i| g.pixel(i, f)).collect();
        for c in 0..3 {
            let m = px.iter().map(|p| p[c]).sum::<f64>() / n as f64;
            assert!((m - 1.0).abs() < 0.02, "footprint {f:.4} m, channel {c}: mean {m:.4}");
        }
        let y: Vec<f64> = px.iter().map(|&p| luma(p)).collect();
        let m = y.iter().sum::<f64>() / n as f64;
        let sd = (y.iter().map(|v| (v - m).powi(2)).sum::<f64>() / n as f64).sqrt();
        eprintln!("footprint {f:8.4} m: mean {m:.4}, contrast {sd:.4}");
        assert!(sd <= last * 1.01, "footprint {f:.4} m: contrast rises from {last:.4} to {sd:.4}");
        // the coarsest grains (1 m) are gone at 4 pixels; from there on terrain's own shade varies
        assert!(f > 0.18 || sd > 0.05, "footprint {f:.4} m: flat, contrast {sd:.4}");
        last = sd;
        // 2% wider: no pixel moves by more than a few percent of what its next level differs by
        for i in (0..n).step_by(16) {
            let (l, _) = g.sch.level(f);
            let span = (l.saturating_sub(1)..=l + 1).filter_map(|q| g.drawn.get(q)).map(|d| luma(d[i]));
            let (lo, hi) = span.fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
            let d = (luma(g.pixel(i, 1.02 * f)) - luma(px[i])).abs();
            assert!(d <= 0.05 * (hi - lo) + 1e-9, "footprint {f:.4} m, point {i}: moves {d:.4} of {:.4}", hi - lo);
        }
    }
}

/// No grain under 4 pixels is drawn as geometry, at any footprint.
#[test]
fn small_grains_are_statistics_only() {
    let k = Consts::new(&GroundRecipe::talus_broads_fork());
    let sch = Schedule::new(&k);
    for i in 0..500 {
        let f = 10f64.powf(-3.0 + 0.01 * i as f64);
        for (o, w) in sch.geom_weights(f).iter().enumerate() {
            assert!(*w == 0.0 || k.oct[o].d as f64 > GEOM_PX * f, "footprint {f:.4} m draws grains of {} m", k.oct[o].d);
        }
    }
}
