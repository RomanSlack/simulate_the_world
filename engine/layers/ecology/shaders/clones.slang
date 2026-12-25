// Quaking aspen clones: GPU twin of layers/ecology/src/clones.rs (proposed ADR 0113), and the
// seasonal state of a clone. Needs pcg4d (procgen.slang).

uint4 clone_hash(uint face, uint i, uint j, uint stream)
{
    return pcg4d(uint4(face | (stream << 8u), i, j, 0x4153504eu));
}

int clone_noise(uint face, uint x, uint y, uint shift, uint stream)
{
    uint ci = x >> shift, cj = y >> shift;
    uint fx = (x >> (shift - 6u)) & 63u, fy = (y >> (shift - 6u)) & 63u;
    uint a = clone_hash(face, ci, cj, stream).x & 1023u;
    uint b = clone_hash(face, ci + 1u, cj, stream).x & 1023u;
    uint c = clone_hash(face, ci, cj + 1u, stream).x & 1023u;
    uint d = clone_hash(face, ci + 1u, cj + 1u, stream).x & 1023u;
    return int((a * (64u - fx) * (64u - fy) + b * fx * (64u - fy) + c * (64u - fx) * fy + d * fx * fy) >> 12u);
}

// x traits, y 1 where the clone holds a grove
uint2 clone_at(uint face, uint i, uint j)
{
    uint px = i >> 4u, py = j >> 4u;
    int x = int(px) + (((clone_noise(face, px, py, 9u, 1u) - 512) * 5) >> 3) + ((clone_noise(face, px, py, 7u, 2u) - 512) >> 2);
    int y = int(py) + (((clone_noise(face, px, py, 9u, 3u) - 512) * 5) >> 3) + ((clone_noise(face, px, py, 7u, 4u) - 512) >> 2);
    int ci = x >> 11, cj = y >> 11;
    int best = 0x7fffffff;
    uint4 own = uint4(0u, 0u, 0u, 0u);
    for (int k = 0; k < 9; k++)
    {
        int a = ci + (k % 3) - 1, b = cj + (k / 3) - 1;
        uint4 h = clone_hash(face, uint(a), uint(b), 0u);
        int dx = (a << 11) + int(h.x & 2047u) - x, dy = (b << 11) + int((h.x >> 11u) & 2047u) - y;
        int d = dx * dx + dy * dy - int((h.y & 1023u) * 900u);
        if (d < best)
        {
            best = d;
            own = h;
        }
    }
    return uint2(own.z, (own.w >> 24u) < 200u ? 1u : 0u);
}

bool aspen_edge(uint face, uint i, uint j, uint share)
{
    uint x = i >> 4u, y = j >> 4u;
    int n = (clone_noise(face, x, y, 10u, 5u) + clone_noise(face, x, y, 8u, 6u)) >> 4;
    return int(share) >= 64 + n;
}
