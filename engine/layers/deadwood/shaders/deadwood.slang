// stw-deadwood: snags, fallen trunks, stumps, root plates, branches (../src/pass.rs, proposed
// ADR 0142). Writes vis.depth and trees_broadleaf.surface (rgb shade in terrain's units,
// a = 1 + direct share), as the trees do. No `continue` or `break` in loops.

struct Frame
{
    float4x4 view_proj;
    float4 anchor; // items' anchor minus camera (local ENU, m); w: radians per pixel
    float4 enu_e;  // local axes in ECEF
    float4 enu_n;
    float4 enu_u;
    float4 sun;    // unit, local ENU; w: snow on the ground (m)
    float4 sun_w;  // rgb terrain's direct weight; w: 1 in the sun map
    float4 sky_w;  // rgb terrain's sky weight; w: snow-covered share of the ground
    float4 snow;   // x: snow held by plants
};

struct Item
{
    float4 pos;  // start of the axis, length
    float4 axis; // unit, radius at the start
    float4 side; // unit, radius at the end
    uint4 info;  // shape * 4 + variant, hash, decay | kind << 8, reach (m)
};

[[vk::binding(0, 0)]] ConstantBuffer<Frame> F;
[[vk::binding(1, 0)]] StructuredBuffer<Item> items;
[[vk::binding(2, 0)]] StructuredBuffer<uint> list;

static const uint STEM = 0u, LIMB = 1u, BROKEN = 2u, SOIL = 3u, ROOT = 4u, DRIFT = 5u;
static const uint LOG0 = 4u, PLATE = 8u, STUMP = 9u, BRANCH = 10u, PIT = 11u, GNARLED = 12u;

struct VIn
{
    [[vk::location(0)]] float4 at;
    [[vk::location(1)]] float4 dir;
    [[vk::location(2)]] float4 nrm;
    [[vk::location(3)]] float rad;
    [[vk::location(4)]] float2 uv;
    [[vk::location(5)]] float foot;
    [[vk::location(6)]] uint mat;
};

struct VOut
{
    float4 pos : SV_Position;
    float3 n : NRM;
    float3 wp : WP;   // camera-relative local ENU
    float2 uv : UV;   // turns, metres along
    float3 size : SIZE; // radius here, height over the foot of the piece, relative radius (breaks)
    nointerpolation float foot : FOOT;
    nointerpolation uint2 id : ID; // item, material
};

uint hash(uint x)
{
    x ^= x >> 16;
    x *= 0x7feb352du;
    x ^= x >> 15;
    x *= 0x846ca68bu;
    x ^= x >> 16;
    return x;
}
float h01(uint x) { return float(hash(x) >> 8) * (1.0 / 16777216.0); }

[shader("vertex")]
VOut wood_vs(VIn i, uint inst : SV_VulkanInstanceID)
{
    uint k = list[inst];
    Item p = items[k];
    uint shape = p.info.x / 4u;
    float R = lerp(p.axis.w, p.side.w, saturate(shape < LOG0 || shape == GNARLED ? 0.0 : i.at.x));
    float3 A = p.axis.xyz, B = p.side.xyz, C = cross(A, B);
    float decay = float(p.info.z & 255u) / 255.0;
    if (i.mat == DRIFT)
        i.at.z -= 0.55 - 0.9 * decay * decay; // the ground under the axis: place.rs `sink`
    float3 c = p.pos.xyz + F.anchor.xyz + A * (i.at.x * p.pos.w + i.at.w * R) + B * (i.at.y * R) + C * (i.at.z * R);
    // A branch thinner than a pixel is drawn a pixel wide, and as many fewer of them: the rank
    // decides which. Trunks are always there.
    float r = i.rad * R;
    float least = F.sun_w.w > 0.5 ? 0.10 : 0.55 * F.anchor.w * length(c);
    float share = saturate(i.foot * R * 0.8 / least);
    bool gone = i.dir.w > 0.0 && i.dir.w > share;
    if (i.mat != BROKEN && i.mat != SOIL && i.rad > 0.0)
        r = max(r, least);
    float3 q = c + (A * i.dir.x + B * i.dir.y + C * i.dir.z) * (gone ? 0.0 : r);
    VOut o;
    o.pos = mul(F.view_proj, float4(q.x * F.enu_e.xyz + q.y * F.enu_n.xyz + q.z * F.enu_u.xyz, 1.0));
    if (gone || (i.mat == DRIFT && (decay < 0.4 || F.sun_w.w > 0.5))) // fresh ones are propped up, nothing lies against them
        o.pos = float4(0.0, 0.0, -1.0, 1.0);
    o.n = A * i.nrm.x + B * i.nrm.y + C * i.nrm.z;
    o.wp = q;
    o.uv = float2(i.uv.x, i.mat == LIMB || i.mat == ROOT ? i.uv.y * R : i.at.x * p.pos.w + i.at.w * R);
    o.size = float3(i.rad * R, q.z - p.pos.z - F.anchor.z, i.uv.y);
    o.foot = max(i.foot * R, 0.004);
    o.id = uint2(k, i.mat);
    return o;
}

