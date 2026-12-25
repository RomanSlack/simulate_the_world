// stw-micro-plant (micro-plant-0002): the upper surface of a bluebunch wheatgrass leaf from
// arm's length to its epidermal cells, ray-marched as a height field over a bent ribbon.
//
// Units are micrometres in the tangent frame of the blade point nearest the camera: x along
// the blade, y across, z along the outward normal. Along the blade a position is whole
// micrometres (integer, from the root) plus a small float, so every lattice index is exact.
// Anatomy and sizes: README "What reality looks like". Loops never break or continue (they
// hung the L40S after naga).

#include "procgen.slang"

struct Frame
{
    float4x4 view_proj;
    float4x4 inv_view_proj;
    float4 axes[3]; // along, across, normal (ECEF); w: camera there (um)
    int4 s0;        // whole um along the blade at the origin, seed
    float4 shape;   // fraction of a um, curvature (1/um), length, half width (um)
    float4 sun;
    float4 up;
    float4 sun_w;
    float4 sky_w;
};
[[vk::binding(0, 0)]] ConstantBuffer<Frame> F;

static const float PI = 3.14159265;
static const float VEIN = 320.0;      // vein spacing
static const float ROW = 20.0;        // epidermal cell row width: 16 rows per vein
static const int CELL_L = 128;        // mean long-cell length
static const float THICK = 170.0;     // leaf thickness
static const float SHELL = 420.0;     // hairs and ribs stay inside this height

struct FsIn { float4 pos : SV_Position; };

[shader("vertex")]
FsIn fs_vs(uint vid : SV_VulkanVertexID)
{
    float2 p = float2(float((vid << 1) & 2u), float(vid & 2u));
    FsIn o;
    o.pos = float4(p * 2.0 - 1.0, 0.0, 1.0);
    return o;
}

float h01(uint s) { return float(s >> 8u) * (1.0 / 16777216.0); }
uint4 cellhash(int a, int b, uint salt) { return pcg4d(uint4(uint(a), uint(b), salt, uint(F.s0.y))); }

// Blade coordinates of a frame point: (along relative to the origin, across, height over the
// middle surface). Written so nothing large cancels at small distances.
float3 to_blade(float3 p)
{
    float k = F.shape.y;
    float a = 1.0 + p.z * k, b = p.x * k;
    float h = (p.z * (p.z * k + 2.0) + p.x * p.x * k) / (sqrt(a * a + b * b) + 1.0);
    float th = abs(b) < 0.02 * a ? b / a * (1.0 - b * b / (3.0 * a * a)) : atan2(b, a);
    return float3(th / k, p.y, h);
}

// Lattice cell and offset from its start, of spacing L um along the blade.
int along(float ds, int L, out float r)
{
    int m = F.s0.x % L;
    float x = float(m) + F.shape.x + ds;
    float c = floor(x / float(L));
    r = x - c * float(L);
    return F.s0.x / L + int(c);
}
float s_total(float ds) { return float(F.s0.x) + ds; }

float half_width(float ds)
{
    float q = saturate(s_total(ds) / F.shape.z);
    return F.shape.w * (0.62 + 0.38 * smoothstep(0.0, 0.35, q)) * (1.0 - q * q * q * q);
}

float vnoise(float2 x, uint salt)
{
    float2 i = floor(x);
    float2 f = x - i;
    f = f * f * (3.0 - 2.0 * f);
    int2 c = int2(i);
    float a = h01(cellhash(c.x, c.y, salt).x), b = h01(cellhash(c.x + 1, c.y, salt).x);
    float d = h01(cellhash(c.x, c.y + 1, salt).x), e = h01(cellhash(c.x + 1, c.y + 1, salt).x);
    return lerp(lerp(a, b, f.x), lerp(d, e, f.x), f.y);
}
// Planet-fixed noise of wavelength L um.
float snoise(float ds, float y, int L, uint salt)
{
    float r;
    int k = along(ds, L, r);
    float2 f = float2(r, y) / float(L);
    float yi = floor(f.y);
    float2 t = float2(f.x, f.y - yi);
    t = t * t * (3.0 - 2.0 * t);
    int j = int(yi);
    float a = h01(cellhash(k, j, salt).x), b = h01(cellhash(k + 1, j, salt).x);
    float d = h01(cellhash(k, j + 1, salt).x), e = h01(cellhash(k + 1, j + 1, salt).x);
    return lerp(lerp(a, b, t.x), lerp(d, e, t.x), t.y);
}

