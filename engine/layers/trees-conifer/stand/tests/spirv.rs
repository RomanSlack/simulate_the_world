//! Every entry point of the crate's shaders passes naga's validator (no GPU needed).
use wgpu::naga;

#[test]
fn shaders_validate() {
    for (name, spv) in [("stand", stw_trees_conifer_stand::pass::SPIRV), ("skyline", stw_trees_conifer_stand::skyline::SPIRV)] {
        let m = naga::front::spv::parse_u8_slice(spv, &Default::default()).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        if let Err(e) = naga::valid::Validator::new(Default::default(), naga::valid::Capabilities::all()).validate(&m) {
            panic!("{name}: {e:?}");
        }
    }
}
