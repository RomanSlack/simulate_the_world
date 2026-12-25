// stw-geology: rock between 1 cm and 1 mm, crystals and grains. Requires procgen.slang (LatticePoint3,
// pcg3d) and quartzite.slang (qz_w). CPU twin with the tests: src/rock_grain.rs. Measurements and
// sources: docs/research/bands/band-10-1mm.md.
//
// Three levels of cells of 3.9, 1.95 and 0.98 mm fill the rock's volume, so any broken face cuts
// through them. One hashed cell is one grain: its mineral, how far it stands out and how its own
// face is tilted. Neighbours meet in a narrow worn edge, so height and slope are continuous.
// Prefilter (ADR 0010): a level fades to its mean from 4 to 2 footprints per cell; the slopes it
// no longer draws widen the lobe (lobe2). Nothing is evaluated from 2 mm per pixel on.

struct RockGrain
{
    float3 tone;   // multiplies the rock's colour, mean 1 (Lambert light lost on the slopes given back)
    float3 grad;   // height gradient (m per m), ECEF axes; the caller projects it into the surface
    float lobe2;   // alpha^2 of the GGX lobe for what is not drawn
};

struct RgRock
{
    float3 amp;           // height amplitude per level (m)
    uint crystal;         // the level whose cells are the mineral grains
    float3 mineral[4];    // colour over the rock's mean
    uint3 upto;           // shares of 256, cumulative
    float fine2;          // slope variance (both axes) below 1 mm
};

RgRock rg_rock(uint lith)
{
    RgRock r;
    // quartzite: joint profile 7 of Barton and Choubey (rough aplite), 1 mm sugar
    r.amp = float3(0.228e-3, 0.120e-3, 0.063e-3);
    r.crystal = 2u;
    r.mineral[0] = float3(0.871, 0.912, 0.947);
    r.mineral[1] = float3(1.150, 1.160, 1.170);
    r.mineral[2] = float3(1.080, 0.995, 0.920);
    r.mineral[3] = float3(0.500);
    r.upto = uint3(104u, 188u, 248u);
    r.fine2 = 0.19;
    if (lith == 5u) // granite: joint profile 4 (granite), 4 mm quartz, feldspars, dark mica
    {
        r.amp = float3(0.205e-3, 0.151e-3, 0.111e-3);
        r.crystal = 0u;
        r.mineral[0] = float3(0.825, 0.850, 0.878);
        r.mineral[1] = float3(1.157, 1.171, 1.184);
        r.mineral[2] = float3(1.214, 1.155, 1.104);
        r.mineral[3] = float3(0.405, 0.401, 0.402);
        r.upto = uint3(67u, 172u, 228u);
        r.fine2 = 0.114;
    }
    else if (lith == 4u) // argillite and shale: joint profile 1 (slate cleavage), a faint mottle
    {
        r.amp = float3(0.065e-3, 0.046e-3, 0.032e-3);
        r.crystal = 1u;
        r.mineral[0] = float3(0.950);
        r.mineral[1] = float3(1.050);
        r.mineral[2] = float3(0.985, 1.000, 1.010);
        r.mineral[3] = float3(1.030, 0.995, 0.970);
        r.upto = uint3(96u, 192u, 224u);
        r.fine2 = 0.12;
    }
    else if (lith == 3u) // limestone: joint profile 3 (gneiss), lime mud with 2 mm shell and spar
    {
        r.amp = float3(0.146e-3, 0.092e-3, 0.059e-3);
        r.crystal = 1u;
        r.mineral[0] = float3(0.982, 0.986, 0.992);
        r.mineral[1] = float3(1.180);
        r.mineral[2] = float3(0.840);
        r.mineral[3] = float3(1.020, 0.960, 0.880);
        r.upto = uint3(168u, 212u, 244u);
        r.fine2 = 0.164;
    }
    return r;
}

