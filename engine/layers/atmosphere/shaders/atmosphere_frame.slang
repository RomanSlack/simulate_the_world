// Include-only. The per-frame atmosphere resources and the functions other layers call
// (spec "Outputs": sun_radiance, sky_irradiance, sky_radiance). Clouds, water and
// lighting include this file instead of re-implementing scattering.
//
// Binding contract: all atmosphere resources live in one descriptor set, chosen by the
// includer with `#define ATMOSPHERE_SET n` before the include (default 0, which is what
// the atmosphere's own passes use). Build that set with
// `stw_atmosphere::sky_pass::consumer_layout` / `consumer_bind_group` (explicit layout,
// so a shader may use any subset of the functions).
//
// Units: radiance W m^-2 sr^-1 and irradiance W m^-2 per linear Rec.709 channel,
// physical (not multiplied by pre_exposure; multiply when writing color.hdr).
// Directions and positions are in the camera-relative world frame of
// frame.uniforms (rotation as the view-projection, origin at the camera), positions in
// metres.

#ifndef ATMOSPHERE_SET
#define ATMOSPHERE_SET 0
#endif

#include "atmosphere.slang"

struct SkyFrame
{
    float4x4 inv_view_proj; // clip -> camera-relative world (rotation only), column-major
    float4 up;              // xyz: unit up at the camera; w: camera height above the local ground (km), clamped 10 m under the top
    float4 east;            // xyz: unit horizontal direction towards the sun's azimuth
    float4 north;           // xyz: cross(up, east)
    float4 sun;             // xyz: unit direction to the sun; w: cos sun zenith
    float4 solar;           // rgb: TOA solar irradiance (W m^-2) times lut_scale; w: lut_scale (= pre_exposure)
    float4 twilightDir;
    float4 twilightLight;
    float4 twilightEast;
    float4 twilightNorth;
    float4 albedo;          // rgb: regional mean ground albedo (ADR 0016)
    float4 cam;             // x: camera height above the local ground (km, not clamped); y: samples of the per-pixel march beyond the froxels; z: segments of the sky march above the atmosphere; w: strength of the air shadow (0: none this frame)
    uint4 size;             // xy: render size; z: sky-view ray samples; w: 1 = compute the SH9 sums
};

[[vk::binding(0, ATMOSPHERE_SET)]] ConstantBuffer<AtmosphereGpu> atmo;
[[vk::binding(1, ATMOSPHERE_SET)]] Texture2D<float4> atmo_transmittance_lut;
[[vk::binding(2, ATMOSPHERE_SET)]] Texture2DArray<float4> atmo_multiscatter_lut;
[[vk::binding(3, ATMOSPHERE_SET)]] SamplerState atmo_sampler;
[[vk::binding(4, ATMOSPHERE_SET)]] ConstantBuffer<SkyFrame> atmo_frame;
[[vk::binding(6, ATMOSPHERE_SET)]] Texture2DArray<float4> atmo_sky_view_lut;
[[vk::binding(7, ATMOSPHERE_SET)]] Texture2D<float4> atmo_mie_phase_lut;
// `atmosphere.sky_sh9`: 9 x float4, rgb = sky radiance SH coefficients (W m^-2 sr^-1),
// real basis in the order of `sh9_basis` below (the same as lighting-gi's).
[[vk::binding(11, ATMOSPHERE_SET)]] StructuredBuffer<float4> atmo_sky_sh9;
// `atmosphere.ap_inscatter` / `atmosphere.ap_transmittance` (atmosphere-0005): 32 x 32 x 32
// froxels over the screen, slice k at distance AP_RANGE_KM ((k + 1) / 32)^2 from the
// camera. rgb: in-scattered radiance x TOA irradiance x lut_scale / transmittance (true
// extinction, per channel) from the camera to the slice. The in-scatter volume holds a second
// block of 32 slices with the aerosol single scattering of the sun without its phase, like the
// sky-view LUT's second layer: the forward peak is narrower than a froxel column, so
// `ap_froxel` applies the phase per pixel.
[[vk::binding(12, ATMOSPHERE_SET)]] Texture3D<float4> atmo_ap_inscatter;
[[vk::binding(13, ATMOSPHERE_SET)]] Texture3D<float4> atmo_ap_transmittance;

