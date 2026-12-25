// Half-resolution shading with a guided upsample (ADR 0308). CPU twin and tests: src/halfres.rs.
//
// A term is shaded on one pixel of every 2 x 2 (half_pick: another one each frame, so four frames
// visit them all and TAA joins them). Its target is Rgba16Float at half size: rgb the value, a the
// key of the pixel it was shaded on (half_key), so the upsample reads one texture. A full-size
// pixel then averages the TAPS x TAPS half texels around it, each weighted by half_weight.
//
// The key is the view distance in metres, negative for the second group (leaves, blades and stems
// against ground and rock). A sample more than 1 / HALF_DEPTH_SHARPNESS off in distance counts for
// little, one of the other group for almost nothing, while any sample fits.

static const float HALF_KEY_NONE = 65504.0;       // sky, or farther than half floats reach
static const float HALF_DEPTH_SHARPNESS = 60.0;
static const float HALF_FLOOR_SAME = 1e-2;          // same group at another distance: receding ground skips rows
static const float HALF_FLOOR_OTHER = 1e-4;         // keeps a pixel without any sample of its group defined

// Pixel of `size` that half texel `h` is shaded on in `frame`.
uint2 half_pick(uint2 h, uint frame, uint2 size)
{
    uint k = frame & 3u;
    uint2 o = uint2((k == 1u || k == 2u) ? 1u : 0u, (k == 1u || k == 3u) ? 1u : 0u);
    return min(2u * h + o, size - 1u);
}

float half_key(float view_m, bool second)
{
    if (!(view_m < HALF_KEY_NONE))
        return HALF_KEY_NONE;
    return second ? -view_m : view_m;
}

float half_weight(float own, float key)
{
    if (key == HALF_KEY_NONE)
        return 0.0;
    if (own * key <= 0.0)
        return HALF_FLOOR_OTHER;
    return saturate(1.0 - abs(key / own - 1.0) * HALF_DEPTH_SHARPNESS) + HALF_FLOOR_SAME;
}

// First half texel of the window of `taps` x `taps` around full-size pixel `px`.
int2 half_first(int2 px, int taps)
{
    return (taps & 1) == 0 ? (px + (px & 1)) / 2 - taps / 2 : px / 2 - taps / 2;
}
