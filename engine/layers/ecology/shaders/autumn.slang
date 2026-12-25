// Autumn of the Wasatch's plants (proposed ADR 0130): the one shared phenology function. GPU twin
// of layers/ecology/src/phenology.rs. Pure arithmetic: no bindings, no noise, no loops.
//
// Fitted to HLS v2.0 at 30 m (2019 to 2024, 20 Jul to 25 Nov, 9,000 maple, 9,000 aspen, 5,500 oak
// pixels; tools/autumn_phenology.py, tools/autumn_curves.py, data/autumn_curves.csv). A place has a
// turn day by species, elevation and aspect; a plant turns up to 12 days either side of it. Colours
// are canopy means seen from above, so a stand of these plants averages to what the satellite saw.
#ifndef STW_AUTUMN
#define STW_AUTUMN

static const uint AUT_NONE = 0u;     // evergreen, bare or water: no autumn
static const uint AUT_ASPEN = 1u;
static const uint AUT_MAPLE = 2u;    // bigtooth maple
static const uint AUT_OAK = 3u;      // Gambel oak
static const uint AUT_RIPARIAN = 4u; // mountain streams: birch, alder, willow, dogwood
static const uint AUT_VALLEY = 5u;   // valley streams: cottonwood, box elder
static const uint AUT_HERB = 6u;     // grass, forbs and low shrubs: cured, not shed
static const uint AUT_KINDS = 7u;
static const float AUT_SPREAD = 12.0; // days a plant may turn before or after its place

// Day of year at 2,100 m on level ground, days per km of elevation, days per unit of the normal's
// south and east parts.
static const float4 AUT_DAY[7] = {
    float4(0.0, 0.0, 0.0, 0.0), float4(268.5, 3.7, 1.3, -1.7), float4(268.6, -9.0, 4.2, -4.0), float4(272.3, -8.1, 1.0, -1.9),
    float4(270.5, -5.1, 2.2, -4.1), float4(273.9, -14.0, 9.5, -2.1), float4(273.6, -10.0, 3.4, -1.6) };
// Canopy from above, linear Rec.709: summer; turned (two ends of the hue range); bare with its litter.
// Maple is its map unit with the unit's quarter of oak taken out.
static const float3 AUT_GREEN[7] = {
    float3(1.0, 1.0, 1.0), float3(0.0424, 0.0433, 0.0218), float3(0.0417, 0.0440, 0.0236), float3(0.0571, 0.0554, 0.0302),
    float3(0.0384, 0.0403, 0.0197), float3(0.0509, 0.0505, 0.0303), float3(0.0773, 0.0653, 0.0384) };
static const float3 AUT_HUE0[7] = {
    float3(1.0, 1.0, 1.0), float3(0.0870, 0.0420, 0.0130), float3(0.0730, 0.0200, 0.0075), float3(0.1150, 0.0550, 0.0240),
    float3(0.0620, 0.0330, 0.0080), float3(0.0500, 0.0370, 0.0060), float3(0.1013, 0.0690, 0.0338) };
static const float3 AUT_HUE1[7] = {
    float3(1.0, 1.0, 1.0), float3(0.0745, 0.0525, 0.0165), float3(0.0660, 0.0520, 0.0078), float3(0.0870, 0.0770, 0.0316),
    float3(0.0510, 0.0428, 0.0080), float3(0.0470, 0.0430, 0.0060), float3(0.1013, 0.0690, 0.0338) };
static const float3 AUT_BARE[7] = {
    float3(1.0, 1.0, 1.0), float3(0.0985, 0.0665, 0.0418), float3(0.0487, 0.0326, 0.0221), float3(0.1327, 0.0883, 0.0555),
    float3(0.0588, 0.0408, 0.0240), float3(0.0690, 0.0530, 0.0340), float3(0.1164, 0.0793, 0.0506) };
// Days after its own turn a plant starts and ends dropping its leaves.
static const float2 AUT_FALL[7] = {
    float2(1e6, 2e6), float2(8.0, 42.0), float2(0.0, 38.0), float2(8.0, 42.0), float2(0.0, 34.0), float2(2.0, 26.0), float2(4.0, 42.0) };