// `atmosphere.air_deficit` (ADR 0305): sunlight missing from the in-scatter where clouds or
// mountains shade the air; two blocks of AIR_SLICES slices (shaders/air_shadow.slang).
[[vk::binding(17, ATMOSPHERE_SET)]] Texture3D<float4> atmo_air_deficit;

static const float AP_RANGE_KM = 128.0;
static const float AP_SLICES = 32.0;
static const float AIR_SLICES = 20.0; // to 50 km: the reach of the shadow maps

// ---- Shared integrands (sky view, froxels, the march beyond them) ----

float3 sun_transmittance_h(float h, float mu_s)
{
    float d;
    if (ground_hit_h(atmo, h, mu_s, d))
        return float3(0.0, 0.0, 0.0);
    return transmittance_from_lut(atmo_transmittance_lut, atmo, h, mu_s);
}

// Delta-M version for sunlight that is scattered into the view (atmosphere-0009).
float3 sun_transmittance_dm_h(float h, float mu_s)
{
    float d;
    if (ground_hit_h(atmo, h, mu_s, d))
        return float3(0.0, 0.0, 0.0);
    return transmittance_dm_from_lut(atmo_transmittance_lut, atmo, h, mu_s);
}

// Multiple-scattering factor for the frame's ground albedo: layer 0 + albedo x layer 1.
float3 multiscatter_h(float h, float mu_s)
{
    uint w, hh, layers;
    atmo_multiscatter_lut.GetDimensions(w, hh, layers);
    float2 uv = multiscatter_uv(atmo, atmo.radii.x + h, mu_s, float2(w, hh));
    float3 a = atmo_multiscatter_lut.SampleLevel(atmo_sampler, float3(uv, 0.0), 0.0).rgb;
    float3 b = atmo_multiscatter_lut.SampleLevel(atmo_sampler, float3(uv, 1.0), 0.0).rgb;
    return a + atmo_frame.albedo.rgb * b;
}

// Clips [t0, t1] (km along `dir` from the camera) to the atmosphere's top shell. False if
// nothing is left.
bool clip_to_atmosphere(float3 dir, inout float t0, inout float t1)
{
    float r = atmo.radii.x + atmo_frame.cam.x;
    float top = atmo.radii.y;
    float r_mu = r * dot(dir, atmo_frame.up.xyz);
    float disc = (top - r) * (top + r) + r_mu * r_mu;
    if (disc < 0.0)
        return false;
    float s = sqrt(disc);
    t0 = max(t0, -r_mu - s);
    t1 = min(t1, -r_mu + s);
    return t1 > t0;
}

// Per-pixel marches place their n segments over [t0, t1] with cubic spacing towards the
// ray's lowest point when that is an end (the far end for a view down to the ground),
// where the medium changes fastest; uniform spacing put a 625 km grazing transmittance
// from 90 km 2.8% off with 16 segments. When the lowest point is inside (a tangent),
// height is flattest there and spacing stays uniform: cubic spacing towards it put a
// 280 km grazing transmittance 1.5% off with 12.
// Boundary i (0..n) of the segments; na = n when the lowest point is t1, 0 when t0.
// Uniform when `dense` is false.
float ap_boundary(uint i, uint n, uint na, float t0, float t_low, float t1, bool dense)
{
    if (!dense)
        return lerp(t0, t1, float(i) / float(n));
    if (i <= na)
    {
        float u = na > 0 ? 1.0 - float(i) / float(na) : 0.0;
        return t_low - (t_low - t0) * u * u * u;
    }
    float u = float(i - na) / float(n - na);
    return t_low + (t1 - t_low) * u * u * u;
}

