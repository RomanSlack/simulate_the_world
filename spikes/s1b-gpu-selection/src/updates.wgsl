// S1b: scatter child-table updates from the CPU allocator.

// Child table updates from the CPU allocator: (index, value) pairs; index 0xFFFFFFFF is padding.
@group(0) @binding(0) var<storage, read> updates: array<vec2<u32>>;
@group(0) @binding(1) var<storage, read_write> child: array<u32>;

@compute @workgroup_size(64)
fn apply_updates(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= arrayLength(&updates)) { return; }
    let u = updates[gid.x];
    if (u.x != 0xFFFFFFFFu) { child[u.x] = u.y; }
}
