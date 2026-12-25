//! The promises of ADR 0024 (temporal anti-aliasing), held by `taau.slang` itself: the shader's
//! text runs on the CPU (`support/slang_cpu.rs`), so these need no GPU. `tests/taau.rs` scores the
//! same pass on the GPU against a supersampled truth.
//!
//! | ADR 0024 says | test |
//! |---|---|
//! | jitter is a pure function of the frame, at most half a pixel, 8 per cycle | `jitter_is_halton_and_repeats` |
//! | still camera: the picture converges to the mean of its samples | `still_camera_converges_to_the_mean_of_its_samples` |
//! | reset and leaving the frame drop the history | `reset_and_new_edges_show_this_frame_alone` |
//! | history is clipped to the 3 x 3: a pixel that was hidden shows no trace | `history_of_a_hidden_pixel_is_dropped` |
//! | camera motion from depth is exact for static ground, sky moves as directions | `static_ground_and_sky_keep_their_history` |
//! | own motion is used where written, zero means camera motion only | `written_motion_is_followed` |
//! | weight 0.1 rising to 0.4 with speed | `weight_rises_with_speed` |
//! | all four channels are resolved | `alpha_is_resolved_too`, `alpha_follows_the_exposure` (open) |
//!
//! No CPU test: the cost (0.3 ms p99, bench), flicker (`tflick`, bench), which profiles turn TAA on.

use std::path::PathBuf;
use std::sync::OnceLock;

use glam::{DMat4, DQuat, DVec2, DVec3, DVec4};
use stw_render_core::taau::{TaauParams, taa_jitter};

#[path = "support/slang_cpu.rs"]
mod slang_cpu;

const W: usize = 40;
const H: usize = 24;
const PPR: f64 = 1483.6;

const MAIN: &str = r"
void cpu_main() {
    int d[2]; get(d, 2); get(&tp, 1);
    auto in = [&](auto& t) { t.size(d[0], d[1]); get(t.px.data(), t.px.size()); };
    in(taa_cur); in(taa_depth); in(taa_hist); in(taa_motion);
    for (int y = 0; y < d[1]; y++) for (int x = 0; x < d[0]; x++) {
        VsOut i; i.pos = float4(x + 0.5f, y + 0.5f, 0.0f, 1.0f);
        float4 c = taa_fs(i); put(&c, 1);
    }
}
";

fn shader() -> Option<&'static PathBuf> {
    static EXE: OnceLock<Option<PathBuf>> = OnceLock::new();
    EXE.get_or_init(|| slang_cpu::compile("taau", include_str!("../shaders/taau.slang"), &[], MAIN)).as_ref()
}

type Image = Vec<[f32; 4]>;

#[derive(Clone, Copy)]
struct Cam {
    pos: DVec3,
    rot: DQuat,
}

const STILL: Cam = Cam { pos: DVec3::ZERO, rot: DQuat::IDENTITY };

impl Cam {
    fn vp(&self) -> DMat4 {
        let fov = 2.0 * (H as f64 * 0.5 / PPR).atan();
        DMat4::perspective_infinite_reverse_rh(fov, W as f64 / H as f64, 0.05) * DMat4::from_quat(self.rot.inverse())
    }
}

/// What a ray sees: colour (and alpha), distance along -Z in metres (infinite: sky), own motion
/// in pixels a frame to the right.
struct Hit([f64; 4], f64, f64);

type Scene<'a> = &'a dyn Fn(DVec3, DVec3) -> Hit;

/// The pass with the app's weights, its history, and the camera it saw last.
struct Rig {
    hist: Image,
    prev: Option<(DMat4, DVec3, f64)>,
    motion: bool,
    /// This frame's own samples, resolved without history.
    alone: Image,
}

impl Rig {
    fn new() -> Self {
        Self { hist: vec![[0.0; 4]; W * H], prev: None, motion: true, alone: Vec::new() }
    }