// Aerial perspective along the view ray `dir` from t0 to t1 (km from the camera), n
// segments (ap_boundary; uniform unless `dense`) sampled at their midpoints, the integrand
// of the sky-view LUT (delta-M weights for the in-scatter, true extinction for `thr`).
// Accumulates in-scatter per unit TOA irradiance onto `l`, except the sun's aerosol single
// scattering, which goes to `mie` without its phase, and multiplies `thr`, `thr_dm`.
void ap_integrate_parts(float3 dir, float t0, float t1, uint n, bool dense, inout float3 l, inout float3 mie, inout float3 thr, inout float3 thr_dm)
{
    if (!clip_to_atmosphere(dir, t0, t1))
        return;
    n = max(n, 2u);
    float h = atmo_frame.cam.x;
    float r = atmo.radii.x + h;
    float r_mu = r * dot(dir, atmo_frame.up.xyz);
    float t_low = clamp(-r_mu, t0, t1);
    bool dense_here = t_low <= t0 || t_low >= t1;
    uint na = t_low >= t1 ? n : 0;
    float mu_s0 = atmo_frame.sun.w;
    float nu = dot(dir, atmo_frame.sun.xyz);
    float ph_r = rayleigh_phase(nu);
    float3 fwd = atmo.misc.xyz;
    float ta = t0;
    for (uint s = 1; s <= n; s++)
    {
        float tb = ap_boundary(s, n, na, t0, t_low, t1, dense && dense_here);
        float dt = tb - ta;
        float t = 0.5 * (ta + tb);
        ta = tb;
        float hs = height_from_rho2(atmo, rho2_along(atmo, h, r_mu, t));
        float mu_s = clamp((r * mu_s0 + t * nu) / (atmo.radii.x + hs), -1.0, 1.0);
        Medium m = sample_medium(atmo, hs);
        float3 ts = sun_transmittance_dm_h(hs, mu_s);
        float3 ms = multiscatter_h(hs, mu_s);
        float3 ext_dm = max(m.extinction - fwd * m.sca_mie, float3(1e-9, 1e-9, 1e-9));
        float3 st_dm = exp(-ext_dm * dt);
        float3 wgt = thr_dm * (1.0 - st_dm) / ext_dm;
        l += wgt * (ts * m.sca_ray * ph_r + ms * (m.sca_ray + (1.0 - fwd) * m.sca_mie));
        mie += wgt * ts * m.sca_mie;
        if (atmo_frame.twilightLight.w > 0.)
        {
            float nu2 = dot(dir,atmo_frame.twilightDir.xyz);
            float mu2 = clamp((r*atmo_frame.twilightDir.w+t*nu2)/(atmo.radii.x+hs),-1.,1.);
            float3 phase = m.sca_ray*rayleigh_phase(nu2) + m.sca_mie*mie_phase_from_lut(atmo_mie_phase_lut,atmo_sampler,nu2);
            float3 ratio = atmo_frame.twilightLight.rgb/max(atmo_frame.solar.rgb,1e-15);
            l += wgt * ratio * (sun_transmittance_dm_h(hs,mu2)*phase + multiscatter_h(hs,mu2)*(m.sca_ray+(1.-fwd)*m.sca_mie));
        }
        thr *= exp(-m.extinction * dt);
        thr_dm *= st_dm;
    }
}

// `ap_integrate_parts` with the aerosol phase applied.
void ap_integrate(float3 dir, float t0, float t1, uint n, bool dense, inout float3 l, inout float3 thr, inout float3 thr_dm)
{
    float3 mie = float3(0.0, 0.0, 0.0);
    ap_integrate_parts(dir, t0, t1, n, dense, l, mie, thr, thr_dm);
    l += mie * mie_phase_from_lut(atmo_mie_phase_lut, atmo_sampler, dot(dir, atmo_frame.sun.xyz));
}

// Column (km x relative density, per component) of the piece of a view ray from height
// h0 to h1 (km), dt km long, with height monotonic along it. Height is close to linear
// along a piece (curvature 1/R), so the column is dt / (h1 - h0) times the vertical column
// between the heights, exact for any layering (atmosphere-0006); nearly level pieces (rare:
// a tangent) take the densities at the mid height.
float3 ap_piece_column(float dt, float h0, float h1, float3 c0, float3 c1)
{
    float dh = h1 - h0;
    return abs(dh) > 0.01 ? (c1 - c0) * (dt / dh) : dt * medium_densities(atmo, 0.5 * (h0 + h1));
}

