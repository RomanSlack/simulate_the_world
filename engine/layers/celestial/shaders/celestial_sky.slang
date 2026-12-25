// Pass celestial.sky (celestial-0007): top-of-atmosphere radiance of the Sun and Moon
// discs, the stars and the Milky Way, times the atmosphere's transmittance along the
// apparent (refracted) view direction, times pre_exposure, added into the sky pixels of
// color.hdr after atmosphere.composite. Three draws in one raster pass, additive blend:
//   disc_vs / disc_fs        2 instances (Sun, Moon), a screen quad around each disc
//   sky_vs / milky_way_fs    full-screen triangle, the Milky Way cube (skipped by day)
//   star_vs / star_fs        one 7 x 7 px quad per star (skipped by day)
//
// Units: W m^-2 sr^-1 per linear Rec.709 channel (spectral convention of `spectral.rs`).
// Directions: camera-relative world frame (ECEF axes, origin at the camera), as in
// frame.uniforms and the atmosphere's consumer set.

#define ATMOSPHERE_SET 1
#include "atmosphere_frame.slang"

struct CelestialGpu
{
    float4x4 inv_view_proj; // clip -> camera-relative world, column-major
    float4x4 view_proj;     // camera-relative world -> clip (reversed-Z infinite)
    float4 icrs_x;          // rows of the ICRS (epoch) -> world rotation, xyz
    float4 icrs_y;
    float4 icrs_z;
    float4 aberration;      // xyz: observer velocity / c (annual + diurnal), world frame; w: star sigma (px)
    float4 up;              // xyz: geodetic up at the camera; w: refraction scale (P/101 kPa x 283 K/T), ~0 in space
    float4 forward;         // xyz: camera forward; w: unused
    float4 pix;             // x, y: pixel size in tangent units (pixel solid angle = x y cos^3 off-axis); z, w: width, height
    float4 sun;             // xyz: unit direction to the Sun's centre (true, topocentric); w: angular radius (rad)
    float4 sun_poly[6];     // rgb: radiance polynomial in mu, coefficient k (W m^-2 sr^-1), Neckel and Labs limb darkening
    float4 moon;            // xyz: unit direction to the Moon's centre; w: angular radius (rad)
    float4 moon_sun;        // xyz: unit direction from the Moon to the Sun
    float4 moon_k;          // rgb: Lommel-Seeliger radiance scale: L = k mu0 / (mu0 + mu)
    float4 misc;            // x: pre_exposure; y: 1 / Milky Way storage scale; z: output clamp; w: zenith airglow
    uint4 counts;           // x: star count
    float4 phase;
    float4 amplitude;
};

[[vk::binding(0, 0)]] ConstantBuffer<CelestialGpu> cel;
// celestial.stars: per star, xyz ICRS unit vector propagated to the epoch, rgb
// irradiance at the top of the atmosphere (W m^-2 per channel).
struct StarGpu
{
    float4 dir;
    float4 rgb;
};
[[vk::binding(1, 0)]] StructuredBuffer<StarGpu> stars;
[[vk::binding(2, 0)]] TextureCube<float4> milky_way; // ICRS, radiance x storage scale
[[vk::binding(3, 0)]] SamplerState linear_sampler;
[[vk::binding(4, 0)]] Texture2D<float> depth;        // vis.depth, reversed Z: 0 = sky

static const float ARCMIN = 2.908882086657216e-4;

// ---- geometry ----

float3 pixel_dir(float2 pos)
{
    float2 ndc = float2(pos.x / cel.pix.z * 2.0 - 1.0, 1.0 - pos.y / cel.pix.w * 2.0);
    float4 wp = mul(cel.inv_view_proj, float4(ndc, 1.0, 1.0));
    return normalize(wp.xyz / wp.w);
}

