// Shadow of the placed broadleaves past the tree sun map (src/far_shadow.rs): each tree
// splats a prefix of its own leaves, as soft discs of leaf optical depth, onto the plane
// across the sun. r: optical depth, g: r x height of the leaves over
// a plane through the trees' feet (km).

struct Frame
{
    float4 u;    // map plane axes in the anchor's ENU frame; w: minus the map centre (m)
    float4 v;
    float4 cam;  // camera in that frame; w: half extent of this ring (m)
    float4 leaf; // leaves per tree, smallest splat radius (m), foliage share
    float4 rise; // height over that plane (m) = dot(xyz, position) + w
    float4 fade; // outer and inner distance of the own trees' hand-over to the stand (m)
    float4 trunk[8]; // width of the stems over the height of the tree, by species
};

struct LeafArch
{
    float4 box;
    float4 crown_c;
    float4 crown_r;
    uint4 range; // x first leaf, y leaves, z twig length, w extinction per m (float bits)
};

[[vk::binding(0, 0)]] ConstantBuffer<Frame> fr;
[[vk::binding(1, 0)]] StructuredBuffer<LeafArch> archs;
[[vk::binding(2, 0)]] StructuredBuffer<uint4> leaves;

struct VOut
{
    float4 pos : SV_Position;
    float2 q : Q;
    nointerpolation float2 tau : TAU;
};

[shader("vertex")]
VOut splat_vs(uint vid : SV_VulkanVertexID,
              [[vk::location(4)]] float4 ipos, [[vk::location(5)]] float2 irot,
              [[vk::location(6)]] uint ifade, [[vk::location(7)]] uint iarch)
{
    VOut o;
    LeafArch a = archs[iarch];
    uint rank = vid / 6u;
    uint c = vid % 6u;
    float2 corner = float2((c == 1u || c == 2u || c == 4u) ? 1.0 : -1.0, (c == 2u || c == 4u || c == 5u) ? 1.0 : -1.0);
    uint4 rec = leaves[a.range.x + min(rank, a.range.y - 1u)];
    float3 lp = a.box.xyz + a.box.w * float3(float(rec.x & 65535u), float(rec.x >> 16u), float(rec.y & 65535u)) / 65535.0;
    lp *= ipos.w;
    float3 w = ipos.xyz + float3(lp.x * irot.x - lp.y * irot.y, lp.x * irot.y + lp.y * irot.x, lp.z);

    // Leaf optical depth times area of the whole tree, shared by its splats.
    float3 r = a.crown_r.xyz;
    // An aspen that stands for thinned ones beside it is as much wider: the length of the yaw.
    float wide = length(irot);
    float f = asfloat(ifade);
    // A dead stem (rank -2) has no leaves.
    float mass = f < -1.5 ? 0.0 : asfloat(a.range.w) * 4.18879 * r.x * r.y * r.z * ipos.w * ipos.w * wide * wide * fr.leaf.z;
    float sigma = max(0.5 * r.x * ipos.w * wide * pow(fr.leaf.x, -1.0 / 3.0), fr.leaf.y);
    float tau = mass / (fr.leaf.x * 6.2831853 * sigma * sigma);

    // The last three splats are the trunk, up into the crown.
    if (rank >= uint(fr.leaf.x))
    {
        float top = max(a.crown_c.z - 0.5 * r.z, 0.3 * a.crown_c.w) * ipos.w;
        w = ipos.xyz + float3(0.0, 0.0, top * (float(rank) - fr.leaf.x + 0.5) / 3.0);
        sigma = max(top / 7.0, fr.leaf.y) * wide;
        // The splats are far wider than the trunk, so their optical depth is its area over theirs.
        uint kind = uint(a.crown_r.w);
        tau = fr.trunk[kind >> 2u][kind & 3u] * a.crown_c.w * ipos.w * top / 3.0 * wide * wide / (6.2831853 * sigma * sigma);
    }

    // The same one by one hand-over as the drawn trees.
    float t = saturate((length(ipos.xyz - fr.cam.xyz) - fr.fade.x) / (fr.fade.y - fr.fade.x));
    bool gone = f >= 0.0 && f >= t * t * (3.0 - 2.0 * t);

    float2 m = float2(dot(w, fr.u.xyz) + fr.u.w, dot(w, fr.v.xyz) + fr.v.w) + corner * (2.6 * sigma);
    o.pos = gone ? float4(2.0, 2.0, 0.5, 1.0) : float4(m / fr.cam.w, 0.5, 1.0);
    o.q = corner * 2.6;
    o.tau = float2(tau, tau * (dot(fr.rise.xyz, w) + fr.rise.w) * 0.001);
    return o;
}

[shader("fragment")]
float2 splat_fs(VOut i) : SV_Target0
{
    return i.tau * exp(-0.5 * dot(i.q, i.q));
}