// One leaf: reflectance and transmittance at full colour, at the two ends of the hue range. Aspen
// is measured (docs/research/measured-optics.md); the red and russet leaves are estimates.
static const float3 AUT_LEAF0[7] = {
    float3(0.30, 0.20, 0.10), float3(0.44, 0.190, 0.020), float3(0.30, 0.045, 0.028), float3(0.25, 0.095, 0.040),
    float3(0.34, 0.150, 0.025), float3(0.44, 0.310, 0.022), float3(0.295, 0.201, 0.100) };
static const float3 AUT_LEAF1[7] = {
    float3(0.30, 0.20, 0.10), float3(0.51, 0.327, 0.013), float3(0.40, 0.230, 0.030), float3(0.28, 0.190, 0.070),
    float3(0.45, 0.320, 0.030), float3(0.47, 0.385, 0.030), float3(0.295, 0.201, 0.100) };

// Transmittance of a turned, still moist leaf (an estimate: no turned leaf was measured in transmission).
// A bright yellow leaf absorbs almost no red light: what it does not reflect goes through.
float3 autumn_leaf_trans(float3 refl) { return refl * float3(lerp(0.72, 0.86, smoothstep(0.35, 0.50, refl.r)), 0.62, 0.45); }

// World days with an autumn of their own (CPU twin: phenology.rs AUTUMN).
static const float2 AUT_WINDOW = float2(234.0, 335.0);

// Share of the single leaves left where the satellite still sees `keep` of the canopy: leaves hide
// each other (Beer's law through a crown of 1.5 extinction lengths), so half the cover is a third of them.
float autumn_leaf_share(float keep) { return -log(1.0 - 0.7769 * saturate(keep)) / 1.5; }

struct AutumnPlant
{
    float turned; // 0 green, 1 full colour
    float keep;   // share of the leaves on the plant
    float green;  // share of the canopy that still shows its summer colour
    float3 rest;  // what the other share shows (turned leaves, twigs, litter), times that share,
                  // per unit of the canopy's summer luminance
};

// A canopy or ground of reflectance `summer` now. The satellite's autumn colour at the brightness
// this plant had: a ratio to the mean summer canopy would keep a deep green plant green.
float3 autumn_over(float3 summer, float3 rest, float green)
{
    return summer * green + rest * dot(summer, float3(0.2126, 0.7152, 0.0722));
}

// Day of year the plants of `kind` turn at a place. `south` and `east`: parts of the slope's unit normal.
float autumn_turn_day(uint kind, float elevation_m, float south, float east)
{
    float4 c = AUT_DAY[kind];
    return c.x + c.y * (clamp(elevation_m, 1200.0, 3300.0) * 0.001 - 2.1) + c.z * clamp(south, -0.6, 0.6) + c.w * clamp(east, -0.6, 0.6);
}

// 0 the red end, 1 the yellow end, from a uniform number. Most aspen clones are yellow; maples of a
// stand are close to one red (the width is an estimate, the mean is the satellite's).
float autumn_hue(uint kind, float u)
{
    return kind == AUT_ASPEN ? 1.0 - smoothstep(0.78, 0.98, u) : kind == AUT_MAPLE ? lerp(0.5, u, 0.35) : u;
}

// One plant `days` after its own turn day; `u` in 0..1 picks its hue.
AutumnPlant autumn_plant(uint kind, float days, float u)
{
    AutumnPlant a;
    a.turned = kind == AUT_NONE ? 0.0 : smoothstep(-8.0, 8.0, days);
    a.keep = 1.0 - smoothstep(AUT_FALL[kind].x, AUT_FALL[kind].y, days);
    a.green = a.keep * (1.0 - a.turned);
    a.rest = (lerp(AUT_HUE0[kind], AUT_HUE1[kind], autumn_hue(kind, u)) * (a.keep * a.turned) + AUT_BARE[kind] * (1.0 - a.keep))
        / dot(AUT_GREEN[kind], float3(0.2126, 0.7152, 0.0722));
    return a;
}

