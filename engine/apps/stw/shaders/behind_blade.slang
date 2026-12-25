// The nearest pixel beside a blade that shows what stands behind it (grass coverage 0 and a
// surface well behind the blade, or sky): xy its offset, z 1 when found. A blade's own pixel
// knows only the blade's depth. Constant trip count, no early exit. Needs vis_depth and
// grass_surface in scope.
int3 behind_blade(int2 px, int2 size, float blade_depth)
{
    static const int2 at[12] = { int2(-2, 0), int2(2, 0), int2(-4, 0), int2(4, 0), int2(0, -3), int2(-7, 0),
                                 int2(7, 0), int2(0, -6), int2(-11, 0), int2(11, 0), int2(0, -11), int2(0, -18) };
    int3 found = int3(0, 0, 0);
    [loop] for (int k = 11; k >= 0; --k) // the last hit wins, so the nearest one stays
    {
        int2 q = clamp(px + at[k], int2(0, 0), size - 1);
        if (grass_surface.Load(int3(q, 0)).r <= 0.0 && vis_depth.Load(int3(q, 0)) < blade_depth * .5)
            found = int3(q - px, 1);
    }
    return found;
}
