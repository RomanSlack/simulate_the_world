// river_surface: the river rows of water.surface (ADR 0033, review notes). Imported by the
// water.surface fragment (water-lakes' lakes.slang) and bound as descriptor set 2. Mirrors
// src/lib.rs: the same segment buffer, cell grid and coverage function, in f32.
//
// Plane: the pixel's ECEF position minus the anchor, dotted with the anchor's east and north
// axes (orthographic tangent plane, as the baker projected the segment vertices). The camera
// minus the anchor is formed in f64 on the CPU and passed as f32 (|d| <= 60 km: 4 mm steps).

#define RIVER_SET 2

struct RiverFrame
{
    float4 cam_minus_anchor; // xyz: camera ECEF minus anchor ECEF (m); w: time (s, mod 2048)
    float4 east;             // xyz: plane east axis (ECEF); w: cell size (m)
    float4 north;            // xyz: plane north axis (ECEF); w: pad (m): max footprint is sqrt(2) x pad
    float4 grid;             // (e0, n0, cols, rows)
    float4 misc;             // x: body row of rivers in the shared body table (as float), yzw: 0
};

struct RiverSegment
{
    float4 a; // e0 n0 e1 n1 (plane m)
    float4 b; // h0 h1 (ellipsoidal m) half_width depth (m)
    float4 c; // velocity (m/s, section mean) froude reach (uint bits) slope
};

struct RiverSample
{
    float coverage;   // water fraction of the footprint (0..1)
    float surface_h;  // water surface, ellipsoidal m (valid when coverage > 0)
    float depth_m;    // local depth (parabolic section, mean = reach depth)
    float2 velocity;  // surface velocity (plane east, north; m/s)
    float s_up;       // slope variance along the flow
    float s_cross;    // slope variance across the flow
    float azimuth;    // flow direction (rad from east, counter-clockwise)
    uint body_row;    // row in the shared body table (WaterBody.kind 5)
    uint reach;
};

[[vk::binding(0, RIVER_SET)]] ConstantBuffer<RiverFrame> river_frame;
[[vk::binding(1, RIVER_SET)]] StructuredBuffer<RiverSegment> river_segments;
[[vk::binding(2, RIVER_SET)]] StructuredBuffer<uint> river_cell_start;
[[vk::binding(3, RIVER_SET)]] StructuredBuffer<uint> river_cell_items;

float2 river_plane(float3 pos_rel_camera)
{
    float3 d = pos_rel_camera + river_frame.cam_minus_anchor.xyz;
    return float2(dot(d, river_frame.east.xyz), dot(d, river_frame.north.xyz));
}

// A pixel's ground footprint: an ellipse with axes `major` along `dir` (unit, in the river
// plane) and `minor` across it (water-rivers-0009: at grazing views major = minor / sin).
// Isotropic: major = minor. Each segment sees it as the box of the ellipse's extents along
// and across the segment, so the unclamped sum still integrates to the wetted area exactly.
struct RiverFootprint
{
    float2 dir;
    float major;
    float minor;
};

RiverFootprint river_footprint_iso(float f)
{
    RiverFootprint fp;
    fp.dir = float2(1.0, 0.0);
    fp.major = f;
    fp.minor = f;
    return fp;
}

// Extents (along, across) of the footprint in the frame of unit direction t.
float2 river_footprint_extents(RiverFootprint fp, float2 t)
{
    float c = dot(t, fp.dir);
    float c2 = c * c;
    float s2 = max(1.0 - c2, 0.0);
    float M2 = fp.major * fp.major;
    float m2 = fp.minor * fp.minor;
    return float2(sqrt(M2 * c2 + m2 * s2), sqrt(M2 * s2 + m2 * c2));
}

