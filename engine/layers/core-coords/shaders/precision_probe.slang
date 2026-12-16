// Precision probe: runs the blessed vertex path (core_coords.rte_clip) for N
// sample vertices and writes each resulting clip position, unmodified, into
// one texel of an Rgba32Float render target. The CPU reads the target back and
// compares with f64 truth (precision::check). This measures the GPU's own
// arithmetic (including any FMA contraction), not a CPU emulation.
//
// Each sample is drawn as one tiny triangle that covers only the centre of its
// own texel; the clip value travels as a flat varying.
import core_coords;

struct ProbeParams
{
    uint width;  // texels per row of the target
    uint height; // rows
    uint count;  // number of samples
    uint pad;
};

struct Sample
{
    float3 local_pos; // anchor-local position, metres, anchor basis
    uint anchor;      // index into `anchors`
};

[[vk::binding(0, 0)]] ConstantBuffer<CameraGpu> camera;
[[vk::binding(1, 0)]] StructuredBuffer<AnchorRte> anchors;
[[vk::binding(2, 0)]] StructuredBuffer<Sample> samples;
[[vk::binding(3, 0)]] ConstantBuffer<ProbeParams> probe;

struct VsOut
{
    float4 pos : SV_Position;
    nointerpolation float4 clip : TEXCOORD0;
};

[shader("vertex")]
VsOut vs_main(uint vid : SV_VulkanVertexID)
{
    uint s = vid / 3u;
    uint corner = vid % 3u;
    Sample smp = samples[s];
    AnchorRte a = anchors[smp.anchor];

    VsOut o;
    o.clip = rte_clip(camera, a, smp.local_pos);

    // Texel (x, y), y down. Triangle corners at centre + (-0.45, -0.45),
    // (+0.9, -0.45), (-0.45, +0.9) texels: contains only this texel's centre.
    float x = float(s % probe.width) + 0.5;
    float y = float(s / probe.width) + 0.5;
    float2 d = corner == 0u ? float2(-0.45, -0.45) : (corner == 1u ? float2(0.9, -0.45) : float2(-0.45, 0.9));
    float2 px = float2(x, y) + d;
    float2 ndc = float2(px.x / float(probe.width) * 2.0 - 1.0, 1.0 - px.y / float(probe.height) * 2.0);
    o.pos = float4(ndc, 0.5, 1.0);
    return o;
}

[shader("fragment")]
float4 fs_main(VsOut i) : SV_Target
{
    return i.clip;
}
