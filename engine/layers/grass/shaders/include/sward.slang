// The standing sward (ADR 0181): grass past the explicit blades as a layer of tussocks with depth.
//
// A painted canopy has no height, so from a standing eye the field turned flat where the blades
// thin out. Here the view ray enters a layer over the ground and is followed row by row through
// the far tufts' own lattice (grass.place, one tuft per level-24 cell: same address, same place,
// same growth field). Each tuft is a fan of strands with its own height and curing; colour is the
// canopy pass's mean, so the layer only moves light around within it. With distance every fourth
// tuft of a group of 2 x 2 stands for the group, so rows stay a few pixels apart.
//
// Constant trip counts, no `break` or `continue` (they hung the L40S).

static const uint SWARD_ROWS = 32u;
static const float SWARD_TOP = 1.9;  // tallest culm over the mean leaf height
static const uint SWARD_PICK = 0x5be0cd19u;

// Height above the anchor at local metres, bilinear in the far tufts' window.
float far_height(float2 q)
{
    float2 g = clamp(q / float(FAR_UNITS) + float(FAR_N / 2), 0.0, float(FAR_N) - 1.01);
    int2 gi = int2(floor(g));
    float2 f = g - float2(gi);
    return lerp(lerp(far_ground.Load(int3(gi, 0)).x, far_ground.Load(int3(gi + int2(1, 0), 0)).x, f.x),
                lerp(far_ground.Load(int3(gi + int2(0, 1), 0)).x, far_ground.Load(int3(gi + int2(1, 1), 0)).x, f.x), f.y);
}

float2 to_units(float2 m) { return float2(dot(fr.l2f.xy, m), dot(fr.l2f.zw, m)); }

// Child of a lattice group that stands for it at range, 0 to 3.
uint2 sward_pick(uint2 cell, uint shift)
{
    uint k = hash4(cell.x, cell.y, shift, SWARD_PICK).x;
    return uint2(k & 1u, (k >> 1u) & 1u);
}

// Height and tone in [0, 1] of the strand at s in [-1, 1] across a fan of `count` strands.
float2 sward_strands(float s, float count, uint seed)
{
    float v = (s * .5 + .5) * count;
    float iv = floor(v), f = v - iv;
    uint k = uint(int(iv) + 512) + (uint(count) << 12u);
    float2 a = float2(hash4(k, seed, 3u, 9u).xy & 0xffffu) / 65535.0;
    float2 b = float2(hash4(k + 1u, seed, 3u, 9u).xy & 0xffffu) / 65535.0;
    return lerp(a, b, f * f * (3.0 - 2.0 * f));
}

float sward_weight(float t) { return (1.0 - explicit_weight(t)) * (1.0 - smoothstep(FAR_R0, FAR_R1, t)); }