// Transmittance (true extinction) along `dir` from t0 to t1 km, n segments (ap_boundary),
// each split at the ray's tangent point when it holds one, so height is monotonic along
// every piece (ap_piece_column). End-point interpolation of the densities (the method up
// to atmosphere-0005) put a 625 km grazing transmittance from 90 km 2.1% off with the
// layered profile, whose 2 km aerosol mixing layer and ozone layer it cannot see.
float3 ap_transmittance_march(float3 dir, float t0, float t1, uint n)
{
    if (!clip_to_atmosphere(dir, t0, t1))
        return float3(1.0, 1.0, 1.0);
    n = max(n, 2u);
    float h = atmo_frame.cam.x;
    float r_mu = (atmo.radii.x + h) * dot(dir, atmo_frame.up.xyz);
    float t_low = clamp(-r_mu, t0, t1);
    bool dense_here = t_low <= t0 || t_low >= t1;
    uint na = t_low >= t1 ? n : 0;
    float ta = t0;
    float ha = height_from_rho2(atmo, rho2_along(atmo, h, r_mu, t0));
    float3 ca = medium_column(atmo, ha);
    float3 col = float3(0.0, 0.0, 0.0); // km x relative density, per component
    for (uint s = 1; s <= n; s++)
    {
        float tb = ap_boundary(s, n, na, t0, t_low, t1, dense_here);
        float hb = height_from_rho2(atmo, rho2_along(atmo, h, r_mu, tb));
        float3 cb = medium_column(atmo, hb);
        if (t_low > ta && t_low < tb)
        {
            float hl = height_from_rho2(atmo, rho2_along(atmo, h, r_mu, t_low));
            float3 cl = medium_column(atmo, hl);
            col += ap_piece_column(t_low - ta, ha, hl, ca, cl) + ap_piece_column(tb - t_low, hl, hb, cl, cb);
        }
        else
        {
            col += ap_piece_column(tb - ta, ha, hb, ca, cb);
        }
        ta = tb;
        ha = hb;
        ca = cb;
    }
    return exp(-(atmo.rayleigh.xyz * col.x + atmo.mie_ext.xyz * col.y + atmo.ozone.xyz * col.z));
}

// Froxel lookup at screen `uv` and distance d_km: in-scatter (x TOA x lut_scale) and
// transmittance from the camera, the froxel volume up to AP_RANGE_KM.
void ap_froxel(float2 uv, float d_km, out float3 l, out float3 t)
{
    float s = AP_SLICES * sqrt(clamp(d_km / AP_RANGE_KM, 0.0, 1.0));
    float3 c = float3(uv, (max(s, 1.0) - 0.5) / AP_SLICES);
    float4 wp = mul(atmo_frame.inv_view_proj, float4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 1.0, 1.0));
    float3 ph_m = mie_phase_from_lut(atmo_mie_phase_lut, atmo_sampler, dot(normalize(wp.xyz / wp.w), atmo_frame.sun.xyz));
    // c.z stays half a texel inside each block, so the two never mix.
    l = atmo_ap_inscatter.SampleLevel(atmo_sampler, float3(uv, 0.5 * c.z), 0.0).rgb
        + ph_m * atmo_ap_inscatter.SampleLevel(atmo_sampler, float3(uv, 0.5 * c.z + 0.5), 0.0).rgb;
    t = atmo_ap_transmittance.SampleLevel(atmo_sampler, c, 0.0).rgb;
    if (s < 1.0)
    {
        // Below the first slice (125 m): linear in distance (d / 125 m = s^2) towards no
        // atmosphere at the camera. Linear in s put 25x the in-scatter at 0.2 m.
        float f = s * s;
        l *= f;
        t = lerp(float3(1.0, 1.0, 1.0), t, f);
    }
}