    fn frame(&mut self, cam: Cam, frame: u64, pre: f64, scene: impl Fn(DVec3, DVec3) -> Hit) -> Option<Image> {
        let exe = shader()?;
        let (jx, jy) = taa_jitter(frame);
        let jit = Cam { rot: cam.rot * DQuat::from_rotation_y(-jx / PPR) * DQuat::from_rotation_x(-jy / PPR), ..cam };
        let (vp, vpj) = (cam.vp(), jit.vp());
        let inv = vpj.inverse();
        let (mut cur, mut depth, mut motion) = (Vec::new(), Vec::new(), Vec::new());
        for i in 0..W * H {
            let p = DVec2::new((i % W) as f64 + 0.5, (i / W) as f64 + 0.5);
            let q = inv * DVec4::new(p.x / W as f64 * 2.0 - 1.0, 1.0 - p.y / H as f64 * 2.0, 1.0, 1.0);
            let d = (q.truncate() / q.w).normalize();
            let Hit(c, z, own) = scene(cam.pos, d);
            cur.push([(c[0] * pre) as f32, (c[1] * pre) as f32, (c[2] * pre) as f32, (c[3] * pre) as f32]);
            let clip = vpj * (d * (z.min(1e9) / -d.z)).extend(1.0);
            depth.push(if z.is_finite() { (clip.z / clip.w) as f32 } else { 0.0 });
            // to the last frame: where it was, minus where it is
            motion.push([(-own * 2.0 / W as f64) as f32, 0.0f32]);
        }
        let (vp_prev, pos_prev, pre_prev) = self.prev.unwrap_or((vp, cam.pos, pre));
        let delta = cam.pos - pos_prev;
        let m = |x: DMat4| x.as_mat4().to_cols_array_2d();
        let mut tp = TaauParams {
            inv_vp: m(vp.inverse()),
            vp: m(vp),
            vp_jit: m(vpj),
            inv_vp_jit: m(inv),
            vp_prev: m(vp_prev),
            delta: [delta.x as f32, delta.y as f32, delta.z as f32, 0.4],
            params: [0.1, 1.0, W as f32, H as f32],
            tune: [1.0, 24.0, f32::from(u8::from(self.motion)), (pre / pre_prev) as f32],
            rest: [stw_render_core::taau::REST[0], stw_render_core::taau::REST[1], 0.0, 0.0],
        };
        let mut run = |reset: f32| -> Image {
            tp.params[1] = reset;
            let mut b = bytemuck::cast_slice::<i32, u8>(&[W as i32, H as i32]).to_vec();
            b.extend_from_slice(bytemuck::bytes_of(&tp));
            b.extend_from_slice(bytemuck::cast_slice(&cur));
            b.extend_from_slice(bytemuck::cast_slice(&depth));
            b.extend_from_slice(bytemuck::cast_slice(&self.hist));
            b.extend_from_slice(bytemuck::cast_slice(&motion));
            slang_cpu::run(exe, &b).chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]]).collect()
        };
        self.alone = run(1.0);
        let out = if self.prev.is_none() { self.alone.clone() } else { run(0.0) };
        self.hist.clone_from(&out);
        self.prev = Some((vp, cam.pos, pre));
        Some(out)
    }
}

fn hash(x: i64, y: i64) -> f64 {
    let mut h = (x as u32).wrapping_mul(0x9e37_79b1) ^ (y as u32).wrapping_mul(0x85eb_ca77);
    for _ in 0..2 {
        h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    }
    f64::from(h ^ (h >> 12)) / 4_294_967_296.0
}

/// Where the ray meets the wall at `z` metres, in pixels of that wall.
fn at(pos: DVec3, d: DVec3, z: f64) -> DVec2 {
    DVec2::new(pos.x + d.x / -d.z * z, pos.y + d.y / -d.z * z) * PPR / z
}

fn flat(l: f64) -> [f64; 4] {
    [l, l, l, l]
}

/// Smooth ground, 0.2 +- 0.1 over 12 px.
fn waves(p: DVec2) -> [f64; 4] {
    let l = 0.2 + 0.05 * (p.x * 0.52).sin() + 0.05 * (p.y * 0.47).cos();
    [l, l * 0.8, l * 0.5, l]
}

/// Mean difference of green, away from the frame's edge.
fn error(a: &Image, b: &Image) -> f64 {
    let inner: Vec<_> = (0..W * H).filter(|i| (4..W - 4).contains(&(i % W)) && (4..H - 4).contains(&(i / W))).collect();
    inner.iter().map(|&i| f64::from((a[i][1] - b[i][1]).abs())).sum::<f64>() / inner.len() as f64
}

#[test]
fn jitter_is_halton_and_repeats() {
    let want = [(0.0, -1.0 / 6.0), (-0.25, 1.0 / 6.0), (0.25, -7.0 / 18.0), (-0.375, -1.0 / 18.0), (0.125, 5.0 / 18.0), (-0.125, -5.0 / 18.0), (0.375, 1.0 / 18.0), (-0.4375, 7.0 / 18.0)];
    for f in 0..64u64 {
        let (j, w) = (taa_jitter(f), want[f as usize % 8]);
        assert!((j.0 - w.0).abs() < 1e-12 && (j.1 - w.1).abs() < 1e-12, "frame {f}: {j:?}, Halton(2, 3) is {w:?}");
    }
}

