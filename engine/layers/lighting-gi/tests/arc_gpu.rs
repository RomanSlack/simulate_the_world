//! Arc pages (hour-0630): the finer horizons around the sun come from the same generator as
//! the 16 sectors, start exactly at a sector, and hold the crest line the sectors cut off.
//! Needs a Vulkan device. Run under `tools/gpu-lock --shared`.

use std::collections::HashMap;

use glam::DVec3;
use stw_lighting_gi::horizon::*;
use stw_lighting_gi::horizon_gpu::{HorizonGpu, TEXEL_WORDS, job, job_arc, needed_pages, unpack_texel};
use stw_planet_shape::{finest_to_normal, normal_from_geodetic, normal_to_key};
use stw_render_core::GpuContext;

/// A north-south range 15 km east of the page, 1,200 m high, with peaks every 2.2 km.
struct Range(DVec3, DVec3, DVec3);
impl Surface for Range {
    fn height(&self, n: DVec3) -> f64 {
        let (x, y) = (n.dot(self.1) * R0, n.dot(self.2) * R0);
        1200.0 * (-((x - 15_000.0) / 1500.0).powi(2)).exp() * (1.0 + 0.3 * (y / 350.0).sin())
    }
}

struct Pages(HashMap<PageId, (f32, f32, Vec<u16>)>);
impl HeightPages for Pages {
    fn page(&self, id: PageId) -> Option<PageData<'_>> {
        self.0.get(&id).map(|(offset, scale, q)| PageData { q, offset: *offset, scale: *scale })
    }
}

fn page(s: &Range, id: PageId) -> (f32, f32, Vec<u16>) {
    let sh = 32 - id.level as u32;
    let at = |p: u32, x: u32| ((((p * PAGE_CELLS) as i64 + x as i64 - PAGE_BORDER as i64) << sh) + (1i64 << (sh - 1))).clamp(0, (1 << 32) - 1) as u64;
    let scale = 1700.0 / 65_535.0;
    let q = (0..PAGE_SIDE * PAGE_SIDE)
        .map(|i| (s.height(finest_to_normal(id.face, at(id.pi, i % PAGE_SIDE), at(id.pj, i / PAGE_SIDE))) / scale).round() as u16)
        .collect();
    (0.0, scale as f32, q)
}

#[test]
fn arc_pages_start_at_a_sector_and_follow_the_crest() {
    if std::env::var_os("STW_SKIP_GPU").is_some() {
        return;
    }
    let gpu = GpuContext::headless().expect("reference device");
    let n = normal_from_geodetic(40.6f64.to_radians(), -111.9f64.to_radians());
    let enu = stw_planet_shape::enu_basis(n);
    let s = Range(n, enu.x_axis, enu.y_axis);
    let (k, _) = normal_to_key(n, 32);
    let id = PageId { level: 17, face: k.face, pi: k.i >> 21, pj: k.j >> 21 };
    let f = PageFrame::new(id, 0.0);
    let kp = KernelParams::default();
    let need = needed_pages(id, f.cell_m, &kp, &|_| true);
    let pages = Pages(need.iter().map(|&p| (p, page(&s, p))).collect());
    let mut hz = HorizonGpu::new(&gpu, need.len() as u32 + 1, 2, 256, 1);
    hz.upload(&gpu, &pages, &need).unwrap();
    // The sun's arc here: sectors 3 (67.5 deg) to 4 (90 deg).
    let arc = 3u32;
    let texels: Vec<u32> = (0..64).map(|i| (i * 61 + 17) % 4096).collect();
    let items: Vec<[u32; 2]> = texels.iter().flat_map(|&t| [[0, t], [1, t]]).collect();
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    hz.dispatch_items(&gpu, &mut enc, &[job(&f, 0), job_arc(&f, 0, arc)], &items, &kp);
    gpu.queue.submit([enc.finish()]);
    let w = hz.read_out(&gpu, 0, (items.len() * TEXEL_WORDS) as u64);
    assert!(gpu.take_errors().is_empty());
    let p = RefParams { r_min: R_H_CELLS as f64 * f.cell_m, r_max: 40_000.0, min_step: 15.0, rel_step: 5e-4 };
    let (mut fine, mut coarse) = (0.0f64, 0.0f64);
    for (i, &t) in texels.iter().enumerate() {
        let at = |j: usize| unpack_texel(&w[j * TEXEL_WORDS..(j + 1) * TEXEL_WORDS]);
        let (base, a) = (at(2 * i), at(2 * i + 1));
        assert_eq!(a[0], base[arc as usize], "step 0 is the sector itself");
        let no = texel_normal(id, t % 64, t / 64);
        for (j, &got) in a.iter().enumerate() {
            let want = horizon_ref(no, s.height(no), arc_azimuth(arc, j), &p, &s);
            fine = fine.max((got - want).abs().to_degrees());
            let f = j as f64 / SECTORS as f64;
            let lin = base[arc as usize] * (1.0 - f) + base[arc as usize + 1] * f;
            coarse = coarse.max((lin - want).abs().to_degrees());
        }
    }
    println!("worst error over the arc: arc page {fine:.3} deg, 16 sectors {coarse:.3} deg");
    assert!(fine < 0.1, "{fine}");
    assert!(coarse > 0.5, "the test range must be one that 16 sectors get wrong: {coarse}");
}