// Transmittance between the camera and the point at distance d_km along `dir`: a
// per-pixel march (atmo_frame.cam.y segments). Not from the froxels: their 1.9 deg
// columns are interpolated across the horizon, where one column runs underground, which
// put a horizontal 20 km transmittance 2.9% high.
float3 aerial_transmittance(float3 dir, float d_km)
{
    return ap_transmittance_march(dir, 0.0, d_km, uint(atmo_frame.cam.y));
}

// Camera heights (km) between which the in-scatter moves from the froxels to a per-pixel
// march. From above the aerosol layer the in-scatter of a view down piles up in the last
// km before the ground, shorter than the slice spacing (2 to 7 km there): froxel error
// against the CPU march 1.8% at 10 km, 3.3% at 20 km, 7.6% at 90 km (rings on screen).
static const float AP_MARCH_FROM_KM = 10.0;
static const float AP_MARCH_TO_KM = 15.0;

// Light missing between the camera and distance d_km (km; any large number for the sky)
// because the air there is in shadow, in the unit of `aerial_inscatter_scaled`.
float3 air_deficit_scaled(float2 uv, float3 dir, float d_km)
{
    if (atmo_frame.cam.w <= 0.0)
        return float3(0.0, 0.0, 0.0);
    float s = min(AP_SLICES * sqrt(max(d_km, 0.0) / AP_RANGE_KM), AIR_SLICES);
    float z = (max(s, 1.0) - 0.5) / (2.0 * AIR_SLICES);
    float3 l = atmo_air_deficit.SampleLevel(atmo_sampler, float3(uv, z), 0.0).rgb
        + mie_phase_from_lut(atmo_mie_phase_lut, atmo_sampler, dot(dir, atmo_frame.sun.xyz)) * atmo_air_deficit.SampleLevel(atmo_sampler, float3(uv, z + 0.5), 0.0).rgb;
    return l * (atmo_frame.cam.w * min(s * s, 1.0));
}

// In-scatter (x lut_scale, color.hdr's unit) between the camera and the point at distance
// d_km along `dir`, seen at screen `uv`. Low cameras: froxels, then beyond them a march
// that continues from the last slice, so the two agree at the seam by construction. High
// cameras: one per-pixel march from the camera.
float3 aerial_inscatter_scaled(float2 uv, float3 dir, float d_km)
{
    float w_march = smoothstep(AP_MARCH_FROM_KM, AP_MARCH_TO_KM, atmo_frame.cam.x);
    uint n = uint(atmo_frame.cam.y);
    float3 l = float3(0.0, 0.0, 0.0);
    if (w_march < 1.0)
    {
        float3 t;
        ap_froxel(uv, d_km, l, t);
        if (d_km > AP_RANGE_KM)
        {
            float3 lf = float3(0.0, 0.0, 0.0);
            float3 thr = float3(1.0, 1.0, 1.0);
            float3 thr_dm = float3(1.0, 1.0, 1.0);
            ap_integrate(dir, AP_RANGE_KM, d_km, n, true, lf, thr, thr_dm);
            l += t * lf * atmo_frame.solar.rgb;
        }
    }
    if (w_march > 0.0)
    {
        float3 lm = float3(0.0, 0.0, 0.0);
        float3 thr = float3(1.0, 1.0, 1.0);
        float3 thr_dm = float3(1.0, 1.0, 1.0);
        ap_integrate(dir, 0.0, d_km, n, true, lm, thr, thr_dm);
        l = lerp(l, lm * atmo_frame.solar.rgb, w_march);
    }
    return max(l - air_deficit_scaled(uv, dir, d_km), float3(0.0, 0.0, 0.0));
}

// Aerial perspective for a surface (or cloud) at `pos_rel_camera` (metres) seen at screen
// position `uv` (0..1, the pixel's): radiance x transmittance + in-scattered light, all
// physical units. `transmittance` and `inscatter` are also returned.
float3 apply_aerial_perspective(float3 radiance, float2 uv, float3 pos_rel_camera, out float3 transmittance, out float3 inscatter)
{
    float d_km = length(pos_rel_camera) * 1e-3;
    float3 dir = pos_rel_camera / max(length(pos_rel_camera), 1e-6);
    transmittance = aerial_transmittance(dir, d_km);
    inscatter = aerial_inscatter_scaled(uv, dir, d_km) / atmo_frame.solar.w;
    return radiance * transmittance + inscatter;
}

