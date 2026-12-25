// The top layer of a deposit of loose rock where its blocks are too small to be drawn as solids
// (ADR 0187). Works on the pixels terrain drew: finds the cell of the deposit field (deposit.rs),
// rebuilds the stones of the four size octaves around the pixel from the same integer
// addresses talus.rs settles them by, and writes their normal, weathering and shadow.
// Alpha of terrain.color: talus.slang `pack`.

#include "include/loose.slang"

struct DepositFrame
{
    float4x4 inv_vp;
    float4 sun;      // direction, w intensity
    float4 sky;      // rgb, w ambient
    float4 up;       // vertical at the camera, w: pixel angle (rad)
    float4 ji, jj;   // level-15 tiles per metre at the camera
    int4 cam;        // the camera's tile, z face, w 1 if valid
    float4 frac;     // its place in that tile, z, w: size in pixels
};
struct DepositTile
{
    float4 c;        // tile centre from the camera, w 1 if there
    float4 ji, jj;   // finest units per metre
    float4 ei, ej;   // metres per finest unit
    int4 key;        // tile i, j
};

[[vk::binding(0, 0)]] ConstantBuffer<DepositFrame> F;
[[vk::binding(1, 0)]] Texture2D<float> depth;
[[vk::binding(2, 0)]] StructuredBuffer<DepositTile> tiles;
[[vk::binding(3, 0)]] Texture2D<float4> field;    // cover, coarse, age, lithology / 255
[[vk::binding(4, 0)]] Texture2D<float4> normals;  // ground normal at 4.7 m (ECEF)

static const int RING = 32;      // deposit_pass.rs RING
static const float FAR = 4300.0;

[shader("vertex")]
float4 vs_deposit(uint v : SV_VulkanVertexID) : SV_Position
{
    return float4(v == 1u ? 3.0 : -1.0, v == 2u ? 3.0 : -1.0, 0.0, 1.0);
}

struct DepositPixel { float4 color : SV_Target0; float4 normal : SV_Target1; };