float vnoise(float2 p, int wrap, uint seed)
{
    int2 c = int2(floor(p));
    float2 f = frac(p);
    f = f * f * (3.0 - 2.0 * f);
    float4 v;
    [unroll] for (int k = 0; k < 4; ++k)
    {
        int2 q = c + int2(k & 1, k >> 1);
        v[k] = h01(uint(((q.x % wrap) + wrap) % wrap) * 73856093u ^ uint(q.y) * 19349663u ^ seed);
    }
    return lerp(lerp(v.x, v.y, f.x), lerp(v.z, v.w, f.x), f.y) * 2.0 - 1.0;
}

// Measured reflectances, linear Rec.709 (docs/research/measured-optics.md): wood_weathered_grey
// is a board, a trunk bleached by sun is up to 1.5 times as bright.
static const float3 GREY = float3(0.142, 0.105, 0.074);
// Sun-bleached for years. A judgement, not a measurement: the silver log in the evaluation photo
// from the Adams Falls trail (Rocky Mountain NP) is neutral as shot, but so is the brown litter
// beside it, and scaled by that litter it would be as tan as GREY. This lies in between.
static const float3 SILVER = float3(0.256, 0.227, 0.184);
static const float3 FRESH = float3(0.363, 0.204, 0.110);
static const float3 TWIG = float3(0.157, 0.127, 0.098);
static const float3 MOSSY = float3(0.105, 0.088, 0.063);
static const float3 ROT = float3(0.128, 0.080, 0.046);  // brown cubical rot, by eye
static const float3 DUFF = float3(0.112, 0.083, 0.054); // old needles (litter_fir, darker and greyer)

float3 bark_of(uint kind)
{
    if (kind <= 2u) return float3(0.129, 0.102, 0.074);      // bark_fir
    if (kind == 3u) return float3(0.330, 0.300, 0.235);      // aspen, below bark_birch
    return float3(0.117, 0.095, 0.070);                      // cottonwood, oak, maple
}

struct Surf
{
    float h;     // relief (m)
    float crack; // 1 in the floor of a check or furrow
    float bark;  // 1 where bark is left
    float fib;   // fibres, -1..1
    float cube;  // rot cracks
};

