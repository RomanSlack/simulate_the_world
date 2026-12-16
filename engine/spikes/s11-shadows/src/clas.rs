//! Arm C feasibility probe: can `VK_NV_cluster_acceleration_structure` be reached through
//! `wgpu-hal`? Enables the extension at device creation (`open_with_callback`), loads its entry
//! points, reads its limits and asks the driver for cluster acceleration-structure sizes of our
//! cluster format. Builds nothing: ash 0.38 has no bindings for the extension, so the structs
//! below are hand-written from the Vulkan registry (docs.vulkan.org refpages, revision 4).

use std::ffi::c_void;

use ash::vk;

const EXT: &std::ffi::CStr = c"VK_NV_cluster_acceleration_structure";
const ST_FEATURES: i32 = 1_000_569_000;
const ST_PROPERTIES: i32 = 1_000_569_001;
const ST_BOTTOM_LEVEL_INPUT: i32 = 1_000_569_002;
const ST_TRIANGLE_CLUSTER_INPUT: i32 = 1_000_569_003;
const ST_INPUT_INFO: i32 = 1_000_569_005;
const OP_BUILD_CLUSTERS_BOTTOM_LEVEL: i32 = 1;
const OP_BUILD_TRIANGLE_CLUSTER: i32 = 2;
const MODE_IMPLICIT: i32 = 0;

#[repr(C)]
struct Features {
    s_type: i32,
    p_next: *mut c_void,
    cluster_acceleration_structure: u32,
}

#[repr(C)]
#[derive(Default, Debug)]
struct Properties {
    s_type: i32,
    p_next: usize,
    max_vertices_per_cluster: u32,
    max_triangles_per_cluster: u32,
    cluster_scratch_byte_alignment: u32,
    cluster_byte_alignment: u32,
    cluster_template_byte_alignment: u32,
    cluster_bottom_level_byte_alignment: u32,
    cluster_template_bounds_byte_alignment: u32,
    max_cluster_geometry_index: u32,
}

#[repr(C)]
struct BottomLevelInput {
    s_type: i32,
    p_next: *mut c_void,
    max_total_cluster_count: u32,
    max_cluster_count_per_acceleration_structure: u32,
}

#[repr(C)]
struct TriangleClusterInput {
    s_type: i32,
    p_next: *mut c_void,
    vertex_format: i32,
    max_geometry_index_value: u32,
    max_cluster_unique_geometry_count: u32,
    max_cluster_triangle_count: u32,
    max_cluster_vertex_count: u32,
    max_total_triangle_count: u32,
    max_total_vertex_count: u32,
    min_position_truncate_bit_count: u32,
}

#[repr(C)]
struct InputInfo {
    s_type: i32,
    p_next: *mut c_void,
    max_acceleration_structure_count: u32,
    flags: u32,
    op_type: i32,
    op_mode: i32,
    op_input: *mut c_void, // union of pointers
}

