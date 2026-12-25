// Nearly level beds for the alpine ground (ADR 0205): thin limestone and sandstone ledges,
// grey-blue and tan, stepped like stairs. The bed coordinate is the height over one plane of the
// planet, so a ledge follows the contour round a cirque. Four thicknesses, each faded before it
// goes under the footprint; boundaries are integer hashes of the bed number.
//
// Colours: measured medians of grey limestone, brown shale and dark slate
// (docs/research/measured-optics.md), the grey ones a little bluer after photos of the wall.
// Included by alpine.slang after its noise helpers.

struct AlpineBeds
{
    float3 rho;
    float3 g;      // normal offset
};

// Share of bedded rock at p: 1 inside the mapped area, 0 outside it.
float bed_share(AlpineFrame A, float3 p)
{
    if (A.bed_rel.w <= 0.0) return 0.0;
    float3 r = A.bed_rel.xyz + p;
    float3 h = r - A.bed_n.xyz * dot(r, A.bed_n.xyz);
    return 1.0 - smoothstep(0.92, 1.0, length(h) / A.bed_rel.w);
}

// Level ground carries rubble or turf, never polished rock: these beds break, they do not polish.
float bed_cover(float share, float nu) { return share * smoothstep(0.76, 0.84, nu); }

// Height of the lower boundary of bed i, in beds: thick and thin ones alternate at random.
float bed_edge(int i, uint seed) { return float(i) + 0.8 * (alp_unit(alp_hash(int3(i, 5, 1), seed)) - 0.5); }

// Bed at height x (in beds): its hash, the place t in it (0 foot, 1 top) and its thickness (in beds).
uint bed_at(float x, uint seed, out float t, out float thick)
{
    int i = int(floor(x + 0.5));
    i -= x < bed_edge(i, seed) ? 1 : 0;
    float lo = bed_edge(i, seed), hi = bed_edge(i + 1, seed);
    thick = hi - lo;
    t = (x - lo) / thick;
    return alp_hash(int3(i, 9, 2), seed);
}

// Value noise over the horizontal plane (constant up the wall) on cells of `cell` metres, a power
// of two: the camera phases repeat every 4096 m, and the lattice wraps with them.
float bed_flutes(float2 h, float cell, uint seed)
{
    int m = int(4096.0 / cell);
    float2 x = h / cell;
    int2 c = int2(floor(x));
    float2 f = x - float2(c), u = f * f * (3.0 - 2.0 * f);
    float v[4];
    [unroll] for (int k = 0; k < 4; ++k)
        v[k] = alp_unit(alp_hash(int3(alp_wrap(c.x + (k & 1), m), alp_wrap(c.y + (k >> 1), m), 3), seed)) * 2.0 - 1.0;
    return lerp(lerp(v[0], v[1], u.x), lerp(v[2], v[3], u.x), u.y);
}

AlpineBeds alpine_beds(AlpineFrame A, float3 p, float3 ns, float3 up, float fp, float n13, float n11, float n9, float n7, float green, float3 leaf)
{
    AlpineBeds o;
    float nu = saturate(dot(ns, up));
    float3 out_ = ns - up * nu;
    float run = length(out_);
    out_ = run > 1e-3 ? out_ / run : A.flow[0].xyz;
    float riser_share = 1.0 - nu * nu;   // of the surface of a staircase drawn as its mean plane
    float wall = smoothstep(0.35, 0.65, riser_share);
    float s = dot(A.bed_rel.xyz + p, A.bed_n.xyz) + 0.9 * n13 + 0.25 * n11 + 0.06 * n9;
    float2 h = float2(A.flow[2].w + dot(A.flow[2].xyz, p), A.flow[0].w + dot(A.flow[0].xyz, p));
    // a pixel covers this much height
    float dz = fp * max(run, 0.25);

    static const float SIZE[4] = { 52.0, 13.0, 3.2, 0.8 };
    float tan_ = 0.0, tone = 0.0, dark = 0.0, soil = 0.0;
    float3 g = 0.0;
    [unroll] for (int e = 0; e < 4; ++e)
    {
        float keep = alp_keep(SIZE[e], dz);
        if (keep > 0.0)
        {
            float t, thick;
            uint b = bed_at(s / SIZE[e] + 0.37 * float(e), 141u + uint(e), t, thick);
            float hard = alp_unit(b), size = SIZE[e] * thick;
            tan_ += keep * (alp_unit(b * 31u) - 0.5) * (e == 0 ? 0.95 : e == 1 ? 0.75 : e == 2 ? 0.45 : 0.2);
            tone += keep * (alp_unit(b * 131u) - 0.5) * (e == 0 ? 0.30 : e == 1 ? 0.42 : e == 2 ? 0.40 : 0.28);
            if (e > 0)
            {
                // a hard bed stands as a wall, a soft one lies back as a bench; ledges pinch out sideways
                float r = saturate(riser_share + 0.55 * (hard - 0.5) + 0.16 * n11 + 0.12 * n9);
                float aa = 0.6 * dz / size + 0.03;
                float riser = 1.0 - smoothstep(r - aa, r + aa, t);
                g += (lerp(up, out_, riser) - ns) * (keep * (e == 1 ? 0.45 : e == 2 ? 0.60 : 0.40));
                soil = max(soil, (1.0 - riser) * keep * (e == 1 ? 0.85 : e == 2 ? 0.7 : 0.4));
                // the overhang above a soft bed shades the top of the bed below
                dark = max(dark, (1.0 - smoothstep(0.10, 0.10 + aa + 0.10, t)) * 0.10 / (0.10 + aa) * keep * wall * lerp(0.35, 1.0, hard));
            }
        }
    }
    // water-worn flutes and stains run straight down the wall across the beds
    float f32 = bed_flutes(h, 32.0, 151u) * alp_keep(32.0, fp), f8 = bed_flutes(h, 8.0, 152u) * alp_keep(8.0, fp), f2 = bed_flutes(h, 2.0, 153u) * alp_keep(2.0, fp);
    float3 side = cross(up, out_);
    float2 sh = float2(dot(side, A.flow[2].xyz), dot(side, A.flow[0].xyz));
    if (wall > 0.0)
    {
        float k32 = alp_keep(16.0, fp), k8 = alp_keep(5.0, fp);
        g -= side * (wall * (k32 * 1.1 * (bed_flutes(h + 6.0 * sh, 32.0, 151u) - f32) + k8 * 0.8 * (bed_flutes(h + 1.5 * sh, 8.0, 152u) - f8)));
    }
    float stain = wall * smoothstep(0.05, 0.75, 0.45 * f32 + 0.55 * f8 + 0.45 * f2 + 0.25 * n9);

    float3 grey = float3(0.196, 0.196, 0.192), buff = float3(0.290, 0.232, 0.168);
    float3 rho = lerp(grey, buff, smoothstep(-0.22, 0.30, tan_ + 0.10 * n13 - 0.04));
    rho *= max(0.35, 1.0 + tone + 0.10 * n9 + 0.10 * n7);
    rho = lerp(rho, float3(0.088, 0.088, 0.086), 0.62 * stain);
    // every bench holds its own scree, or turf where the 30 m cover shows green
    float3 bench = lerp(float3(0.212, 0.190, 0.164) * (1.0 + 0.2 * n7), leaf, smoothstep(0.25, 0.55, green + 0.2 * n11));
    rho = lerp(rho, bench, soil * 0.75);
    o.rho = rho * (1.0 - 0.72 * dark);
    o.g = g;
    return o;
}
