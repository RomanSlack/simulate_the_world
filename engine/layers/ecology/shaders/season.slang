// Leaf season of a mountain broadleaf clone (proposed ADR 0113). `traits` is the clone's
// trait word (clones.rs): bits 0..8 phenology, 8..16 autumn hue. Days are day of year at
// about 2,500 m in the Wasatch: leaf-out late May to mid June, colour from mid September,
// leaf fall through mid October. Autumn is fitted to 30 m satellite data by the autumn lane
// (proposed ADR 0130, phenology.rs): aspen and maple turn around day 268.5, clones spread about
// 12 days either side, leaves fall 8 to 42 days after (maple 0 to 38). Leaf-out is an estimate.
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
    float early = float(traits & 255u) / 255.0 - 0.5;
    float day = doy - early * 18.0, turn = doy - early * 24.0 - 268.5;
    float hue = float((traits >> 8u) & 255u) / 255.0;
    s.keep = smoothstep(143.0, 158.0, day) * (kind == 1u ? 1.0 - smoothstep(0.0, 38.0, turn) : 1.0 - smoothstep(8.0, 42.0, turn));
    s.fresh = 1.0 - smoothstep(160.0, 195.0, day);
    s.turned = smoothstep(-8.0, 8.0, turn);
    float red = kind == 1u ? 0.55 + 0.45 * hue : smoothstep(0.80, 0.97, hue) * (kind == 0u ? 0.7 : 0.4);
    // Gold: between measured turning and full yellow leaves (docs/research/measured-optics.md,
    // autumn_aspen_*); transmittance is an estimate that keeps R + T under 0.95. Aspens turn
    // light orange at most, maples red.
    s.refl = lerp(float3(0.47, 0.310, 0.025), kind == 0u ? float3(0.46, 0.190, 0.030) : float3(0.36, 0.075, 0.035), red);
    s.trans = lerp(float3(0.42, 0.280, 0.008), kind == 0u ? float3(0.42, 0.150, 0.008) : float3(0.24, 0.030, 0.008), red);
    return s;
}
