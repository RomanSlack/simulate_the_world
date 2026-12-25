// stw-materials: procedural surface detail (materials-0002 spike, ADR 0018).
//
// One material function ("talus regolith v0") evaluated per pixel from procgen-core's
// planet-fixed 3D gradient noise (ADR 0009), band-limited by the pixel footprint
// (ADR 0010), with zero-mean octaves so the albedo mean is preserved (rule 4).
//
// Entry points:
//   detail_main  materials.detail: per pixel, analytic or from the page cache (mode)
//   bake_main    materials.bake:   bakes page-cache pages (PVT mode)
//   probe_main   tests: the material function at given points (CPU twin parity)
//
// No `continue` or `break` in loops (they hung the L40S after naga, journal 2026-12-10).

#include "procgen.slang"

static const uint MAX_OCT = 16;
static const uint MODE_ANALYTIC = 0u;
static const uint MODE_PVT = 1u;

struct MatFrame
{
    float4x4 inv_view_proj; // camera-relative clip -> position (m, ECEF axes)
    int4 cam;               // xyz: camera lattice point (units of 2^-8 m), w: octave count
    float4 cam_sub;         // xyz: camera sub-unit offset [0, 1), w: pixel angle (rad)
    float4 lod;             // xyz: LOD camera minus camera (m), w: 1 = read terrain_micro
    float4 relief;          // x, y: relief fade-out ratio (cell / footprint) start, end; z: base roughness; w: debug bits (1 no relief, 2 no albedo, 4 loop from the finest octave)
    uint4 dims;             // x, y: size; z: w of octave 0; w: mode
    // PVT (mode 1): plane of the cache region and the camera's place on it
    float4 east;            // xyz: plane east (ECEF), w: finest texel size t0 (m)
    float4 north;           // xyz: plane north (ECEF), w: levels
    float4 cam_plane;       // z: camera height above the region plane (m); xyw: unused
    int4 pvt;               // x: window (pages per side), y: page texels, z: atlas pages per row, w: feedback on
    int4 lvl_page[24];      // per level: xy camera texel index (integer), zw: window origin page (integer)
    float4 lvl_frac[24];    // per level: xy camera texel fraction, zw: unused
    // standing steppe (include/steppe.slang): the cube-face lattice linearised at the camera
    uint4 steppe_ij;        // xy: finest units (integer), z: face, w: 1 = on
    float4 steppe_ri;       // xyz: finest units of I per metre (ECEF), w: camera's fraction
    float4 steppe_rj;
    float4 steppe_ei;       // xyz: metres per unit of I (ECEF), w: metres per unit (mean edge)
    float4 steppe_ej;
    float4 steppe_up;       // xyz: up at the camera, w: distance where the steppe starts (m)
    float4 steppe_sun;      // xyz: direction to the sun, w: distance where it is complete
        float4 steppe_cover;    // xy: camera in land-cover texels, zw: 1 / size (0: no map)
    float4 steppe_sage;     // xy: distances over which sagebrush fades in (m), z: sum of 1 << lithology with a rock colour (0: no geology)
};

struct Oct
{
    float4 amp;  // x: albedo amplitude, y: warm amplitude, z: relief height per cell size, w: relief slope rms
    uint4 sa;    // albedo stream seed (xyz), w: octave w
    uint4 oa;    // albedo stream lattice offset (xyz)
    uint4 sr;    // relief stream seed (xyz), w: float bits of the slope variance of the octaves up to this one
    uint4 orl;   // relief stream lattice offset (xyz)
};

