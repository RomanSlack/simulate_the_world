// Study mesh. Load terrain depth, then write the same forward color and normal.
struct BlockFrame { float4x4 vp; float4 offset; float4 sun; float4 sky; float4 up; float4 draw; float4 anchor; uint4 detail; float4 origin; };
struct Block { float4 p; float4 x; float4 y; float4 z; float4 rho; float4 water; };
[[vk::binding(30, 0)]] ConstantBuffer<BlockFrame> bf;
[[vk::binding(31, 0)]] StructuredBuffer<Block> blocks;
struct BlockOut {
    float4 pos : SV_Position;
    float3 local : LOCAL;
    float height : HEIGHT;
    nointerpolation float4 rho : RHO;
};

float3 rock_vertex(Block b, uint vid)
{
    uint ring = vid / 8u;
    uint k = vid % 8u;
    // Channel stones are worn: near even corners, a full crown. Walls keep their fractures.
    bool worn = b.rho.w >= 0. && bf.up.w > 2.5;
    float cut = 0.06 + 0.80 * frac(b.p.w + float(k) * b.x.w);
    if (worn) cut = lerp(cut, .42, .72);
    float a = 1.0 - cut;
    float2 q = float2(a, 1.0);
    if ((k & 1u) == 1u) q = float2(-a, 1.0);
    for (uint j = 0; j < k / 2u; j++) q = float2(-q.y, q.x);
    bool wall = b.rho.w < 0.;
    float2 tilt = float2(b.y.w, b.z.w) - 0.5;
    if (worn) tilt *= .55;
    if (wall)
    {
        tilt *= .52;
        // Spall the shoulder back unevenly so a cut across the rim also
        // breaks the shadow line. Keep the buried ring close to its root.
        float bite = frac(b.x.w * 7.83 + float(k) * (b.y.w + .32));
        q *= ring == 0u ? .83 : .69 + .34 * bite;
    }
    // Pinch one end and shear the fracture planes along the dip. The lower
    // ring is sunk into the slope so the mesh has a root below the surface.
    q.x *= 1.0 + 0.82 * tilt.x * q.y;
    q.y += 0.83 * tilt.y * q.x;
    float h = ring == 0u ? -1.5 : (ring == 1u ? 0.08 + 0.29 * frac(b.z.w + float(k) * b.y.w) : 0.71);
    // Unequal setbacks and a raised break across the crown avoid a single
    // flat cap, without subdividing the hidden underside.
    if (ring == 2u)
    {
        float chip = frac(b.x.w + float(k) * b.z.w);
        q *= worn ? .60 + .14 * b.p.w + .08 * chip : .32 + .37 * b.p.w + .19 * chip;
        h += .25 * (chip - .5);
    }
    if (ring == 3u)
    {
        q = .31 * tilt;
        h = .76 + .29 * (wall ? -1. - b.rho.w : b.rho.w);
    }
    h += 0.86 * dot(q, tilt);
    q += h * 0.54 * tilt.yx;
    return b.x.xyz * q.x + b.y.xyz * q.y + b.z.xyz * h;
}

[shader("vertex")]
BlockOut vs_block(uint vid : SV_VulkanVertexID, uint iid : SV_VulkanInstanceID)
{
    bool split = vid >= 32u;
    Block b = blocks[iid + (split ? 0u : bf.detail.y)];
    // Skip zero-area blocks and geometry outside the study view.
    float3 center = b.p.xyz + bf.offset.xyz;
    float4 clip = mul(bf.vp, float4(center, 1.0));
    float extent = length(b.y.xyz);
    if (extent == 0.0 || clip.w < -3.0 * extent)
    {
        BlockOut empty = (BlockOut)0;
        empty.pos = float4(0.0, 0.0, -1.0, 1.0);
        return empty;
    }
    bool wall = b.rho.w < 0.;
    uint a = split ? (vid - 32u) / 25u : vid;
    uint z = split ? (vid - 32u) % 25u : vid;
    float3 local = rock_vertex(b, a);
    if (a != z)
    {
        float3 end = rock_vertex(b, z);
        float r = frac(b.p.w * 23.7 + float(vid) * .618034);
        float3 mid = lerp(local, end, .35 + .3 * r);
        float chip = frac(r * 17.31 + b.x.w);
        local = mid * (1. + (.085 - .23 * chip) * min(1., length(end - local) / (.42 * extent)));
    }
    local *= 1.0 - smoothstep(0.4 * extent, extent, bf.offset.w);
    BlockOut o;
    o.pos = mul(bf.vp, float4(center + local, 1.0));
    o.local = wall ? local + (b.p.xyz + bf.origin.yzw) : local;
    o.height = dot(b.water.xyz,local) + b.water.w;
    o.rho = b.rho;
    return o;
}

struct BlockPixel { float4 color : SV_Target0; float4 normal : SV_Target1; float4 stone : SV_Target2; };

