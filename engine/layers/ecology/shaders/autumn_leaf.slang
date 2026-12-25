// One leaf of a plant drawn leaf by leaf (proposed ADR 0130), on autumn.slang's plant.
#include "autumn.slang"

struct AutumnLeaf
{
    bool on;      // still on the plant
    float turned; // 0 green, 1 full colour
    float3 refl;  // full colour: reflectance
    float3 trans; // and transmittance
};

// `plant` and `hue`: the plant's uniform numbers; `bough`: its part's lead over the rest, about
// -0.5 to 0.5; `leaf`: three uniform numbers of the leaf.
AutumnLeaf autumn_leaf(uint kind, float doy, float elevation_m, float plant, float hue, float bough, float3 leaf)
{
    AutumnLeaf a;
    a.on = true;
    a.turned = 0.0;
    a.refl = float3(0.0, 0.0, 0.0);
    a.trans = float3(0.0, 0.0, 0.0);
    if (kind == AUT_NONE || doy < AUT_WINDOW.x || doy > AUT_WINDOW.y)
        return a;
    float days = doy - autumn_turn_day(kind, elevation_m, 0.0, 0.0) + (plant * 2.0 - 1.0) * 10.0;
    // Leaves on the ground still look turned to the satellite. Oak stems counted in Red Butte were half
    // bare on day 291, SD 6 (docs/research/species/gambel-oak.md): six days before the canopy's curve.
    float lead = kind == AUT_OAK ? 6.0 : 0.0;
    a.on = leaf.x < autumn_leaf_share(autumn_plant(kind, days + lead + 5.0 * bough, hue).keep);
    // A leaf turns within a week; the leaves of one plant spread over two.
    float d = days + 9.0 * bough + (leaf.y - 0.5) * 9.0;
    a.turned = smoothstep(-3.0, 3.0, d);
    float h = saturate(autumn_hue(kind, hue) + (leaf.z - 0.5) * 0.5);
    a.refl = lerp(AUT_LEAF0[kind], AUT_LEAF1[kind], h);
    // Half turned leaves pass through yellow-green, late ones dry to brown.
    a.refl = lerp(float3(0.326, 0.280, 0.031) * (kind == AUT_MAPLE ? 0.6 : 0.9), a.refl, smoothstep(-1.0, 5.0, d));
    float dry = smoothstep(14.0, 30.0, d + 8.0 * (leaf.z - 0.5));
    a.refl = lerp(a.refl, float3(0.227, 0.157, 0.096), 0.75 * dry);
    a.trans = lerp(autumn_leaf_trans(a.refl), a.refl * float3(0.30, 0.25, 0.18), dry);
    return a;
}
