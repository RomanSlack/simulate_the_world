// Foliage lobes of a crown, shared by the leaves (near.slang) and the ray-traced crowns
// (shrubs.slang), so a crown keeps its shape where one form hands over to the other.

static const uint OAK_LOBES = 11u;

// Lobe k of n in the unit crown box (xy radius 1, z 0 ground to 1 top): centre and radius (the
// vertical radius is LOBE_FLAT of it). Lobes sit in golden-angle order around the axis, higher
// near it. h0: three hashes of the crown; the lobes step through them by an R3 sequence.
static const float LOBE_FLAT = 0.62;
float4 crown_lobe(float3 h0, uint k, uint n, uint kind)
{
    float3 h = frac(h0 + float(k) * float3(0.8191725, 0.6710436, 0.5497005));
    float r = sqrt((float(k) + 0.5) / float(n)) * 0.72;
    float a = 2.399963 * float(k) + 6.2831853 * h0.z + 0.8 * (h.x - 0.5);
    float top = sqrt(max(1.0 - r * r * 0.95, 0.05));
    float R = kind == 0u ? 0.34 + 0.12 * h.y : 0.26 + 0.12 * h.y;
    // foliage reaches the ground at the rim (thicket mantle, sagebrush mounds)
    float z = kind == 0u ? lerp(0.16, 0.80, top) * (0.75 + 0.45 * h.z) : lerp(0.06, 0.70, top) * (0.75 + 0.45 * h.z);
    return float4(r * cos(a), r * sin(a), min(z, 1.0 - LOBE_FLAT * R), R); // the top lobe ends at the crown height
}
