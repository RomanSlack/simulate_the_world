// Untimed ballast that keeps the GPU at full clock between measured passes (AGENTS.md).
@group(0) @binding(0) var<storage, read_write> buf: array<u32>;
@group(0) @binding(1) var<uniform> iters: vec4<u32>;

@compute @workgroup_size(256)
fn busy(@builtin(global_invocation_id) gid: vec3<u32>) {
    var x = gid.x * 747796405u + 2891336453u;
    for (var i = 0u; i < iters.x; i++) {
        x = x * 747796405u + 2891336453u;
        x = x ^ (x >> 13u);
    }
    if (x == 0x12345678u) {
        buf[gid.x & 1023u] = x;
    }
}
