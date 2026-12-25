//! Shaded air (ADR 0305): the CPU model against the clear-air integral, the terrain sweep
//! against geometry, the measured size of the effect (docs/research/air/air-rays.md), and
//! the GPU pass against the CPU. The GPU test needs a device (`STW_SKIP_GPU=1` skips it).

use glam::{DMat4, DVec3};
use stw_atmosphere::AtmosphereParams;
use stw_atmosphere::air_shadow::{HeightGrid, SUN_RADIUS, TerrainShade, deficit, pieces, slice_m, terrain_visibility};
use stw_atmosphere::model::{Luts, Model, aerial_perspective, build_multiscatter_lut, build_transmittance_lut};
use stw_atmosphere::sky_pass::{AIR_SIZE, AirShade, AirShadowPass, ConsumerQuery, MapPlace, TERRAIN_SHADE_SIZE, TerrainPlace, probe_consumer, standalone_graph};
use stw_render_core::{GpuContext, ResourceId, register_pass};

const Y: [f64; 3] = [0.2126, 0.7152, 0.0722];

fn lum(c: [f64; 3]) -> f64 {
    (0..3).map(|i| c[i] * Y[i]).sum()
}

fn dir(el: f64, az: f64) -> [f64; 3] {
    let (e, a) = (el.to_radians(), az.to_radians());
    [e.cos() * a.cos(), e.cos() * a.sin(), e.sin()]
}

fn model(aod: f32) -> (Model, Luts) {
    let p = AtmosphereParams::natural_present_slc().with_aod550(aod);
    let transmittance = build_transmittance_lut(&p, 256, 64, 100);
    let (multiscatter, multiscatter_albedo) = build_multiscatter_lut(&p, &transmittance, 32, 16, 8, 20);
    (Model::new(&p), Luts { transmittance, multiscatter, multiscatter_albedo })
}

#[test]
fn no_shadow_is_the_clear_air_and_full_shadow_leaves_scattered_light() {
    let (m, l) = model(0.1);
    let (v, s) = (dir(3.0, 60.0), dir(20.0, 0.0));
    let ph = m.mie_phase(stw_atmosphere::model::dot(v, s));
    let pos = [0.0, 0.0, m.bottom + 1.7];
    let b: Vec<f64> = (0..=400).map(|i| i as f64 * 100.0).collect();
    let p = pieces(&m, &l, pos, v, s, &b, 1);
    let (clear, _) = aerial_perspective(&m, &l, pos, v, s, 40_000.0, 400);
    let all = deficit(&p, ph, 1, |_| 0.0);
    for (c, clear) in clear.iter().enumerate() {
        let ms: f64 = p.iter().map(|p| p.ms[c]).sum();
        let sum = all.last().unwrap()[c] + ms;
        assert!((sum / clear - 1.0).abs() < 1e-9, "channel {c}: {sum} vs {clear}");
        assert_eq!(deficit(&p, ph, 1, |_| 1.0).last().unwrap()[c], 0.0);
    }
}

#[test]
fn a_ridge_shades_the_air_behind_it_along_the_sunlight() {
    // A ridge 1400 m high, 10 km towards the sun, on a plain.
    let (n, texel_m, el, r) = (256usize, 200.0, 5f64.to_radians(), 6.37e6);
    for az in [0.0f64, 30.0, 200.0] {
        let sh = [az.to_radians().sin(), az.to_radians().cos()];
        let h = (0..n * n)
            .map(|k| {
                let (e, w) = (((k % n) as f64 + 0.5 - 128.0) * texel_m, ((k / n) as f64 + 0.5 - 128.0) * texel_m);
                if ((e * sh[0] + w * sh[1]) - 10_000.0).abs() < 400.0 { 1400.0 } else { 0.0 }
            })
            .collect();
        let t = TerrainShade::sweep(&HeightGrid { n, texel_m, h }, sh, el, r);
        let at = |u: f64| t.t[128 * n + (u / texel_m + 128.0) as usize];
        for u in [5_000.0, 0.0, -4_000.0] {
            // Height of the ray that grazes the ridge, with the Earth curving away below it.
            let s = 10_000.0 - u;
            let want = 1400.0 - s * (el + (u + 0.5 * s) / r).tan();
            let q = at(u);
            assert!((q[0] as f64 - want).abs() < 60.0, "az {az}, u {u}: {} m, want {want:.0}", q[0]);
            assert!((q[1] as f64 * 1e3 - s).abs() < 700.0, "az {az}, u {u}: cast from {} km", q[1]);
        }
        assert_eq!(at(-12_000.0), [0.0, 0.0], "past the shadow's end the ground is lit");
        assert_eq!(at(14_000.0), [0.0, 0.0], "the sunny side is lit");
    }
}