// The same plant where its crown fills the pixel. The satellite's canopy colour is mixed with the soil,
// shade and evergreens between the crowns; a crown alone keeps that brightness and shows half of its
// leaves' own hue (the half is an estimate).
AutumnPlant autumn_crown(uint kind, float days, float u)
{
    float3 lum = float3(0.2126, 0.7152, 0.0722);
    AutumnPlant a = autumn_plant(kind, days, u);
    float h = autumn_hue(kind, u);
    float3 canopy = lerp(AUT_HUE0[kind], AUT_HUE1[kind], h), leaf = lerp(AUT_LEAF0[kind], AUT_LEAF1[kind], h);
    a.rest += (leaf * (dot(canopy, lum) / dot(leaf, lum)) - canopy) * (0.5 * a.keep * a.turned / dot(AUT_GREEN[kind], lum));
    return a;
}

// Mean of the plants whose turn days spread `spread` days around `days`; `w` 0..1 is how much of
// the hue range they cover around `u` (1: all of it).
AutumnPlant autumn_mean(uint kind, float days, float spread, float u, float w)
{
    AutumnPlant a = autumn_plant(kind, days - 0.8 * spread, lerp(u, 0.3, w));
    AutumnPlant b = autumn_plant(kind, days - 0.4 * spread, lerp(u, 0.9, w));
    AutumnPlant c = autumn_plant(kind, days, lerp(u, 0.5, w));
    AutumnPlant d = autumn_plant(kind, days + 0.4 * spread, lerp(u, 0.1, w));
    AutumnPlant e = autumn_plant(kind, days + 0.8 * spread, lerp(u, 0.7, w));
    a.turned = 0.2 * (a.turned + b.turned + c.turned + d.turned + e.turned);
    a.keep = 0.2 * (a.keep + b.keep + c.keep + d.keep + e.keep);
    a.green = 0.2 * (a.green + b.green + c.green + d.green + e.green);
    a.rest = 0.2 * (a.rest + b.rest + c.rest + d.rest + e.rest);
    return a;
}

// Grass and forbs between the plants, of summer reflectance `summer`: what was green in July cures.
float3 autumn_floor(float3 summer, float doy, float elevation_m)
{
    if (doy < AUT_WINDOW.x || doy > AUT_WINDOW.y)
        return summer;
    AutumnPlant m = autumn_mean(AUT_HERB, doy - autumn_turn_day(AUT_HERB, elevation_m, 0.0, 0.0), AUT_SPREAD, 0.5, 1.0);
    return lerp(summer, autumn_over(summer, m.rest, m.green), 1.0 - smoothstep(1.12, 1.42, summer.r / max(summer.g, 1e-5)));
}

// Broadleaf share of the evergreen part of a mixed mountain forest. The 30 m community map says "mixed
// conifer" where the July albedo shows either; aspen is about twice as bright as fir and spruce.
float autumn_aspen_share(float3 july, float elevation_m)
{
    float lum = dot(july, float3(0.2126, 0.7152, 0.0722));
    return smoothstep(0.033, 0.046, lum) * (1.0 - smoothstep(1.04, 1.20, july.r / max(july.g, 1e-4))) * smoothstep(1900.0, 2150.0, elevation_m);
}

// Rubber rabbitbrush flowers late: share of its shoot tips in gold flower. It opens in the last days
// of August and is in full gold through September and early October, a week earlier per 500 m up
// (USDA Fire Effects Information System: August to October); then the heads stand on as grey-tan
// seed. The flower's colour and the seed heads' are estimates.
static const float3 RABBITBRUSH_GOLD = float3(0.52, 0.36, 0.035);
static const float3 RABBITBRUSH_SEED = float3(0.34, 0.27, 0.165);
float2 rabbitbrush_bloom(float doy, float elevation_m, float u) // x in flower, y gone to seed
{
    float d = doy + (elevation_m - 1400.0) * 0.014 + (u - 0.5) * 16.0;
    float over = smoothstep(288.0, 304.0, d);
    return float2(smoothstep(238.0, 254.0, d) * (1.0 - over), over);
}

// season.ground alpha: kind and days since the turn in one half float (0: no autumn here).
float autumn_pack(uint kind, float days) { return kind == AUT_NONE ? 0.0 : float(kind) * 128.0 + clamp(days, -63.0, 63.0) + 64.0; }
uint autumn_unpack(float a, out float days)
{
    uint k = min(uint(max(a, 0.0) / 128.0), AUT_KINDS - 1u);
    days = a - float(k) * 128.0 - 64.0;
    return k;
}
#endif
