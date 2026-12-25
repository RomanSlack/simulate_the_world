// How dry the grass is, by day of year and elevation: the one curve for near blades, canopy tint,
// far steppe and the openings between shrubs (rule 4). GPU twin of layers/ecology/src/phenology.rs
// (grass_dry), where the sources are; its test holds the constants and the formula together.
#ifndef STW_GRASS_YEAR
#define STW_GRASS_YEAR

static const float2 GRASS_GREENING = float2(78.0, 115.0);
static const float2 GRASS_CURING = float2(98.0, 230.0);
static const float GRASS_LEVEL_M = 1600.0;
static const float GRASS_DAYS_PER_M = 0.027;
static const float2 GRASS_RANGE_M = float2(1200.0, 3300.0);
static const float2 GRASS_UPSLOPE_M = float2(1750.0, 2700.0);
static const float GRASS_UPSLOPE_DAYS = 35.0;
static const float GRASS_JUNE = 0.7342;

// Cured share of the year's grass: 1 in winter, about 0.1 at its greenest in May, 1 from late summer.
float grass_dry(float doy, float elevation_m)
{
    float z = clamp(elevation_m, GRASS_RANGE_M.x, GRASS_RANGE_M.y);
    float d = doy - GRASS_DAYS_PER_M * (z - GRASS_LEVEL_M);
    float late = GRASS_UPSLOPE_DAYS * smoothstep(GRASS_UPSLOPE_M.x, GRASS_UPSLOPE_M.y, z);
    return 1.0 - smoothstep(GRASS_GREENING.x, GRASS_GREENING.y, d) * (1.0 - smoothstep(GRASS_CURING.x, GRASS_CURING.y, d - late));
}

// Against the owner's bench on 25 June, for which the layers' colours were tuned: x, the share of
// what is straw there that is still green here; y, the share of what is green there that is straw here.
float2 grass_since_june(float dry)
{
    return saturate(float2(1.0 - dry / GRASS_JUNE, (dry - GRASS_JUNE) / (1.0 - GRASS_JUNE)));
}

#endif