#[test]
fn shadow_edge_is_as_wide_as_the_sun() {
    // 10 km behind a crest, fine grid: the disc's 0.53 deg is 93 m.
    let w = |z| terrain_visibility(z, 1000.0, 10.0, 0.0, 0.0);
    assert_eq!((w(1000.0), w(1000.0 - 10_000.0 * SUN_RADIUS - 6.0), w(1000.0 + 10_000.0 * SUN_RADIUS + 6.0)), (0.5, 0.0, 1.0));
}

/// The size of the effect (table A of the research note): a shadow 1 km wide crossed at
/// 10 km, sun 12 deg up. Beside the sun's direction it is near 1%, below what an eye notices,
/// on a clear day and no stronger in haze; towards the sun it is many times plainer.
#[test]
fn one_shadow_is_faint_except_towards_the_sun() {
    let contrast = |aod: f32, view_az: f64| {
        let (m, l) = model(aod);
        let (v, s) = (dir(4.0, view_az), dir(12.0, 0.0));
        let c = stw_atmosphere::model::dot(v, s);
        let ph = m.mie_phase(c);
        let pos = [0.0, 0.0, m.bottom + 1.7];
        let mut b: Vec<f64> = (0..=600).map(|i| i as f64 * 50.0).collect();
        b.extend((1..=100).map(|i| 30_000.0 * (1.0 + i as f64 * 0.2)));
        let p = pieces(&m, &l, pos, v, s, &b, 1);
        let d = deficit(&p, ph, 1, |t| if ((t - 10_000.0) * c.acos().sin()).abs() < 500.0 { 0.0 } else { 1.0 });
        let sky: f64 = p.iter().map(|p| lum([0, 1, 2].map(|c| p.ray[c] + ph[c] * p.mie[c] + p.ms[c]))).sum();
        lum(*d.last().unwrap()) / sky
    };
    let (side, hazy, smoky, sunward) = (contrast(0.05, 90.0), contrast(0.3, 90.0), contrast(0.8, 90.0), contrast(0.05, 0.0));
    println!("{{\"shaft_contrast_90deg\": [{side:.4}, {hazy:.4}, {smoky:.4}], \"8deg\": {sunward:.4}}}");
    assert!((0.008..0.015).contains(&side), "{side}");
    assert!(hazy < side && smoky < 0.5 * hazy, "{hazy} {smoky}");
    assert!((0.15..0.30).contains(&sunward), "{sunward}");
}

const W: u32 = 160;
const H: u32 = 90;