float3 apply_aerial_perspective(float3 radiance, float2 uv, float3 pos_rel_camera)
{
    float3 t, l;
    return apply_aerial_perspective(radiance, uv, pos_rel_camera, t, l);
}

// Real SH basis, order [Y00, Y1-1, Y10, Y11, Y2-2, Y2-1, Y20, Y21, Y22] (lighting-gi's
// `light_sh9_basis`, Ramamoorthi and Hanrahan 2001 constants).
void sh9_basis(float3 d, out float b[9])
{
    b[0] = 0.282095;
    b[1] = 0.488603 * d.y;
    b[2] = 0.488603 * d.z;
    b[3] = 0.488603 * d.x;
    b[4] = 1.092548 * d.x * d.y;
    b[5] = 1.092548 * d.y * d.z;
    b[6] = 0.315392 * (3.0 * d.z * d.z - 1.0);
    b[7] = 1.092548 * d.x * d.z;
    b[8] = 0.546274 * (d.x * d.x - d.y * d.y);
}

// Sky radiance (x lut_scale) for a camera above the modelled atmosphere (atmosphere-0006,
// band B0): a per-pixel ray march from where `dir` enters the top shell to where it
// leaves it or meets the ground (then the sunlit Lambertian ground is added, as in the
// sky-view LUT). Rays that miss the shell see space: 0. The integrand and the segment
// placement are the aerial march's (`ap_integrate`): uniform around a limb's tangent
// point, cubic towards the ground. atmo_frame.cam.z segments.
float3 sky_march_scaled(float3 dir)
{
    float h = atmo_frame.cam.x;
    float mu = dot(dir, atmo_frame.up.xyz);
    float d_ground;
    bool ground = ground_hit_h(atmo, h, mu, d_ground);
    float3 l = float3(0.0, 0.0, 0.0);
    float3 thr = float3(1.0, 1.0, 1.0);
    float3 thr_dm = float3(1.0, 1.0, 1.0);
    // ap_integrate clips [0, t1] to the shell and returns at once when the ray misses it.
    ap_integrate(dir, 0.0, ground ? d_ground : 1e9, uint(atmo_frame.cam.z), true, l, thr, thr_dm);
    if (ground)
    {
        float3 pg = atmo_frame.up.xyz * (atmo.radii.x + h) + d_ground * dir;
        float mu_sg = dot(normalize(pg), atmo_frame.sun.xyz);
        l += thr * sun_transmittance_h(0.0, mu_sg) * saturate(mu_sg) * atmo_frame.albedo.rgb / PI;
    }
    return l * atmo_frame.solar.rgb;
}

// Whether the camera is above the modelled atmosphere, where the sky-view LUT (built at
// most 10 m under the top) gives way to `sky_march_scaled`.
bool camera_above_atmosphere()
{
    return atmo_frame.cam.x >= atmo.radii.y - atmo.radii.x;
}

float3 sky_pair(float3 dir, float3 source, float3 east, float3 north, float base)
{
    float3 l = float3(dot(dir, east), dot(dir, north), dot(dir, atmo_frame.up.xyz));
    float horiz = length(l.xy);
    float cos_az = horiz > 1e-6 ? l.x / horiz : 1.0;
    uint w, hh, layers;
    atmo_sky_view_lut.GetDimensions(w, hh, layers);
    float2 uv = sky_view_uv(atmo, atmo_frame.up.w, l.z, cos_az, float2(w, hh));
    float3 a = atmo_sky_view_lut.SampleLevel(atmo_sampler, float3(uv, base), 0.0).rgb;
    float3 b = atmo_sky_view_lut.SampleLevel(atmo_sampler, float3(uv, base + 1.), 0.0).rgb;
    return a + mie_phase_from_lut(atmo_mie_phase_lut, atmo_sampler, dot(dir, source)) * b;
}

