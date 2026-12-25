// Leaf season of a mountain broadleaf clone (proposed ADR 0113). `traits` is the clone's
// trait word (clones.rs): bits 0..8 phenology, 8..16 autumn hue. Days are day of year:
// leaf-out late May to mid June (an estimate, at about 2,500 m); autumn is autumn.slang's
// (proposed ADR 0130), the one function every plant turns by, moved by the clone's traits.
#include "autumn.slang"

struct Season
{
    float keep;   // share of the leaves on the tree
    float fresh;  // 1 newly opened, 0 mature
    float turned; // 0 green, 1 full colour (mean of the crown)
    float3 refl;  // full colour: reflectance
    float3 trans; // and transmittance
};

// kind 0: aspen, gold with a few orange clones; 1: maple, red; 2: birch and cherry
Season leaf_season(uint traits, float doy, uint kind, float elevation_m)
{
    Season s;
    uint k = kind == 0u ? AUT_ASPEN : kind == 1u ? AUT_MAPLE : AUT_RIPARIAN;
    float early = float(traits & 255u) / 255.0 - 0.5;
    float hue = float((traits >> 8u) & 255u) / 255.0;
    AutumnPlant a = autumn_plant(k, doy - 2.0 * AUT_SPREAD * early - autumn_turn_day(k, elevation_m, 0.0, 0.0), hue);
    float day = doy - early * 18.0;
    s.keep = smoothstep(143.0, 158.0, day) * a.keep;
    s.fresh = 1.0 - smoothstep(160.0, 195.0, day);
    s.turned = a.turned;
    s.refl = lerp(AUT_LEAF0[k], AUT_LEAF1[k], autumn_hue(k, hue));
    s.trans = autumn_leaf_trans(s.refl);
    return s;
}
