// Include-only. Frame of the local-weather passes (src/air.rs `AirGpu`), ADR 0110.
// Positions are camera relative (ECEF axes, metres). The map plane is the local
// tangent plane at the anchor: x east, y north, altitude above the ellipsoid.
struct AirFrame
{
    float4x4 inv_view_proj;
    float4 east;     // w: camera east of the anchor (m)
    float4 north;    // w: camera north of the anchor (m)
    float4 up;       // w: camera altitude (m)
    float4 grid;     // half width of the map (m), ground texel (m), sky texel (m), frame index
    float4 size;     // render w, h, march w, h
    float4 sun;      // direction, w: sin elevation
    float4 beam;     // rgb: pre-exposed normal irradiance at the ground
    float4 sky;      // rgb: pre-exposed sky irradiance on a level surface
    float4 fog;      // extinction (1/m), pool depth (m), patchiness, hill mist extinction (1/m)
    float4 haze;     // extinction (1/m), lid height over the valley floor (m), rain scale, rain threshold (tau)
    float4 wind;     // zw: shaft shear east, north (m per m fallen)
    float4 phase[3]; // drifted ECEF noise phase of the anchor for the three periods, w: period (m)
    float4 band;     // lowest ground, highest rain base, cold-pool cloud thickness (m), unused
    float4 pool;     // cold pool (ADR 0303): top altitude (m), top over the floor (m), haze and cloud extinction (1/m)
};

static const float AIR_R = 6371000.0;

// Map plane position and altitude of a camera-relative point.
float3 air_local(AirFrame f, float3 p)
{
    float3 l = float3(dot(p, f.east.xyz), dot(p, f.north.xyz), dot(p, f.up.xyz));
    l.z += dot(l.xy, l.xy) / (2.0 * AIR_R) + f.up.w;
    l.xy += float2(f.east.w, f.north.w);
    return l;
}