// The surface at (turns, metres along) of a piece whose foot has radius r0. `left`: share of the
// bark still on.
Surf surface_at(float2 uv, float r0, float left, float decay, uint kind, uint seed, float fp)
{
    Surf s;
    float girth = 6.2831853 * r0;
    float mid = 1.0 - smoothstep(0.004, 0.014, fp);
    float fine = 1.0 - smoothstep(0.0008, 0.003, fp);
    // the grain winds round the trunk
    float x = uv.x + (h01(seed + 77u) - 0.5) * 0.12 * uv.y / max(girth, 0.05);
    int n = max(int(girth / 0.075), 3);
    // checks: the zero lines of a noise drawn out along the grain, open only in places
    float w = vnoise(float2(x * n, uv.y * 0.6), n, seed) + 0.30 * vnoise(float2(x * n * 3, uv.y * 3.1), n * 3, seed + 2u);
    float where1 = vnoise(float2(x * n, uv.y * 0.8), n, seed + 9u);
    float gap1 = smoothstep(0.0, 0.085, abs(w)), open1 = smoothstep(0.0, 0.5, where1);
    float w2 = vnoise(float2(x * n * 5, uv.y * 2.6), n * 5, seed + 5u);
    float gap2 = smoothstep(0.0, 0.14, abs(w2)), open2 = smoothstep(0.0, 0.7, vnoise(float2(x * n * 3, uv.y * 1.9), n * 3, seed + 6u));
    int nf = n * 24;
    s.fib = mid * vnoise(float2(x * nf, uv.y * 7.0), nf, seed + 4u);
    float hair = fine * vnoise(float2(x * nf * 4, uv.y * 24.0), nf * 4, seed + 8u);
    float check = max(open1 * (1.0 - gap1), 0.55 * open2 * (1.0 - gap2) * mid);
    float wood = -0.012 * open1 * (1.0 - gap1) - 0.003 * open2 * (1.0 - gap2) * mid + 0.0008 * s.fib + 0.0003 * hair;
    // rot breaks the wood across the grain as well
    s.cube = 0.0;
    if (decay > 0.45)
    {
        int nc = max(int(girth / 0.035), 4);
        // short cracks across the grain, each a third of the way round at most, only in soft places
        int nr = max(nc / 5, 2);
        float b = vnoise(float2(x * nr, uv.y * 30.0), nr, seed + 13u);
        float soft = smoothstep(0.1, 0.6, vnoise(float2(x * nc, uv.y * 5.0), nc, seed + 12u) + 1.2 * (decay - 0.6));
        s.cube = soft * smoothstep(0.45, 0.75, decay) * mid * (1.0 - smoothstep(0.0, 0.16, abs(b)));
        wood -= 0.007 * s.cube;
    }
    // Bark hangs on in patches drawn out along the trunk; its broken edge stands proud of the wood.
    int nb = max(int(girth / 0.16), 2);
    float patch = 0.62 * vnoise(float2(uv.x * nb, uv.y * 1.6), nb, seed + 21u) + 0.28 * vnoise(float2(uv.x * nb * 3, uv.y * 6.0), nb * 3, seed + 22u) + 0.10 * mid * vnoise(float2(uv.x * nb * 11, uv.y * 25.0), nb * 11, seed + 23u);
    float lim = lerp(0.75, -0.75, left);
    s.bark = smoothstep(lim - 0.012 - fp, lim + 0.012 + fp, patch);
    float bh = 0.0, bc = 0.0;
    if (s.bark > 0.0)
    {
        if (kind == 3u)
        {
            // aspen: smooth, with dark scars lying across the stem
            int na = max(int(girth / 0.09), 3);
            float sc = vnoise(float2(uv.x * na, uv.y * 38.0), na, seed + 31u) + 0.25 * mid * vnoise(float2(uv.x * na * 4, uv.y * 90.0), na * 4, seed + 35u);
            bc = smoothstep(0.58, 0.80, sc) * 0.9;
            bh = 0.003 * bc + 0.0006 * s.fib;
        }
        else
        {
            int ns = max(int(girth / 0.024), 5);
            float a = vnoise(float2(uv.x * ns, uv.y * 24.0), ns, seed + 32u), b = vnoise(float2(uv.x * ns * 2, uv.y * 15.0), ns * 2, seed + 33u);
            // loose scales in staggered rows, their outline bent by the noise
            float2 q = float2(uv.x * ns, uv.y * 26.0) + 0.75 * float2(b, a);
            q.x += h01(uint(int(floor(q.y))) ^ (seed + 34u));
            float2 e = 0.5 - abs(frac(q) - 0.5);
            float ridge = smoothstep(0.0, 0.28, min(e.x, e.y));
            bh = (0.006 * ridge + 0.002 * b) * mid;
            bc = (1.0 - ridge) * mid;
        }
    }
    float thick = min(0.012, 0.12 * r0);
    s.h = lerp(wood, thick + bh, s.bark);
    s.crack = lerp(check, bc, s.bark);
    return s;
}

struct Lit
{
    float4 shade : SV_Target0;
};

