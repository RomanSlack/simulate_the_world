// core-coords shader module (contract: layers/core-coords/README.md, Outputs).
//
// The one blessed GPU path for positions: the CPU computes
// rel = (anchor.origin - camera.pos) in f64 and casts it to f32; the GPU adds
// the anchor-local vertex (rotated by the anchor basis) and applies a
// view-projection that has no translation. No absolute ECEF position ever
// exists in f32.
//
// Matrices are passed as explicit float4 columns so the memory layout is the
// same as WGSL mat4x4<f32> / mat3x3<f32> and independent of Slang's matrix
// layout flags.
module core_coords;

// One per view. 160 bytes, std140; must match `CameraGpu` in src/lib.rs.
public struct CameraGpu
{
    public float4 view_proj[4];  // columns; rotation + reversed-Z infinite projection, no translation
    public uint3 cell;           // packed CellKey of the camera cell (procgen-core packing)
    public uint pad0;
    public float3 in_cell;       // camera offset from the camera cell anchor, metres, anchor basis
    public float pad1;
    public float4 cell_basis[3]; // columns (xyz used)
    public float t_rel;
    public uint frame;
    public float near_m;
    public float px_per_rad;
};

// Per-anchor data on the CPU-driven path. 64 bytes; must match `AnchorRte` in src/lib.rs.
public struct AnchorRte
{
    public float4 rel;      // xyz = f32(anchor.origin - camera.pos), computed in f64
    public float4 basis[3]; // columns of the anchor basis (xyz used)
};

// Camera-relative position (metres, world axes) of an anchor-local vertex.
public float3 rte_position(AnchorRte a, float3 local_pos)
{
    float3 r = a.basis[0].xyz * local_pos.x + a.basis[1].xyz * local_pos.y + a.basis[2].xyz * local_pos.z;
    return r + a.rel.xyz;
}

// Clip-space position of an anchor-local vertex.
public float4 rte_clip(CameraGpu cam, AnchorRte a, float3 local_pos)
{
    float3 p = rte_position(a, local_pos);
    return cam.view_proj[0] * p.x + cam.view_proj[1] * p.y + cam.view_proj[2] * p.z + cam.view_proj[3];
}

// GPU-driven path (Precision model point 3): clip-space position of a
// camera-relative position given in the camera cell's basis (for terrain:
// planet_shape.camera_rel, computed from integer key differences).
public float4 cell_clip(CameraGpu cam, float3 p_cell)
{
    float3 p = cam.cell_basis[0].xyz * p_cell.x + cam.cell_basis[1].xyz * p_cell.y + cam.cell_basis[2].xyz * p_cell.z;
    return cam.view_proj[0] * p.x + cam.view_proj[1] * p.y + cam.view_proj[2] * p.z + cam.view_proj[3];
}
