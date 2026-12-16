// Shared render-core types. Must match src/vis.rs (`FrameUniforms`, `ClusterHeader`).

struct FrameUniforms
{
    float4x4 view_proj; // camera-relative: view rotation only, reversed-Z infinite projection
    uint2 size;         // render resolution in pixels
    uint frame_index;
    uint _pad;
};

struct ClusterHeader
{
    uint anchor_slot;
    float center_x; // float3 would be 16-byte aligned in std430; the Rust struct is packed
    float center_y;
    float center_z;
    float radius;
    float lod_error_m;
    float parent_error_m;
    uint vertex_offset;
    uint vertex_count;
    uint index_offset;
    uint triangle_count;
    uint material_layer; // material_id in the low 16 bits, layer_id in the high 16 bits
};
