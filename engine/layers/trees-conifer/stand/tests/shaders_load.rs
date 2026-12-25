//! wgpu reads the SPIR-V through naga, which knows less than slangc (no 16 bit integers, for one):
//! load both modules as wgpu does, without a GPU.
use stw_trees_conifer_stand::{pass, shoots};
use wgpu::naga::{front::spv, valid};

#[test]
fn naga_loads_both_shaders() {
    for (name, bytes) in [("stand", pass::SPIRV), ("shoots", shoots::SPIRV)] {
        let options = spv::Options { adjust_coordinate_space: false, strict_capabilities: true, block_ctx_dump_prefix: None };
        let module = spv::parse_u8_slice(bytes, &options).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        valid::Validator::new(valid::ValidationFlags::all(), valid::Capabilities::all()).validate(&module).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        eprintln!("{name}: {} entry points", module.entry_points.len());
    }
}
