// Satellite bands to colour (ADR 0034 step 3, ADR 0117). GPU twin of layers/materials/src/bands.rs:
// fit, classes and errors there and in docs/research/measured-optics.md. Rows sum to 1: grey stays grey.

// b: MODIS band 1, 4, 3 reflectance (what terrain's albedo pages hold). Returns linear Rec.709.
float3 bands_to_rgb(float3 b)
{
    return max(float3(dot(b, float3(0.8376, 0.3125, -0.1501)),
                      dot(b, float3(0.0600, 0.7085, 0.2315)),
                      dot(b, float3(-0.1376, -0.0546, 1.1922))), 0.0);
}

// The inverse, for thresholds and tables that were tuned on band values.
float3 rgb_to_bands(float3 c)
{
    return float3(dot(c, float3(1.2765, -0.5426, 0.2661)),
                  dot(c, float3(-0.1539, 1.4559, -0.3020)),
                  dot(c, float3(0.1403, 0.0040, 0.8557)));
}