// Large relief: a shallow V, the midrib keel, ribs over the veins, the rolled edge.
float relief(float ds, float y)
{
    float hw = half_width(ds);
    float edge = saturate(1.0 - abs(y) / hw);
    float rib = 0.5 + 0.5 * cos(2.0 * PI * y / VEIN);
    float mid = exp(-y * y / (150.0 * 150.0));
    float wave = 26.0 * (snoise(ds, y, 2048, 11u) - 0.5) + 9.0 * (snoise(ds, y, 512, 12u) - 0.5);
    return 0.20 * (sqrt(y * y + 40000.0) - 200.0) + 46.0 * rib * rib * (0.35 + 0.65 * min(edge * 6.0, 1.0)) - 70.0 * mid
         + wave - 60.0 * (1.0 - smoothstep(0.0, 0.05, edge));
}

// One look at the epidermis.
struct Epi
{
    float h;     // relief over `relief` (um)
    float wall;  // 1 on an anticlinal wall
    float pore;  // 1 in a stomatal pore
    float guard; // 1 on a guard cell
    float silica;
    float costal; // 1 over a vein
    uint id;     // cell hash
};

// Wall between rows b - 1 and b: sinuous, as in most Festuca and Triticeae long cells.
float wall_y(int b, float ds)
{
    uint4 h = cellhash(b, 0, 21u);
    int L = 10 + int(h.x & 3u);
    float r;
    along(ds, L, r);
    r += 16.0 * h01(h.z); // each wall has its own phase and swing
    float swing = 0.7 + 1.0 * h01(h.w);
    float r2;
    along(ds, 64 + int(h.y & 31u), r2);
    // the folds are uneven: their phase and depth wander along the wall
    float r3;
    int k3 = along(ds, 48, r3);
    float t3 = r3 / 48.0;
    t3 = t3 * t3 * (3.0 - 2.0 * t3);
    uint4 a3 = cellhash(k3, b, 26u), b3 = cellhash(k3 + 1, b, 26u);
    float wander = 8.0 * lerp(h01(a3.x), h01(b3.x), t3);
    float deep = 0.10 + 1.35 * lerp(h01(a3.y), h01(b3.y), t3);
    int q = b - int(floor(float(b) / 16.0)) * 16;
    if (q < 2 || q > 14) deep *= 0.4; // nearly straight over a vein
    float slow = 1.5 * (lerp(h01(a3.z), h01(b3.z), t3) - 0.5);
    float lobe = sin(2.0 * PI * r / float(L) + wander); // flattened below: round lobes, not teeth
    // rows are unequally wide
    float shift = 0.30 * ROW * (h01(h.y * 2654435769u) - 0.5);
    return float(b) * ROW + shift + swing * deep * lobe / sqrt(0.45 + 0.55 * lobe * lobe) + slow
         + 0.9 * sin(2.0 * PI * r2 / float(64 + int(h.y & 31u)));
}

// End wall k of row r: position relative to lattice point k.
float end_jitter(int k, int r) { return (h01(cellhash(k, r, 22u).x) - 0.5) * 0.5 * float(CELL_L); }

