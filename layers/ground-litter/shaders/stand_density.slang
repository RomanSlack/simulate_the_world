// DUFF_FRAME is the consuming pass's constant buffer. Read one UNORM
// count (a stem contributes 64 total) from a 16 cubed ECEF lattice.
float stand_sample(int3 cell)
{
    uint offset = uint(cell.x + 16*cell.y + 256*cell.z);
    uint bits = DUFF_FRAME.woodland[offset >> 4u][(offset >> 2u) & 3u];
    return float((bits >> (8u*(offset & 3u))) & 255u);
}

float stand_cover(float3 p)
{
    float4 offset = DUFF_FRAME.woodland_offset;
    if (offset.w == 0.0 || dot(p,p) >= 96.0*96.0) return 0.0;
    float3 uv = offset.xyz + p * offset.w;
    int3 c = int3(floor(uv));
    float3 f = frac(uv);
    float a = lerp(stand_sample(c),stand_sample(c+int3(1,0,0)),f.x);
    float b = lerp(stand_sample(c+int3(0,1,0)),stand_sample(c+int3(1,1,0)),f.x);
    float d = lerp(stand_sample(c+int3(0,0,1)),stand_sample(c+int3(1,0,1)),f.x);
    float e = lerp(stand_sample(c+int3(0,1,1)),stand_sample(c+int3(1,1,1)),f.x);
    float count = lerp(lerp(a,b,f.y),lerp(d,e,f.y),f.z);
    return smoothstep(5.0,81.0,count);
}
