// Far-to-near drawing order for grass.draw (ADR 0024 follow-up, scout-antialias).
//
// Blades are blended by their coverage and write depth. If the near one of two overlapping
// blades is drawn first, its half-covered edge pixels lock the depth, the far blade fails the
// test and the dark ground shows through the edge. The far one first gives the right "over".
// So each bucket's clumps are drawn far to near: a counting sort by log distance, BINS per
// bucket (0.35% of the distance each), on top of the list grass.place appends. That list's own
// order changes from frame to frame (atomic append), which alone made the still field flicker:
// only clumps in one bin still swap.

struct Clump
{
    float4 pos; // xyz: camera-relative root (m)
    uint4 info;
};

static const uint BUCKETS = 4u;
static const uint CAPACITY = 262144u; // src/lib.rs CAPACITY
static const uint BINS = 2048u;       // src/order.rs BINS

[[vk::binding(0, 0)]] StructuredBuffer<Clump> clumps;
[[vk::binding(1, 0)]] RWStructuredBuffer<uint> args;   // BUCKETS x (vertices, clumps, 0, 0), then BUCKETS x indexed draw
[[vk::binding(2, 0)]] RWStructuredBuffer<uint> order;  // BUCKETS x CAPACITY: clump index in its bucket, group << 18
[[vk::binding(3, 0)]] RWStructuredBuffer<uint> bins;   // BUCKETS x BINS
[[vk::binding(4, 0)]] RWStructuredBuffer<uint> groups; // indirect dispatch
[[vk::binding(5, 0)]] ConstantBuffer<uint4> mode;      // x: 1 far first, 0 as placed, 2 near first (checks)

// Drawn instances of a clump: groups of 8 blades (6 for the far tufts), as many as it keeps.
uint groups_of(uint b, Clump c)
{
    uint sp = c.info.x & 0xffu;
    uint n = sp == 129u ? 64u : ((c.info.x >> 8u) & 0xffu) + ((c.info.x >> 16u) & 0xffu); // 129: a fallen bole
    return b == 3u ? 1u : (min(n, b == 0u ? 128u : b == 1u ? 64u : 16u) + 7u) / 8u; // at most BUCKET_BLADES
}

uint bin_of(float3 p)
{
    if (mode.x == 0u)
        return 0u;
    uint near = uint(clamp(log2(max(length(p), 0.25)) * 200.0 + 400.0, 0.0, float(BINS) - 1.0)); // 0.25 m to 285 m
    return mode.x == 2u ? near : BINS - 1u - near;
}

// Thread to (bucket, clump): the buckets' lists one after the other.
bool clump_at(uint i, out uint b, out uint k)
{
    b = 0u;
    k = i;
    for (uint q = 0u; q < BUCKETS - 1u; q++)
    {
        uint n = args[q * 4u + 1u];
        if (b == q && k >= n)
        {
            k -= n;
            b = q + 1u;
        }
    }
    return k < args[b * 4u + 1u];
}

[shader("compute")]
[numthreads(256, 1, 1)]
void order_start_cs(uint3 tid : SV_DispatchThreadID)
{
    if (tid.x < BUCKETS * BINS)
        bins[tid.x] = 0u;
    if (tid.x == 0u)
    {
        uint n = args[1] + args[5] + args[9] + args[13];
        groups[0] = (n + 255u) / 256u;
        groups[1] = 1u;
        groups[2] = 1u;
    }
}

[shader("compute")]
[numthreads(256, 1, 1)]
void order_count_cs(uint3 tid : SV_DispatchThreadID)
{
    uint b, k;
    if (clump_at(tid.x, b, k))
    {
        Clump c = clumps[b * CAPACITY + k];
        InterlockedAdd(bins[b * BINS + bin_of(c.pos.xyz)], groups_of(b, c));
    }
}

groupshared uint runs[256];

// Counts to first slots.
[shader("compute")]
[numthreads(256, 1, 1)]
void order_scan_cs(uint3 gid : SV_GroupID, uint t : SV_GroupIndex)
{
    // one group per bucket, each thread a run of bins
    const uint RUN = BINS / 256u;
    uint base = gid.x * BINS + t * RUN;
    uint sum = 0u;
    uint i;
    for (i = 0u; i < RUN; i++)
        sum += bins[base + i];
    runs[t] = sum;
    GroupMemoryBarrierWithGroupSync();
    // More groups than places: the first, farthest ones start below zero (they wrap, and
    // order_place_cs skips them), so the blades at the camera keep theirs.
    uint total = 0u;
    for (i = 0u; i < 256u; i++)
        total += runs[i];
    sum = min(total, CAPACITY) - total;
    for (i = 0u; i < t; i++)
        sum += runs[i];
    for (i = 0u; i < RUN; i++)
    {
        uint n = bins[base + i];
        bins[base + i] = sum;
        sum += n;
    }
    if (t == 255u)
        args[BUCKETS * 4u + gid.x * 5u + 1u] = sum;
}

[shader("compute")]
[numthreads(256, 1, 1)]
void order_place_cs(uint3 tid : SV_DispatchThreadID)
{
    uint b, k;
    if (clump_at(tid.x, b, k))
    {
        Clump c = clumps[b * CAPACITY + k];
        uint n = groups_of(b, c), slot;
        InterlockedAdd(bins[b * BINS + bin_of(c.pos.xyz)], n, slot);
        for (uint g = 0u; g < n; g++)
            if (slot + g < CAPACITY)
                order[b * CAPACITY + slot + g] = k | (g << 18u);
    }
}
