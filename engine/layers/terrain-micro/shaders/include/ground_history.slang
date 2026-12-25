// Ground as the result of moving things around (ADR 0182): a short, deterministic history of one
// 2 m cell, computed from slope, soil and what stands there. Integers only, so a cell gives the
// same bits everywhere; src/history.rs is the CPU twin of `gh_noise`, `gh_start` and `gh_step`.
//
// A cell is 64 x 64 texels of 31.25 mm. It is computed with a rim of GH_RIM texels, as far as
// anything can travel in the 20 steps (6 at stride 4, 6 at stride 2, 8 at stride 1), so two
// neighbouring cells agree on their border to the bit.
//
// State: x bed height (1/64 mm), y loose pebbles | loose litter << 16 (1024 = mean),
//        z water | movement << 16, w what stands here | its shelter << 8 (0..255), fixed.
// Every move is an exchange between two texels that both compute alike: nothing is lost.

static const int GH_CORE = 64;
static const int GH_RIM = 44;
static const int GH_SIDE = 152;           // GH_CORE + 2 GH_RIM
static const uint GH_TEXEL = 6u;          // 2^6 units a texel
static const int2 GH_WIND = int2(90, 60); // dry litter drifts to the north-east

int gh_noise(int2 p, uint k, uint salt)   // -128..127
{
    int2 c = p >> int2(int(k));
    int2 f = ((p & int2((1 << int(k)) - 1)) << int2(8)) >> int2(int(k));
    int2 w = (f * f * (768 - 2 * f)) >> int2(16);
    int a = int(s_hash(c, salt) & 255u) - 128, b = int(s_hash(c + int2(1, 0), salt) & 255u) - 128;
    int d = int(s_hash(c + int2(0, 1), salt) & 255u) - 128, e = int(s_hash(c + int2(1, 1), salt) & 255u) - 128;
    return ((a * (256 - w.x) + b * w.x) * (256 - w.y) + (d * (256 - w.x) + e * w.x) * w.y) >> 16;
}

// The ground before anything moved. stands: what blocks (0..255), shelter: its lee (0..255).
int4 gh_start(int2 p, uint seed, int stands, int shelter)
{
    int h = 12 * gh_noise(p, 13u, seed ^ 0x11u) + 9 * gh_noise(p, 11u, seed ^ 0x12u) + 7 * gh_noise(p, 10u, seed ^ 0x13u)
          + 5 * gh_noise(p, 9u, seed ^ 0x14u) + 4 * gh_noise(p, 8u, seed ^ 0x15u) + 3 * gh_noise(p, 7u, seed ^ 0x16u) + 3 * shelter;
    int s = 1024 + 4 * gh_noise(p, 10u, seed ^ 0x21u) + 3 * gh_noise(p, 12u, seed ^ 0x22u);
    return int4(h, s | (1024 << 16), 0, stands | (shelter << 8));
}

struct GhMove { int bed, stone, litter, water, moved; };

// What texel a gains from its neighbour n at offset o strides s away. slope: rise per texel
// (1/64 mm) toward east and north.
GhMove gh_move(int4 a, int4 n, int2 o, int s, int2 slope)
{
    GhMove m;
    int open_ = ((255 - max(a.w & 255, n.w & 255)) * (o.x != 0 && o.y != 0 ? 181 : 256)) >> 8;
    int tilt = slope.x * o.x + slope.y * o.y;
    int dz = (n.x - a.x) / s + tilt;              // rise toward n, per texel
    bool down = dz > 0;                           // n lies above and gives
    int4 g = down ? n : a;                        // the giver
    int sg = down ? 1 : -1;
    int steep = min(abs(dz), 255);
    int water = g.z & 0xffff;
    // rain runs off
    int q = (((water * steep) >> 8) * open_) >> 11;
    m.water = sg * q;
    // soil creeps and is washed from rises into hollows
    int d = clamp(n.x - a.x, -400, 400);
    int e = (((abs(d) * (6 + min(water >> 5, 40))) >> 4) * open_) >> 13;
    m.bed = d > 0 ? e : -e;
    // pebbles go only where water runs deep enough
    int st = (((((g.y & 0xffff) * steep) >> 8) * clamp(water - 220, 0, 800)) >> 10) * open_ >> 10;
    m.stone = sg * st;
    // straw and husks go with water and wind until something holds them
    int dl = dz - GH_WIND.x * o.x - GH_WIND.y * o.y;
    bool dn = dl > 0;
    int4 gl = dn ? n : a;
    int l = (((((gl.y >> 16) * min(abs(dl), 255)) >> 8) * open_) >> 11) * (270 - ((gl.w >> 8) & 255)) >> 8;
    m.litter = dn ? l : -l;
    m.moved = q + 4 * e;
    return m;
}

int4 gh_apply(int4 a, GhMove m)
{
    int stone = a.y & 0xffff, litter = a.y >> 16, shelter = (a.w >> 8) & 255;
    // splash takes the bed down where nothing covers it: plants, straw and stones stay on pedestals
    int cover = min(shelter + (litter >> 4) + (stone >> 5), 255);
    int4 r;
    r.x = a.x + m.bed + ((cover - 110) >> 3);
    r.y = clamp(stone + m.stone, 0, 32767) | (clamp(litter + m.litter, 0, 32767) << 16);
    r.z = clamp((a.z & 0xffff) + 64 + m.water, 0, 32767) | (min((a.z >> 16) + m.moved, 32767) << 16);
    r.w = a.w;
    return r;
}

// ------------------------------------------------------------------ what the soil reads
// What the soil generator is told about a place. Shares are relative to their mean (1).
struct History
{
    float h;         // m
    float stone, litter, water;
    float still;     // 0 everything moved here .. 1 nothing did
    float stands;    // 0..1 a stem base or a cobble
    float2 along;    // which way straw lies, longer the surer
    bool on;         // false: no history, the generator's own patches
};
History gh_none() { History w; w.h = 0.0; w.stone = 1.0; w.litter = 1.0; w.water = 1.0; w.still = 0.5; w.stands = 0.0; w.along = float2(0.0); w.on = false; return w; }

// x: bed + 32768, stone / 32 << 16, litter / 32 << 24.  y: water / 32, movement / 128 << 8, stands << 16
uint2 gh_pack(int4 s)
{
    uint2 r;
    r.x = uint(clamp(s.x + 32768, 0, 65535)) | (uint(min((s.y & 0xffff) >> 5, 255)) << 16) | (uint(min((s.y >> 16) >> 5, 255)) << 24);
    r.y = uint(min((s.z & 0xffff) >> 5, 255)) | (uint(min((s.z >> 16) >> 7, 255)) << 8) | (uint(s.w & 255) << 16);
    return r;
}