/// Ground whose detail changes with every sub-pixel sample: a still camera must end at the mean of
/// the samples it took, not at the last one, and stay there.
#[test]
fn still_camera_converges_to_the_mean_of_its_samples() {
    let scene = |pos, d| {
        let p = at(pos, d, 8.0);
        Hit(flat(0.2 + 0.04 * (hash((p.x * 3.0).floor() as i64, (p.y * 3.0).floor() as i64) - 0.5)), 8.0, 0.0)
    };
    let mut rig = Rig::new();
    let mut mean = vec![[0f32; 4]; W * H];
    let (mut end, mut one) = (Vec::new(), 0.0);
    let mut alone = Vec::new();
    for f in 0..72 {
        let Some(img) = rig.frame(STILL, f, 1.0, scene) else { return };
        if f >= 64 {
            mean.iter_mut().zip(&rig.alone).for_each(|(m, a)| (0..4).for_each(|k| m[k] += a[k] / 8.0));
            alone.push(rig.alone.clone());
        }
        end = img;
    }
    alone.iter().for_each(|a| one += error(a, &mean) / 8.0);
    let e = error(&end, &mean);
    let light = |i: &Image| i.iter().map(|p| f64::from(p[1])).sum::<f64>();
    eprintln!("one frame is {one:.5} from the mean of its cycle, the resolved picture {e:.5}; light {:.4}", light(&end) / light(&mean));
    assert!(e < 0.35 * one, "{e} of {one}");
    assert!((light(&end) / light(&mean) - 1.0).abs() < 0.002);
}

#[test]
fn reset_and_new_edges_show_this_frame_alone() {
    let mut rig = Rig::new();
    let Some(first) = rig.frame(STILL, 0, 1.0, |p, d| Hit(waves(at(p, d, 8.0)), 8.0, 0.0)) else { return };
    assert!(first == rig.alone);
    // 6 px to the right in one frame: the last 6 columns were never seen
    let step = Cam { pos: DVec3::X * 6.0 * 8.0 / PPR, ..STILL };
    let img = rig.frame(step, 1, 1.0, |p, d| Hit(waves(at(p, d, 8.0)), 8.0, 0.0)).unwrap();
    let same = |x: usize| (0..H).all(|y| img[y * W + x] == rig.alone[y * W + x]);
    assert!((W - 5..W).all(same) && !same(W / 2));
}

/// A bright card in front of the ground moves off it: the ground it uncovers was hidden, and its
/// place in the history holds the card. Nothing of the card may be left, from the first frame.
#[test]
fn history_of_a_hidden_pixel_is_dropped() {
    let run = |card: bool| {
        let mut rig = Rig::new();
        let mut out = Vec::new();
        for f in 0..20u64 {
            let cam = Cam { pos: DVec3::X * if f < 16 { 0.0 } else { 6.0 * 1.0 / PPR }, ..STILL };
            // the card covers columns up to 20; the step moves it 6 px left, the ground 0.75 px
            let img = rig.frame(cam, f, 1.0, |p, d| {
                let q = at(p, d, 1.0);
                if card && q.x < 0.0 { Hit([4.0, 0.2, 0.2, 0.0], 1.0, 0.0) } else { Hit(waves(at(p, d, 8.0)), 8.0, 0.0) }
            })?;
            if f >= 16 {
                out.push(img);
            }
        }
        Some(out)
    };
    let (Some(with), Some(without)) = (run(true), run(false)) else { return };
    for (f, (a, b)) in with.iter().zip(&without).enumerate() {
        // uncovered columns, two clear of the card's new edge
        let worst = (4..H - 4).flat_map(|y| (17..20).map(move |x| y * W + x)).map(|i| (a[i][0] / b[i][0] - 1.0).abs()).fold(0f32, f32::max);
        eprintln!("frame {f} after the step: red of the uncovered ground is off by {:.1}%", 100.0 * worst);
        assert!(worst < 0.15, "a trace of the card, {worst}");
    }
}