// Radiance arriving from `dir` (unit, camera-relative world frame) times lut_scale.
// Inside the atmosphere from the sky-view LUT; above it from a per-pixel march.
float3 sky_radiance_scaled(float3 dir)
{
    if (camera_above_atmosphere())
        return sky_march_scaled(dir);
    float3 sky = sky_pair(dir,atmo_frame.sun.xyz,atmo_frame.east.xyz,atmo_frame.north.xyz,0.);
    if (atmo_frame.twilightLight.w > 0.)
        sky += sky_pair(dir,atmo_frame.twilightDir.xyz,atmo_frame.twilightEast.xyz,atmo_frame.twilightNorth.xyz,2.);
    return sky;
}

// Radiance (W m^-2 sr^-1 per Rec.709 channel) arriving at the camera from `dir`: sky
// above the horizon, the atmosphere's Lambertian ground (frame albedo, direct sun) seen
// through the air below it. No sun disc (`celestial`).
float3 sky_radiance(float3 dir)
{
    return sky_radiance_scaled(dir) / atmo_frame.solar.w;
}

// Direct sunlight at `pos_rel_camera` (metres): irradiance on a surface facing the sun,
// W m^-2 per channel = TOA solar irradiance x transmittance to the sun, 0 when the
// planet (the fitted sphere) hides the sun's centre. Works above the atmosphere too.
float3 sun_radiance(float3 pos_rel_camera)
{
    float3 p = pos_rel_camera * 1e-3;
    float b = atmo.radii.x;
    float top_h = atmo.radii.y - b;
    float hc = atmo_frame.cam.x;
    float rc = b + hc;
    float3 up = atmo_frame.up.xyz;
    float3 sun = atmo_frame.sun.xyz;
    // rho^2 = r^2 - b^2 as a sum of small terms (no f32 cancellation at Earth radius).
    float rho2 = max(hc * (2.0 * b + hc) + 2.0 * rc * dot(up, p) + dot(p, p), 0.0);
    float r = sqrt(rho2 + b * b);
    float h = rho2 / (r + b);
    float mu = (rc * atmo_frame.sun.w + dot(p, sun)) / r;
    float3 solar = atmo_frame.solar.rgb / atmo_frame.solar.w;
    if (h >= top_h)
    {
        // Above the modelled atmosphere: free space unless the ray enters it.
        if (mu >= 0.0)
            return solar;
        float top = atmo.radii.y;
        float disc_top = r * r * (mu * mu - 1.0) + top * top;
        if (disc_top < 0.0)
            return solar;
        if (r * r * (mu * mu - 1.0) + b * b >= 0.0)
            return float3(0.0, 0.0, 0.0);
        float t = -r * mu - sqrt(disc_top);
        float mu_e = clamp((r * mu + t) / top, -1.0, 1.0);
        return solar * transmittance_from_lut(atmo_transmittance_lut, atmo, top_h, mu_e);
    }
    float d;
    if (ground_hit_h(atmo, h, mu, d))
        return float3(0.0, 0.0, 0.0);
    return solar * transmittance_from_lut(atmo_transmittance_lut, atmo, h, mu);
}

// Diffuse irradiance (W m^-2 per channel) on a surface with unit normal `n` (any
// direction, including -n for transmission) from the whole sphere of `sky_radiance` at
// the camera, through `atmosphere.sky_sh9` (band factors pi, 2 pi / 3, pi / 4). No
// occlusion: visibility and terrain bounce are lighting-gi's.
float3 sky_irradiance(float3 n)
{
    float b[9];
    sh9_basis(n, b);
    float3 e = float3(0.0, 0.0, 0.0);
    [ForceUnroll]
    for (int i = 0; i < 9; i++)
    {
        float a = (i == 0) ? PI : ((i < 4) ? (2.0 * PI / 3.0) : (PI / 4.0));
        e += a * b[i] * atmo_sky_sh9[i].rgb;
    }
    return max(e, float3(0.0, 0.0, 0.0));
}