// The place in units of 2^-12 m: the integers wrap after 1049 km, which nobody can see.
LatticePoint3 rg_fine(LatticePoint3 q)
{
    float3 s = q.sub * 16.0;
    float3 fl = floor(s);
    LatticePoint3 r;
    r.p = asint((asuint(q.p) << 4u) + asuint(int3(fl)));
    r.sub = s - fl;
    return r;
}

// One level, cells of 2^w units. x: height over the amplitude, yzw: its gradient per cell.
// color: the grains' colour, where `colored`.
float4 rg_cells(LatticePoint3 q, uint w, RgRock rock, bool colored, out float3 color)
{
    uint size = 1u << w;
    uint3 c = asuint(q.p) - (size >> 1u);
    float3 f = (float3(c & (size - 1u)) + q.sub) / float(size);
    float3 s = f * f * (3.0 - 2.0 * f);
    float3 ds = 6.0 * f * (1.0 - f);
    uint3 key = uint3(0x2545f491u, 0x9e3779b9u, 0x6c8e9cf5u) + (40u * 256u + w);
    uint mask = 0xffffffffu >> w;
    float sum = 0.0;
    float h = 0.0;
    float3 dsum = 0.0, dh = 0.0;
    color = 0.0;
    [unroll] for (uint k = 0u; k < 8u; ++k)
    {
        uint3 o = uint3(k & 1u, (k >> 1u) & 1u, k >> 2u);
        uint3 j = pcg3d((((c >> w) + o) & mask) ^ key);
        float3 r = f - float3(o) - 0.7 * (float3(j >> 8u) / 16777216.0 - 0.5);
        // the window is zero where a cell leaves the eight, so nothing jumps
        float3 win = select(o == 1u, s, 1.0 - s);
        float3 dwin = select(o == 1u, ds, -ds);
        float e = exp(-8.0 * dot(r, r));
        float g = e * win.x * win.y * win.z;
        float3 dg = e * dwin * float3(win.y * win.z, win.x * win.z, win.x * win.y) - 16.0 * r * g;
        uint3 a = pcg3d(j ^ 0x5bd1e995u);
        // the grain's own face: how far out, and how tilted
        float3 t = float3(uint3(a.x, a.x >> 10u, a.x >> 20u) & 1023u) / 511.5 - 1.0;
        float hi = 2.0 * float(a.y >> 8u) / 16777216.0 - 1.0 + dot(t, r);
        sum += g;
        h += g * hi;
        dsum += dg;
        dh += dg * hi + g * t;
        if (colored)
        {
            uint m = a.z & 255u;
            color += g * (m < rock.upto.x ? rock.mineral[0] : m < rock.upto.y ? rock.mineral[1] : m < rock.upto.z ? rock.mineral[2] : rock.mineral[3]);
        }
    }
    h /= sum;
    color /= sum;
    return float4(h, (dh - dsum * h) / sum);
}

// q: the lattice point of the rock material (units of 2^-8 m). fp: footprint (m).
RockGrain rock_grain(LatticePoint3 q, float fp, uint lith)
{
    RgRock rock = rg_rock(lith);
    RockGrain o;
    o.tone = 1.0;
    o.grad = 0.0;
    o.lobe2 = rock.fine2;
    float drawn2 = 0.0;
    LatticePoint3 qf = rg_fine(q);
    [unroll] for (uint l = 0u; l < 3u; ++l)
    {
        uint w = 4u - l;
        float cell = float(1u << w) / 4096.0;
        float k = qz_w(cell, fp);
        float slope = rock.amp[l] / cell;
        float v = 2.0 * 1.749 * 1.749 * slope * slope;
        drawn2 += k * k * v;
        o.lobe2 += 0.6 * (1.0 - k * k) * v; // the flat faces, not the worn edges, make the highlight
        if (k > 0.0)
        {
            float3 color;
            float4 c = rg_cells(qf, w, rock, l == rock.crystal, color);
            o.grad += k * slope * c.yzw;
            if (l == rock.crystal)
                o.tone += k * (color - 1.0);
        }
    }
    o.tone /= 1.0 - 0.5 * min(drawn2, 0.8);
    return o;
}
