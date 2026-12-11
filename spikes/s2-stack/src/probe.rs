//! Q1a: which features does the adapter report, and can a device be created
//! with each one enabled (experimental token on)?

use wgpu::Features as F;

pub fn run(inst: &wgpu::Instance) {
    let adapter = crate::adapter(inst);
    let info = adapter.get_info();
    let reported = adapter.features();
    let all_names: Vec<String> = reported.iter_names().map(|(n, _)| n.to_string()).collect();

    let probes: &[(&str, F)] = &[
        ("EXPERIMENTAL_RAY_QUERY", F::EXPERIMENTAL_RAY_QUERY),
        ("EXPERIMENTAL_RAY_HIT_VERTEX_RETURN", F::EXPERIMENTAL_RAY_HIT_VERTEX_RETURN),
        ("EXPERIMENTAL_RAY_TRACING_PIPELINES", F::EXPERIMENTAL_RAY_TRACING_PIPELINES),
        ("EXPERIMENTAL_RAY_TRACING_PIPELINES_INDIRECT", F::EXPERIMENTAL_RAY_TRACING_PIPELINES_INDIRECT),
        ("EXPERIMENTAL_RAY_TRACING_INVOCATION_REORDER", F::EXPERIMENTAL_RAY_TRACING_INVOCATION_REORDER),
        ("EXPERIMENTAL_MESH_SHADER", F::EXPERIMENTAL_MESH_SHADER),
        ("EXPERIMENTAL_MESH_SHADER_MULTIVIEW", F::EXPERIMENTAL_MESH_SHADER_MULTIVIEW),
        ("EXPERIMENTAL_MESH_SHADER_POINTS", F::EXPERIMENTAL_MESH_SHADER_POINTS),
        ("EXPERIMENTAL_COOPERATIVE_MATRIX", F::EXPERIMENTAL_COOPERATIVE_MATRIX),
        ("PASSTHROUGH_SHADERS", F::PASSTHROUGH_SHADERS),
        ("SHADER_INT64", F::SHADER_INT64),
        ("SHADER_INT64_ATOMIC_ALL_OPS", F::SHADER_INT64_ATOMIC_ALL_OPS),
        ("SHADER_FLOAT32_ATOMIC", F::SHADER_FLOAT32_ATOMIC),
        ("SHADER_F64", F::SHADER_F64),
        ("SHADER_F16", F::SHADER_F16),
        ("SUBGROUP", F::SUBGROUP),
        ("TIMESTAMP_QUERY_INSIDE_PASSES", F::TIMESTAMP_QUERY_INSIDE_PASSES),
        ("MULTI_DRAW_INDIRECT_COUNT", F::MULTI_DRAW_INDIRECT_COUNT),
        ("BUFFER_BINDING_ARRAY", F::BUFFER_BINDING_ARRAY),
        ("PARTIALLY_BOUND_BINDING_ARRAY", F::PARTIALLY_BOUND_BINDING_ARRAY),
        ("IMMEDIATES", F::IMMEDIATES),
        ("MULTIVIEW", F::MULTIVIEW),
    ];

    let mut rows = Vec::new();
    for (name, f) in probes {
        let rep = reported.contains(*f);
        let dev = match crate::gpu(adapter.clone(), *f) {
            Ok(_) => "ok".to_string(),
            Err(e) => format!("error: {e}"),
        };
        eprintln!("{name:46} reported={rep:5} device={dev}");
        rows.push(serde_json::json!({"feature": name, "reported": rep, "device": dev}));
    }
    // Everything the adapter reports, at once.
    let all = match crate::gpu(adapter.clone(), reported) {
        Ok(_) => "ok".to_string(),
        Err(e) => format!("error: {e}"),
    };
    eprintln!("device with all {} reported features: {all}", all_names.len());

    let coop: Vec<String> = adapter
        .cooperative_matrix_properties()
        .iter()
        .map(|c| format!("{}x{}x{} {:?}->{:?}", c.m_size, c.n_size, c.k_size, c.ab_type, c.cr_type))
        .collect();
    eprintln!("cooperative matrix configurations wgpu exposes: {coop:?}");

    crate::write_json(
        "probe.json",
        &serde_json::json!({
            "adapter": info.name, "driver": info.driver_info, "backend": format!("{:?}", info.backend),
            "probes": rows,
            "device_with_all_reported": all,
            "cooperative_matrix_configs": coop,
            "all_reported_features": all_names,
        }),
    );
}
