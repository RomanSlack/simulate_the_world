// Aspen groves beyond the drawn trees (proposed ADR 0113): the clones trees-broadleaf plants,
// as canopy albedo and season. Same integer lattice, so the near grove and the far patch have
// one outline.
#include "../../../ecology/shaders/clones.slang"
#include "../../../ecology/shaders/season.slang"

struct AspenFar
{
    float grove;     // canopy share of the pixel that is aspen grove
    float3 season;   // colour of the canopy now over its June colour
};

// Aspen forest from above, linear Rec.709: `canopy_aspen`, one airborne spectrum (USGS splib07,
// docs/research/measured-optics.md).
static const float3 ASPEN_JUNE = float3(0.039, 0.042, 0.022);

AspenFar aspen_far(uint3 key, float share, float foot, float doy, float elevation_m)
{
    AspenFar a;
    float see = 1.0 - smoothstep(12.0, 45.0, foot);
    uint2 c = clone_at(key.x, key.y, key.z);
    float inside = aspen_edge(key.x, key.y, key.z, uint(share * 255.0 + 0.5)) && c.y != 0u ? 1.0 : 0.0;
    a.grove = lerp(share * 0.78, inside, see);
    Season s = leaf_season(c.x, doy, 0u, elevation_m);
    // A canopy of coloured leaves is darker than one leaf: gaps, shade and bark. The satellite
    // sees full gold at about 0.09, 0.05, 0.015 (autumn.slang, AUT_HUE0 and AUT_HUE1).
    float3 leaf = lerp(ASPEN_JUNE * lerp(float3(1.0, 1.0, 1.0), float3(1.15, 1.25, 0.95), s.fresh), s.refl * float3(0.21, 0.19, 0.90), s.turned);
    // Bare crowns in autumn stand over their own bright litter, as the satellite sees them; later pale bark.
    float3 bare = lerp(AUT_BARE[AUT_ASPEN], float3(0.150, 0.138, 0.118), doy < 200.0 ? 1.0 : smoothstep(315.0, AUT_WINDOW.y, doy));
    float3 now = lerp(bare, leaf, s.keep);
    // Light and dark clones.
    now *= 0.88 + 0.24 * float((c.x >> 24u) & 255u) / 255.0;
    // Crowns and the shade between them (about 4 and 12 m), gone once they are under a pixel.
    float fine = 1.0 - smoothstep(1.2, 3.5, foot), broad = 1.0 - smoothstep(4.0, 11.0, foot);
    float rough = fine * (float(clone_noise(key.x, key.y >> 4u, key.z >> 4u, 7u, 11u)) / 1023.0 - 0.5)
                + broad * (float(clone_noise(key.x, key.y >> 4u, key.z >> 4u, 9u, 12u)) / 1023.0 - 0.5);
    now *= exp(1.1 * rough);
    a.season = now / ASPEN_JUNE;
    return a;
}
