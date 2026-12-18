// Packed depth is camera range in metres. Reversed Z selects the closest
// water hit before the composite compares that hit to the opaque scene.
struct SheetOut
{
    float4 pos : SV_Position;
    float3 rel : TEXCOORD0;
    float3 grad_weight : TEXCOORD1;
};

[shader("vertex")]
SheetOut vs_sheet(float4 pos : POSITION, float4 flow : TEXCOORD0, float4 state : TEXCOORD1)
{
    float2 q = flow.xy;
    float2 dir = flow.zw;
    float2 uv = (q - pf.obstacles.xy) * pf.obstacles.z;
    float4 wake = 0.0;
    if (pf.obstacles.z > 0.0 && all(uv > 0.0) && all(uv < 1.0))
        wake = wake_map.Load(int3(int2(uv * pf.obstacles.w / pf.obstacles.z), 0));
    float3 rel = pf.sheet.xyz + pos.xyz;
    float fade = smoothstep(0.0, 1.0, pos.w) * (1.0 - smoothstep(23.0, 52.0, length(rel)));
    float head = min(0.4 * state.y, 0.62 * state.x * state.x / (2.0 * G));
    // A stationary hydraulic mound plus shorter packets crossing its face.
    // Two short overlapping advection windows bound strain at bends.
    float t = pf.misc.y;
    float2 v = dir * min(3.0, state.x);
    float3 packet = flow_wave(q, v, 0.6, t, 11u);
    float3 fixedWave = gnoise(q * 0.94, 715u);
    float amp = min(head,0.19) * (0.72 + wake.x + 0.55 * wake.z);
    // Sharpen positive crests, retaining the derivative for lighting.
    float shape = packet.x + 0.57 * (packet.x * packet.x - 0.047);
    float z = head * (wake.x - 0.25 * wake.z) + amp * (fixedWave.x + 0.78 * shape);
    // Even a slow receiving pool has energetic upwellings below a jet.
    float2 breakingSlope = 0.;
    if (state.z > .001)
    {
        float height = min(.17, .65 * state.y) * state.z;
        z += height * (1.4 * shape - .34 * fixedWave.x);
        breakingSlope = height * (1.4 * (1. + 1.14 * packet.x) * packet.yz / .6 - .32 * fixedWave.yz);
        // A submerged trough under the jet and a broken wave train
        // moving out of it. Widths exceed the 8 cm mesh spacing.
        float x = state.w;
        float trough = exp(-6. * x * x);
        float rim = exp(-5. * (x - .58) * (x - .58));
        float phase = TAU * (x / 1.15 - frac(1.25 * t)) + 1.4 * fixedWave.x;
        float wave = sin(phase);
        float u = saturate((x - .06) / .59);
        float reach = u * u * (3. - 2. * u);
        float grad = 6. * u * (1. - u) / .59;
        float a = min(.13, .32 * state.y) * state.z;
        z += a * (-trough + .66 * rim + .52 * reach * wave);
        breakingSlope += a * (dir * (12. * x * trough - 6.6 * (x - .58) * rim + .52 * grad * wave)
            + .52 * reach * cos(phase) * (dir * (TAU / 1.15) + 1.316 * fixedWave.yz));
    }
    rel += pf.up_c.xyz * (fade * z);
    SheetOut o;
    o.pos = mul(pf.view_proj, float4(rel,1.0));
    o.rel = rel;
    o.grad_weight = float3(breakingSlope + amp * (0.94 * fixedWave.yz + 1.3 * (1.0 + 1.14 * packet.x) * packet.yz),fade);
    return o;
}

[shader("fragment")]
float4 fs_sheet(SheetOut i) : SV_Target0
{
    return float4(length(i.rel), i.grad_weight);
}