[[vk::binding(0, 0)]] ConstantBuffer<MatFrame> F;
[[vk::binding(1, 0)]] StructuredBuffer<Oct> octs;
[[vk::binding(2, 0)]] Texture2D<float> vis_depth;            // reversed Z, 0 = nothing drawn
[[vk::binding(3, 0)]] Texture2D<float4> micro_surface;       // terrain_micro.surface (stand-in when off)
[[vk::binding(4, 0)]] Texture2D<float4> micro_material;      // terrain_micro.material
[[vk::binding(5, 0)]] [[vk::image_format("rgba16f")]] WTexture2D<float4> out_albedo; // materials.albedo
[[vk::binding(6, 0)]] [[vk::image_format("rgba16f")]] WTexture2D<float4> out_normal; // materials.normal
// PVT
[[vk::binding(7, 0)]] StructuredBuffer<uint> page_table;     // per (level, wx, wy): slot + 1, 0 = not resident
[[vk::binding(8, 0)]] RWStructuredBuffer<uint> feedback;     // same indexing: 1 = wanted this frame
[[vk::binding(9, 0)]] Texture2D<float4> atlas;               // baked pages (Rgba16Float: lum, warm, slope x, slope y)
[[vk::binding(10, 0)]] [[vk::image_format("rgba16f")]] WTexture2D<float4> atlas_w;
[[vk::binding(11, 0)]] StructuredBuffer<int4> bake_jobs;     // 3 per page: (level, page x, page y, slot), page origin lattice units (xyz), origin sub-unit offset (asint)
// probes
[[vk::binding(12, 0)]] StructuredBuffer<float4> probe_in;    // xyz: offset from the camera lattice point (m), w: footprint (m)
[[vk::binding(13, 0)]] RWStructuredBuffer<float4> probe_out; // 2 per point: (ratio rgb, roughness), (slope xyz per m, sigma^2)
[[vk::binding(14, 0)]] Texture2D<float4> terrain_normal;   // terrain.normal: 0.5 + 0.5 x the normal terrain shaded with (ECEF), w 1
[[vk::binding(15, 0)]] Texture2D<float4> land_cover;       // ecology landcover.rs: shrubs, moisture, salt, steppe share
[[vk::binding(16, 0)]] SamplerState land_sampler;
[[vk::binding(17, 0)]] Texture2DArray<float> ground;          // heights around the camera (m), wrapped 512 x 512
[[vk::binding(18, 0)]] Texture2D<uint2> density;             // plants per cell / 256 on the 8.8 m nodes: shrubs, tussocks
[[vk::binding(19, 0)]] Texture2D<float4> ground_color;       // terrain's own shade
[[vk::binding(21, 0)]] Texture2D<float4> trees_surface; // trees_broadleaf.surface: a at least 1 where a near tree is drawn
[[vk::binding(22, 0)]] Texture2D<float4> grass_surface; // grass.surface: r the blades' share of the pixel
[[vk::binding(23, 0)]] Texture2D<float4> rock_cover;    // geology.rock: x the rock's share of the pixel, y the cell's, z lithology and class, w 0 no data
[[vk::binding(24, 0)]] Texture2D<float4> stand_surface; // trees_conifer.stand: a below -1 where crowns or their shade lie on the rock
[[vk::binding(20, 0)]] Texture2D<float4> surface_color;      // the same under the grass canopy

static const float3 WARM = float3(0.5, 0.15, -0.45);

float smooth01(float a, float b, float x)
{
    float t = saturate((x - a) / (b - a));
    return t * t * (3.0 - 2.0 * t);
}

OctaveSeed3 oseed(uint4 s, uint4 o)
{
    OctaveSeed3 r;
    r.s = s.xyz;
    r.off = o.xyz;
    return r;
}

struct MatSample
{
    float3 ratio;  // albedo ratio
    float3 slope;  // relief gradient (height per metre), ECEF axes
    float sigma2;  // resolved relief slope variance
    float rough;   // roughness: base plus the omitted octaves' slope variance
};

// The first octave wider than 2 footprints (2^w > 512 f, exact from the float's exponent).
uint first_octave(float f)
{
    return uint(clamp(int(asuint(f * 512.0) >> 23u) - 126 - int(F.dims.z), 0, F.cam.w));
}

