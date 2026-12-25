// Pools, riffles and steps inside a reach (water-rivers-0034). CPU twin: src/bedform.rs.
//
// The bake gives one mean depth and speed per reach. Real beds alternate: water thins and speeds
// up over a lip, plunges, breaks in a hydraulic jump and slows in the pool below it. One unit
// runs from a toe (the foot of a lip) to the next, at the spacing the bake already carries
// (step_cyc: 1 to 2 widths on steep beds, 6 widths for riffles).
//
//   depth ratio  r(u) = 1 + a (g(u) - mean g),  g = 6.75 u (1 - u)^2   (pool a third of the way)
//   speed ratio  1 / r        so every section carries the reach's discharge
//   travel time  + (gap / U) a (integral of g - mean g)   exact, closed, zero at both toes
//   jump         F1 from the speed at the lip plus 0.3 of the unit's drop, d1 = q / u1;
//                it breaks between F1 = 1.2 and 2.6 (undular below about 1.3 to 1.7: Ohtsu et al.
//                2001); roller length 4.7 (y2 - d1) (Hassanpour et al. 2017).

static const float BF_MEAN = 0.5625;

struct Bedform
{
    float x;      // m downstream of the last toe
    float gap;    // m from that toe to the next
    float ratio;  // local depth over the reach mean; the speed ratio is its inverse
    float lag_s;  // travel time beyond the reach mean's
    float skew;   // cross-section lean, -0.8 to 0.8: the pool hugs one bank, then the other
    float brk;    // 0 smooth or undular, 1 fully breaking jump
    float roller; // roller length (m)
    float tail;   // e-folding length of the foam trail (m)
};

float bf_hash01(float k)
{
    uint h = uint(int(k)) * 0x8da6b343u ^ (53u + 0x9e3779b9u) * 0xcb1ab31fu;
    h ^= h >> 16;
    h *= 0x7feb352du;
    h ^= h >> 15;
    h *= 0x846ca68bu;
    h ^= h >> 16;
    return float(h & 0xffffu) / 65536.0;
}

// How deep the pools are cut, by bed code (1 cascade, 2 step-pool, 3 plane, 4 pool-riffle, 5 dune).
float bf_amp(uint bed)
{
    return bed == 2u ? 1.1 : (bed == 4u ? 0.95 : (bed == 1u ? 0.75 : (bed == 5u ? 0.35 : 0.25)));
}

// cyc: step coordinate; len: mean unit length; slope, u, d: the reach's.
Bedform bedform_at(float cyc, float len, uint bed, float slope, float u, float d)
{
    Bedform o;
    float k = floor(cyc);
    float f = cyc - k;
    // Toes sit at a hashed place in each cycle: spacing between regular and random.
    float here = 0.1 + 0.8 * bf_hash01(k);
    bool past = f >= here;
    float from = past ? here : 0.1 + 0.8 * bf_hash01(k - 1.0) - 1.0;
    float to = past ? 1.1 + 0.8 * bf_hash01(k + 1.0) : here;
    o.gap = (to - from) * len;
    o.x = (f - from) * len;
    float t = saturate(o.x / o.gap);
    float a = bf_amp(bed);
    float g = 6.75 * t * (1.0 - t) * (1.0 - t);
    float gi = 6.75 * t * t * (0.5 + t * (0.25 * t - 0.6666667));
    o.ratio = 1.0 + a * (g - BF_MEAN);
    u = max(u, 0.05);
    o.lag_s = o.gap / u * a * (gi - BF_MEAN * t);
    float toe = past ? k : k - 1.0;
    float side = (int(toe) & 1) == 0 ? 1.0 : -1.0;
    o.skew = side * g * (bed == 4u ? 0.8 : (bed == 5u ? 0.6 : 0.4));
    float q = u * max(d, 0.02);
    float lip = u / (1.0 - a * BF_MEAN);
    float u1 = sqrt(lip * lip + 2.0 * 9.80665 * 0.3 * clamp(slope, 0.0, 0.8) * o.gap);
    float d1 = q / u1;
    float f1 = u1 / sqrt(9.80665 * d1);
    o.brk = bed == 5u ? 0.0 : smoothstep(1.2, 2.6, f1);
    o.roller = max(4.7 * d1 * (0.5 * sqrt(1.0 + 8.0 * f1 * f1) - 1.5), 0.15);
    // Bubbles leave at about 0.25 m/s; foam rafts last a second or two longer.
    o.tail = u * (0.7 + min(d / 0.25, 2.0));
    return o;
}

// Depth and speed factors at eta = across / half width. The lean moves water to one bank and
// keeps the section's area and discharge.
float2 bedform_section(Bedform b, float eta)
{
    float lean = 1.0 + b.skew * clamp(eta, -1.0, 1.0);
    return float2(b.ratio * lean, pow(lean, 0.6666667) / (b.ratio * (1.0 + 0.095 * b.skew * b.skew)));
}

// Foam share expected at x: the roller's dense body, then a trail.
float2 bedform_foam(Bedform b, float x)
{
    float s = x / b.roller;
    float d = max(s - 0.35, 0.0);
    float body = smoothstep(-0.08, 0.10, s) * exp(-1.5 * d * d);
    float trail = 0.34 * smoothstep(0.2, 1.0, s) * exp(-max(x - b.roller, 0.0) / b.tail);
    return b.brk * float2(0.86 * body, trail);
}

// Mean of the above over the unit, for footprints that cannot see the roller.
float bedform_foam_mean(Bedform b)
{
    float left = max(b.gap - b.roller, 0.0);
    float body = 0.86 * min(1.065 * b.roller, b.gap);
    float trail = 0.34 * (0.4 * min(b.roller, b.gap) + b.tail * (1.0 - exp(-left / b.tail)));
    return b.brk * min((body + 0.85 * trail) / b.gap, 0.9);
}

// Coverage whose mean over a unit normal field n is p, at any softness: phi((n + zp s) / t),
// s^2 = 1 + soft^2, t^2 = soft^2 + the variance the footprint has averaged out of n.
float probit_cover(float n, float p, float soft2, float lost)
{
    float q = clamp(p, 0.001, 0.999);
    float zp = atanh(2.0 * q - 1.0) / 0.851;
    return p <= 0.0 ? 0.0 : 0.5 + 0.5 * tanh(0.851 * (n + zp * sqrt(1.0 + soft2)) / sqrt(soft2 + lost));
}