type GetSizes = unsafe extern "system" fn(vk::Device, *const InputInfo, *mut vk::AccelerationStructureBuildSizesInfoKHR<'static>);

pub fn probe() -> serde_json::Value {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
        apply_limit_buckets: false,
    }))
    .expect("adapter");
    let features = wgpu::Features::EXPERIMENTAL_RAY_QUERY;
    // SAFETY: probe only. The callback adds one extension the adapter reports, and chains its
    // feature struct (leaked so it outlives vkCreateDevice).
    let (supported, open) = unsafe {
        let hal = adapter.as_hal::<wgpu_hal::api::Vulkan>().expect("vulkan adapter");
        let supported = hal.physical_device_capabilities().supports_extension(EXT);
        if !supported {
            return serde_json::json!({"extension_reported": false});
        }
        let feat: &'static mut Features = Box::leak(Box::new(Features { s_type: ST_FEATURES, p_next: std::ptr::null_mut(), cluster_acceleration_structure: 1 }));
        let open = hal.open_with_callback(
            features,
            &adapter.limits(),
            &wgpu::MemoryHints::Performance,
            Some(Box::new(move |args: wgpu_hal::vulkan::CreateDeviceCallbackArgs| {
                args.extensions.push(EXT);
                feat.p_next = args.create_info.p_next as *mut c_void;
                args.create_info.p_next = feat as *const Features as *const c_void;
            })),
        );
        (supported, open)
    };
    let open = match open {
        Ok(o) => o,
        Err(e) => return serde_json::json!({"extension_reported": supported, "device_with_extension": format!("failed: {e}")}),
    };
    // SAFETY: the hal device came from this adapter.
    let (device, _queue) = unsafe {
        adapter
            .create_device_from_hal(open, &wgpu::DeviceDescriptor {
                label: Some("clas probe"),
                required_features: features,
                required_limits: adapter.limits(),
                experimental_features: wgpu::ExperimentalFeatures::enabled(),
                ..Default::default()
            })
            .expect("wgpu device from hal")
    };
    // SAFETY: raw handles are used only for queries while the device is alive.
    unsafe {
        let hal = device.as_hal::<wgpu_hal::api::Vulkan>().expect("vulkan device");
        let raw = hal.raw_device().handle();
        let inst = hal.shared_instance().raw_instance();
        let mut props = Properties { s_type: ST_PROPERTIES, ..Default::default() };
        let mut p2 = vk::PhysicalDeviceProperties2::default();
        p2.p_next = &mut props as *mut Properties as *mut c_void;
        inst.get_physical_device_properties2(hal.raw_physical_device(), &mut p2);
        let get = inst.get_device_proc_addr(raw, c"vkGetClusterAccelerationStructureBuildSizesNV".as_ptr());
        let cmd = inst.get_device_proc_addr(raw, c"vkCmdBuildClusterAccelerationStructureIndirectNV".as_ptr());
        let Some(get) = get else {
            return serde_json::json!({"extension_reported": true, "device_with_extension": "ok", "get_sizes_entry_point": false});
        };
        let get: GetSizes = std::mem::transmute(get);
        let tri_sizes = |clusters: u32, tris: u32, verts: u32| -> (u64, u64) {
            let mut tci = TriangleClusterInput {
                s_type: ST_TRIANGLE_CLUSTER_INPUT,
                p_next: std::ptr::null_mut(),
                vertex_format: vk::Format::R32G32B32_SFLOAT.as_raw(),
                max_geometry_index_value: 0,
                max_cluster_unique_geometry_count: 1,
                max_cluster_triangle_count: tris,
                max_cluster_vertex_count: verts,
                max_total_triangle_count: clusters * tris,
                max_total_vertex_count: clusters * verts,
                min_position_truncate_bit_count: 0,
            };
            let info = InputInfo {
                s_type: ST_INPUT_INFO,
                p_next: std::ptr::null_mut(),
                max_acceleration_structure_count: clusters,
                flags: vk::BuildAccelerationStructureFlagsKHR::PREFER_FAST_TRACE.as_raw(),
                op_type: OP_BUILD_TRIANGLE_CLUSTER,
                op_mode: MODE_IMPLICIT,
                op_input: &mut tci as *mut TriangleClusterInput as *mut c_void,
            };
            let mut s = vk::AccelerationStructureBuildSizesInfoKHR::default();
            get(raw, &info, &mut s);
            (s.acceleration_structure_size, s.build_scratch_size)
        };
        let blas_sizes = |clusters: u32| -> (u64, u64) {
            let mut bli = BottomLevelInput {
                s_type: ST_BOTTOM_LEVEL_INPUT,
                p_next: std::ptr::null_mut(),
                max_total_cluster_count: clusters,
                max_cluster_count_per_acceleration_structure: clusters,
            };
            let info = InputInfo {
                s_type: ST_INPUT_INFO,
                p_next: std::ptr::null_mut(),
                max_acceleration_structure_count: 1,
                flags: vk::BuildAccelerationStructureFlagsKHR::PREFER_FAST_TRACE.as_raw(),
                op_type: OP_BUILD_CLUSTERS_BOTTOM_LEVEL,
                op_mode: MODE_IMPLICIT,
                op_input: &mut bli as *mut BottomLevelInput as *mut c_void,
            };
            let mut s = vk::AccelerationStructureBuildSizesInfoKHR::default();
            get(raw, &info, &mut s);
            (s.acceleration_structure_size, s.build_scratch_size)
        };
        // One terrain page: 64 clusters of 128 triangles, 81 vertices (render-core's format).
        let (page_clas, page_clas_scratch) = tri_sizes(64, 128, 81);
        let (page_blas, _) = blas_sizes(64);
        // Grass disc at 20 m: 1.26 M blades as clusters of 25 blades (125 triangles, 175 vertices).
        let grass_clusters = crate::world::max_blades().div_ceil(25);
        let (grass_clas, grass_scratch) = tri_sizes(grass_clusters, 125, 175);
        let (grass_blas, _) = blas_sizes(grass_clusters);
        serde_json::json!({
            "extension_reported": true,
            "device_with_extension": "ok (wgpu-hal open_with_callback + create_device_from_hal)",
            "get_sizes_entry_point": true,
            "cmd_build_indirect_entry_point": cmd.is_some(),
            "properties": format!("{props:?}"),
            "page_64x128": {"clas_bytes": page_clas, "clas_scratch": page_clas_scratch, "cluster_blas_bytes": page_blas,
                             "bytes_per_tri": (page_clas + page_blas) as f64 / 8192.0},
            "grass_disc": {"clusters": grass_clusters, "clas_bytes": grass_clas, "scratch": grass_scratch, "cluster_blas_bytes": grass_blas,
                           "bytes_per_tri": (grass_clas + grass_blas) as f64 / (grass_clusters as f64 * 125.0)},
            "wgpu_interop": "wgpu 31 has create_buffer_from_hal and create_texture_from_hal but no BLAS/TLAS from hal: a cluster BLAS cannot enter a wgpu TLAS and a raw TLAS cannot be bound in a wgpu bind group, so the whole sun-ray pass (CLAS builds, TLAS build, ray-query dispatch) would be raw Vulkan recorded into wgpu's command buffer",
        })
    }
}
