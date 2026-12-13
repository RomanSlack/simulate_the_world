// Optically resolved packets from the larger impacts. The unresolved
// part contributes slope variance. q is measured in metres from the
// event origin. The neighbour stencil covers the entire packet lifetime.
float2 rain_impacts(float2 q, float t, float foot, float intensity)
{
    float keep = 1.0 - smoothstep(.006,.016,foot);
    if (keep <= 0.0 || intensity <= 0.0) return 0.0;
    float2 cell = q / .12;
    // A tile outside the nearest 2x2 can have no centre closer
    // than (.5 + .13) * .12 = .0756 m. Taper inside that radius.
    int2 centre = int2(floor(cell - .5));
    float2 result = 0.0;
    [ForceUnroll]
    for (int j = 0; j < 4; j++)
    {
        int2 tile = centre + int2(j % 2, j / 2);
        uint seed = uint(tile.x)*0x8da6b343u ^ uint(tile.y)*0xd8163841u;
        seed ^= seed >> 16;
        float epoch = 2.5*t + float(seed & 65535u)/65536.0;
        uint h = seed ^ uint(floor(epoch))*0x9e3779b9u;
        h ^= h >> 16;
        h *= 0x7feb352du;
        h ^= h >> 15;
        h *= 0x846ca68bu;
        h ^= h >> 16;
        float2 hit = .13 + .74 * float2(h & 4095u,(h >> 12) & 4095u)/4096.0;
        float2 delta = (cell - float2(tile) - hit) * .12;
        float r = length(delta);
        float age = frac(epoch) * .4;
        float size = float((h >> 5) & 255u) / 255.0;
        float front = r - age * (.215 + .045 * size);
        float envelope = exp(-2400.0 * front * front) * smoothstep(.0,.027,age) * (1.0-smoothstep(.07,.38,age));
        envelope *= 1.0 - smoothstep(.053,.075,r);
        float weight = saturate(intensity * 1.35 - float(h >> 24) / 255.0);
        result += delta / max(.002,r) * (.18 * envelope * weight * sin((256.0 - 75.0 * size) * front));
    }
    return result * keep;
}