// The material function at lattice point q with footprint f (m). Octaves whose cell is
// under 2 footprints are dropped (weight smoothstep(2, 4, cell / f)); relief only from
// octaves under relief.y footprints (the terrain mesh carries the coarser relief).
// `albedo_from` > 0: only octaves with cell >= albedo_from (m) contribute albedo (the
// hybrid split); `albedo_to` > 0: only octaves with cell < albedo_to.
MatSample mat_eval(LatticePoint3 q, float f, float albedo_from, float albedo_to, bool relief_on)
{
    MatSample m;
    float lum = 0.0;
    float warm = 0.0;
    float3 s = float3(0.0, 0.0, 0.0);
    float sig2 = 0.0;
    float omit2 = 0.0;
    uint n = uint(F.cam.w);
    uint dbg = uint(F.relief.w);
    // The finer octaves have weight 0 and only their slope variance counts.
    uint k0 = (dbg & 4u) != 0u ? 0u : first_octave(f);
    if (k0 > 0u)
        omit2 = asfloat(octs[k0 - 1u].sr.w);
    for (uint k = k0; k < n; k++)
    {
        float4 amp = octs[k].amp;
        uint w = F.dims.z + k;
        float cell = float(1u << w) * (1.0 / 256.0);
        float r = cell / f;
        float wt = smooth01(2.0, 4.0, r);
        float wr = (relief_on && (dbg & 1u) == 0u) ? wt * (1.0 - smooth01(F.relief.x, F.relief.y, r)) : 0.0;
        bool alb = (dbg & 2u) == 0u && wt > 0.0 && (albedo_from <= 0.0 || cell >= albedo_from) && (albedo_to <= 0.0 || cell < albedo_to);
        omit2 += (1.0 - wt) * (1.0 - wt) * amp.w * amp.w;
        if (alb)
        {
            float v = gnoise3(q, w, oseed(octs[k].sa, octs[k].oa)).x;
            lum += wt * amp.x * v;
            warm += wt * amp.y * v;
        }
        if (wr > 0.0)
        {
            float4 g = gnoise3(q, w, oseed(octs[k].sr, octs[k].orl));
            float hamp = amp.z * cell;   // height amplitude (m)
            s += (wr * hamp * 256.0) * g.yzw;   // d/d(unit) -> d/d(m)
            sig2 += wr * wr * amp.w * amp.w;
        }
    }
    m.ratio = float3(1.0, 1.0, 1.0) * (1.0 + lum) + WARM * warm;
    m.slope = s;
    m.sigma2 = sig2;
    m.rough = sqrt(F.relief.z * F.relief.z + omit2);
    return m;
}

float3 rel_pos(uint2 px, float d)
{
    float2 ndc = float2((float(px.x) + 0.5) / float(F.dims.x) * 2.0 - 1.0, 1.0 - (float(px.y) + 0.5) / float(F.dims.y) * 2.0);
    float4 wp = mul(F.inv_view_proj, float4(ndc, max(d, 1e-30), 1.0));
    return wp.xyz / wp.w;
}

// Neighbour position, or `p` itself where nothing is drawn.
float3 nb_pos(int2 q, float3 p)
{
    int2 c = clamp(q, int2(0, 0), int2(F.dims.xy) - 1);
    float d = vis_depth.Load(int3(c, 0));
    return d > 0.0 ? rel_pos(uint2(c), d) : p;
}

// Base normal from depth: per axis the one-sided difference with the smaller step
// (silhouettes do not bend it), facing the camera.
float3 depth_normal(int2 px, float3 p)
{
    float3 xr = nb_pos(px + int2(1, 0), p) - p;
    float3 xl = p - nb_pos(px - int2(1, 0), p);
    float3 yd = nb_pos(px + int2(0, 1), p) - p;
    float3 yu = p - nb_pos(px - int2(0, 1), p);
    float3 dx = (dot(xr, xr) < dot(xl, xl) && dot(xr, xr) > 0.0) || dot(xl, xl) == 0.0 ? xr : xl;
    float3 dy = (dot(yd, yd) < dot(yu, yu) && dot(yd, yd) > 0.0) || dot(yu, yu) == 0.0 ? yd : yu;
    float3 n = cross(dx, dy);
    float l = length(n);
    n = l > 0.0 ? n / l : -normalize(p);
    return dot(n, p) > 0.0 ? -n : n;
}

// Where rock fills the pixel the resolve takes its colour and normal from geology's rock material:
// of this pass only the roughness shows. Not under a stand on rock, whose crowns take the detail.
bool all_rock(int2 px)
{
    float4 rk = rock_cover.Load(int3(px, 0));
    uint code = uint(rk.z * 255.0 + 0.5);
    if (rk.x < 1.0 || rk.y <= 0.0 || rk.w <= 0.0 || ((uint(F.steppe_sage.z) >> (code & 15u)) & 1u) == 0u)
        return false;
    return (code & 128u) == 0u || stand_surface.Load(int3(px, 0)).a >= -1.0;
}

LatticePoint3 lattice_at(float3 p)
{
    float3 u = F.cam_sub.xyz + p * 256.0;
    float3 fl = floor(u);
    LatticePoint3 q;
    q.p = F.cam.xyz + int3(fl);
    q.sub = u - fl;
    return q;
}