// Elevation of `d` above the plane normal to `up`, and the unit tangent towards the
// zenith (zero at the zenith). atan2 of (sin, |cross|) keeps precision near the zenith.
float elevation(float3 d, out float3 t)
{
    float3 up = cel.up.xyz;
    float sh = dot(d, up);
    float ch = length(cross(d, up));
    t = ch > 1e-7 ? (up - d * sh) / ch : float3(0.0, 0.0, 0.0);
    return atan2(sh, ch);
}

// Refraction (radians) as a function of the true elevation, Saemundsson 1986 (Sky and
// Telescope 72, 70), and of the apparent elevation, Bennett 1982 (J. Navigation 35,
// 255), each with Meeus' constant that makes it zero at the zenith. Both at 101.0 kPa
// and 10 C, scaled by cel.up.w. Elevations below -1 deg are clamped (the formulas
// diverge near -4.4 deg). Mirrors src/refraction.rs.
float refraction_true(float h)
{
    float hd = max(degrees(h), -1.0);
    return max(1.02 / tan(radians(hd + 10.3 / (hd + 5.11))) + 0.0019279, 0.0) * ARCMIN * cel.up.w;
}

float refraction_apparent(float h)
{
    float hd = max(degrees(h), -1.0);
    return max(1.0 / tan(radians(hd + 7.31 / (hd + 4.4))) + 0.0013515, 0.0) * ARCMIN * cel.up.w;
}

// True direction -> apparent (lifted towards the zenith).
float3 refract_up(float3 d)
{
    float3 t;
    float h = elevation(d, t);
    float r = refraction_true(h);
    return d * cos(r) + t * sin(r);
}

// Apparent direction -> true: Bennett's estimate, then three fixed-point steps of
// h_true = h_app - R_true(h_true), so discs and the Milky Way invert exactly the
// refraction the stars get (Bennett alone differs by up to 0.4 arcmin near the horizon).
float3 refract_down(float3 d)
{
    float3 t;
    float h = elevation(d, t);
    float ht = h - refraction_apparent(h);
    ht = h - refraction_true(ht);
    ht = h - refraction_true(ht);
    ht = h - refraction_true(ht);
    float r = h - ht;
    return d * cos(r) - t * sin(r);
}

// Transmittance from the camera to space along `dir` (the apparent direction: the ray
// the light arrives on), from the atmosphere's published LUT functions; 0 when the
// atmosphere's ground sphere is in the way (which also hides the sky below the limb at
// B0). Mirrors `sun_radiance` in atmosphere_frame.slang with the sun replaced by `dir`.
float3 transmittance_to_space(float3 dir)
{
    float b = atmo.radii.x;
    float top_h = atmo.radii.y - b;
    float h = max(atmo_frame.cam.x, 0.0);
    float mu = dot(dir, atmo_frame.up.xyz);
    if (h >= top_h)
    {
        float r = b + h;
        if (mu >= 0.0)
            return float3(1.0, 1.0, 1.0);
        float top = atmo.radii.y;
        float disc_top = r * r * (mu * mu - 1.0) + top * top;
        if (disc_top < 0.0)
            return float3(1.0, 1.0, 1.0);
        if (r * r * (mu * mu - 1.0) + b * b >= 0.0)
            return float3(0.0, 0.0, 0.0);
        float t = -r * mu - sqrt(disc_top);
        float mu_e = clamp((r * mu + t) / top, -1.0, 1.0);
        return transmittance_from_lut(atmo_transmittance_lut, atmo, top_h, mu_e);
    }
    float d;
    if (ground_hit_h(atmo, h, mu, d))
        return float3(0.0, 0.0, 0.0);
    return transmittance_from_lut(atmo_transmittance_lut, atmo, h, mu);
}

float3 finish(float3 radiance)
{
    return min(radiance * cel.misc.x, float3(cel.misc.z, cel.misc.z, cel.misc.z));
}

bool is_sky(float2 pos)
{
    return depth.Load(int3(int2(pos), 0)) <= 0.0;
}

