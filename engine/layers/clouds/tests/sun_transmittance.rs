//! ADR 0037: `clouds.sun_transmittance` lies in 0 to 1, is 1 without cloud, and a receiver of any
//! height below the cloud base finds the texel whose cloud stands on its own line to the sun. The
//! reference is a march through the CPU density (`cloud_density`) from the receiver.

mod common;
use common::*;
use glam::DVec3;
use stw_clouds::density::{cloud_density, east_north};
use stw_clouds::pass::{CloudFrameInput, SharedCloudState, shared_state};
use stw_clouds::shadow::{FP_TEXELS, HALF_M, LOW_SUN_FACTOR, SIZE, SLICES, SUN_TRANSMITTANCE, ShadowPass, SunMapping, create_texture, mapping};
use stw_clouds::field::CloudField;
use stw_clouds::{CloudParams, Snapshot};
use stw_planet_shape::ellipsoid::{WGS84, normal_from_geodetic};
use stw_render_core::{FrameGraph, GpuContext};

const BASE_M: f64 = 4600.0;
const TOP_M: f64 = 7000.0;

/// Broken cloud from `BASE_M` to `TOP_M` (none for `cover` 0), all of it above the receivers.
fn deck(cover: f32) -> Snapshot {
    let mut s = Snapshot::synthetic();
    for (l, g) in s.layers.iter_mut().enumerate() {
        let c = if l == 1 { cover } else { 0.0 };
        g.cover.fill(c);
        g.cover_lod0.fill(c);
    }
    s
}

/// Unit direction to the sun at elevation `el` degrees over the Wasatch, in the south-west.
fn sun(el: f64) -> DVec3 {
    let (lat, lon) = (TWIN_PEAKS.0.to_radians(), TWIN_PEAKS.1.to_radians());
    let (e, n) = east_north(lat, lon);
    let (up, el) = (normal_from_geodetic(lat, lon), el.to_radians());
    up * el.sin() - (e * 0.8 + n * 0.6) * el.cos()
}

/// Direct sun left at `p` after every cloud on its line to the sun.
fn march(p: DVec3, sun: DVec3, s: &Snapshot) -> f64 {
    let (dt, fp, params) = (40.0, 2.0 * HALF_M / f64::from(SIZE) * FP_TEXELS, CloudParams::default());
    let (mut tau, mut t) = (0.0f64, 0.5 * dt);
    loop {
        let q = p + sun * t;
        let h = WGS84.ecef_to_geodetic(q).2;
        if h > TOP_M {
            return (-tau).exp();
        }
        if h > BASE_M {
            tau += f64::from(cloud_density(q, 0.0, fp, &params, s, noise()).sigma_t_per_m) * dt;
        }
        t += dt;
    }
}

/// Receivers from the valley to the summits, up to 35 km away.
fn receivers(n: usize) -> Vec<DVec3> {
    let mut r = Rng::new(37);
    let mut d = |a: f64| (2.0 * r.f64() - 1.0) * a;
    (0..n).map(|_| ecef(TWIN_PEAKS.0 + d(0.3), TWIN_PEAKS.1 + d(0.4), 2650.0 + d(1350.0))).collect()
}

/// lighting-gi's lookup (sun_vis.slang): bilinear around the receiver's place on the two axes.
fn lookup(map: &[f32], m: &SunMapping, p: DVec3) -> f64 {
    let n = SIZE as usize;
    let at = |a: DVec3| ((p - m.centre).dot(a) / (2.0 * m.half_m) + 0.5) * n as f64 - 0.5;
    let (x, y) = (at(m.axis_u), at(m.axis_v));
    let (i, j) = (x.floor() as usize, y.floor() as usize);
    let (fx, fy) = (x.fract(), y.fract());
    let t = |i: usize, j: usize| f64::from(map[j * n + i]);
    (t(i, j) * (1.0 - fx) + t(i + 1, j) * fx) * (1.0 - fy) + (t(i, j + 1) * (1.0 - fx) + t(i + 1, j + 1) * fx) * fy
}

#[test]
fn transmittance_is_a_share_and_one_without_cloud() {
    let (clear, cloudy) = (deck(0.0), deck(0.4));
    for el in [6.0, 50.0] {
        let s = sun(el);
        let (mut dark, mut open) = (0, 0);
        for p in receivers(60) {
            assert_eq!(march(p, s, &clear), 1.0);
            let t = march(p, s, &cloudy);
            assert!((0.0..=1.0).contains(&t), "{t}");
            dark += usize::from(t < 0.2);
            open += usize::from(t > 0.99);
        }
        assert!(dark > 5 && (el < 10.0 || open > 5), "sun {el}: {dark} dark, {open} open: the deck does not test the range");
    }
}

