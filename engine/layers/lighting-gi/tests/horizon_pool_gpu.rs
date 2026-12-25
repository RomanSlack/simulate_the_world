//! A horizon page made from a pool that has been full and refilled a frame at a time equals the
//! one made from a fresh pool (needs a Vulkan device, run under `tools/gpu-lock --shared`).

use stw_lighting_gi::horizon::{HeightPages, KernelParams, PAGE_SIDE, PageData, PageFrame, PageId};
use stw_lighting_gi::horizon_gpu::{HorizonGpu, TEXEL_WORDS, UPLOADS_PER_FRAME, job, needed_pages};
use stw_render_core::GpuContext;

/// Every page of the planet, with heights that tell pages apart.
struct Hills(Vec<Vec<u16>>);
impl HeightPages for Hills {
    fn page(&self, id: PageId) -> Option<PageData<'_>> {
        let k = (id.pi * 31 + id.pj * 17 + id.level as u32 * 7) as usize % self.0.len();
        Some(PageData { q: &self.0[k], offset: 100.0 * k as f32, scale: 0.02 })
    }
}

#[test]
fn a_refilled_pool_gives_the_same_horizons() {
    let gpu = GpuContext::headless().expect("reference device");
    let n = PAGE_SIDE * PAGE_SIDE;
    let src = Hills((0..13u32).map(|k| (0..n).map(|i| (i.wrapping_mul(2_654_435_761 + 2 * k) >> 18) as u16).collect()).collect());
    let kp = KernelParams::default();
    let frame = PageFrame::new(PageId { level: 14, face: 1, pi: 120, pj: 90 }, 0.0);
    let need = needed_pages(frame.id, frame.cell_m, &kp, &|p| p.level < 10 || (p.pi + p.pj) % 7 != 0); // with pages that are not there
    let other: Vec<PageId> = (0..need.len() as u32 + 40).map(|k| PageId { level: 18, face: 1, pi: 900 + k % 32, pj: 700 + k / 32 }).collect();
    let make = |hz: &HorizonGpu| {
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        hz.dispatch_page_levels(&gpu, &mut enc, &[job(&frame, 0)], 0, 0, &kp, None);
        gpu.queue.submit([enc.finish()]);
        hz.read_out(&gpu, 0, 4096 * TEXEL_WORDS as u64)
    };
    let slots = need.len() as u32 + 40;
    let mut fresh = HorizonGpu::new(&gpu, slots, 1, 1, 1);
    fresh.upload(&gpu, &src, &need).unwrap();
    let want = make(&fresh);

    let mut hz = HorizonGpu::new(&gpu, slots, 1, 1, 1);
    let mut now = 0;
    for list in [&other, &need, &other, &need] {
        for batch in list.chunks(UPLOADS_PER_FRAME) {
            now += 1;
            list.iter().for_each(|&p| {
                hz.touch(p, now);
            });
            hz.stage(&src, batch, now).unwrap();
            assert!(batch.iter().all(|&p| hz.has(p)), "a batch found no room");
            let mut enc = gpu.device.create_command_encoder(&Default::default());
            hz.flush(&gpu, &mut enc);
            gpu.queue.submit([enc.finish()]);
        }
        // 40 pages of the list before are still there beside `need`
        assert!(list.iter().all(|&p| hz.has(p)));
    }
    assert_eq!(hz.resident(), slots as usize);
    assert!(want.iter().any(|&w| w != want[0]));
    assert!(make(&hz) == want, "horizons differ");
}