#[test]
fn gpu_pass_vs_cpu() {
    if std::env::var("STW_SKIP_GPU").is_ok_and(|v| v == "1") {
        return;
    }
    let gpu = GpuContext::headless().expect("GPU");
    let p = AtmosphereParams::natural_present_slc();
    let (mut g, sky) = standalone_graph(&gpu, p, W, H);
    // A cloud map without any sun.
    let black = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("black cloud map"),
        size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R16Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    g.import_texture(ResourceId::Shared("clouds.sun_transmittance"), black);
    register_pass(&mut g, Box::new(AirShadowPass::new(&gpu, sky.clone())));
    let (up, east, north) = (DVec3::Z, DVec3::X, DVec3::Y);
    let at = |a: [f64; 3]| DVec3::from_array(a);
    let (fwd, sun) = (at(dir(4.0, 60.0)), at(dir(12.0, 0.0)));
    let vp = DMat4::perspective_infinite_reverse_rh(60f64.to_radians(), W as f64 / H as f64, 0.1) * DMat4::look_to_rh(DVec3::ZERO, fwd, up);
    let map = MapPlace { centre: DVec3::ZERO, axis_u: east, axis_v: north, half_m: 1e6 };
    let m = Model::new(&p);
    // Every texel: shadow up to 500 m, sharp edge.
    let top = 0x5FD0u16; // 500.0 as f16
    let shade = AirShade {
        cloud: None,
        terrain: Some(TerrainPlace { map, strength: 1.0, zero_m: 0.0, edge_m: 5.0 }),
        upload: Some(vec![[top, 0]; (TERRAIN_SHADE_SIZE * TERRAIN_SHADE_SIZE) as usize]),
        ..Default::default()
    };
    let cloud = AirShade { cloud: Some((map, [20_000.0, 21_000.0])), ..Default::default() };
    // A closed deck: all light of the haze is the deck's.
    const DECK: f64 = 0.05;
    let deck = AirShade { deck: [DECK, DECK, DECK, 1.0], ..cloud.clone() };
    for (name, air, ceiling) in [("none", AirShade::default(), -1.0), ("terrain to 500 m", shade, 500.0), ("cloud over all", cloud, 20_000.0), ("closed deck", deck, 20_000.0)] {
        {
            let mut st = sky.lock().unwrap();
            st.air = air;
            st.frame.up = up;
            st.frame.height_m = 1.7;
            st.frame.sun_dir = sun;
            st.frame.solar_irradiance = [1.0; 3];
            st.frame.view_proj = vp;
            st.frame.width = W;
            st.frame.height = H;
        }
        g.run_frame(&gpu).unwrap();
        g.finish(&gpu);
        let (t, a) = {
            use stw_atmosphere::lut_pass::{MULTISCATTER_LUT, TRANSMITTANCE_LUT, read_lut, read_lut_layer};
            let r = g.resources();
            (read_lut(&gpu, r.texture(TRANSMITTANCE_LUT)), [read_lut_layer(&gpu, r.texture(MULTISCATTER_LUT), 0), read_lut_layer(&gpu, r.texture(MULTISCATTER_LUT), 1)])
        };
        let [multiscatter, multiscatter_albedo] = a;
        let l = Luts { transmittance: t, multiscatter, multiscatter_albedo };
        for d_km in [2.0, 8.0, 20.0, 45.0] {
            let pos = (fwd * d_km * 1e3).as_vec3().to_array();
            let got = probe_consumer(&gpu, &g, &[ConsumerQuery::ApInscatter { uv: [0.5, 0.5], pos }])[0].map(|x| x as f64);
            let bounds: Vec<f64> = (0..=1000).map(|i| i as f64 * d_km).collect();
            let q = pieces(&m, &l, [0.0, 0.0, m.bottom + 1.7], fwd.to_array(), sun.to_array(), &bounds, 1);
            let ph = m.mie_phase(fwd.dot(sun));
            let z = |t: f64| t * fwd.z + (t * fwd.x.hypot(fwd.y)).powi(2) / (2.0 * m.bottom);
            let d = *deficit(&q, ph, 1, |t| if z(t) < ceiling { 0.0 } else { 1.0 }).last().unwrap();
            let clear = [0, 1, 2].map(|c| q.iter().map(|p| p.ray[c] + ph[c] * p.mie[c] + p.ms[c]).sum::<f64>());
            let want = if name == "closed deck" {
                let ph_r = stw_atmosphere::model::rayleigh_phase(fwd.dot(sun));
                lum([0, 1, 2].map(|c| q.iter().map(|p| DECK * (p.mie[c] + p.ray[c] / ph_r)).sum::<f64>()))
            } else {
                lum(clear) - lum(d)
            };
            let err = (lum(got) - want) / lum(clear);
            println!("{{\"case\": \"{name}\", \"d_km\": {d_km}, \"shaded_share\": {:.4}, \"err_of_haze\": {err:.4}}}", lum(d) / lum(clear));
            assert!(err.abs() < 0.03, "{name} at {d_km} km: {err}");
        }
    }
    assert_eq!(AIR_SIZE[2] as usize, 20);
    assert!((slice_m(20) - 50_000.0).abs() < 1.0);
    let e = gpu.take_errors();
    assert!(e.is_empty(), "{e:?}");
}