Epi epidermis(float ds, float y)
{
    Epi e;
    e.pore = 0.0; e.guard = 0.0; e.silica = 0.0;
    // the lattice of rows, corrected for the wavy wall
    int r = int(floor(y / ROW));
    float w0 = wall_y(r, ds), w1 = wall_y(r + 1, ds);
    if (y < w0) { r -= 1; w1 = w0; w0 = wall_y(r, ds); }
    else if (y > w1) { r += 1; w0 = w1; w1 = wall_y(r + 1, ds); }
    int q = r - int(floor(float(r) / 16.0)) * 16; // 0 and 15 lie on the vein's crest
    bool costal = q < 2 || q > 13;
    bool bulliform = q > 5 && q < 10;
    e.costal = costal ? 1.0 : 0.0;
    float at;
    int k = along(ds, CELL_L, at);
    float j0 = end_jitter(k, r);
    float lo, hi;
    int kc;
    if (at < j0) { kc = k - 1; lo = at - (end_jitter(k - 1, r) - float(CELL_L)); hi = j0 - at; }
    else
    {
        float j1 = end_jitter(k + 1, r) + float(CELL_L);
        if (at > j1) { kc = k + 1; lo = at - j1; hi = end_jitter(k + 2, r) + 2.0 * float(CELL_L) - at; }
        else { kc = k; lo = at - j0; hi = j1 - at; }
    }
    e.id = cellhash(kc, r, 23u).x;
    // short cells between long cells: a silica body and a cork cell
    uint hs = cellhash(kc, r, 24u).x;
    float d_end = min(lo, hi);
    float share = costal ? 0.85 : bulliform ? 0.0 : 0.22;
    bool short_cell = h01(hs) < share && lo < 15.0;
    if (short_cell)
    {
        d_end = min(lo, 15.0 - lo);
        if (lo < 8.5) { d_end = min(lo, 8.5 - lo); e.silica = 1.0; }
        else d_end = min(lo - 8.5, 15.0 - lo);
        e.id = hs * 747796405u;
    }
    else if (h01(hs) < share) d_end = min(lo - 15.0, hi);
    float d_side = min(y - w0, w1 - y);
    float d = min(d_side, d_end);
    // outer wall: a flat dome that dips to the groove over the wall
    float round = bulliform ? 9.0 : 6.5;
    float x = saturate(d / round);
    float dome = 1.0 - (1.0 - x) * (1.0 - x);
    e.h = (bulliform ? 6.0 : costal ? 2.6 : 3.8) * dome + 1.2 * (h01(e.id) - 0.5) * x;
    e.h += e.silica * 1.4 * x;
    e.wall = 1.0 - smoothstep(0.55, 1.5, d);
    // stomata: one row on each flank of a vein, in the end gaps of that row
    float yv = y - floor(y / VEIN) * VEIN;
    float c = yv < 0.5 * VEIN ? 4.5 * ROW : 11.5 * ROW;
    int row = int(floor(y / VEIN)) * 16 + (yv < 0.5 * VEIN ? 4 : 11);
    float b = yv - c;
    if (abs(b) < 17.0)
    {
        int ks = along(ds + 0.5 * float(CELL_L), CELL_L, at);
        float a = at - 0.5 * float(CELL_L) - end_jitter(ks, row);
        uint4 hh = cellhash(ks, row, 25u);
        float half_l = 18.5 + 6.5 * h01(hh.y);
        float tilt = 0.16 * (h01(hh.y * 747796405u) - 0.5); // up to 4.6 degrees
        float a0 = a;
        a += b * tilt;
        b -= a0 * tilt;
        if (h01(hh.x) < 0.86 && abs(a) < half_l + 3.0)
        {
            float na = a / half_l;
            float out_b = 14.5 * sqrt(max(1.0 - na * na * na * na, 0.0)) * (1.0 - 0.22 * na * na);
            float ds_ = min(out_b - abs(b), half_l - abs(a)); // inside distance of the complex
            if (ds_ > 0.0)
            {
                // two dumbbell guard cells: bulbs at the ends, a narrow waist by the pore
                float waist = 3.6 + 3.4 * smoothstep(0.42, 0.72, abs(na)) * (1.0 - smoothstep(0.86, 1.0, abs(na)));
                float slit = (0.35 + 1.25 * h01(hh.z)) * sqrt(saturate(1.0 - (a * a) / (100.0)));
                float bb = abs(b);
                float inner = slit + 0.25;
                float dg = min(bb - inner, inner + waist - bb);
                float dsub = min(bb - inner - waist, ds_);
                float h0 = e.h;
                e.id = hh.w + (b > 0.0 ? 77u : 0u);
                e.silica = 0.0;
                if (bb < slit && abs(a) < 10.0)
                {
                    e.pore = 1.0;
                    float into = saturate((slit - bb) / max(slit, 0.5));
                    e.h = -1.2 - 2.6 * into * into;
                    e.wall = 0.0;
                }
                else if (dg > 0.0 || bb < inner)
                {
                    float xg = saturate(dg / 1.8);
                    e.h = -1.2 + 3.4 * (1.0 - (1.0 - xg) * (1.0 - xg));
                    e.guard = 1.0;
                    e.wall = 1.0 - smoothstep(0.35, 1.0, dg);
                }
                else
                {
                    float xs = saturate(dsub / 5.0);
                    e.h = -0.8 + 4.2 * (1.0 - (1.0 - xs) * (1.0 - xs));
                    e.wall = 1.0 - smoothstep(0.5, 1.4, dsub);
                }
                // the complex sits in the epidermis without a step
                e.h = lerp(h0, e.h, smoothstep(0.0, 4.0, ds_));
            }
        }
    }
    return e;
}

