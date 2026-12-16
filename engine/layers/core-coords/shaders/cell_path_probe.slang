// GPU-driven camera-cell path probe (core-coords-0004).
//
// The GPU selects terrain clusters itself and places their vertices from
// integer key differences only: no CPU-computed per-node offset exists.
//
// cs_select: one quadtree level per dispatch. Each node's centre and corners
//   are placed relative to the camera with planet_shape.camera_rel (integer
//   differences from the face's camera anchor, rel_offset, minus in_cell);
//   nodes are culled by the 2^31-unit reach of the face anchor, the horizon
//   and the frustum, then split (S1's rule: a cluster is 8 x 8 cells, split
//   while a cell is larger than split_px) or emitted as a leaf cluster.
// cs_vertices: the 9 x 9 vertices of every leaf cluster, camera_rel then
//   core_coords.cell_clip; clip positions are written for readback.
//
// Node buffers are u32 arrays: [0] count, [1..3] unused (leaves[2]: overflow),
// node k at [4 + 4k ..]: (face << 8 | level, i, j, 0).
import core_coords;
import planet_shape;

struct SelectParams
{
    float4 planes[5];   // frustum: xyz inward normal (cell basis), w offset; inside if dot(n, p) - w >= -r
    float horizon_m;    // cull nodes farther than this
    float split_px;     // split while a cell is larger than this on screen
    float px_per_rad;
    float near_m;
    uint max_level;
    uint cap_nodes;     // capacity of each node buffer (nodes)
    uint cap_leaves;    // capacity of the leaf buffer (nodes)
    float h_rel;        // vertex height above the face anchors' h_ref (flat test surface)
};

[[vk::binding(0, 0)]] ConstantBuffer<CameraGpu> camera;
[[vk::binding(1, 0)]] ConstantBuffer<CameraFacesGpu> faces;
[[vk::binding(2, 0)]] ConstantBuffer<SelectParams> params;
[[vk::binding(3, 0)]] RWStructuredBuffer<uint> nodes_in;
[[vk::binding(4, 0)]] RWStructuredBuffer<uint> nodes_out;
[[vk::binding(5, 0)]] RWStructuredBuffer<uint> leaves;
[[vk::binding(6, 0)]] RWStructuredBuffer<float4> clips;

float3 place(uint face, uint I, uint J)
{
    return camera_rel(faces, face, I, J, float2(0.0, 0.0), params.h_rel);
}

void push(RWStructuredBuffer<uint> buf, uint cap, uint n, uint4 a, uint4 b, uint4 c, uint4 d)
{
    uint at;
    InterlockedAdd(buf[0], n, at);
    if (at + n > cap)
    {
        leaves[2] = 1u; // sticky overflow flag (node headers are cleared per pass)
        return;
    }
    uint4 v[4] = { a, b, c, d };
    for (uint k = 0; k < n; k++)
    {
        uint o = 4u + 4u * (at + k);
        buf[o] = v[k].x;
        buf[o + 1u] = v[k].y;
        buf[o + 2u] = v[k].z;
        buf[o + 3u] = 0u;
    }
}

[shader("compute")]
[numthreads(64, 1, 1)]
void cs_select(uint3 tid : SV_DispatchThreadID)
{
    uint idx = tid.x;
    if (idx >= nodes_in[0])
        return;
    uint o = 4u + 4u * idx;
    uint fl = nodes_in[o];
    uint ni = nodes_in[o + 1u];
    uint nj = nodes_in[o + 2u];
    uint face = fl >> 8;
    uint level = fl & 255u;
    if (faces.in_cell[face].w == 0.0)
        return;
    uint s = 32u - level;
    // Reach of the face anchor: every corner within 2^31 finest units.
    AnchorGpu a = faces.anchor[face];
    int limit = (1 << (level - 1u)) - 2;
    int di = int(ni) - int(a.ij.x >> s);
    int dj = int(nj) - int(a.ij.y >> s);
    if (abs(di) > limit || abs(dj) > limit)
        return;
    uint I0 = ni << s, J0 = nj << s;
    uint size = 1u << s, half = 1u << (s - 1u);
    float3 pc = place(face, I0 + half, J0 + half);
    float r = 0.0;
    r = max(r, length(place(face, I0, J0) - pc));
    r = max(r, length(place(face, I0 + size, J0) - pc));
    r = max(r, length(place(face, I0, J0 + size) - pc));
    r = max(r, length(place(face, I0 + size, J0 + size) - pc));
    float radius = 1.05 * r + r * r / 1.26e7;
    float dist = max(length(pc) - radius, params.near_m);
    if (dist > params.horizon_m)
        return;
    for (uint k = 0; k < 5; k++)
    {
        float4 pl = params.planes[k];
        if (dot(pl.xyz, pc) - pl.w < -radius)
            return;
    }
    float cell = r * 1.41421356 / 8.0;
    if (level < params.max_level && cell / dist * params.px_per_rad > params.split_px)
    {
        uint cl = (face << 8) | (level + 1u);
        push(nodes_out, params.cap_nodes, 4u,
             uint4(cl, 2u * ni, 2u * nj, 0u), uint4(cl, 2u * ni + 1u, 2u * nj, 0u),
             uint4(cl, 2u * ni, 2u * nj + 1u, 0u), uint4(cl, 2u * ni + 1u, 2u * nj + 1u, 0u));
    }
    else
    {
        uint4 z = uint4(0u, 0u, 0u, 0u);
        push(leaves, params.cap_leaves, 1u, uint4(fl, ni, nj, 0u), z, z, z);
    }
}

[shader("compute")]
[numthreads(64, 1, 1)]
void cs_vertices(uint3 tid : SV_DispatchThreadID)
{
    uint idx = tid.x;
    if (idx >= min(leaves[0], params.cap_leaves))
        return;
    uint o = 4u + 4u * idx;
    uint fl = leaves[o];
    uint face = fl >> 8;
    uint level = fl & 255u;
    uint s = 32u - level;
    uint I0 = leaves[o + 1u] << s, J0 = leaves[o + 2u] << s;
    uint step = 1u << (s - 3u);
    for (uint gy = 0; gy <= 8u; gy++)
    {
        for (uint gx = 0; gx <= 8u; gx++)
        {
            float3 p = place(face, I0 + gx * step, J0 + gy * step);
            clips[idx * 81u + gy * 9u + gx] = cell_clip(camera, p);
        }
    }
}