void sward_over(float3 p, SwardMean m, inout GrassTargets o)
{
    float3 eye = fr.cam_local.xyz;
    float3 rel = to_local(p - fr.anchor_rel.xyz) - eye;
    float d = length(rel);
    float3 D = rel / d;
    // Looking down there are no rows to see, and straight down no direction to follow.
    float level = 1.0 - smoothstep(.45, .75, -D.z);
    if (d < fr.lod.x || D.z > .10 || level <= 0.0)
        return;
    float reach = min(d, FAR_R1);
    float2 qO = to_units(eye.xy), qD = to_units(D.xy);
    // the drawn terrain is finer than this grid: take the difference at the hit along
    float off = d < FAR_R1 ? (eye.z + rel.z - far_height(qO + qD * d)) * (1.0 - smoothstep(200.0, FAR_R1, d)) : 0.0;

    // Where the ray first comes under the tallest culms, and where it is lowest: over a rise the
    // ground behind can be far away.
    const float top = .75;
    float first = -1.0, low_t = reach, low = 1e9, last_t = fr.lod.x, last_c = 1e9;
    float t = fr.lod.x, grow = pow(reach / fr.lod.x, 1.0 / 13.0);
    [loop] for (uint k = 0u; k < 14u; ++k)
    {
        float c = eye.z + D.z * t - far_height(qO + qD * t) - off;
        if (first < 0.0 && c < top)
            first = last_c > 1e8 ? t : lerp(last_t, t, saturate((last_c - top) / max(last_c - c, 1e-4)));
        if (c < low) { low = c; low_t = t; }
        last_t = t;
        last_c = c;
        t *= grow;
    }
    if (first < 0.0)
        return;
    if (low_t < .9 * d) // the grass on a rise in front of the ground this pixel shows
    {
        float unused;
        canopy_at(p * (low_t / d), unused, m);
    }
    if (m.density <= 0.0 || m.height <= 0.0 || dot(m.lit, float3(1.0)) <= 0.0)
        return;

    float per_m = length(fr.l2f.xy);
    float zoom = max(1.0, sqrt(fr.anchor_rel.w / 1500.0)); // a long lens resolves single tufts further out
    float far0 = 70.0 * zoom, far1 = 140.0 * zoom;
    uint shift = first < far0 ? 8u : first < far1 ? 9u : 10u;
    float S = float(1u << shift);
    uint2 origin = fr.cell0.yz * 64u;
    float2 frac0 = float2(origin & 1023u);
    qO += frac0; // from here on units from a level-22 lattice corner
    uint2 base = (origin >> 10u) << (10u - shift);

    bool ax = abs(qD.x) > abs(qD.y);
    float oa = ax ? qO.x : qO.y, da = ax ? qD.x : qD.y;
    float ob = ax ? qO.y : qO.x, db = ax ? qD.y : qD.x;
    int dir = da > 0.0 ? 1 : -1;
    int row0 = int(floor((oa + da * first) / S));
    float q2 = dot(qD, qD);
    float occupied = saturate(m.density * .18);

    float3 sun = to_local(fr.sun.xyz);
    float2 side = float2(D.y, -D.x) / max(length(D.xy), 1e-4); // to the right of the ray
    float across_sun = dot(side, sun.xy);
    float ahead = saturate(dot(D.xy, sun.xy));
    // Light through the layer along the sun ray: the lower the sun, the more grass in its way.
    float thick = .42 / max(sun.z, .16);
    float3 sky_lit = max(m.lit - m.sun, 0.0);

    float clear = 1.0;
    float3 lit = float3(0.0), direct = float3(0.0);
    [loop] for (uint n = 0u; n < SWARD_ROWS; ++n)
    {
        int row = row0 + dir * int(n);
        float tm = ((float(row) + .5) * S - oa) / da;
        float2 qm = qO - frac0 + qD * tm;
        float under = clear > .02 ? eye.z + D.z * tm - far_height(qm) - off : 0.0;
        // taller and shorter ground over about two metres, as the blades have it
        float2 qf = floor(qm);
        float growth = (fnoise(int2(origin) + int2(qf), qm - qf, 10u, 0x713bu) - 127.5) * (.72 / 128.0);
        float edge = 1.0 - smoothstep(float(SWARD_ROWS) - 6.0, float(SWARD_ROWS), float(n) + .5);
        int mid = int(floor((ob + db * tm) / S));
        if (clear > .02) // covered: the rows behind add nothing
        [unroll] for (int j = -1; j <= 1; ++j)
        {
            int2 c = ax ? int2(row, mid + j) : int2(mid + j, row);
            uint2 cell = base + uint2(c);
            int2 c8 = c;
            uint2 a8 = cell;
            if (shift == 10u) { uint2 k = sward_pick(a8, 10u); a8 = a8 * 2u + k; c8 = c8 * 2 + int2(k); }
            if (shift >= 9u) { uint2 k = sward_pick(a8, 9u); a8 = a8 * 2u + k; c8 = c8 * 2 + int2(k); }
            uint4 h = hash4(a8.x, a8.y, fr.cell0.x, 0x8f1bbcdcu); // grass.place far tuft
            float2 dq = float2(c8) * 256.0 + float2(h.xy & 255u) - qO;
            float tc = dot(dq, qD) / q2;
            float x = (dq.x * qD.y - dq.y * qD.x) / sqrt(q2) / per_m;
            // the ones that will not stand for their group shrink away before the group takes over
            uint2 g9 = a8 >> 1u, g10 = a8 >> 2u;
            float g1 = smoothstep(.70 * far0, .98 * far0, tc), g2 = smoothstep(.70 * far1, .98 * far1, tc);
            float keep = 1.0;
            if (shift == 8u && any(sward_pick(g9, 9u) != (a8 & 1u))) keep = 1.0 - g1;
            if (shift <= 9u && any(sward_pick(g10, 10u) != (g9 & 1u))) keep *= 1.0 - g2;
            float4 r = float4(hashf(h.z), hashf(h.w), float(h.x >> 24u) / 255.0, float(h.y >> 24u) / 255.0);
            float foot = tc / fr.anchor_rel.w;
            float wide = m.radius * (1.0 + .9 * g1 + .9 * g2) * (1.0 + .5 * growth) * (.95 + .75 * r.y);
            float H = max(m.height * 1.25 * (.70 + .60 * r.x) * (1.0 + growth) * keep, .02);
            float y = under + D.z * (tc - tm);
            float u = max(y / H, 0.0);
            float hw = wide * (.55 + .60 * min(u, 1.0)) + .5 * foot;
            float s = x / hw;
            // Strands at about two pixels each, in two octaves so that nothing changes at once as
            // the eye comes nearer: up to the count of real blade bundles, down to the fan's mean.
            float want = clamp(2.0 * hw / (1.9 * foot), 1.0, wide * 90.0);
            float lg = log2(want), lf = floor(lg);
            float2 strand = lerp(sward_strands(s, exp2(lf), h.z), sward_strands(s, exp2(lf + 1.0), h.z), lg - lf);
            strand = lerp(float2(.5), strand, smoothstep(1.0, 2.5, want));
            float tip = .42 + .92 * strand.x;
            float soft = foot / H;
            float body = (1.0 - smoothstep(tip - .22, tip + .06 + soft, u)) * (.42 + .80 * strand.y);
            float culm = .55 * strand.y * strand.y * (1.0 - smoothstep(1.0, 1.25 + .75 * strand.x, u));
            float a = max(body, culm) * saturate((1.0 - s * s) * 1.8);
            a *= level * edge * keep * sward_weight(tc) * smoothstep(-.15, .15, occupied - r.w * .9) * saturate((d - tc) * 4.0 + 1.0);
            a = saturate(a) * (tc > fr.lod.x ? 1.0 : 0.0);
            // light: from the top down along the sun ray, the sunward flank first, tips against the sun glow
            float up1 = min(u, 1.15);
            float sv = exp(-thick * (1.0 - up1)) * exp(thick * .42) * (1.0 + .45 * across_sun * clamp(s, -1.0, 1.0))
                     * (1.0 + ahead * .55 * (up1 - .6));
            float kv = lerp(.66, 1.24, up1);
            float3 tone = lerp(float3(.80, .98, .84), float3(1.17, 1.05, 1.06), r.w * .55 + .45 * strand.y) * (.80 + .40 * strand.x);
            float3 dc = m.sun * tone * max(sv, 0.0);
            lit += clear * a * (dc + sky_lit * tone * kv);
            direct += clear * a * dc;
            clear *= 1.0 - a;
        }
    }
    float cover = 1.0 - clear;
    if (cover < 1.0 / 255.0)
        return;
    const float3 Y = float3(0.2126, 0.7152, 0.0722);
    float a0 = o.ldr.a, share0 = o.surf.b;
    // what shows between tufts lies in their shade
    float gap = 1.0 - .18 * cover * (d < FAR_R1 ? 1.0 : 0.0);
    float a1 = cover + clear * a0;
    o.ldr = float4((lit + clear * a0 * gap * o.ldr.rgb) / max(a1, 1e-4), a1);
    o.surf = float4(cover, saturate(dot(direct, Y) / max(dot(lit, Y), 1e-6)) * cover, clear * share0, a1);
}