// Cell detail fades to its mean as cells drop under two pixels (ADR 0010).
// Rounded cells of size L um (nearest seed distance over L, and its hash).
float2 cells(float ds, float y, int L, uint salt)
{
    float r;
    int k = along(ds, L, r);
    float2 f = float2(r, y) / float(L);
    float yi = floor(f.y);
    f.y -= yi;
    float2 best = float2(9.0, 0.0);
    [unroll] for (int a = -1; a <= 1; a++)
        [unroll] for (int b = -1; b <= 1; b++)
        {
            uint4 h = cellhash(k + a, int(yi) + b, salt);
            float2 s = float2(float(a) + 0.15 + 0.7 * h01(h.x), float(b) + 0.15 + 0.7 * h01(h.y));
            float d = length(s - f);
            if (d < best.x) best = float2(d, h01(h.z));
        }
    return best;
}

float cell_keep(float foot) { return 1.0 - smoothstep(3.0, 9.0, foot); }
float wax_keep(float foot) { return 1.0 - smoothstep(0.20, 0.7, foot); }

float surface_h(float ds, float y, float foot)
{
    float h = relief(ds, y);
    float k = cell_keep(foot);
    if (k > 0.0)
        h += k * epidermis(ds, y).h;
    float w = wax_keep(foot);
    if (w > 0.0) // cuticle folds and wax grains, about 1 to 3 um across
        h += w * (0.16 * snoise(ds, y, 3, 31u) + 0.07 * snoise(ds, y, 1, 32u));
    return h;
}

// Hairs along the ribs, none on the midrib: tapering, bent toward the tip. Returns distance; id for shading.
float hairs(float3 q, float foot)
{
    float d = 1e9;
    [unroll] for (int i = -1; i <= 0; i++)
    {
        float at;
        int k = along(q.x + float(i) * 512.0, 512, at);
        float yv = floor(q.y / VEIN + 0.5);
        uint4 h = cellhash(k, int(yv), 41u);
        // hairs thinner than a pixel leave one by one instead of sparkling
        if (yv != 0.0 && h01(h.x) < 0.52 * (1.0 - smoothstep(6.0, 24.0, foot)))
        {
            float3 c = float3(at - float(i) * 512.0 - 40.0 - 400.0 * h01(h.y), q.y - yv * VEIN - 60.0 * (h01(h.z) - 0.5), q.z - 0.20 * (sqrt(yv * yv * VEIN * VEIN + 40000.0) - 200.0) - 34.0); // rooted in the rib's crest (relief)
            // c.x here is measured from the hair's root lattice cell
            float len = 170.0 + 210.0 * h01(h.w);
            float t = saturate((c.x * 0.80 + c.z * 0.60) / len);
            float3 axis = float3(0.80 * t + 0.16 * t * t, 0.25 * (h01(h.w * 31u) - 0.5) * t, 0.60 * t - 0.20 * t * t) * len;
            // a swollen base cell set into the skin, then a long taper
            float rad = max(lerp(9.5, 0.5, pow(t, 0.7)) + 9.0 * exp(-t * t * 260.0), 0.35 * foot);
            d = min(d, length(c - axis) - rad);
        }
    }
    return d;
}

