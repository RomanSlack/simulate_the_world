// stw-geology: what covers the ground between the rocks (ADR 0172), from the soil window
// (src/soil.rs). One table for every reader:
//   geology.ground       shares of the ground (not rock): x bare gravel, y bunchgrass, z low shrub,
//                        w brush. Their sum is the table's weight: 1 on slopes inside the window,
//                        0 where there is no table.
//   geology.ground_tone  rgb: colour of the shares over the colour of their 150 m mean, x 0.4 (a
//                        ratio: the measured albedo keeps the mean); a: 0.5 + 0.5 (brush share - its mean).

// twin: src/soil.rs shares(), COLOUR
static const float3 GROUND_GRAVEL = float3(0.150, 0.125, 0.092); // quartzite rubble and thin mineral soil
static const float3 GROUND_GRASS = float3(0.090, 0.096, 0.042);  // bunchgrass in June, between green and cured
static const float3 GROUND_SHRUB = float3(0.070, 0.068, 0.036);  // low sagebrush, snowberry, ninebark
static const float3 GROUND_BRUSH = float3(0.036, 0.046, 0.019);  // oak and maple

float3 ground_colour(float4 s)
{
    return (s.x * GROUND_GRAVEL + s.y * GROUND_GRASS + s.z * GROUND_SHRUB + s.w * GROUND_BRUSH) / max(s.x + s.y + s.z + s.w, 1e-4);
}

float ground_weight(float4 s) { return saturate(s.x + s.y + s.z + s.w); }

float3 ground_tone(float4 t) { return t.rgb * 2.5; }

float ground_sig(float x) { return 1.0 / (1.0 + exp(-x)); }

// t: soil window texel. fray: finer cells of the same field (about -1 to 1). rock: rock share
// around the point. sharp: 1 where the fray is resolved, less where a pixel averages it.
float4 ground_shares(float4 t, float fray, float rock, float sharp)
{
    float depth = 2.0 * t.x * t.x;
    float x = log2(max(depth, 0.06) / 0.30) + 1.5 * fray - 0.8 * rock; // 0 at 30 cm of soil; what is not rock holds some
    float moist = 1.1 * (t.y - 0.22) - 1.5 * (t.w - 0.62) + 0.22 * fray;
    float gravel = ground_sig(sharp * (2.6 * (-3.0 - x) + 3.6 * (t.z - 0.45) - 2.0 * moist));
    float brush = ground_sig(sharp * (1.7 * (x - 0.6) + 7.0 * moist));
    float shrub = ground_sig(sharp * (1.9 * (x + 0.9) + 4.0 * moist));
    float3 s = float3(1.0 - gravel, brush, shrub);
    return float4(gravel, s.x * (1.0 - s.y) * (1.0 - s.z), s.x * (1.0 - s.y) * s.z, s.x * s.y);
}