#include "include/steppe.slang"

// ---------------------------------------------------------------- page cache (PVT)
// Pages are 2D: the material on the cache region's tangent plane (east, north), level L
// has texel t0 2^L; each level keeps a window of pages around the camera (toroidal).
// Texel content: (luminance sum, warm sum, relief slope east, north) of the octaves
// band-limited to the texel size (footprint = texel).

uint pt_index(int L, int2 page)
{
    int win = F.pvt.x;
    int2 wm = ((page % win) + win) % win;
    return uint(L * win * win + wm.y * win + wm.x);
}

bool in_window(int L, int2 page)
{
    int2 o = F.lvl_page[L].zw;
    int2 d = page - o;
    return all(d >= 0) && all(d < F.pvt.x);
}

// Texel coordinates (continuous) of plane offset `xy` (m, from the camera) at level L.
float2 texel_at(int L, float2 xy)
{
    float t = F.east.w * float(1u << uint(L));
    return float2(F.lvl_page[L].xy) + F.lvl_frac[L].xy + xy / t;
}

// Bilinear sample of level L at texel coordinate tc; false if the page is not resident.
bool sample_level(int L, float2 tc, out float4 v)
{
    v = float4(0.0, 0.0, 0.0, 0.0);
    int pt = F.pvt.y;
    float2 c = tc - 0.5;
    int2 i0 = int2(floor(c));
    float2 fr = c - float2(i0);
    int2 page = int2(floor(float2(i0) / float(pt)));
    // a 2 x 2 footprint never crosses a page: pages carry a 1-texel border on the high side
    if (!in_window(L, page))
        return false;
    uint e = page_table[pt_index(L, page)];
    if (e == 0u)
        return false;
    uint slot = e - 1u;
    int per = F.pvt.z;
    int2 origin = int2(int(slot) % per, int(slot) / per) * (pt + 1);
    int2 t = origin + (i0 - page * pt);
    float4 a = atlas.Load(int3(t, 0));
    float4 b = atlas.Load(int3(t + int2(1, 0), 0));
    float4 cc = atlas.Load(int3(t + int2(0, 1), 0));
    float4 d = atlas.Load(int3(t + int2(1, 1), 0));
    v = lerp(lerp(a, b, fr.x), lerp(cc, d, fr.x), fr.y);
    return true;
}

void request(int L, float2 tc)
{
    int2 page = int2(floor((tc - 0.5) / float(F.pvt.y)));
    if (in_window(L, page))
        feedback[pt_index(L, page)] = 1u;
}

// ---------------------------------------------------------------- materials.detail