// Signed distance bound to the leaf at frame point p.
float field(float3 p, float foot, out float hair)
{
    float3 q = to_blade(p);
    float s = s_total(q.x);
    float hw = half_width(q.x);
    float lat = abs(q.y) - hw;
    float ends = max(-s, s - F.shape.z);
    float out_d = max(max(lat, ends), abs(q.z) - SHELL);
    hair = 1e9;
    if (out_d > 30.0)
        return max(out_d, 30.0);
    float top = q.z - surface_h(q.x, q.y, foot);
    float bottom = -q.z - THICK + 150.0 * (1.0 - smoothstep(0.0, 700.0, -lat)); // thin margin
    float leaf = max(max(top, bottom), max(lat, ends));
    hair = hairs(q, foot);
    // guard cells and pores are steep: shorter steps once cells are resolved
    return min(leaf * lerp(0.72, 0.5, cell_keep(foot)), hair * 0.85);
}

struct Targets
{
    float4 ldr : SV_Target0;
    float4 surf : SV_Target1;
    float2 motion : SV_Target2; // vis.motion: the leaf stands still, the grass behind it does not
    float depth : SV_Depth;
}

float ggx(float nh, float a)
{
    float a2 = a * a;
    float d = nh * nh * (a2 - 1.0) + 1.0;
    return a2 / (PI * d * d);
}

