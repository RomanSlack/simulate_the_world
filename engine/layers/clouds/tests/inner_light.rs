//! shade-truth: two things the light inside a cloud must do, on the shader the march uses
//! (`cloud_inner_light.slang`). Both failed with the formulas before it: the first gave 0.25 to
//! 0.38 of the surroundings, the second 0.33.

mod common;
use common::gpu::gpu;

const SPV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/inner_light_probe.spv"));

/// (ambient, scatter share) for (e_up, e_dn, hn, sigma).
fn probe(cases: &[[f32; 4]]) -> Option<Vec<[f32; 2]>> {
    let words: Vec<u32> = cases.iter().flatten().map(|x| x.to_bits()).collect();
    let r = gpu()?.run(SPV, "inner_light_main", &[&words], 2 * cases.len(), 1);
    Some(r.chunks(2).map(|c| [f32::from_bits(c[0]), f32::from_bits(c[1])]).collect())
}

/// White furnace: no absorption, equal light from above and below, so the cloud vanishes.
#[test]
fn a_white_cloud_in_a_white_room_is_invisible() {
    let cases: Vec<[f32; 4]> = (0..=10).map(|i| [std::f32::consts::PI, std::f32::consts::PI, i as f32 / 10.0, 0.01]).collect();
    let Some(r) = probe(&cases) else { return };
    for (c, v) in cases.iter().zip(&r) {
        assert!((v[0] - 1.0).abs() < 1e-4, "height {}: {} of the surrounding radiance", c[2], v[0]);
    }
}

/// Optical depth decides how a cloud scatters. The owner view's ice layer (4.9 deep over 916 m)
/// keeps most of the diffuse light a dense cumulus of the same depth has.
#[test]
fn thin_ice_and_dense_cumulus_of_one_depth_scatter_alike() {
    let Some(r) = probe(&[[1.0, 1.0, 0.1, 4.9 / 916.0], [1.0, 1.0, 0.1, 0.067]]) else { return };
    let ratio = r[0][1] / r[1][1];
    assert!(ratio > 0.7, "ice over cumulus {ratio}");
}