// ---- discs ----

struct DiscOut
{
    float4 pos : SV_Position;
    nointerpolation uint body : BODY;
};

// Radiance (W m^-2 sr^-1) of body 0 (Sun) or 1 (Moon) along the true direction `d`.
float3 disc_radiance(uint body, float3 d)
{
    float4 c = body == 0 ? cel.sun : cel.moon;
    float3 off = d - c.xyz * dot(d, c.xyz);
    float rho = length(off) / sin(c.w);
    if (rho >= 1.0 || dot(d, c.xyz) <= 0.0)
        return float3(0.0, 0.0, 0.0);
    float mu = sqrt(max(1.0 - rho * rho, 0.0));
    if (body == 0)
    {
        float3 l = cel.sun_poly[5].rgb;
        [ForceUnroll]
        for (int k = 4; k >= 0; k--)
            l = l * mu + cel.sun_poly[k].rgb;
        return max(l, float3(0.0, 0.0, 0.0));
    }
    // Moon: a sphere seen from far away; normal of the visible point, Lommel-Seeliger.
    float3 e = rho > 1e-6 ? off / length(off) : float3(0.0, 0.0, 0.0);
    float3 n = e * rho - c.xyz * mu;
    float mu0 = dot(n, cel.moon_sun.xyz);
    if (mu0 <= 0.0)
        return float3(0.0, 0.0, 0.0);
    return cel.moon_k.rgb * (mu0 / (mu0 + mu));
}

[shader("vertex")]
DiscOut disc_vs(uint vid : SV_VulkanVertexID, uint iid : SV_VulkanInstanceID)
{
    DiscOut o;
    o.body = iid;
    float4 c = iid == 0 ? cel.sun : cel.moon;
    float3 a = refract_up(c.xyz);
    // Half size: the angular radius plus 3 pixels (refraction only flattens the disc).
    float half_t = tan(c.w) + 3.0 * max(cel.pix.x, cel.pix.y);
    float3 t1 = normalize(cross(a, abs(a.z) < 0.9 ? float3(0.0, 0.0, 1.0) : float3(1.0, 0.0, 0.0)));
    float3 t2 = cross(a, t1);
    // 6 vertices, 2 triangles: x bits 0b110010, y bits 0b101100.
    float2 q = float2(float((0x32u >> vid) & 1u), float((0x2Cu >> vid) & 1u)) * 2.0 - 1.0;
    float4 p = mul(cel.view_proj, float4(a + (t1 * q.x + t2 * q.y) * half_t, 0.0));
    // Any corner behind the camera: degenerate (the disc is at least ~90 deg off axis).
    bool behind = false;
    [ForceUnroll]
    for (int k = 0; k < 4; k++)
    {
        float2 qk = float2(float(k & 1), float(k >> 1)) * 2.0 - 1.0;
        behind = behind || mul(cel.view_proj, float4(a + (t1 * qk.x + t2 * qk.y) * half_t, 0.0)).w <= 0.0;
    }
    o.pos = behind ? float4(0.0, 0.0, 0.0, 1.0) : float4(p.xy, 0.0, p.w);
    return o;
}

[shader("fragment")]
float4 disc_fs(DiscOut i) : SV_Target0
{
    if (!is_sky(i.pos.xy))
        discard;
    float3 d_app = pixel_dir(i.pos.xy);
    float4 c = i.body == 0 ? cel.sun : cel.moon;
    float3 d = refract_down(d_app);
    float s = length(d - c.xyz * dot(d, c.xyz));
    float px = sqrt(cel.pix.x * cel.pix.y);
    float3 l;
    if (abs(s - sin(c.w)) < 1.5 * px)
    {
        // Edge pixel: 8 x 8 samples, so the disc integral is right at any size.
        l = float3(0.0, 0.0, 0.0);
        for (int y = 0; y < 8; y++)
            for (int x = 0; x < 8; x++)
                l += disc_radiance(i.body, refract_down(pixel_dir(i.pos.xy + (float2(x, y) + 0.5) / 8.0 - 0.5)));
        l *= 1.0 / 64.0;
    }
    else
        l = disc_radiance(i.body, d);
    if (all(l <= 0.0))
        discard;
    return float4(finish(l * transmittance_to_space(d_app)), 0.0);
}