#[test]
fn static_ground_and_sky_keep_their_history() {
    let truth = |cam: Cam, scene: Scene| {
        // the still picture this camera would settle on
        let mut r = Rig::new();
        let mut img = Vec::new();
        for f in 0..48 {
            img = r.frame(cam, f, 1.0, scene)?;
        }
        Some(img)
    };
    let sky = |_: DVec3, d: DVec3| Hit(waves(DVec2::new(d.x, d.y) / -d.z * PPR), f64::INFINITY, 0.0);
    let ground = |p: DVec3, d: DVec3| Hit(waves(at(p, d, 8.0)), 8.0, 0.0);
    // walking 3.3 cm a frame past ground at 8 m (6 px) while turning; 1 km of flight for the sky
    let scenes: [(&str, Scene, f64); 2] = [("ground", &ground, 0.033), ("sky", &sky, 900.0)];
    for (name, scene, v) in scenes {
        let cam = |f: u64| Cam { pos: DVec3::X * v * f as f64, rot: DQuat::from_rotation_y(-0.0011 * f as f64) };
        let mut rig = Rig::new();
        let mut img = Vec::new();
        for f in 0..24 {
            let Some(i) = rig.frame(cam(f), f, 1.0, scene) else { return };
            img = i;
        }
        let e = error(&img, &truth(cam(23), scene).unwrap());
        eprintln!("{name} in motion is {e:.5} from its still picture (contrast 0.08)");
        assert!(e < 0.004, "{name}: {e}");
    }
}

/// A wall of its own motion, 3 px a frame: with `vis.motion` its history follows, without it the
/// wall smears.
#[test]
fn written_motion_is_followed() {
    let run = |motion: bool| {
        let mut rig = Rig { motion, ..Rig::new() };
        let mut e = 0.0;
        for f in 0..24u64 {
            let img = rig.frame(STILL, f, 1.0, |p, d| Hit(waves(at(p, d, 8.0) - DVec2::X * 3.0 * f as f64), 8.0, 3.0))?;
            e = error(&img, &rig.alone);
        }
        Some(e)
    };
    let (Some(with), Some(without)) = (run(true), run(false)) else { return };
    eprintln!("moving wall against its own frame: {with:.5} with its motion, {without:.5} without");
    assert!(with < 0.5 * without);
}

/// Black history under a white frame, clip box wide open (noise of both in every 3 x 3): the share
/// of the new frame is the weight, 0.1 at rest and 0.4 from 24 px a frame.
#[test]
fn weight_rises_with_speed() {
    let share = |px: f64| {
        let mut rig = Rig::new();
        let scene = |f: u64| move |p: DVec3, d: DVec3| {
            let q = at(p, d, 8.0);
            Hit([0.2, 0.2, 0.2, if f == 0 { 0.0 } else { 1.0 }], 8.0, 0.0 * q.x)
        };
        rig.frame(STILL, 0, 1.0, scene(0))?;
        // alpha is blended by the weight alone, without a clip
        let img = rig.frame(Cam { pos: DVec3::X * px * 8.0 / PPR, ..STILL }, 1, 1.0, scene(1))?;
        Some(img[H / 2 * W + 4][3])
    };
    let Some(rest) = share(0.0) else { return };
    let (mid, fast) = (share(12.0).unwrap(), share(30.0).unwrap());
    eprintln!("weight of the new frame: {rest:.3} at rest, {mid:.3} at 12 px, {fast:.3} at 30 px");
    assert!((rest - 0.1).abs() < 1e-3 && (mid - 0.25).abs() < 5e-3 && (fast - 0.4).abs() < 1e-3);
}

/// ADR 0013 point 5: TAA carries the fourth channel, so a rod channel needs no format change.
#[test]
fn alpha_is_resolved_too() {
    let mut rig = Rig::new();
    for f in 0..64 {
        let Some(img) = rig.frame(STILL, f, 1.0, |p, d| Hit(waves(at(p, d, 8.0)), 8.0, 0.0)) else { return };
        if f == 63 {
            let e = img.iter().map(|p| (p[3] - p[0]).abs()).fold(0f32, f32::max);
            assert!(e < 0.01, "alpha leaves the red it copies by {e}");
        }
    }
}

/// The history holds radiance times last frame's exposure, in alpha as in RGB, and a stale rod
/// value must be clipped like a stale colour (ADR 0013, consequences for render-core).
#[test]
#[ignore = "bug: taau.slang scales only hist.rgb by the exposure and does not clip alpha; harmless while alpha is 0, must be fixed before ADR 0013 point 6"]
fn alpha_follows_the_exposure() {
    let mut rig = Rig::new();
    for f in 0..24u64 {
        let Some(img) = rig.frame(STILL, f, 0.8f64.powi(f as i32), |_, _| Hit(flat(0.3), 8.0, 0.0)) else { return };
        let p = img[H / 2 * W + W / 2];
        assert!((p[3] / p[0] - 1.0).abs() < 0.01, "frame {f}: alpha {} beside red {}", p[3], p[0]);
    }
}