// Box of the footprint's extents at p, aligned with the segment, overlapped with its
// rectangle, / box area (src/lib.rs segment_coverage_fp).
float river_segment_coverage_fp(RiverSegment s, float2 p, RiverFootprint fp)
{
    float2 a = s.a.xy;
    float2 ab = s.a.zw - a;
    float len = max(length(ab), 1e-6);
    float2 t = ab / len;
    float2 r = p - a;
    float along = dot(r, t);
    float across = -r.x * t.y + r.y * t.x;
    float hw = s.b.z;
    float2 e = river_footprint_extents(fp, t);
    float2 h = 0.5 * e;
    float ov_a = max(min(along + h.x, len) - max(along - h.x, 0.0), 0.0);
    float ov_c = max(min(across + h.y, hw) - max(across - h.y, -hw), 0.0);
    return ov_a * ov_c / (e.x * e.y);
}

// Square box of side f (src/lib.rs segment_coverage).
float river_segment_coverage(RiverSegment s, float2 p, float f)
{
    float2 a = s.a.xy;
    float2 ab = s.a.zw - a;
    float len = max(length(ab), 1e-6);
    float2 t = ab / len;
    float2 r = p - a;
    float along = dot(r, t);
    float across = -r.x * t.y + r.y * t.x;
    float hw = s.b.z;
    float h = 0.5 * f;
    float ov_a = max(min(along + h, len) - max(along - h, 0.0), 0.0);
    float ov_c = max(min(across + h, hw) - max(across - h, -hw), 0.0);
    return ov_a * ov_c / (f * f);
}

// Smoothed inside-ness of the segment capsule (radius hw), fading out for footprints wider
// than 2 hw: closes the wedges the boxes leave on the outer side of bends (lib.rs
// capsule_coverage).
float river_capsule_coverage_fp(RiverSegment s, float2 p, RiverFootprint fp)
{
    float2 ab = s.a.zw - s.a.xy;
    float len = max(length(ab), 1e-6);
    float2 t = ab / len;
    float2 r = p - s.a.xy;
    float ac = clamp(dot(r, t), 0.0, len);
    float dist = length(r - t * ac);
    float hw = s.b.z;
    float f = river_footprint_extents(fp, t).y; // across the segment
    return saturate((hw - dist) / f + 0.5) * saturate(2.0 * hw / f - 1.0);
}

float river_capsule_coverage(RiverSegment s, float2 p, float f)
{
    float2 ab = s.a.zw - s.a.xy;
    float len = max(length(ab), 1e-6);
    float2 t = ab / len;
    float2 r = p - s.a.xy;
    float ac = clamp(dot(r, t), 0.0, len);
    float dist = length(r - t * ac);
    float hw = s.b.z;
    return saturate((hw - dist) / f + 0.5) * saturate(2.0 * hw / f - 1.0);
}

bool river_cell(float2 p, out uint k)
{
    float2 c = floor((p - river_frame.grid.xy) / river_frame.east.w);
    k = 0;
    if (any(c < 0.0) || c.x >= river_frame.grid.z || c.y >= river_frame.grid.w)
        return false;
    k = uint(c.y) * uint(river_frame.grid.z) + uint(c.x);
    return true;
}

// Water fraction of a square footprint (side footprint_m) at the pixel: complete up to
// sqrt(2) x pad (45 m); coarser footprints belong to the coverage pyramid (water-rivers-0005).
// Axes clamped to [1 mm, sqrt(2) x pad]: the box then reaches at most pad from p along
// either axis of any segment frame (the padded cell lists stay complete).
RiverFootprint river_footprint_clamp(RiverFootprint fp)
{
    float fmax = 1.41421356 * river_frame.north.w;
    fp.major = clamp(fp.major, 1e-3, fmax);
    fp.minor = clamp(fp.minor, 1e-3, fp.major);
    return fp;
}

