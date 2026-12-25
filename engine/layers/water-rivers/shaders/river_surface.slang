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
    float4 d; // chainage at a.xy (m, continuous along the chain) bed code (uint bits) chain (uint bits) 0
};

// Slope variance per axis of the short waves and boils (see river_at; UNVERIFIED).
static const float RIVER_SHORT_WAVE_MSS = 0.001;
static const float RIVER_CYCLE_WRAP = 4096.0; // bake_segments.py CYCLE_WRAP
static const float RIVER_STEP_H = 0.5;        // bake_segments.py STEP_H_M (UNVERIFIED)

// bake_segments.py wave_length: l0 = 2 pi D F^2 / (1 + F^2 / 3) (Muraro et al. 2021), >= 0.05 m.
float river_wave_length(RiverSegment s)
{
    float f2 = s.c.y * s.c.y;
    return max(6.28318530718 * s.b.w * f2 / (1.0 + f2 / 3.0), 0.05);
}

// bake_segments.py step_spacing: step-pool and cascade (codes 1, 2) L = H / (1.6 S) within 1 to
// 2 widths; other beds riffles every 6 widths.
float river_step_spacing(RiverSegment s)
{
    float w = max(2.0 * s.b.z, 0.5);
    uint bed = asuint(s.d.y) & 7u;
    if (bed == 1u || bed == 2u)
        return clamp(RIVER_STEP_H / (1.6 * max(s.c.w, 1e-4)), w, 2.0 * w);
    return 6.0 * w;
}

