// Demo scene for camera-optics (NOT a sky model: `atmosphere` and `celestial` own the
// real sky). Writes color.hdr = absolute radiance (W m^-2 sr^-1, linear Rec.709)
// times pre_exposure: a sky gradient with a horizon glow towards the Sun, Sun and Moon
// discs, hashed stars, and a uniform Lambertian ground. Layout must match src/demo.rs.

struct DemoParams
{
    uint4 dims;        // x width, y height
    float4 view;       // x tan(half fov y), y aspect, z pre_exposure
    float4 fwd;        // camera basis in a local east-north-up frame (z up)
    float4 right;
    float4 up;
    float4 sun_dir;    // xyz, w angular radius (rad)
    float4 sun_rad;    // disc radiance rgb
    float4 moon_dir;   // xyz, w angular radius (rad)
    float4 moon_rad;   // disc radiance rgb
    float4 zenith;     // sky radiance at the zenith, rgb
    float4 horizon;    // sky radiance at the horizon away from the Sun, rgb
    float4 glow;       // extra radiance at the horizon towards the Sun, rgb; w azimuth width (rad)
    float4 aureole;    // radiance near the Sun disc, rgb; w angular scale (rad)
    float4 ground;     // ground radiance, rgb
    float4 stars;      // x radiance of a V = 0 star filling one pixel (per channel), y pixel solid angle (sr)
};

[[vk::binding(0, 0)]] ConstantBuffer<DemoParams> D;
[[vk::binding(1, 0)]] [[vk::image_format("rgba16f")]] WTexture2D<float4> hdr_out;

uint pcg(uint v)
{
    uint s = v * 747796405u + 2891336453u;
    uint w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
    return (w >> 22u) ^ w;
}

float3 star_field(float3 d)
{
    // Cells of about 0.2 deg in (azimuth, elevation); a cell holds at most one star.
    float az = atan2(d.y, d.x);
    float el = asin(clamp(d.z, -1.0, 1.0));
    float cell = radians(0.2);
    int2 c = int2(floor(az / cell), floor(el / cell));
    uint h = pcg(uint(c.x + 4096) ^ pcg(uint(c.y + 4096)));
    // 9,100 stars to V = 6.5 over the sky, counts x3.16 per magnitude, cut at V = 8.
    float cell_sr = cell * cell * cos(el);
    float p_star = 9100.0 / (4.0 * 3.14159265) * cell_sr * pow(10.0, 0.5 * (8.0 - 6.5));
    float u = float(h >> 8) / 16777216.0;
    if (u >= p_star)
        return 0.0;
    float mag = 8.0 + 2.0 * log10(max(u / p_star, 1e-6));
    uint h2 = pcg(h);
    float2 jit = float2(float(h2 & 0xffffu), float(h2 >> 16)) / 65536.0;
    float saz = (float(c.x) + jit.x) * cell;
    float sel = (float(c.y) + jit.y) * cell;
    float3 sd = float3(cos(sel) * cos(saz), cos(sel) * sin(saz), sin(sel));
    float pix = sqrt(D.stars.y);
    if (acos(clamp(dot(sd, d), -1.0, 1.0)) > 0.5 * pix)
        return 0.0;
    // Colour from B-V-like hash: blue-white to orange.
    float t = float(pcg(h2) & 0xffu) / 255.0;
    float3 col = lerp(float3(0.85, 0.95, 1.25), float3(1.25, 0.95, 0.7), t);
    return col * D.stars.x * pow(10.0, -0.4 * mag);
}

[shader("compute")]
[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID)
{
    if (any(id.xy >= D.dims.xy))
        return;
    float2 ndc = (float2(id.xy) + 0.5) / float2(D.dims.xy) * 2.0 - 1.0;
    float3 d = normalize(D.fwd.xyz + ndc.x * D.view.x * D.view.y * D.right.xyz - ndc.y * D.view.x * D.up.xyz);
    float3 L;
    if (d.z < 0.0)
    {
        L = D.ground.rgb;
    }
    else
    {
        float el = asin(d.z);
        float hz = exp(-el / 0.12);
        L = lerp(D.zenith.rgb, D.horizon.rgb, hz);
        float2 sh = normalize(D.sun_dir.xy + 1e-6);
        float daz = acos(clamp(dot(normalize(d.xy + 1e-6), sh), -1.0, 1.0));
        L += D.glow.rgb * exp(-(daz * daz) / (D.glow.w * D.glow.w)) * exp(-el / 0.08);
        float ts = acos(clamp(dot(d, D.sun_dir.xyz), -1.0, 1.0));
        L += D.aureole.rgb / (1.0 + (ts / D.aureole.w) * (ts / D.aureole.w));
        if (ts < D.sun_dir.w)
            L += D.sun_rad.rgb;
        float tm = acos(clamp(dot(d, D.moon_dir.xyz), -1.0, 1.0));
        if (tm < D.moon_dir.w)
            L += D.moon_rad.rgb;
        L += star_field(d) * smoothstep(0.0, 0.05, el);
    }
    hdr_out.Store(id.xy, float4(L * D.view.z, 1.0));
}
