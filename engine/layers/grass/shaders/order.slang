// Far-to-near drawing order for grass.draw (ADR 0024 follow-up, scout-antialias).
//
// Blades are blended by their coverage and write depth. If the near one of two overlapping
// blades is drawn first, its half-covered edge pixels lock the depth, the far blade fails the
// test and the dark ground shows through the edge. The far one first gives the right "over".
// So each bucket's clumps are drawn far to near: a counting sort by log distance, BINS per
// bucket (2.8% of the distance each), on top of the append-ordered list grass.place writes.

struct Clump
{
    float4 pos; // xyz: camera-relative root (m)
    uint4 info;
};

static const uint BUCKETS = 4u;
static const uint CAPACITY = 262144u; // src/lib.rs CAPACITY
static const uint BINS = 256u;        // src/order.rs BINS

[[vk::binding(0, 0)]] StructuredBuffer<Clump> clumps;
[[vk::binding(1, 0)]] StructuredBuffer<uint> args;     // BUCKETS x (vertices, instances, 0, 0)
[[vk::binding(2, 0)]] RWStructuredBuffer<uint> order;  // BUCKETS x CAPACITY: clump index in its bucket
[[vk::binding(3, 0)]] RWStructuredBuffer<uint> bins;   // BUCKETS x BINS
[[vk::binding(4, 0)]] RWStructuredBuffer<uint> groups; // indirect dispatch
[[vk::binding(5, 0)]] ConstantBuffer<uint4> mode;      // x: 1 far first, 0 as placed, 2 near first (checks)

uint bin_of(float3 p)
{
    if (mode.x == 0u)
        return 0u;
    uint near = uint(clamp(log2(max(length(p), 0.25)) * 25.0 + 50.0, 0.0, float(BINS) - 1.0)); // 0.25 m to 285 m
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
        InterlockedAdd(bins[b * BINS + bin_of(clumps[b * CAPACITY + k].pos.xyz)], 1u);
}

// Counts to first slots.
[shader("compute")]
[numthreads(4, 1, 1)]
void order_scan_cs(uint3 tid : SV_DispatchThreadID)
{
    uint sum = 0u;
    for (uint i = 0u; i < BINS; i++)
    {
        uint n = bins[tid.x * BINS + i];
        bins[tid.x * BINS + i] = sum;
        sum += n;
    }
}

[shader("compute")]
[numthreads(256, 1, 1)]
void order_place_cs(uint3 tid : SV_DispatchThreadID)
{
    uint b, k;
    if (clump_at(tid.x, b, k))
    {
        uint slot;
        InterlockedAdd(bins[b * BINS + bin_of(clumps[b * CAPACITY + k].pos.xyz)], 1u, slot);
        order[b * CAPACITY + slot] = k;
    }
}