[shader("fragment")]
Targets blade_fs(FsIn i)
{
    float2 res = float2(F.sun.w, F.up.w);
    float2 ndc = float2(i.pos.x / res.x * 2.0 - 1.0, 1.0 - i.pos.y / res.y * 2.0);
    float4 wp = mul(F.inv_view_proj, float4(ndc, 0.5, 1.0));
    float3 rd = normalize(wp.xyz / wp.w);
    float3 dir = float3(dot(rd, F.axes[0].xyz), dot(rd, F.axes[1].xyz), dot(rd, F.axes[2].xyz));
    float3 o = float3(F.axes[0].w, F.axes[1].w, F.axes[2].w);
    float px = F.sun_w.w; // radians per pixel
    float t = 0.0;
    bool hit = false, gone = false;
    float hair = 1e9, last = 1e9;
    for (int n = 0; n < 180; n++)
    {
        if (!hit && !gone)
        {
            float foot = max(t * px, 0.002);
            float hd;
            float d = field(o + dir * t, foot, hd);
            hair = hd;
            last = d;
            if (d < 0.35 * foot) hit = true;
            else t += max(d, 0.3 * foot);
            gone = t > 6.0e6;
        }
    }
    // out of steps while grazing a groove: that is the surface, not a hole
    if (!hit && last > 6.0)
        discard;
    float foot = max(t * px, 0.002);
    float3 p = o + dir * t;
    float eps = max(0.7 * foot, 0.05);
    float hd;
    float d0 = field(p, foot, hd);
    float3 n = normalize(float3(field(p + float3(eps, 0, 0), foot, hd) - field(p - float3(eps, 0, 0), foot, hd),
                                field(p + float3(0, eps, 0), foot, hd) - field(p - float3(0, eps, 0), foot, hd),
                                field(p + float3(0, 0, eps), foot, hd) - field(p - float3(0, 0, eps), foot, hd)) + float3(0, 0, 1e-6));
    float3 q = to_blade(p);
    float ke = F.shape.y * q.x;
    float3 nup = float3(sin(ke), 0.0, cos(ke)); // the ribbon's own normal here
    bool on_hair = hair < 1.2 * foot + 0.5;
    bool under = dot(n, nup) < -0.3;
    // light scatters over about 100 um in the leaf: diffuse light sees the relief, not cells
    float e2 = max(12.0, foot);
    float gx = (relief(q.x + e2, q.y) - relief(q.x - e2, q.y)) / (2.0 * e2);
    float gy = (relief(q.x, q.y + e2) - relief(q.x, q.y - e2)) / (2.0 * e2);
    float3 tang = float3(cos(ke), 0.0, -sin(ke));
    float3 soft = normalize(nup - tang * gx - float3(0, 1, 0) * gy);
    if (under) soft = -nup;
    float3 nd = on_hair ? n : normalize(lerp(soft, n, 0.38));

    // ---- pigment
    float kc = cell_keep(foot);
    float vein = 0.5 + 0.5 * cos(2.0 * PI * q.y / VEIN);
    float costal = smoothstep(0.72, 0.97, vein);
    float vk = 1.0 - smoothstep(60.0, 160.0, foot);
    // mesophyll green between the veins, pale fibre over them, a pale midrib; mean near
    // the grass layer's leaf green (0.065 0.105 0.055)
    float3 R = lerp(float3(0.044, 0.084, 0.032), float3(0.084, 0.114, 0.072), lerp(0.25, costal, vk));
    R = lerp(R, float3(0.110, 0.138, 0.088), 0.7 * exp(-q.y * q.y / (130.0 * 130.0)));
    R *= 0.82 + 0.36 * snoise(q.x, q.y, 1024, 51u) * (1.0 - smoothstep(300.0, 900.0, foot)) + 0.18 * smoothstep(300.0, 900.0, foot);
    R *= 1.0 + 0.30 * (snoise(q.x, q.y, 128, 52u) - 0.5) * (1.0 - smoothstep(30.0, 90.0, foot));
    float q01 = s_total(q.x) / F.shape.z;
    R = lerp(R, float3(0.30, 0.23, 0.085), smoothstep(0.86, 1.0, q01 + 0.10 * (snoise(q.x, q.y, 1024, 53u) - 0.5))); // cured tip
    float3 L = float3(dot(F.sun.xyz, F.axes[0].xyz), dot(F.sun.xyz, F.axes[1].xyz), dot(F.sun.xyz, F.axes[2].xyz));
    float3 U = float3(dot(F.up.xyz, F.axes[0].xyz), dot(F.up.xyz, F.axes[1].xyz), dot(F.up.xyz, F.axes[2].xyz));
    float3 v = -dir;
    float rough = 0.36;
    float gleam = 1.0;
    if (kc > 0.0 && !on_hair && !under)
    {
        Epi e = epidermis(q.x, q.y);
        // the green lies below the clear epidermis: refract the view down to the mesophyll
        float3 rf = refract(dir, normalize(lerp(soft, n, 0.30)), 1.0 / 1.42);
        float2 sh = rf.xy / max(-rf.z, 0.25) * 26.0;
        float2 cm = cells(q.x + sh.x, q.y + sh.y, 26, 61u); // mesophyll cells
        float2 cc = cells(q.x + sh.x, q.y + sh.y, 6, 62u);  // chloroplasts, 5 um discs
        float kp = 1.0 - smoothstep(1.2, 3.0, foot);
        // light scattered in the wall and sap blurs what lies 20 um down
        float body = 1.0 - smoothstep(0.30, 0.72, cm.x);
        float plast = lerp(0.45, 1.0 - smoothstep(0.18, 0.55, cc.x), kp) * (0.7 + 0.6 * cc.y);
        float3 deep = R * lerp(float3(1.28, 1.20, 1.32), float3(0.70, 0.86, 0.60), body * (0.45 + 0.75 * plast));
        float3 cell = deep * (0.76 + 0.48 * h01(e.id * 2654435769u));
        cell = lerp(cell, R * float3(1.75, 1.60, 2.05), (0.45 + 0.45 * h01(e.id * 1597334677u)) * e.wall); // walls scatter: pale lines
        cell = lerp(cell, R * float3(0.50, 0.95, 0.40) * (0.8 + 0.6 * plast), 0.75 * e.guard * (1.0 - e.wall)); // guard cells hold chloroplasts
        cell = lerp(cell, R * float3(1.55, 1.45, 1.75), 0.55 * e.silica * (1.0 - e.wall));
        cell = lerp(cell, float3(0.006, 0.012, 0.004), e.pore);
        R = lerp(R, cell, kc);
        rough = lerp(rough, 0.24, kc);
        gleam = lerp(1.0, 1.0 - e.pore, kc);
    }
    float T = 0.35;
    if (on_hair) { R = float3(0.17, 0.20, 0.13); T = 1.0; rough = 0.16; gleam = 2.2; } // clear cellulose: mostly edge and gleam

    // ---- light
    float ndl = dot(nd, L);
    // short march toward the sun: ribs and hairs shade the furrows
    float shade = 1.0;
    float ts = max(3.0 * foot, 0.6);
    float gl = 0.0;
    for (int m = 0; m < 26; m++)
    {
        if (shade > 0.02 && ts < 900.0)
        {
            float d = field(p + n * max(1.5 * foot, 0.2) + L * ts, max(foot, 0.02 * ts), gl);
            shade = min(shade, saturate(0.5 + 9.0 * d / ts));
            ts += clamp(d, max(0.6 * foot, 0.04 * ts), 120.0);
        }
    }
    if (dot(soft, L) < 0.0) shade = 1.0;
    float3 Tc = T * R * float3(1.05, 1.45, 0.45);
    float3 direct = max(ndl, 0.0) * R * lerp(0.35, 1.0, shade) + max(-ndl, 0.0) * Tc;
    float3 h = normalize(v + L);
    float nl = max(dot(n, L), 0.0), nv = clamp(dot(n, v), 0.05, 1.0);
    float fr_ = 0.034 + 0.966 * pow(1.0 - saturate(dot(v, h)), 5.0);
    float spec = PI * ggx(saturate(dot(n, h)), rough) * fr_ / (4.0 * max(nv, 0.2)) * step(0.001, nl);
    direct += min(spec, 1.6) * shade * gleam * lerp(0.95, 0.45, kc); // glossy streaks along the ribs until cells resolve
    float nu = dot(nd, U);
    float cav = saturate(0.72 + 0.28 * (surface_h(q.x, q.y, foot) - relief(q.x, q.y)) / 4.0);
    float fz = 0.034 + 0.966 * pow(1.0 - nv, 5.0);
    float3 sky = (R * (0.6 + 0.4 * nu) + Tc * 0.3 * (1.0 - nu)) * lerp(1.0, cav, kc) + min(fz, 0.35) * 0.30 * gleam;
    float3 ds = F.sun_w.rgb * direct;
    // one NaN here would blacken the whole picture through TAA and exposure
    float3 all = ds + F.sky_w.rgb * sky;
    if (!(dot(all, float3(1.0)) < 1e4)) { all = F.sky_w.rgb * R; ds = float3(0.0); }
    Targets r;
    r.ldr = float4(all, 1.0);
    // the sun's part for a grey surface, as the app's resolve expects it (sun_share in app.slang)
    float3 w = direct + sky;
    float a = dot(direct, w) * dot(F.sun_w.rgb, float3(0.2126, 0.7152, 0.0722));
    float share = a / max(a + dot(sky, w) * dot(F.sky_w.rgb, float3(0.2126, 0.7152, 0.0722)), 1e-9);
    if (!(share <= 1.0)) share = 0.0;
    // closer than a few cm the leaf's own march is the shadow; the frame's shadow maps and
    // screen-space rays are coarser than the leaf
    r.surf = float4(1.0, share * smoothstep(2.0e4, 1.2e5, t), 0.0, 1.0);
    r.motion = float2(0.0, 0.0);
    float4 clip = mul(F.view_proj, float4(rd * (t * 1e-6), 1.0));
    r.depth = saturate(clip.z / max(clip.w, 1e-12));
    return r;
}