[shader("compute")]
[numthreads(8, 8, 1)]
void detail_main(uint3 id : SV_DispatchThreadID)
{
    uint2 px = id.xy;
    if (px.x >= F.dims.x || px.y >= F.dims.y)
        return;
    float d = vis_depth.Load(int3(int2(px), 0));
    // The resolve shows a near tree, or a blade that fills the pixel, without reading this pass.
    float blade = grass_surface.Load(int3(int2(px), 0)).r;
    // So does a mapped conifer (ADR 0090), at the end of the resolve.
    bool conifer = F.steppe_sage.z > 0.0 && blade <= 0.0 && stand_surface.Load(int3(int2(px), 0)).a < -3.5;
    if (d <= 0.0 || conifer || blade >= 1.0 || (blade < 0.5 && trees_surface.Load(int3(int2(px), 0)).a >= 1.0))
    {
        out_albedo.Store(px, float4(1.0, 1.0, 1.0, 1.0));
        out_normal.Store(px, float4(0.0, 0.0, 0.0, 0.0));
        return;
    }
    float3 p = rel_pos(px, d);
    float3 v = normalize(p);
    float3 n = depth_normal(int2(px), p);
    // terrain-0025: the detail sits on the normal terrain shaded with (the resolve divides
    // by the shade at it); the depth normal shows terrain's level-32 faces at 2 cm
    float4 tn = terrain_normal.Load(int3(int2(px), 0));
    if (tn.w > 0.5)
    {
        float3 ns = normalize(tn.xyz * 2.0 - 1.0);
        n = dot(ns, n) < 0.0 ? -ns : ns;
    }
    if (F.lod.w > 0.5)
    {
        float4 mm = micro_material.Load(int3(int2(px), 0));
        if (mm.w >= 0.0)
        {
            float4 ms = micro_surface.Load(int3(int2(px), 0));
            n = normalize(ms.xyz);
            p += v * ms.w;
        }
    }
    float3 pl = p - F.lod.xyz;
    float cosi = abs(dot(n, normalize(pl)));
    float f = length(pl) * F.cam_sub.w / max(cosi, 0.25);

    MatSample m;
    if (F.steppe_sage.z > 0.0 && F.lod.w < 0.5 && all_rock(int2(px)))
    {
        // mat_eval's roughness: at most one octave (cells of 2 to 4 footprints) is partly gone
        uint k = first_octave(f);
        float omit2 = k > 0u ? asfloat(octs[k - 1u].sr.w) : 0.0;
        if (k < uint(F.cam.w))
        {
            float gone = (1.0 - smooth01(2.0, 4.0, float(1u << (F.dims.z + k)) * (1.0 / 256.0) / f)) * octs[k].amp.w;
            omit2 += gone * gone;
        }
        out_albedo.Store(px, float4(1.0, 1.0, 1.0, sqrt(F.relief.z * F.relief.z + omit2)));
        out_normal.Store(px, float4(n, 1.0));
        return;
    }
    if (F.dims.w == MODE_PVT)
    {
        // Albedo from the cache (2D, trilinear between the two levels around the footprint);
        // relief stays analytic (it is band-limited to 2 to 32 footprints anyway).
        float2 xy = float2(dot(p, F.east.xyz), dot(p, F.north.xyz));
        float lf = log2(max(f / F.east.w, 1.0));
        int L0 = int(floor(lf));
        float t = lf - float(L0);
        int nl = int(F.north.w);
        float4 acc = float4(0.0, 0.0, 0.0, 0.0);
        // finest resident level at or above L0 (fallback to coarser on a miss)
        float4 a0 = float4(0.0, 0.0, 0.0, 0.0);
        float4 a1 = float4(0.0, 0.0, 0.0, 0.0);
        bool h0 = false;
        bool h1 = false;
        int La = -1;
        for (int L = min(L0, nl - 1); L < nl; L++)
        {
            if (!h1)
            {
                float4 s;
                bool ok = sample_level(L, texel_at(L, xy), s);
                if (ok && !h0)
                {
                    a0 = s;
                    h0 = true;
                    La = L;
                }
                else if (ok && h0)
                {
                    a1 = s;
                    h1 = true;
                }
            }
        }
        // feedback from one pixel in 16 (fixed pattern: pages span hundreds of pixels)
        if (F.pvt.w != 0 && L0 < nl && L0 >= 0 && (px.x & 3u) == 0u && (px.y & 3u) == 0u)
        {
            request(L0, texel_at(L0, xy));
            if (L0 + 1 < nl)
                request(L0 + 1, texel_at(L0 + 1, xy));
        }
        // trilinear only when the two found levels are L0 and L0 + 1
        if (h0 && La == L0 && h1)
            acc = lerp(a0, a1, t);
        else if (h0)
            acc = a0;
        LatticePoint3 q = lattice_at(p);
        m.ratio = float3(1.0, 1.0, 1.0) * (1.0 + acc.x) + WARM * acc.y;
        MatSample rr = mat_eval(q, f, 1e30, 0.0, true); // relief only (albedo_from huge)
        m.slope = rr.slope;
        m.sigma2 = rr.sigma2;
        m.rough = rr.rough;
    }
    else
    {
        LatticePoint3 q = lattice_at(p);
        m = mat_eval(q, f, 0.0, 0.0, true);
    }
    float3 st = m.slope - n * dot(m.slope, n);
    float3 nn = normalize(n - st);
    // Lambert darkening of resolved relief (about sigma^2 / 2) compensated in the albedo,
    // so the footprint mean stays the base (README rule 3).
    float comp = 1.0 / (1.0 - 0.5 * min(m.sigma2, 0.8));
    float3 ratio = clamp(m.ratio * comp, 0.25, 2.0);
    // Gentle ground carries standing plants; `w` over 1 tells the resolve by how much.
    float stand = 0.0;
    float start = F.steppe_ij.w == 0u ? 0.0 : smooth01(F.steppe_up.w, F.steppe_sun.w, length(p));
    if (start > 0.0)
    {
        // Up to about 28 degrees where the grid knows the ground; beyond it the slopes' own
        // cover starts at 8 degrees. The slope is the smooth ground's: a pixel's own relief
        // switched the plants off row by row.
        float2 du = lattice_uv(p);
        float near = ground_known(du);
        float tilt = 1.0 - dot(near > 0.0 ? ground_normal(p, 4.0) : n, F.steppe_up.xyz);
        stand = start * cover_at(du, 0.0).w * lerp(1.0 - smooth01(0.010, 0.030, tilt), 1.0 - smooth01(0.080, 0.120, tilt), near);
        if (stand > 0.0 || near > 0.0)
        {
            SteppeOut st = steppe(int2(px), p, n, length(pl) * F.cam_sub.w);
            stand = max(stand, start * st.solid); // a plant in front of other ground is whole
            // the painted detail stays on the open soil only
            float3 bare = lerp(float3(1.0, 1.0, 1.0), ratio, 0.6 * (1.0 - st.plant));
            // The resolve multiplies the surface's colour, where the grass canopy covers the ground:
            // divide the canopy out, so its smeared shade does not show through the plants.
            float3 under = (ground_color.Load(int3(px, 0)).rgb + 0.002) / (surface_color.Load(int3(px, 0)).rgb + 0.002);
            ratio = lerp(ratio, clamp(st.ratio * bare, 0.12, 2.0) * clamp(under, 0.25, 4.0), stand);
            nn = normalize(lerp(nn, st.n, stand));
            m.rough = lerp(m.rough, 1.0, stand);
        }
    }
    out_albedo.Store(px, float4(ratio, m.rough));
    out_normal.Store(px, float4(nn, 1.0 + stand));
}

