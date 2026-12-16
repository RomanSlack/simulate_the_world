// Fixed-step determinism probe (core-coords-0006): the loop of
// `time::determinism::run_cpu` (src/time.rs), run by one GPU thread with
// 32-bit integers only (64-bit ticks as a carry pair, residues advanced
// incrementally, fixed-point phases by long division) and f32 additions and
// multiplications marked `precise` (no fused multiply-add). Writes the final
// 32-bit FNV-1a hash, the hash of the integer words alone, and the final
// oscillator bits (x0, v0, ..., x3, v3).

struct Params
{
    uint start_lo;   // SimTime ticks, low and high 32 bits (two's complement)
    uint start_hi;
    uint steps;
    uint pad;
    uint4 residues;  // start mod PERIODS[k]
};

[[vk::binding(0, 0)]] ConstantBuffer<Params> params;
[[vk::binding(1, 0)]] RWStructuredBuffer<uint> result;

static const uint STEP_US = 10000;
static const uint PERIODS[4] = { 10000, 3333333, 600000000, 4000000000 };

uint mix(uint h, uint w)
{
    return (h ^ w) * 16777619u;
}

// floor(r * 2^32 / p) for r < p, by restoring long division.
uint phase_q32(uint r, uint p)
{
    uint rem = r;
    uint q = 0;
    for (int b = 31; b >= 0; b--)
    {
        uint carry = rem >> 31;
        rem = rem << 1;
        if (carry != 0u || rem >= p)
        {
            rem = rem - p;
            q = q | (1u << uint(b));
        }
    }
    return q;
}

[shader("compute")]
[numthreads(1, 1, 1)]
void cs_main()
{
    uint h = 2166136261u;
    uint hi_int = 2166136261u; // integer words only
    precise float x[4] = { 0.25, 0.25, 0.25, 0.25 };
    precise float v[4] = { 0.0, 0.0, 0.0, 0.0 };
    uint lo = params.start_lo, hi = params.start_hi;
    uint r[4] = { params.residues.x, params.residues.y, params.residues.z, params.residues.w };
    for (uint s = 0; s < params.steps; s++)
    {
        uint nlo = lo + STEP_US;
        if (nlo < lo)
            hi = hi + 1u;
        lo = nlo;
        h = mix(h, lo);
        h = mix(h, hi);
        hi_int = mix(mix(hi_int, lo), hi);
        for (int k = 0; k < 4; k++)
        {
            uint p = PERIODS[k];
            uint rk = r[k] + STEP_US;
            if (rk >= p)
                rk = rk - p;
            r[k] = rk;
            uint q = phase_q32(rk, p);
            precise float f = float(q >> 8) * (1.0 / 16777216.0) - 0.5;
            precise float vd = v[k] * 0.999755859375;
            precise float fx = (f - x[k]) * 0.001953125;
            v[k] = vd + fx;
            precise float dx = v[k] * 0.03125;
            x[k] = x[k] + dx;
            h = mix(h, rk);
            h = mix(h, q);
            hi_int = mix(mix(hi_int, rk), q);
            h = mix(h, asuint(x[k]));
            h = mix(h, asuint(v[k]));
        }
    }
    result[0] = h;
    result[1] = hi_int;
    for (int k = 0; k < 4; k++)
    {
        result[2 + 2 * k] = asuint(x[k]);
        result[3 + 2 * k] = asuint(v[k]);
    }
}
