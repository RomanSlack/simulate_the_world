// water.waves: explicit lake wave slopes, three 256^2 cascades (water-lakes-0005 step B).
//
// Mirrors stw_water_lakes::waves (CPU reference, f64). Per cascade the time-dependent
// spectrum H(k, t) = h0(k) e^{-i 2 pi c_n(t)} is made Hermitian,
// Hh(k) = (H(k) + conj H(-k)) / 2, so the real elevation is IFFT(Hh); the two real slope
// fields are packed in one complex transform: Z = Hh (i kx - ky), IFFT(Z) = sx + i sy.
// c_n(t) = ((n secs) mod 2048 + n frac) / 2048 cycles, with t mod 2048 s split on the CPU
// from integer SimTime ticks into whole seconds and a fraction (exact at any date).
// Two dispatches: rows (spectrum + 256-point FFT along x, into a scratch buffer), then
// columns (FFT along y, into the slope texture array). 128 threads per line, radix-2
// in shared memory.

struct WaveFrame
{
    float4 tile;     // xyz: tile length of cascades 0..2 (m); w: unused
    uint2 time;      // x: whole seconds of t mod 2048 s; y unused
    uint2 pad;       // (a uint2 member also gives naga's SPIR-V reader the uint2 type it
                     // needs for array image coordinates)
    float4 frac;     // x: fraction of a second; yzw unused
};

struct Mode
{
    float2 h0;       // amplitude x e^{i phi} (m); 0 outside the cascade's band
    uint n;          // quantized frequency index (omega = n omega0)
    uint pad;
};

[[vk::binding(0, 0)]] ConstantBuffer<WaveFrame> wf;
[[vk::binding(1, 0)]] StructuredBuffer<Mode> modes;       // 3 x 256 x 256, row-major (my, mx)
[[vk::binding(2, 0)]] RWStructuredBuffer<float2> scratch; // 4 x 256 x 256
[[vk::binding(3, 0)]] [[vk::image_format("rgba16f")]] WTexture2DArray<float4> slopes;   // rg: (sx, sy) east and north

static const uint N = 256;
static const float PI = 3.14159265358979;

groupshared float2 buf[2][256];

float2 cmul(float2 a, float2 b)
{
    return float2(a.x * b.x - a.y * b.y, a.x * b.y + a.y * b.x);
}

// Phase factor e^{-i 2 pi c_n(t)}.
float2 rot(uint n)
{
    uint whole = (n * wf.time.x) & 2047u;
    float c = frac((float(whole) + float(n) * wf.frac.x) * (1.0 / 2048.0));
    float a = -2.0 * PI * c;
    return float2(cos(a), sin(a));
}

uint rev8(uint i)
{
    return reversebits(i) >> 24;
}

// In-place inverse FFT (e^{+i}) of buf[0] (bit-reversed input order) over 8 stages; result
// in buf[p] where p is returned. Thread t does butterfly t of each stage.
uint fft256(uint t)
{
    uint p = 0;
    [ForceUnroll]
    for (uint s = 0; s < 8; s++)
    {
        uint half = 1u << s;
        uint j = t & (half - 1u);
        uint base = (t >> s) << (s + 1u);
        float a = PI * float(j) / float(half);
        float2 w = float2(cos(a), sin(a));
        float2 u = buf[p][base + j];
        float2 v = cmul(buf[p][base + j + half], w);
        buf[1u - p][base + j] = u + v;
        buf[1u - p][base + j + half] = u - v;
        GroupMemoryBarrierWithGroupSync();
        p = 1u - p;
    }
    return p;
}

// Spectrum value Z at grid index (mx, my) of cascade c (signed indices).
float2 elevation(uint c, int mx, int my)
{
    uint ix = uint(mx) & 255u;
    uint iy = uint(my) & 255u;
    uint jx = uint(-mx) & 255u;
    uint jy = uint(-my) & 255u;
    Mode a = modes[c * N * N + iy * N + ix];
    Mode b = modes[c * N * N + jy * N + jx];
    float2 ha = cmul(a.h0, rot(a.n));
    float2 hb = cmul(b.h0, rot(b.n));
    float2 hh = 0.5 * (ha + float2(hb.x, -hb.y));
    return hh;
}

// Pack two real elevations into the fourth complex transform. The
// shortest capillary band only contributes to the normal.
float2 spectrum_z(uint c, int mx, int my)
{
    if (c == 3)
    {
        float2 a = elevation(0, mx, my);
        float2 b = elevation(1, mx, my);
        return a + float2(-b.y, b.x);
    }
    // Two low-pass copies of the first cascade, identical phases.
    uint band = c;
    if (c >= 4)
    {
        int radius = c == 4 ? 20 : 8;
        if (mx*mx + my*my > radius*radius) return float2(0.0,0.0);
        band = 0;
    }
    float2 hh = elevation(band, mx, my);
    float dk = 2.0 * PI / wf.tile[band];
    float kx = float(mx) * dk;
    float ky = float(my) * dk;
    return cmul(hh, float2(-ky, kx));
}

int signed_index(uint i)
{
    return i >= 128u ? int(i) - 256 : int(i);
}

// Rows: group (row y, cascade c).
[shader("compute")]
[numthreads(128, 1, 1)]
void cs_rows(uint3 gid : SV_GroupID, uint3 tid : SV_GroupThreadID)
{
    uint y = gid.x;
    uint c = gid.y;
    uint t = tid.x;
    int my = signed_index(y);
    [ForceUnroll]
    for (uint h = 0; h < 2; h++)
    {
        uint x = t + h * 128u;
        buf[0][rev8(x)] = spectrum_z(c, signed_index(x), my);
    }
    GroupMemoryBarrierWithGroupSync();
    uint p = fft256(t);
    [ForceUnroll]
    for (uint h = 0; h < 2; h++)
    {
        uint x = t + h * 128u;
        scratch[c * N * N + y * N + x] = buf[p][x];
    }
}

// Columns: group (column x, cascade c).
[shader("compute")]
[numthreads(128, 1, 1)]
void cs_cols(uint3 gid : SV_GroupID, uint3 tid : SV_GroupThreadID)
{
    uint x = gid.x;
    uint c = gid.y;
    uint t = tid.x;
    [ForceUnroll]
    for (uint h = 0; h < 2; h++)
    {
        uint y = t + h * 128u;
        buf[0][rev8(y)] = scratch[c * N * N + y * N + x];
    }
    GroupMemoryBarrierWithGroupSync();
    uint p = fft256(t);
    [ForceUnroll]
    for (uint h = 0; h < 2; h++)
    {
        uint y = t + h * 128u;
        float2 s = buf[p][y];
        slopes.Store(uint3(x, y, c), float4(s, 0.0, 0.0));
    }
}
