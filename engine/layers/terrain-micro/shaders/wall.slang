// Great walls as their own surface (ADR 0190, src/wall.rs): the tiles are meshed on the CPU, this
// only places them. Drawn into terrain's targets before the depth copy, with alpha 2/3 in
// terrain.normal (geology.rock's stone, ADR 0093); terrain.color's alpha says how much sky and sun
// the point sees past the wall's own roofs and buttresses, and how weathered its face is.

struct WallFrame
{
    float4x4 vp;    // camera-relative ECEF to clip
    float4 sun;     // direction, w intensity
    float4 sky;     // rgb, w ambient
    float4 up;      // vertical at the camera, w: pixel angle (rad)
    float4 far;     // x: where walls sink back (m), y: gone
};
struct WallVertex
{
    float px, py, pz;
    uint normal, outward, horizon, mark;
};

[[vk::binding(0, 0)]] ConstantBuffer<WallFrame> F;
[[vk::binding(1, 0)]] StructuredBuffer<WallVertex> verts;
[[vk::binding(2, 0)]] StructuredBuffer<float4> tiles; // origin - camera (m), w: slot

static const uint TILE_VERTS = 35u * 35u; // wall.rs SIDE

struct WallOut
{
    float4 pos : SV_Position;
    float3 view : VIEW;
    float3 n : NORMAL;
    float3 seen : SEEN;                   // sky, sun, weathering
    nointerpolation float3 o : OUTWARD;
};

float3 unpack_oct(uint w)
{
    float2 e = max(float2(int2(int(w << 16u) >> 16, int(w) >> 16)) / 32767.0, -1.0);
    float3 n = float3(e, 1.0 - abs(e.x) - abs(e.y));
    float t = max(-n.z, 0.0);
    n.x += n.x >= 0.0 ? -t : t;
    n.y += n.y >= 0.0 ? -t : t;
    return normalize(n);
}

float3 place(uint vid, uint iid, out WallVertex v, out float3 o, out bool gone)
{
    float4 t = tiles[iid];
    v = verts[uint(t.w) * TILE_VERTS + vid];
    float3 p = t.xyz + float3(v.px, v.py, v.pz);
    o = normalize(max(float3(int3(int(v.outward << 24u) >> 24, int(v.outward << 16u) >> 24, int(v.outward << 8u) >> 24)) / 127.0, -1.0));
    float dist = length(p);
    float share = float((v.mark >> 8u) & 255u) / 255.0;
    float stands = float(v.outward >> 24u) * (8.0 / 255.0);
    // terrain's own mesh is about a pixel off: stay clear of it, and sink into it with distance
    float sink = smoothstep(F.far.x, F.far.y, dist);
    p += o * (share * 1.2 * dist * F.up.w * (1.0 - sink) - sink * (stands + 1.0));
    gone = sink >= 1.0;
    return p;
}

[shader("vertex")]
WallOut vs_wall(uint vid : SV_VulkanVertexID, uint iid : SV_VulkanInstanceID)
{
    WallVertex v;
    float3 o;
    bool gone;
    WallOut r;
    float3 p = place(vid, iid, v, o, gone);
    r.pos = gone ? float4(0.0, 0.0, -1.0, 1.0) : mul(F.vp, float4(p, 1.0));
    r.view = p;
    r.n = unpack_oct(v.normal);
    // the sun against the wall's own horizon (wall.rs horizons, tangents)
    float3 ts = cross(float3(0.0, 0.0, 1.0), o);
    ts = dot(ts, ts) > 1e-8 ? normalize(ts) : float3(1.0, 0.0, 0.0);
    float3 tu = cross(o, ts);
    float high = dot(F.sun.xyz, o);
    float turn = atan2(dot(F.sun.xyz, tu), dot(F.sun.xyz, ts)) * (4.0 / 3.14159265) + 8.0;
    uint k = uint(floor(turn));
    float f = turn - float(k), open = 0.0;
    [unroll] for (uint i = 0u; i < 8u; ++i)
    {
        float h = float((v.horizon >> (4u * i)) & 15u) / 15.0;
        open += (1.0 - h * h) / 8.0;
    }
    float h0 = float((v.horizon >> (4u * (k & 7u))) & 15u) / 15.0, h1 = float((v.horizon >> (4u * ((k + 1u) & 7u))) & 15u) / 15.0;
    float edge = lerp(h0, h1, f);
    r.seen = float3(open, smoothstep(edge - 0.10, edge + 0.06, high + 0.02), float(v.mark & 255u) / 255.0);
    r.o = o;
    return r;
}

[shader("vertex")]
float4 vs_wall_sun(uint vid : SV_VulkanVertexID, uint iid : SV_VulkanInstanceID) : SV_Position
{
    WallVertex v;
    float3 o;
    bool gone;
    float3 p = place(vid, iid, v, o, gone);
    return gone ? float4(0.0, 0.0, -1.0, 1.0) : mul(F.vp, float4(p, 1.0));
}

struct WallPixel { float4 color : SV_Target0; float4 normal : SV_Target1; };

[shader("fragment")]
WallPixel fs_wall(WallOut i)
{
    float3 v = normalize(i.view);
    float3 n = normalize(i.n);
    // roofs, risers and joint sides hang between two edges whose own normals look out of the
    // wall: there the triangle's normal is the true one
    float3 g = cross(ddx(i.view), ddy(i.view));
    g = dot(g, g) > 0.0 ? normalize(g) : n;
    if (dot(g, v) > 0.0) g = -g;
    n = normalize(lerp(g, n, 0.75 * smoothstep(0.45, 0.85, dot(g, n))));
    n = normalize(n - v * max(dot(n, v) + 0.02, 0.0)); // towards the eye
    float3 light = F.sun.w * float3(1.0, 0.96, 0.90) * max(dot(n, F.sun.xyz), 0.0) + F.sky.w * F.sky.rgb * (0.6 + 0.4 * dot(n, F.up.xyz));
    // eight steps of sky and four of sun: the pixel's own threshold hides the steps
    float2 px = floor(i.pos.xy);
    float d = frac(52.9829189 * frac(dot(px, float2(0.06711056, 0.00583715))));
    float d2 = frac(d + 0.38);
    uint sky = uint(clamp(floor(saturate(i.seen.x) * 7.0 + d), 0.0, 7.0));
    uint sun = uint(clamp(floor(saturate(i.seen.y) * 3.0 + d2), 0.0, 3.0));
    float w = saturate(i.seen.z);
    uint past = w < 0.19 ? 0u : (w < 0.35 ? 1u : (w < 0.52 ? 2u : 3u));
    WallPixel o;
    o.color = float4(saturate(float3(0.30, 0.26, 0.21) * light), float(128u + sky * 16u + sun * 4u + past) / 255.0);
    o.normal = float4(n * 0.5 + 0.5, 2.0 / 3.0);
    return o;
}