// Smooth lattice variation in metres, stable on the individual stone.
float mineral(float3 p, float footprint)
{
    float w = 1.0 - smoothstep(0.20, 0.5, footprint);
    if (w == 0.0) return 0.0;
    float3 f = frac(p);
    f = f * f * (3.0 - 2.0 * f);
    float value = 0.0;
    [unroll] for (uint k = 0; k < 8; k++)
    {
        int3 bit = int3(k & 1, (k >> 1) & 1, k >> 2);
        uint3 q = uint3(int3(floor(p)) + bit);
        uint h = q.x * 73856093u ^ q.y * 19349663u ^ q.z * 83492791u;
        h = (h ^ (h >> 16)) * 0x7feb352du;
        float3 t = lerp(1.0 - f, f, float3(bit));
        value += t.x * t.y * t.z * (float(h >> 8u) / 8388608.0 - 1.0);
    }
    return w * value;
}

[shader("fragment")]
BlockPixel fs_block(BlockOut i, bool front : SV_IsFrontFace)
{
    float3 n = normalize(cross(ddy(i.local), ddx(i.local)));
    if (!front) n = -n;
    float3 up = bf.up.xyz;
    bool wall = i.rho.w < 0.;
    if (!wall && bf.up.w > 2.5) n = normalize(n + 2.2 * normalize(i.local)); // worn edges
    float seed = wall ? -1. - i.rho.w : i.rho.w;
    float3 p = wall ? i.local : i.local + seed * 17.0;
    float fp = max(length(ddx(p)), length(ddy(p)));
    float stain = mineral(p * 1.6, fp * 1.6);
    float grain = mineral(p * 12.0, fp * 12.0);
    float roughness = 0.74 + 0.12 * stain;
    float3 rho = i.rho.rgb * (0.82 + 0.28 * seed + 0.21 * stain + 0.16 * grain);
    float3 perturb = float3(stain, grain, -stain) * (0.17 * roughness);
    if (bf.up.w < 1.5)
        n = normalize(n + perturb - dot(perturb, n) * n);
    else
    {
        // Share the wall's angular fracture field. Mineral boundaries
        // weather at different rates, exposing narrow seams in the matrix.
        float4 bed = chip_plane(p * 3.7) * (1.0 - smoothstep(.05, .13, fp));
        float width = .045 + 3.7 * fp;
        float seam = (1.0 - smoothstep(.0, width, abs(bed.w + .08 * grain))) * (.045 / width) * (1.0 - smoothstep(.05, .13, fp));
        float iron = smoothstep(.24, .56, stain + .32 * grain + .14 * bed.w);
        float3 chips = broken_face(p, fp, .84, .52, n);
        // River-worn faces are smoother and stained by the water; walls keep the full break.
        if (!wall) { chips = lerp(float3(1.0), chips, .45); seam *= .4; rho *= float3(1.05, 1.0, .90); }
        rho *= lerp(wall ? float3(1.0, 1.02, 1.02) : float3(1.0, 1.01, 1.0), float3(1.16, .93, .79), iron)
             * chips * (1.0 - .68 * seam + .12 * bed.w);
        roughness = clamp(.62 + .16 * iron - .22 * (chips.g - 1.0) + .12 * smoothstep(.001, .022, fp), .41, .93);
    }
    if (wall)
    {
        rho *= wall_fracture(p, int3(bf.anchor.yzw), fp, 1., n);
    }
    if (wall)
    {
        // Lateral spray reaches beyond the continuous wet film. Stretch
        // the breakup vertically where runoff drains down the wall.
        float3 lateral = p - up * dot(p, up);
        float streak = mineral(lateral * 4.7 + p * .48, fp * 5.);
        float edge = i.height + .43 * stain + .26 * streak + .07 * grain;
        float damp = 1. - smoothstep(.18 - fp, 2.25 + fp, edge);
        float film = 1. - smoothstep(-.15 - fp, .72 + fp, edge);
        rho *= 1. - .34 * damp - .10 * film;
        roughness = lerp(roughness, .46 + .07 * grain, film);
    }
    else if (i.height < .35)
    {
        float level = i.height + .038 * stain + .018 * grain;
        float damp = 1.0 - smoothstep(.05 - fp,.12 + fp,level);
        float film = 1.0 - smoothstep(.005 - fp,.085 + fp,level);
        rho *= 1.0 - .60 * damp;
        roughness = lerp(roughness,.36 + .05 * grain,film);
    }
    float3 light = bf.sun.w * float3(1.0, 0.96, 0.90) * max(dot(n, bf.sun.xyz), 0.0)
        + bf.sky.rgb * (0.6 + 0.4 * dot(n, up));
    BlockPixel o;
    o.stone = float4(saturate(rho), bf.up.w > .5 ? roughness : 0.0);
    o.color = float4(rho * light, 1.0);
    o.normal = float4(n * 0.5 + 0.5, 1.0);
    return o;
}