[shader("fragment")]
DepositPixel fs_deposit(float4 pos : SV_Position)
{
    DepositPixel o;
    o.color = 0.0;
    o.normal = 0.0;
    float d = depth.Load(int3(int2(pos.xy), 0));
    if (d <= 0.0 || F.cam.w == 0) discard;
    float4 wp = mul(F.inv_vp, float4(pos.x / F.frac.z * 2.0 - 1.0, 1.0 - pos.y / F.frac.w * 2.0, d, 1.0));
    float3 p = wp.xyz / wp.w;
    float dist = length(p);
    if (dist > FAR) discard;
    int2 t = F.cam.xy + int2(floor(F.frac.xy + float2(dot(F.ji.xyz, p), dot(F.jj.xyz, p))));
    int2 ts = t & (RING - 1);
    DepositTile T = tiles[ts.y * RING + ts.x];
    if (T.c.w < 0.5 || any(T.key.xy != t)) discard;
    float3 rel = p - T.c.xyz;
    float2 uv = float2(dot(T.ji.xyz, rel), dot(T.jj.xyz, rel)) + 65536.0; // finest units in the tile
    float2 g = uv / 2048.0 - 0.5;
    int2 g0 = int2(floor(g));
    float2 f = g - float2(g0);
    int2 org = ts * 64 + g0;
    int m = RING * 64 - 1;
    float4 a00 = field.Load(int3((org) & m, 0)), a10 = field.Load(int3((org + int2(1, 0)) & m, 0));
    float4 a01 = field.Load(int3((org + int2(0, 1)) & m, 0)), a11 = field.Load(int3((org + int2(1, 1)) & m, 0));
    float4 a = lerp(lerp(a00, a10, f.x), lerp(a01, a11, f.x), f.y);
    if (a.x < 0.02) discard;
    float3 n00 = normals.Load(int3((org) & m, 0)).xyz, n10 = normals.Load(int3((org + int2(1, 0)) & m, 0)).xyz;
    float3 n01 = normals.Load(int3((org + int2(0, 1)) & m, 0)).xyz, n11 = normals.Load(int3((org + int2(1, 1)) & m, 0)).xyz;
    float3 n = normalize(lerp(lerp(n00, n10, f.x), lerp(n01, n11, f.x), f.y));
    uint lith = uint(max(max(a00.w, a10.w), max(a01.w, a11.w)) * 255.0 + 0.5);

    int2 key = (t << 17) + int2(floor(uv));
    float2 sub = frac(uv);
    uint face = uint(F.cam.z);
    float c = patchy(face, uint2(key), a.x);
    c *= 1.0 - smoothstep(0.85 * FAR, FAR, dist);

    // horizontal frame, and the sun in it: height gained per metre along the slope
    float3 up = F.up.xyz;
    float3 eu = normalize(T.ei.xyz), ev = normalize(cross(up, eu));
    ev = dot(ev, T.ej.xyz) < 0.0 ? -ev : ev;
    float mi = length(T.ei.xyz), mj = dot(T.ej.xyz, ev), mk = dot(T.ej.xyz, eu);
    float sn = dot(F.sun.xyz, n);
    float3 st = F.sun.xyz - sn * n;
    float2 sh = float2(dot(st, eu), dot(st, ev));
    float sl = max(length(sh), 1e-3);
    sh /= sl;
    float rise = max(sn, 0.0) / sl;
    float2 fall = float2(dot(n, eu), dot(n, ev));
    fall = length(fall) > 1e-3 ? normalize(fall) : float2(1.0, 0.0);

    float fp = dist * F.up.w;
    int kb = clamp(int(floor(log2(max(fp, 1e-4) / SMALLEST))), 0, 8);
    LooseTop top;
    top.h = 0.0; top.shadow = -1e3; top.tilt = 0.0; top.seed = pcg((uint(key.x) >> 9u) ^ pcg(uint(key.y) >> 9u)); top.up = 1.0; top.w = 0.0;
    [unroll] for (int q = 3; q >= 0; --q)
    {
        int k = kb + q;
        float size = SMALLEST * exp2(float(k));
        float r = size / fp;
        float w = smoothstep(0.8, 1.7, r) * (1.0 - smoothstep(6.0, 9.0, r));
        if (k <= 8 && w > 0.0)
            loose_class(top, uint(k), face, key, sub, float3(mi, mj, mk), fall, sh, rise, c, a.y, w);
    }
    // where no stone of a visible size lies the ground shows at the margin
    float keep = 0.5 + 0.30 * (unit(hash(top.seed ^ 0x91u)) - 0.5);
    if (c < keep && top.h <= 0.0) discard;

    // what stones too small to see take from the light, on all ground no drawn stone covers
    float unseen = own_shade(rise) * (1.0 - top.w);
    float dark = max(unseen, 0.92 * smoothstep(0.0, max(fp, 0.01), top.shadow - top.h));
    float3 tilt = eu * top.tilt.x + ev * top.tilt.y;
    float3 nn = normalize(n + tilt);

    float h1 = unit(hash(top.seed ^ 0x3bu)), h2 = float(hash(top.seed ^ 0xa5u) & 255u) / 255.0;
    float age = saturate(a.z + 0.36 * (unit(top.seed + 13u * 0x9e3779b9u) - 0.5));
    float past = weathered(age, h1, saturate(dot(nn, up)) * top.up);
    // the shadow travels in 3 bits: the tone takes up what the rounding adds or loses
    float q = floor(dark * 7.0 + 0.5) / 7.0;
    float tone = (0.80 + 0.40 * h2) * clamp((1.0 - 0.38 * dark) * (1.0 - dark) / max((1.0 - 0.38 * q) * (1.0 - q), 0.05), 0.85, 1.15);
    float3 light = F.sun.w * float3(1.0, 0.96, 0.90) * max(dot(nn, F.sun.xyz), 0.0) + F.sky.w * F.sky.rgb * (0.6 + 0.4 * dot(nn, up));
    o.color = float4(saturate(rock_mean(lith) * tone * light), pack(past, dark, lith));
    o.normal = float4(nn * 0.5 + 0.5, 2.0 / 3.0);
    return o;
}