// ---- Milky Way ----

struct SkyOut
{
    float4 pos : SV_Position;
};

[shader("vertex")]
SkyOut sky_vs(uint vid : SV_VulkanVertexID)
{
    float2 p = float2(float((vid << 1) & 2u), float(vid & 2u));
    SkyOut o;
    o.pos = float4(p * 2.0 - 1.0, 0.0, 1.0);
    return o;
}

// Length of the forward ray inside a sphere. Kilometres keep the
// difference between the two shell crossings well conditioned.
float chord(float radius, float impact2, float along)
{
    float halfChord = sqrt(max(0.,radius*radius-impact2));
    return max(0., halfChord-along) - max(0., -halfChord-along);
}

// Airglow of a clear night, per unit zenith brightness: the thin limit is the van Rhijn factor.
// Two emitting layers whose zenith colours sum to (.91, 1.06, .68): hydroxyl and sodium at 83 to
// 91 km (orange), and the 557.7 nm oxygen line with the molecular oxygen bands at 92 to 100 km
// (green to blue). From orbit they part into the amber band with a green rim above the limb.
float3 airglow(float impact2, float along)
{
    float g = atmo.radii.x;
    float low = chord(g+91.,impact2,along) - chord(g+83.,impact2,along);
    float high = chord(g+100.,impact2,along) - chord(g+92.,impact2,along);
    return low / 8. * float3(.77,.60,.22) + high / 8. * float3(.14,.46,.46);
}

[shader("fragment")]
float4 milky_way_fs(SkyOut i) : SV_Target0
{
    if (!is_sky(i.pos.xy))
        discard;
    float3 d_app = pixel_dir(i.pos.xy);
    float3 t = transmittance_to_space(d_app);
    if (all(t <= 0.0))
        discard;
    float3 d = refract_down(d_app);
    // World -> ICRS: the transpose of the rows. Aberration (20 arcsec) is far below the
    // map's 13.7 arcmin pixels and is ignored here.
    float3 icrs = cel.icrs_x.xyz * d.x + cel.icrs_y.xyz * d.y + cel.icrs_z.xyz * d.z;
    float3 l = milky_way.SampleLevel(linear_sampler, icrs, 0.0).rgb * cel.misc.y;
    // Also handles observers within and above the emission.
    float r = atmo.radii.x + max(0.,atmo_frame.cam.x);
    float along = r*dot(d_app,atmo_frame.up.xyz);
    float3 glow = cel.misc.w * airglow(r*r-along*along,along);
    // Approximate in-scattering from the luminous upper hemisphere.
    // Restrict this term to observers below the emitter.
    float3 scatter = (.5*cel.misc.w)*(1.-t)*(1.-smoothstep(0.,85.,atmo_frame.cam.x));
    return float4(finish((l + glow) * t + scatter), 0.0);
}

// ---- stars ----

struct StarOut
{
    float4 pos : SV_Position;
    // Footprint: x0, y0 (top-left pixel edge), centre cx, cy, in pixels.
    nointerpolation float4 box : BOX;
    // Irradiance x transmittance / pixel solid angle / footprint weight sum.
    nointerpolation float3 rgb : RGB;
};

// Standard normal CDF via Abramowitz and Stegun 7.1.26 (|error| < 1.5e-7 in erf).
float phi(float x)
{
    float z = abs(x) * 0.70710678;
    float t = 1.0 / (1.0 + 0.3275911 * z);
    float y = 1.0 - (((((1.061405429 * t - 1.453152027) * t) + 1.421413741) * t - 0.284496736) * t + 0.254829592) * t * exp(-z * z);
    return 0.5 + 0.5 * (x < 0.0 ? -y : y);
}