struct RiverSample
{
    float coverage;   // water fraction of the footprint (0..1)
    float surface_h;  // water surface, ellipsoidal m (valid when coverage > 0)
    float depth_m;    // local depth (parabolic section, mean = reach depth)
    float2 velocity;  // surface velocity (plane east, north; m/s)
    float s_up;       // slope variance along the flow
    float s_cross;    // slope variance across the flow
    float slope;      // water surface slope of the segment (m/m)
    float u_mean;     // section mean velocity of the segment (m/s)
    float d_mean;     // section mean depth of the segment (m)
    float inset;      // distance inward from edge of nearest capsule (m)
    float grade;      // local drop / horizontal length
    float transit_s;  // travel time from the start of the chain, modulo 2048 s
    float chain_s;    // chainage (m along the chain, downstream positive; blended across joints)
    float wave_cyc;   // stationary-wave phase (cycles, mod 4096; blended across joints)
    float step_cyc;   // step / riffle coordinate (cycles of the step spacing, mod 4096; blended)
    float across_m;   // signed distance from the centreline (m, left of the flow positive)
    uint bed;         // bed code of the reach (rivers.json bed_codes; 0 unknown)
    float half_width; // of the nearest segment (m)
    float wave_len;   // stationary wavelength of the nearest segment (m)
    float step_len;   // step / riffle spacing of the nearest segment (m)
    float azimuth;    // flow direction (rad from east, counter-clockwise)
    uint body_row;    // row in the shared body table (WaterBody.kind 5)
    uint reach;
    uint segment;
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
    for (uint i = river_cell_start[k] + 16u; i < river_cell_start[k + 1]; i++)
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

// The drawn shoreline is ragged and lies inside the surveyed width (rivers.slang): up to this
// margin (m), and by river_bank_mean on average. Where the footprint can no longer show it
// (river_bank_far to 1) the coverage takes that mean, so a river keeps its width (rule 4).
float river_bank_margin(float half_width) { return min(0.53, 0.27 * half_width); }
float river_bank_mean(float half_width) { return 0.46 * river_bank_margin(half_width); }
float river_bank_far(float half_width, float major) { return smoothstep(0.3, 1.0, major / river_bank_margin(half_width)); }

// Coverage plus the channel state of the segment the pixel is deepest in (capsule distance,
// as Rivers::channel_at inside the banks; outside them the nearest segment, depth 0).
// Slope variance (water-rivers-0010, docs/research/creek-surface-optics.md): stationary waves
// at l0 = 2 pi D F^2 / (1 + F^2 / 3) (Muraro et al. 2021) with rms elevation sigma, so rms
// slope along the flow = (sigma / D)(1 + F^2 / 3) / F^2. sigma / D = 0.025 F is a line through
// the flume ranges (0.004 to 0.01 near F 0.3 to 0.5, Horoshenkov et al. 2013; up to 0.02 at
// F 0.68, Dolcetti et al. 2016): UNVERIFIED for cobble beds. F clamped to the flume range
// 0.3 to 1. Across the flow 0.75 of that (0.5 to 1, estimate), plus 0.001 per axis for
// short waves and boils the flume probes do not resolve (UNVERIFIED).
RiverSample river_at_fp(float3 pos_rel_camera, RiverFootprint fp_in, bool optical = false)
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
    // second nearest segment of any chain: the chainage is blended with it near joints, so it
    // stays continuous on the inner side of bends, where the nearest segment switches
    float best2 = 1e30;
    float grade2 = 0.0;
    float4 c2 = 0.0; // (chainage, wave cycles, step cycles) of the second nearest segment
    uint start = river_cell_start[k];
    uint end = river_cell_start[k + 1];
    if (start == end)
        return o;
    uint first = start + 16u;
    bool near = fp.major <= 0.5 && end - first <= 32u;
    uint2 tile = uint2(frac((p - river_frame.grid.xy) / river_frame.east.w) * 8.0);
    uint mask = near ? (river_cell_items[start + tile.x] & river_cell_items[start + 8u + tile.y]) : 0xffffffffu;
    for (uint j = first; j < end && mask != 0u; j++)
    {
        uint i = near ? first + uint(firstbitlow(mask)) : j;
        if (near)
            mask &= mask - 1u;
        RiverSegment s = river_segments[river_cell_items[i]];
        RiverSegment wet = s;
        if (optical)
            wet.b.z -= river_bank_mean(s.b.z) * river_bank_far(s.b.z, fp.major);
        sum += river_segment_coverage_fp(wet, p, fp);
        cap = max(cap, river_capsule_coverage_fp(wet, p, fp));
        float2 ab = s.a.zw - s.a.xy;
        float len = max(length(ab), 1e-6);
        float2 t = ab / len;
        float2 r = p - s.a.xy;
        float along = dot(r, t);
        float ac = clamp(along, 0.0, len);
        float x = length(r - t * ac) / s.b.z;
        // A narrow tributary can be traced inside the larger receiving
        // channel for many metres. Let the channel containing the widest
        // neighbourhood of the hit own the optical surface there. Keep
        // the hydraulic query and the union coverage unchanged.
        float inset = (1.0 - x) * s.b.z;
        float rank = optical ? -inset : x;
        float transit = float(asuint(s.d.y) >> 3) / 4096.0 + ac / max(0.05, s.c.x);
        float4 c_here = float4(s.d.x + ac, s.d.z + ac / river_wave_length(s), s.d.w + ac / river_step_spacing(s), transit);
        if (rank >= best && rank < best2)
        {
            best2 = rank;
            c2 = c_here;
            grade2 = (s.b.x - s.b.y) / len;
        }
        if (rank < best)
        {
            best2 = best;
            grade2 = o.grade;
            c2 = float4(o.chain_s, o.wave_cyc, o.step_cyc, o.transit_s);
            best = rank;
            o.inset = inset;
            o.chain_s = c_here.x;
            o.wave_cyc = c_here.y;
            o.step_cyc = c_here.z;
            o.transit_s = transit;
            o.grade = (s.b.x - s.b.y) / len;
            o.across_m = -r.x * t.y + r.y * t.x;
            o.bed = asuint(s.d.y) & 7u;
            o.half_width = s.b.z;
            o.wave_len = river_wave_length(s);
            o.step_len = river_step_spacing(s);
            float depth = s.b.w;
            float ld = 1.5 * depth * max(1.0 - x * x, 0.0);
            o.surface_h = lerp(s.b.x, s.b.y, ac / len);
            o.depth_m = ld;
            // lateral profile u ~ d^(2/3), normalised to hold the section discharge (lib.rs PROFILE_NORM)
            o.velocity = t * (s.c.x * pow(ld / max(depth, 1e-3), 2.0 / 3.0) / 1.117606);
            float fr = clamp(s.c.y, 0.3, 1.0);
            float rms = 0.025 * (1.0 + fr * fr / 3.0) / fr;
            o.s_up = rms * rms + RIVER_SHORT_WAVE_MSS;
            o.s_cross = 0.75 * rms * rms + RIVER_SHORT_WAVE_MSS;
            o.slope = s.c.w;
            o.u_mean = s.c.x;
            o.d_mean = depth;
            o.azimuth = atan2(t.y, t.x);
            o.reach = asuint(s.c.z);
            o.segment = river_cell_items[i];
        }
    }
    // symmetric blend: weight 0.5 on the bisector of the two segments, 0 once the second is
    // 0.15 half widths farther; only neighbours along one line (chainages within 2 half widths;
    // confluences keep their seam). Cycles blend through their wrapped difference.
    float tol = optical ? 0.15 * max(o.half_width, 0.1) : 0.15;
    float wb = 0.5 * saturate(1.0 - (best2 - best) / tol);
    if (best2 < 1e29 && abs(c2.x - o.chain_s) < 2.0 * o.half_width && wb > 0.0)
    {
        float2 dc = c2.yz - float2(o.wave_cyc, o.step_cyc);
        dc -= RIVER_CYCLE_WRAP * round(dc / RIVER_CYCLE_WRAP);
        o.grade = lerp(o.grade, grade2, wb);
        float dt = c2.w - o.transit_s;
        o.transit_s += wb * (dt - 2048.0 * round(dt / 2048.0));
        o.chain_s = lerp(o.chain_s, c2.x, wb);
        o.wave_cyc += wb * dc.x;
        o.step_cyc += wb * dc.y;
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
