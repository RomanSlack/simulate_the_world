// Leaf season of a mountain broadleaf clone (proposed ADR 0113). `traits` is the clone's
// trait word (clones.rs): bits 0..8 phenology, 8..16 autumn hue. Days are day of year at
// about 2,500 m in the Wasatch: leaf-out late May to mid June, colour from mid September,
// leaf fall through mid October. The days are estimates, not fitted to data; for a measured
// record see Meier, Brown, Evelsizer and Vogelmann 2015 (doi 10.1016/j.ecolind.2014.05.033).
struct Season
{
    float keep;   // share of the leaves on the tree
    float fresh;  // 1 newly opened, 0 mature
    float turned; // 0 green, 1 full colour (mean of the crown)
    float3 refl;  // full colour: reflectance
    float3 trans; // and transmittance
};

// kind 0: aspen, gold with a few orange clones; 1: maple, red; 2: birch and cherry
Season leaf_season(uint traits, float doy, uint kind)
{
    Season s;
    float day = doy - (float(traits & 255u) / 255.0 - 0.5) * 18.0;
    float hue = float((traits >> 8u) & 255u) / 255.0;
    float early = kind == 1u ? 6.0 : 0.0;
    s.keep = smoothstep(143.0, 158.0, day) * (1.0 - smoothstep(277.0 + early, 291.0 + early, day));
    s.fresh = 1.0 - smoothstep(160.0, 195.0, day);
    s.turned = smoothstep(256.0 - early, 272.0 - early, day);
    float red = kind == 1u ? 0.55 + 0.45 * hue : smoothstep(0.80, 0.97, hue) * (kind == 0u ? 0.7 : 0.4);
    // Gold: between measured turning and full yellow leaves (docs/research/measured-optics.md,
    // autumn_aspen_*); transmittance is an estimate that keeps R + T under 0.95. Aspens turn
    // light orange at most, maples red.
    s.refl = lerp(float3(0.47, 0.310, 0.025), kind == 0u ? float3(0.46, 0.190, 0.030) : float3(0.36, 0.075, 0.035), red);
    s.trans = lerp(float3(0.42, 0.280, 0.008), kind == 0u ? float3(0.42, 0.150, 0.008) : float3(0.24, 0.030, 0.008), red);
    return s;
}
