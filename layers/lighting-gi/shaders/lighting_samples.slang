// Include-only. Deterministic per-pixel sample sequences (lighting spec, determinism
// rule 3). Mirrors src/samples.rs bit for bit. Needs procgen-core's module first:
//     #include "procgen.slang"
//
// seed4(pixel, frame_index, pass_id, world_seed): procgen-core's seed4 for a 3-word key
// [pixel.x | pixel.y << 16, frame_index, pass_id] with stream = sample index, under the
// lighting layer seed (LayerSeed for LIGHTING_LAYER_ID, n_words = 3, computed on the CPU
// and uploaded as `layer_state`). One chunk plus finalization: two pcg4d.

uint4 light_seed4(uint4 layer_state, uint2 pixel, uint frame_index, uint pass_id, uint sample_index)
{
    return seed4_cell(layer_state, uint3(pixel.x | (pixel.y << 16u), frame_index, pass_id), sample_index);
}

// Toroidal offset of the 64 x 64 blue-noise mask for one (frame, pass): stream 0xffffffff
// at pixel (0, 0), never used by a per-pixel sample.
uint2 light_blue_noise_offset(uint4 layer_state, uint frame_index, uint pass_id)
{
    uint4 s = light_seed4(layer_state, uint2(0u, 0u), frame_index, pass_id, 0xffffffffu);
    return uint2(s.x & 63u, s.y & 63u);
}

// Blue-noise value in (0, 1): (rank + 0.5) / 4096 of the code-generated void-and-cluster
// mask (build.rs), shifted per frame and pass. `ranks` holds 4,096 ranks, row-major.
float light_blue_noise(StructuredBuffer<uint> ranks, uint4 layer_state, uint2 pixel, uint frame_index, uint pass_id)
{
    uint2 o = light_blue_noise_offset(layer_state, frame_index, pass_id);
    uint2 q = (pixel + o) & 63u;
    return (float(ranks[q.y * 64u + q.x]) + 0.5) * (1.0 / 4096.0);
}
