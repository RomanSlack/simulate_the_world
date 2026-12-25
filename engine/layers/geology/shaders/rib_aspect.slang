// How much of the rock field's rock shows, by slope direction, slope and height (ADR 0120, next step).
// CPU twin: src/rib_aspect.rs; its test reads the constants below from this file.
// Measured on Olympus (tools/rib_aspect.py, 600 ha, 1 m image and lidar): rock covers 3 % of the north
// slopes and 28 % of the south slopes, while the field says 37 % and 38 %.

static const float RIB_BASE = -0.623;
static const float RIB_SOUTH = 1.325;
static const float RIB_EAST = -0.391;
static const float RIB_STEEP = 0.583;
static const float RIB_HEIGHT = 0.217;
static const float RIB_SOUTH_STEEP = 7.586;
static const float RIB_LOW_M = 1728.0;  // the measured ground, ellipsoidal metres; past its top the
static const float RIB_HIGH_M = 2792.0; // field counts again, over RIB_FADE_M (not measured)
static const float RIB_FADE_M = 200.0;

// south, east: the unit normal's horizontal parts, 0 on flat ground, so no direction is singular;
// steep: sin(slope); h: ellipsoidal height (m).
float rib_kept(float south, float east, float steep, float h)
{
    float s = steep - 0.6;
    float z = RIB_BASE + RIB_SOUTH * south + RIB_EAST * east + RIB_STEEP * s
        + RIB_HEIGHT * (clamp(h, RIB_LOW_M, RIB_HIGH_M) - 2280.0) / 1000.0 + RIB_SOUTH_STEEP * south * s;
    float k = 1.0 / (1.0 + exp(-z));
    return lerp(k, 1.0, smoothstep(RIB_HIGH_M, RIB_HIGH_M + RIB_FADE_M, h));
}

// The same from the unit normal n and the geodetic vertical up (ECEF axes).
float rib_kept_at(float3 n, float3 up, float h)
{
    float c = dot(n, up);
    float flat_up = max(length(up.xy), 1e-3); // cos(latitude)
    float north = (n.z - c * up.z) / flat_up;
    float east = (n.y * up.x - n.x * up.y) / flat_up;
    return rib_kept(-north, east, sqrt(saturate(1.0 - c * c)), h);
}

// The bed noise's level above which a share `kept` of a unit normal variable lies.
float rib_cut(float kept)
{
    return -log(kept / max(1.0 - kept, 1e-4)) / 1.702;
}