float river_coverage_fp(float3 pos_rel_camera, RiverFootprint fp_in)
{
    float2 p = river_plane(pos_rel_camera);
    uint k;
    if (!river_cell(p, k))
        return 0.0;
    RiverFootprint fp = river_footprint_clamp(fp_in);
    float sum = 0.0;
    float cap = 0.0;
    for (uint i = river_cell_start[k]; i < river_cell_start[k + 1]; i++)
    {
        RiverSegment s = river_segments[river_cell_items[i]];
        sum += river_segment_coverage_fp(s, p, fp);
        cap = max(cap, river_capsule_coverage_fp(s, p, fp));
    }
    return max(min(sum, 1.0), cap);
}

float river_coverage(float3 pos_rel_camera, float footprint_m)
{
    return river_coverage_fp(pos_rel_camera, river_footprint_iso(footprint_m));
}

// Coverage plus the channel state of the segment the pixel is deepest in (capsule distance,
// as Rivers::channel_at inside the banks; outside them the nearest segment, depth 0). Slope variance: placeholder, unmeasured (water-rivers-0004 fits it):
// total 0.004 + 0.03 Fr^2, 60 % along the flow.
RiverSample river_at_fp(float3 pos_rel_camera, RiverFootprint fp_in)
{
    RiverSample o = (RiverSample)0;
    o.body_row = uint(river_frame.misc.x);
    float2 p = river_plane(pos_rel_camera);
    uint k;
    if (!river_cell(p, k))
        return o;
    RiverFootprint fp = river_footprint_clamp(fp_in);
    float sum = 0.0;
    float cap = 0.0;
    float best = 1e30; // nearest segment even outside the wetted edge, so the footprint fringe
                       // past the bank still has a surface height (depth 0 there)
    for (uint i = river_cell_start[k]; i < river_cell_start[k + 1]; i++)
    {
        RiverSegment s = river_segments[river_cell_items[i]];
        sum += river_segment_coverage_fp(s, p, fp);
        cap = max(cap, river_capsule_coverage_fp(s, p, fp));
        float2 ab = s.a.zw - s.a.xy;
        float len = max(length(ab), 1e-6);
        float2 t = ab / len;
        float2 r = p - s.a.xy;
        float along = dot(r, t);
        float ac = clamp(along, 0.0, len);
        float x = length(r - t * ac) / s.b.z;
        if (x < best)
        {
            best = x;
            float depth = s.b.w;
            float ld = 1.5 * depth * max(1.0 - x * x, 0.0);
            o.surface_h = lerp(s.b.x, s.b.y, ac / len);
            o.depth_m = ld;
            // lateral profile u ~ d^(2/3), normalised to hold the section discharge (lib.rs PROFILE_NORM)
            o.velocity = t * (s.c.x * pow(ld / max(depth, 1e-3), 2.0 / 3.0) / 1.117606);
            float fr = s.c.y;
            float sv = 0.004 + 0.03 * fr * fr;
            o.s_up = 0.6 * sv;
            o.s_cross = 0.4 * sv;
            o.azimuth = atan2(t.y, t.x);
            o.reach = asuint(s.c.z);
        }
    }
    o.coverage = max(min(sum, 1.0), cap);
    return o;
}

RiverSample river_at(float3 pos_rel_camera, float footprint_m)
{
    return river_at_fp(pos_rel_camera, river_footprint_iso(footprint_m));
}

// Footprint of a pixel at pos_rel_camera seen from the camera: minor = distance x pixel
// angle, major = minor / sin(elevation of the view ray above the local horizontal), along
// the ray's projection on the plane. `up` is the geodetic up at the camera.
RiverFootprint river_pixel_footprint(float3 pos_rel_camera, float px_angle, float3 up)
{
    float dist = length(pos_rel_camera);
    float sin_g = max(abs(dot(pos_rel_camera, up)) / max(dist, 1e-3), 0.025);
    float2 d = float2(dot(pos_rel_camera, river_frame.east.xyz), dot(pos_rel_camera, river_frame.north.xyz));
    RiverFootprint fp;
    fp.dir = length(d) > 1e-6 ? normalize(d) : float2(1.0, 0.0);
    fp.minor = dist * px_angle;
    fp.major = fp.minor / sin_g;
    return fp;
}