/// All receivers on one line to the sun share one texel, whatever their height: no parallax is
/// left for the reader to correct.
#[test]
fn a_sun_line_is_one_texel_at_every_height() {
    let texel = 2.0 * HALF_M / f64::from(SIZE);
    for el in [3.0, 10.0, 60.0] {
        let s = sun(el);
        let m = mapping(ecef(TWIN_PEAKS.0, TWIN_PEAKS.1, 1500.0), s);
        for p in receivers(20) {
            let cloud = p + s * (3000.0 / el.to_radians().sin());
            for a in [m.axis_u, m.axis_v] {
                assert!(((cloud - p).dot(a) / texel).abs() < 1e-6, "sun {el}");
                assert!((p - m.centre).dot(a).abs() < 0.8 * m.half_m, "sun {el}: receiver off the map");
            }
        }
    }
}

/// The map `clouds.shadow` publishes for a camera at Twin Peaks.
fn publish(gpu: &GpuContext, s: &Snapshot, sun: DVec3) -> (Vec<f32>, SunMapping) {
    let state: SharedCloudState = shared_state(CloudField::new(gpu, s, noise()), std::sync::Arc::new(noise().clone()), CloudParams::default());
    let mut graph = FrameGraph::new(gpu, 8);
    graph.import_texture(SUN_TRANSMITTANCE, create_texture(gpu));
    graph.add_pass(Box::new(ShadowPass::new(gpu, state.clone())));
    let camera = ecef(TWIN_PEAKS.0, TWIN_PEAKS.1, 1500.0);
    let mut last = None;
    for k in 0..u64::from(LOW_SUN_FACTOR * SLICES) + 2 {
        {
            let mut st = state.lock().unwrap();
            st.frames = k + 1; // clouds.bake counts them in the engine
            st.frame = CloudFrameInput { camera_ecef: camera, sun_dir: sun, reset: k == 0, ..Default::default() };
            st.field.write_params(gpu, camera, 0.0, &st.params, &st.noise);
        }
        graph.run_frame(gpu).expect("frame");
        if last.is_some() {
            break; // the texture is copied one frame after its mapping appears
        }
        last = state.lock().unwrap().sun_map;
    }
    graph.finish(gpu);
    let row = (SIZE * 2).div_ceil(256) * 256;
    let buf = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: u64::from(row * SIZE), usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    let tex = graph.resources().texture(SUN_TRANSMITTANCE);
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        tex.as_image_copy(),
        wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(SIZE) } },
        tex.size(),
    );
    gpu.queue.submit([enc.finish()]);
    buf.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
    gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let bytes = buf.slice(..).get_mapped_range().unwrap().to_vec();
    let half = |b: &[u8]| stw_clouds::snapshot::f16_to_f32(u16::from_le_bytes([b[0], b[1]]));
    let map = bytes.chunks_exact(row as usize).flat_map(|r| r[..2 * SIZE as usize].chunks_exact(2).map(half)).collect();
    (map, last.expect("no map was published"))
}

/// The published texture itself against the reference, for a high and a low sun.
#[test]
fn published_map_holds_the_cloud_on_the_line_to_the_sun() {
    if std::env::var("STW_SKIP_GPU").is_ok_and(|v| v == "1") {
        eprintln!("skipped: STW_SKIP_GPU=1");
        return;
    }
    let gpu = GpuContext::headless().expect("gpu");
    let (clear, cloudy) = (deck(0.0), deck(0.4));
    let (map, _) = publish(&gpu, &clear, sun(50.0));
    assert!(map.iter().all(|t| *t == 1.0), "a clear sky casts a shadow");
    for el in [50.0, 8.0] {
        let s = sun(el);
        let (map, m) = publish(&gpu, &cloudy, s);
        assert!(map.iter().all(|t| (0.0..=1.0).contains(t)));
        // Mean error of the lookup, and of lookups that are off by 500 m on either axis.
        let miss = [DVec3::ZERO, m.axis_u * 500.0, m.axis_u * -500.0, m.axis_v * 500.0, m.axis_v * -500.0];
        let mut err = [0.0; 5];
        let points = receivers(300);
        for p in &points {
            let want = march(*p, s, &cloudy);
            for (e, d) in err.iter_mut().zip(miss) {
                *e += (lookup(&map, &m, *p + d) - want).abs() / points.len() as f64;
            }
        }
        println!("sun {el}: mean error {:.4}, 500 m off {:.4?}", err[0], &err[1..]);
        assert!(err[0] < 0.03 && err[1..].iter().all(|e| *e > 2.0 * err[0]), "sun {el}: {err:.4?}");
    }
    let errs = gpu.take_errors();
    assert!(errs.is_empty(), "{errs:?}");
}