static const float STAR_HALF = 3.0; // footprint 7 x 7 pixels: floor(c) - 3 .. floor(c) + 3

[shader("vertex")]
StarOut star_vs(uint vid : SV_VulkanVertexID, uint iid : SV_VulkanInstanceID)
{
    StarOut o;
    o.pos = float4(0.0, 0.0, 0.0, 1.0);
    o.box = float4(0.0, 0.0, 0.0, 0.0);
    o.rgb = float3(0.0, 0.0, 0.0);
    StarGpu s = stars[iid];
    float3 u = s.dir.xyz;
    float3 d = normalize(float3(dot(cel.icrs_x.xyz, u), dot(cel.icrs_y.xyz, u), dot(cel.icrs_z.xyz, u)) + cel.aberration.xyz);
    float3 a = refract_up(d);
    float4 p = mul(cel.view_proj, float4(a, 0.0));
    if (p.w <= 0.0)
        return o;
    float2 c = float2((p.x / p.w * 0.5 + 0.5) * cel.pix.z, (0.5 - p.y / p.w * 0.5) * cel.pix.w);
    float2 x0 = floor(c) - STAR_HALF;
    float size = 2.0 * STAR_HALF + 1.0;
    if (any(x0 + size < 0.0) || x0.x > cel.pix.z || x0.y > cel.pix.w)
        return o;
    float3 tr = transmittance_to_space(a);
    if (all(tr <= 0.0))
        return o;
    float sigma = cel.aberration.w;
    float2 lo = (x0 - c) / sigma;
    float2 hi = (x0 + size - c) / sigma;
    float norm = (phi(hi.x) - phi(lo.x)) * (phi(hi.y) - phi(lo.y));
    float cos_off = dot(a, cel.forward.xyz);
    float omega = cel.pix.x * cel.pix.y * cos_off * cos_off * cos_off;
    float2 q = float2(float((0x32u >> vid) & 1u), float((0x2Cu >> vid) & 1u));
    float2 corner = x0 + q * size;
    o.pos = float4(corner.x / cel.pix.z * 2.0 - 1.0, 1.0 - corner.y / cel.pix.w * 2.0, 0.0, 1.0);
    o.box = float4(x0, c);
    // Intensity only. The same scalar applies to all six vertices.
    float gain = 1.;
    if (cel.amplitude.x > .0001)
    {
        uint h = iid * 747796405u + 2891336453u;
        h = ((h >> ((h >> 28u) + 4u)) ^ h) * 277803737u;
        h ^= h >> 22u;
        float4 offset = float4(h & 255u, (h >> 8u) & 255u, (h >> 16u) & 255u, h >> 24u);
        float wave = dot(sin(cel.phase + offset * (6.2831853 / 256.)), cel.amplitude);
        float air = 1. - smoothstep(.04,.76,dot(a,cel.up.xyz));
        gain += wave * (.016 + .103 * air * air);
    }
    o.rgb = s.rgb.rgb * tr * gain / (omega * norm);
    return o;
}

[shader("fragment")]
float4 star_fs(StarOut i) : SV_Target0
{
    if (!is_sky(i.pos.xy))
        discard;
    // Pixel-integrated Gaussian: the 7 x 7 weights sum to the footprint's `norm` exactly
    // (telescoping CDF differences), so the energy is the catalogue irradiance.
    float sigma = cel.aberration.w;
    float2 e0 = (floor(i.pos.xy) - i.box.zw) / sigma;
    float2 e1 = e0 + 1.0 / sigma;
    float w = (phi(e1.x) - phi(e0.x)) * (phi(e1.y) - phi(e0.y));
    return float4(finish(i.rgb * w), 0.0);
}
