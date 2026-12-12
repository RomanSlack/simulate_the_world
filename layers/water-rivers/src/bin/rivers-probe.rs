//! `rivers-probe`: CPU vs GPU check of the river coverage (water-rivers-0004 / 0002 acceptance:
//! `river_coverage` within 1e-3). Evaluates `river_at_fp` and `river_coverage_fp` on the GPU at points
//! around sampled segments near a camera, for square and elliptic footprints (0009), and
//! compares with `Rivers::coverage_plane_fp` and
//! `Rivers::channel_at_plane` in f64. Prints one JSON line.
//!
//! ```text
//! rivers-probe [--camera LAT,LON,H] [--n SEGMENTS]
//! ```

use glam::DVec3;
use stw_render_core::GpuContext;
use stw_water_rivers::{Footprint, Rivers, default_dir, pass};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let arg = |k: &str| {
        args.iter()
            .position(|a| a == k)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let cam: Vec<f64> = arg("--camera")
        .unwrap_or("40.6196,-111.7895,1800".into())
        .split(',')
        .map(|x| x.parse().unwrap())
        .collect();
    let nseg: usize = arg("--n").map_or(400, |v| v.parse().unwrap());
    let r = Rivers::open(&default_dir()).expect("rivers product");
    let gpu = GpuContext::headless().expect("gpu");
    let cam_ecef = stw_planet_shape::ellipsoid::geodetic_to_ecef(
        cam[0].to_radians(),
        cam[1].to_radians(),
        cam[2],
    );
    let (ce, cn) = r.plane(cam_ecef);
    let (anchor, east, north) = r.plane_frame();
    let up = east.cross(north);
    // segments within 3 km of the camera in the plane
    let near: Vec<usize> = (0..r.segments.len())
        .filter(|&i| {
            let s = &r.segments[i];
            ((s.a[0] as f64 - ce).powi(2) + (s.a[1] as f64 - cn).powi(2)).sqrt() < 3000.0
        })
        .collect();
    let step = (near.len() / nseg).max(1);
    let mut pts = Vec::new();
    let mut cpu = Vec::new();
    // isotropic footprints, then elliptic ones (minor, major, major axis angle; 0009)
    let feet: [(&str, Footprint); 6] = [
        ("0.5", Footprint::iso(0.5)),
        ("2", Footprint::iso(2.0)),
        ("8", Footprint::iso(8.0)),
        ("32", Footprint::iso(32.0)),
        (
            "0.5x8",
            Footprint {
                dir: [0.7f64.cos(), 0.7f64.sin()],
                major: 8.0,
                minor: 0.5,
            },
        ),
        (
            "2x40",
            Footprint {
                dir: [2.1f64.cos(), 2.1f64.sin()],
                major: 40.0,
                minor: 2.0,
            },
        ),
    ];
    for &i in near.iter().step_by(step) {
        let s = &r.segments[i];
        let (mx, my) = (
            0.5 * (s.a[0] + s.a[2]) as f64,
            0.5 * (s.a[1] + s.a[3]) as f64,
        );
        let hw = s.b[2] as f64;
        for (k, off) in [-1.6, -1.0, -0.7, -0.3, 0.0, 0.4, 0.9, 1.3, 3.0]
            .iter()
            .enumerate()
        {
            // across the segment, at a few along offsets
            let (dx, dy) = ((s.a[2] - s.a[0]) as f64, (s.a[3] - s.a[1]) as f64);
            let l = (dx * dx + dy * dy).sqrt().max(1e-6);
            let (e, n) = (
                mx - dy / l * off * hw + dx / l * 0.13 * k as f64,
                my + dx / l * off * hw + dy / l * 0.13 * k as f64,
            );
            let p: DVec3 = anchor + east * e + north * n + up * (s.b[0] as f64);
            let rel = p - cam_ecef;
            for (fi, &(_, f)) in feet.iter().enumerate() {
                pts.push([
                    rel.x as f32,
                    rel.y as f32,
                    rel.z as f32,
                    f.minor as f32,
                    f.dir[0] as f32,
                    f.dir[1] as f32,
                    f.major as f32,
                    0.0,
                ]);
                // depth and surface compared only clear of the edge, where f32 vs f64 decides
                let ch = if off.abs() < 0.9 {
                    r.channel_at_plane(e, n)
                } else {
                    None
                };
                cpu.push((
                    r.coverage_plane_fp(e, n, f),
                    fi,
                    ch.map(|c| (c.depth_m, c.surface_h)),
                ));
            }
        }
    }
    let gpu_out = pass::probe(&gpu, &r, cam_ecef, &pts);
    let mut by_f: Vec<Vec<f64>> = vec![Vec::new(); feet.len()];
    let (mut agree_at, mut dmax_depth, mut dmax_h, mut nch) = (0.0f64, 0.0f64, 0.0f64, 0usize);
    for (k, (g, (c, f, ch))) in gpu_out.iter().zip(&cpu).enumerate() {
        let d = (g[1] as f64 - *c as f64).abs();
        by_f[*f].push(d);
        agree_at = agree_at.max((g[0] - g[1]).abs() as f64); // river_at and river_coverage agree
        if let Some((dep, h)) = ch
            && g[0] > 0.0
            && k % feet.len() == 0
        {
            dmax_depth = dmax_depth.max((g[2] - dep).abs() as f64);
            dmax_h = dmax_h.max((g[3] as f64 - h).abs());
            nch += 1;
        }
    }
    let stats = |v: &mut Vec<f64>| {
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let n = v.len();
        format!(
            "{{\"n\":{n},\"max\":{:.3e},\"p99\":{:.3e},\"frac_over_1e-3\":{:.4}}}",
            v[n - 1],
            v[(n * 99 / 100).min(n - 1)],
            v.iter().filter(|&&x| x > 1e-3).count() as f64 / n as f64
        )
    };
    let parts: Vec<String> = feet
        .iter()
        .zip(by_f.iter_mut())
        .map(|((f, _), v)| format!("\"{f}\":{}", stats(v)))
        .collect();
    println!(
        "{{\"segments_near\":{},\"points\":{},\"coverage_abs_diff_by_footprint_m\":{{{}}},\"river_at_vs_river_coverage_max\":{:.3e},\"channel_points\":{nch},\"depth_max_abs_m\":{:.3e},\"surface_h_max_abs_m\":{:.3e}}}",
        near.len(),
        pts.len(),
        parts.join(","),
        agree_at,
        dmax_depth,
        dmax_h
    );
}