// Frayed pieces cut their edge with discard; that would cost solid wood its early depth test
// (0.97 against 0.61 ms in the gap view), so it has its own entry point without one.
Lit shade_wood<let FRAYED : bool>(VOut i)
{
    Item p = items[i.id.x];
    uint mat = i.id.y;
    uint shape = p.info.x / 4u;
    uint kind = (p.info.z >> 8u) & 15u;
    float decay = float(p.info.z & 255u) / 255.0;
    uint seed = hash(p.info.y);
    bool lying = shape >= LOG0 && shape < PLATE || shape == BRANCH;
    float soft = lying || shape == STUMP ? decay : min(decay, 0.45); // cubical rot needs the damp of the ground
    float3 v = -normalize(i.wp), l = F.sun.xyz;
    float3 ng = normalize(i.n);
    ng = dot(ng, v) < 0.0 ? normalize(ng - 1.05 * v * dot(ng, v)) : ng;
    float3 dx = ddx(i.wp), dy = ddy(i.wp);
    float fp = max(length(dx), length(dy));
    fp = min(fp, 4.0 * min(length(dx), length(dy)) + 1e-5);
    float r = max(i.size.x, 0.003);
    float girth = 6.2831853 * r;
    float tone = 0.82 + 0.36 * h01(seed + 3u);
    float3 n = ng, rho;
    float ao = 1.0, shade = 1.0;

    // The share of bark left: lost from the sunny side first, and within about ten years.
    float left = saturate(1.15 - 2.6 * decay) * (0.75 + 0.5 * h01(seed + 5u));
    if (kind == 3u) left = saturate(1.05 - 1.4 * decay);
    if (mat == LIMB) left *= 0.6;

    if (mat == SOIL || mat == ROOT)
    {
        // Soil in the root mat: clods, stones, hanging threads; washed off with age.
        float2 q = float2(i.uv.x * 40.0, i.size.z * 14.0);
        float a = vnoise(q, 40, seed + 1u), b = vnoise(q * float2(3.0, 3.0), 120, seed + 2u) * (1.0 - smoothstep(0.01, 0.04, fp)), c = vnoise(q * float2(11.0, 11.0), 440, seed + 3u) * (1.0 - smoothstep(0.003, 0.012, fp));
        float3 soil = float3(0.089, 0.059, 0.036);
        rho = mat == SOIL ? soil * (0.85 + 0.45 * a + 0.35 * b + 0.25 * c) : lerp(lerp(soil, TWIG, 0.35), lerp(GREY, SILVER, 0.6), smoothstep(0.12, 0.42, decay)) * (0.80 + 0.30 * a + 0.20 * b);
        ao = mat == SOIL ? 0.62 + 0.3 * saturate(a + 0.5 * b) : 0.8;
        // rain washes an old plate down to its roots, from the rim inwards
        if (FRAYED && shape == PLATE && mat == SOIL && i.size.z + 0.45 * a + 0.30 * b > 1.35 - 1.1 * decay)
            discard;
        if (shape == PIT)
        {
            if (FRAYED && i.size.z + 0.22 * a + 0.12 * b > 0.86)
                discard;
            // the middle is the deep part; needles drift in over the years
            ao *= lerp(0.30, 1.0, smoothstep(0.05, 0.70, i.size.z));
            rho = lerp(rho, DUFF, saturate(0.55 + decay + 0.4 * b));
        }
        n = normalize(ng + 0.55 * (dx * 0.0 + float3(a, b, c) * 0.6));
    }
    else if (mat == DRIFT)
    {
        // Needles, crumbs of bark and soil, thinning out over a frayed edge.
        float2 q = float2(i.uv.y, i.uv.x * i.foot);
        float near = 1.0 - smoothstep(0.004, 0.02, fp);
        float a = vnoise(q * 9.0, 4096, seed + 1u), b = vnoise(q * 31.0, 4096, seed + 2u);
        float c = near * vnoise(float2(q.x + 0.7 * q.y, q.y - 0.7 * q.x) * float2(60.0, 420.0), 65536, seed + 3u);
        float d = near * vnoise(float2(q.x - 0.9 * q.y, q.y + 0.9 * q.x) * float2(420.0, 60.0), 65536, seed + 4u);
        if (FRAYED && i.size.z + 0.34 * a + 0.22 * b + 0.16 * max(c, d) > 0.60)
            discard;
        rho = DUFF * (0.80 + 0.30 * a + 0.25 * b + 0.45 * max(c, d));
        ao = lerp(0.40, 1.0, smoothstep(0.0, 0.5, i.size.z));
        n = normalize(ng + 0.35 * float3(c, d, 0.0) + 0.15 * float3(a, b, 0.0));
    }
    else
    {
        // Frame along the grain.
        float2 ux = ddx(i.uv), uy = ddy(i.uv);
        float det = ux.x * uy.y - ux.y * uy.x;
        float3 along = abs(det) > 1e-14 ? (dy * ux.x - dx * uy.x) / det : p.axis.xyz;
        along = normalize(along - ng * dot(along, ng) + 1e-6);
        float3 round = normalize(cross(along, ng));
        float du = abs(det) > 1e-14 ? dot(dx * uy.y - dy * ux.y, round) / det : 1.0;
        round *= du < 0.0 ? -1.0 : 1.0;
        float2 uv = i.uv + float2(0.0, h01(seed) * 9.0);
        float detail = 1.0 - smoothstep(0.010, 0.030, fp);
        Surf s = surface_at(uv, i.foot, left, soft, kind, seed, fp);
        if (detail > 0.0 && mat != BROKEN)
        {
            float2 hit = uv;
            if (fp < 0.004 && r > 0.03)
            {
                // step the view ray into the relief
                float2 vt = float2(dot(v, round) / girth, dot(v, along)) / max(dot(v, ng), 0.35);
                float level = 0.012;
                [unroll] for (int k = 0; k < 4; ++k)
                {
                    level = lerp(level, surface_at(hit, i.foot, left, soft, kind, seed, fp).h, 0.65);
                    hit = uv + vt * (level - 0.006);
                }
                s = surface_at(hit, i.foot, left, soft, kind, seed, fp);
            }
            float e = max(fp, 0.0008);
            float hx = surface_at(hit + float2(e / girth, 0.0), i.foot, left, soft, kind, seed, fp).h;
            float hy = surface_at(hit + float2(0.0, e), i.foot, left, soft, kind, seed, fp).h;
            float2 slope = float2(hx - s.h, hy - s.h) / e * detail;
            slope /= 1.0 + 0.5 * length(slope);
            n = normalize(ng - round * slope.x - along * slope.y);
            float2 lt = float2(dot(l, round) / girth, dot(l, along)) / max(dot(l, ng), 0.25);
            float over = surface_at(hit + lt * 0.004, i.foot, left, soft, kind, seed, fp).h - s.h - 0.004;
            shade = 1.0 - detail * smoothstep(0.0, 0.004, over);
        }
        float keep = lerp(0.35, s.crack, detail); // cracks average out to their share
        ao = 1.0 - 0.55 * s.crack * detail;

        // Wood: tan when the bark has just gone, silver after some years in the sun, brown rot.
        float up = saturate(0.5 + 0.5 * ng.z);
        float streak = vnoise(float2(i.uv.x * 5.0, i.uv.y * 1.3), 5, seed + 41u);
        float silver = saturate(lying ? 0.45 + 0.7 * up : 0.88 + 0.22 * dot(ng, normalize(float3(0.2, -1.0, 0.3))));
        // a standing conifer keeps the grey the conifers' own snags and far spires have
        float3 bare = shape < 3u ? lerp(float3(0.170, 0.150, 0.130), SILVER, 0.3 * silver) : lerp(GREY, SILVER, silver);
        bare = lerp(FRESH * 0.62, bare, smoothstep(0.03, 0.14, decay + 0.05 * streak));
        float rot = lying || shape == STUMP ? smoothstep(0.52, 0.84, decay + 0.16 * streak + 0.12 * (0.5 - up)) : 0.0;
        bare = lerp(bare, ROT, rot * lerp(0.85, 0.45, up)); // the sunny top stays grey
        bare *= (1.0 + 0.20 * s.fib + 0.18 * streak) * (1.0 - 0.72 * keep * (s.bark < 0.5 ? 1.0 : 0.0)) * (1.0 - 0.5 * s.cube);
        float3 bark = bark_of(kind) * (kind == 3u ? lerp(1.0, 0.22, s.crack) : 1.12 - 0.42 * s.crack) * (1.0 + 0.2 * streak);
        rho = lerp(bare, bark, s.bark);
        if (mat == LIMB) rho = lerp(rho, TWIG, 0.7);
        if (mat == BROKEN)
        {
            // torn fibres: fresh wood goes grey in a few years, the heart rots first
            float f = vnoise(float2(i.uv.x * 90.0, i.size.z * 3.0), 90, seed + 51u), d = vnoise(float2(i.uv.x * 23.0, i.size.z * 9.0), 23, seed + 52u);
            rho = lerp(FRESH * 0.85, GREY * 1.15, smoothstep(0.0, 0.35, decay));
            rho = lerp(rho, ROT, smoothstep(0.35, 0.8, decay) * (1.0 - 0.5 * i.size.z));
            rho *= (0.85 + 0.35 * f * detail + 0.25 * d) * (0.70 + 0.30 * i.size.z);
            ao = 0.70 + 0.30 * i.size.z;
            n = normalize(ng + 0.5 * detail * float3(f, d, f * d));
        }
        // Lichen crusts on sound old wood, moss only where it is damp and shaded (about 1% of
        // Wasatch forest ground), needles and soil caught on the top and along the ground.
        int ln = max(int(girth / 0.045), 3);
        float crust = vnoise(float2(i.uv.x * ln, i.uv.y * 21.0), ln, seed + 61u) + 0.6 * streak;
        rho = lerp(rho, float3(0.24, 0.26, 0.19), 0.5 * detail * smoothstep(0.75, 0.95, crust) * smoothstep(0.2, 0.4, decay));
        if (lying)
        {
            float moss = h01(seed + 7u) < 0.10 ? smoothstep(0.35, 0.6, decay) * smoothstep(0.1, 0.5, 0.6 * ng.y + 0.4 * ng.z + 0.4 * streak) : 0.0;
            rho = lerp(rho, lerp(MOSSY, float3(0.062, 0.066, 0.024), 0.6) * (0.8 + 0.4 * s.fib), 0.85 * moss);
            float drift = smoothstep(0.55, 0.95, decay * 0.8 + 0.35 * crust + 0.35 * (ng.z - 0.6));
            rho = lerp(rho, DUFF * (0.85 + 0.4 * s.fib), 0.8 * drift * saturate(1.5 * ng.z));
        }
    }
    rho *= tone;
    // Damp and dirty next to the ground.
    float ground = lying ? 1.0 - smoothstep(-0.7, 0.35, ng.z + 0.15 * h01(uint(int(i.uv.y * 7.0)) ^ seed)) : (shape == PLATE || shape == PIT ? 0.0 : 1.0 - smoothstep(0.0, 0.22, i.size.y));
    rho = lerp(rho, float3(0.060, 0.043, 0.030), 0.70 * ground);

    float nl = dot(n, l);
    float facing = saturate(nl) * smoothstep(-0.05, 0.12, dot(ng, l));
    // The stand around hides part of the sky.
    float open = lying || (shape >= PLATE && shape != GNARLED) ? 0.72 : lerp(0.55, 0.85, saturate(i.size.y / 14.0));
    open *= (lying ? 0.35 + 0.65 * saturate(0.62 + 0.75 * ng.z) : 1.0) * ao;
    float3 h = normalize(l + v);
    float gloss = 0.02 * pow(saturate(dot(n, h)), 12.0);
    float3 direct = F.sun_w.rgb * facing * shade * (rho + gloss);
    float3 sky = F.sky_w.rgb * rho * open * (0.62 + 0.38 * n.z);
    float3 floor_rho = lerp(float3(.085, .066, .042), float3(.81, .84, .86), F.sky_w.w);
    sky += floor_rho * (F.sun_w.rgb * max(l.z, 0.0) * 0.6 + F.sky_w.rgb) * (0.5 - 0.5 * n.z) * rho * 0.6 * ao;
    if (F.snow.x > 0.0)
    {
        // Snow lies on what faces up, on a log a full cap.
        float cap = saturate(max(F.snow.x, lying ? F.sky_w.w : 0.0) * smoothstep(0.25, 0.65, ng.z + 0.1 * h01(seed)));
        direct = lerp(direct, F.sun_w.rgb * float3(.83, .89, .95) * saturate(dot(ng, l)), cap);
        sky = lerp(sky, F.sky_w.rgb * float3(.83, .89, .95) * open, cap);
    }
    float3 sum = direct + sky;
    float3 y = float3(0.2126, 0.7152, 0.0722);
    Lit o;
    o.shade = float4(sum, 1.0 + saturate(dot(direct, y) / max(dot(sum, y), 1e-8)));
    return o;
}

[shader("fragment")]
Lit wood_fs(VOut i) { return shade_wood<false>(i); }

[shader("fragment")]
Lit frayed_fs(VOut i) { return shade_wood<true>(i); }
