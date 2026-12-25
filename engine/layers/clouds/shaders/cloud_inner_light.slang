// Light inside a cloud after many scatterings (shade-truth), the two terms cl_light needs besides
// the direct beam. Physics tests: tests/inner_light.rs. Fitted and checked against a path-traced
// reference of the drawn field (examples/sky_truth.rs), itself checked against DISORT slabs.

static const float CL_INNER_PI = 3.14159265;

// Mean radiance inside a cloud lit by the sky above (irradiance e_up) and the ground below (e_dn);
// hn: height in the layer, 0 base to 1 top. A cloud does not absorb, so with the same light from
// both sides it must equal its surroundings (e / pi) at every height: a white cloud in a white
// room is invisible. The side facing a source gets three quarters of its light from there.
float3 cl_inner_ambient(float3 e_up, float3 e_dn, float hn)
{
    return lerp(1.5 * e_dn + 0.5 * e_up, 0.5 * e_dn + 1.5 * e_up, clamp(hn, 0.0, 1.0)) / (2.0 * CL_INNER_PI);
}

// Share of the sunlight scattered at a point of extinction sigma (1/m) that scatters again nearby
// and joins the diffuse light: the chance of another droplet or crystal within 250 m. It follows
// from optical depth, not from density against a reference cumulus: ice and mixed cloud is ten
// times thinner per metre than cumulus and as opaque through its depth.
float cl_scatter_again(float sigma)
{
    return 1.0 - exp(-250.0 * sigma);
}