// ---------------------------------------------------------------- materials.bake
// One workgroup of 8 x 8 threads per 8 x 8 texel tile; bake_jobs[j] = (level, page x,
// page y, slot); the page's (pt + 1)^2 texels (1-texel border on the high side) are
// covered by ceil((pt + 1) / 8)^2 tiles: dispatch (tiles, jobs).

[shader("compute")]
[numthreads(8, 8, 1)]
void bake_main(uint3 gid : SV_GroupID, uint3 lid : SV_GroupThreadID)
{
    int4 job = bake_jobs[3u * gid.y];
    int4 org = bake_jobs[3u * gid.y + 1u];
    float3 osub = asfloat(bake_jobs[3u * gid.y + 2u].xyz);
    int pt = F.pvt.y;
    int tiles = (pt + 1 + 7) / 8;
    int2 tx = int2(int(gid.x) % tiles, int(gid.x) / tiles) * 8 + int2(lid.xy);
    if (tx.x > pt || tx.y > pt)
        return;
    int L = job.x;
    float t = F.east.w * float(1u << uint(L));
    // texel centre from the page's own origin (f64 on the CPU, a pure function of the page
    // address), so the content never depends on where the camera was when it was baked
    float2 xy = (float2(tx) + 0.5) * t;
    float3 u = osub + (F.east.xyz * xy.x + F.north.xyz * xy.y) * 256.0;
    float3 fl = floor(u);
    LatticePoint3 q;
    q.p = org.xyz + int3(fl);
    q.sub = u - fl;
    MatSample m = mat_eval(q, t, 0.0, 0.0, false);
    // ratio = (1 + lum) + WARM * warm: recover (lum, warm) from r and g
    float warm = (m.ratio.x - m.ratio.y) / (WARM.x - WARM.y);
    float lum1 = m.ratio.y - 1.0 - WARM.y * warm;
    int per = F.pvt.z;
    int slot = job.w;
    int2 origin = int2(slot % per, slot / per) * (pt + 1);
    atlas_w.Store(uint2(origin + tx), float4(lum1, warm, 0.0, 0.0));
}

// ---------------------------------------------------------------- probes (tests)

[shader("compute")]
[numthreads(64, 1, 1)]
void probe_main(uint3 id : SV_DispatchThreadID)
{
    uint i = id.x;
    uint count;
    uint stride;
    probe_in.GetDimensions(count, stride);
    if (i >= count)
        return;
    float4 a = probe_in[i];
    LatticePoint3 q = lattice_at(a.xyz);
    MatSample m = mat_eval(q, a.w, 0.0, 0.0, true);
    probe_out[2u * i] = float4(m.ratio, m.rough);
    probe_out[2u * i + 1u] = float4(m.slope, m.sigma2);
}
