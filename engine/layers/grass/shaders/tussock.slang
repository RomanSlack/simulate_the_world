// Whole tussocks as instances of a library of bent strips (ADR 0175, src/tussock.rs).
// Included by grass.slang. The strips are measured leaves and stalks at true width: under a
// pixel they keep one pixel of geometry and fade by width, so a far leaf is a faint line.

static const uint TUFT_LEVELS = 5u;
static const uint TUFT_VARIANTS = 5u;
static const uint TUFT_SEGS[5] = { 5u, 3u, 2u, 2u, 2u };
// Points of the six along a strip that a level uses.
static const uint TUFT_NODE[5][6] = {
    { 0u, 1u, 2u, 3u, 4u, 5u }, { 0u, 2u, 4u, 5u, 5u, 5u }, { 0u, 3u, 5u, 5u, 5u, 5u }, { 0u, 3u, 5u, 5u, 5u, 5u }, { 0u, 3u, 5u, 5u, 5u, 5u }
};
static const float TUFT_HEADS[5] = { 3.0, 3.0, 3.0, 2.0, 1.0 }; // strands per head
// A level ends at this distance (m) for a bluebunch wheatgrass of mean size, and hands its
// strips over from the first number on.
static const float2 TUFT_REACH[5] = { float2(3.2, 4.8), float2(8.5, 13.0), float2(19.0, 28.0), float2(46.0, 62.0), float2(1e6, 2e6) };

[[vk::binding(18, 0)]] StructuredBuffer<float4> tuft_strips; // 8 per strip
// Size per species (f32 bits; [14], [15]: which species are the dry-patch annual and sod), then four words per
// plant and level (first entry, entries, leaf widening, stalk widening), then the lists.
[[vk::binding(19, 0)]] StructuredBuffer<uint> tuft_lists;
static const uint TUFT_HEAD = 16u;

// Level of a plant at lens distance `d`, and how far (0..1) it has gone over to the next.
uint tuft_level(float d, float size, float rnd, out float over)
{
    float x = d / clamp(size, .12, 1.8) * (.9 + .2 * rnd);
    uint l = 0u;
    [unroll] for (uint k = 0u; k < TUFT_LEVELS - 1u; k++)
        if (x > TUFT_REACH[k].y) l = k + 1u;
    over = smoothstep(TUFT_REACH[l].x, TUFT_REACH[l].y, x);
    return l;
}

BladeOut tuft_vertex(uint level, uint vid, uint inst)
{
    BladeOut o;
    o.pos = float4(0.0, 0.0, -1.0, 1.0);
    o.n = float3(0.0, 0.0, 1.0);
    o.rel = float3(0.0);
    o.refl = float3(0.0);
    o.misc = float4(0.0);
    o.t = float3(0.0, 0.0, 1.0);
    o.aa = 0.0;
    o.load = 0.0;
    o.leaf = float4(0.0);
    o.hab = 0.0;
    o.motion = float2(0.0);
    o.shine = 1.0;
    o.ext = float4(0.0);

    uint per = 2u * (TUFT_SEGS[level] + 1u);
    uint entry = vid / per, rest = vid - entry * per;
    uint point = rest >> 1u, edge = rest & 1u;
    uint bucket = TUFT_BUCKET + level;
    uint group = clump_order[bucket * INSTANCES + inst]; // plant, first strip / 8 << 18
    entry += (group >> 18u) * 8u;
    Clump c = clumps_ro[bucket * CAPACITY + (group & 0x3ffffu)];
    uint sp = c.info.x & 255u;
    uint hd = TUFT_HEAD + ((sp * TUFT_VARIANTS + ((c.info.x >> 8u) & 7u)) * TUFT_LEVELS + level) * 4u;
    uint count = tuft_lists[hd + 1u];
    if (entry >= count) return o;

    Species S = species[sp];
    float hs = float(c.info.w & 0xffffu) / 16384.0;
    float over = float((c.info.x >> 16u) & 255u) / 255.0;
    uint4 ch = hash4(c.info.y, c.info.z, 0x9b05688cu, 0x1f83d9abu);
    float age = hashf(ch.x), tone = hashf(ch.y), flowered = hashf(ch.w);
    uint4 cg = hash4(ch.x, ch.y, 0x5be0cd19u, 3u);
    float3 up = fr.basis_u.xyz, ea = fr.basis_e.xyz, no = fr.basis_n.xyz;

    // The list for the side the eye is on, in the plant's own frame.
    float turn = 2.0 * PI * hashf(cg.x);
    float2 rot = float2(cos(turn), sin(turn));
    float2 eye = -float2(dot(c.pos.xyz, ea), dot(c.pos.xyz, no));
    float2 eye_p = float2(rot.x * eye.x + rot.y * eye.y, rot.x * eye.y - rot.y * eye.x);
    uint sector = uint(int(round(atan2(eye_p.y, eye_p.x) * (8.0 / (2.0 * PI)))) + 8) & 7u;
    uint e = tuft_lists[tuft_lists[hd] + sector * count + entry];
    uint at = (e & 0xfffffu) * 8u;
    float4 a6 = tuft_strips[at + 6u], a7 = tuft_strips[at + 7u];
    uint kind = uint(a6.w + .5); // 0 leaf, 1 thatch, 2 stalk, 3 floret or awn, 4 whole head
    float rnd = a7.x, part = a7.y;
    bool stalk = kind >= 2u;
    uint4 h = hash4(e & 0xfffffu, c.info.y, c.info.z, 0x6a09e667u);
    float r6 = hashf(h.x), r7 = hashf(h.y), r8 = hashf(h.z), r11 = hashf(h.w);

    // Strips handing over to the next level narrow away while the ones that stay widen.
    bool stays = (e & 0x40000000u) != 0u, fresh = (e & 0x80000000u) != 0u;
    float widen = asfloat(tuft_lists[hd + (stalk ? 3u : 2u)]);
    if (kind == 3u) widen = 1.0;
    if (kind == 4u) widen = lerp(3.0 / TUFT_HEADS[level], 3.0 / TUFT_HEADS[min(level + 1u, TUFT_LEVELS - 1u)], stays && !fresh ? over : 0.0) * lerp(widen, asfloat(tuft_lists[hd + (level + 1u < TUFT_LEVELS ? 7u : 3u)]), stays ? over : 0.0);
    float fade = 1.0;
    if (level + 1u < TUFT_LEVELS)
    {
        if (!fresh || !stays) fade = stays ? 1.0 : 1.0 - over;
        if (fresh) fade = stays ? over : 0.0;
        if (stays && kind < 3u) widen = lerp(widen, asfloat(tuft_lists[hd + 4u + (stalk ? 3u : 2u)]), over);
    }
    // How many stalks flowered this year, and how much of last year's growth still lies there.
    if (stalk) fade *= smoothstep(.0, .12, .30 + 1.1 * flowered - part);
    if (kind == 1u) fade *= smoothstep(.0, .2, .25 + 1.15 * age - rnd);
    if (fade <= 0.0) return o;

    uint knot = TUFT_NODE[level][point];
    uint before = point > 0u ? TUFT_NODE[level][point - 1u] : knot;
    uint after = point < TUFT_SEGS[level] ? TUFT_NODE[level][point + 1u] : knot;
    float4 nd = tuft_strips[at + knot];
    float3 q = nd.xyz, tg = tuft_strips[at + after].xyz - tuft_strips[at + before].xyz;
    float3 foot = tuft_strips[at].xyz;
    // Broken last year's stalks fold down past the break.
    bool old = stalk && hashf(hash4(asuint(part), c.info.y, 5u, 1u).x) < .06 + .20 * age;
    // the plant leans as one: pushed to a side, and a little with the prevailing wind
    float slump = 2.0 * PI * hashf(ch.z);
    float2 lean = float2(cos(slump), sin(slump)) * (.05 + .30 * age * hashf(cg.y)) + fr.wind.xy * .10;
    if (old)
    {
        // last year's stalks have shed their heads and slump
        if (kind >= 3u) return o;
        lean += float2(cos(part * 90.0), sin(part * 90.0)) * .55;
    }
    float2 xy = float2(rot.x * q.x - rot.y * q.y, rot.y * q.x + rot.x * q.y);
    float2 txy = float2(rot.x * tg.x - rot.y * tg.y, rot.y * tg.x + rot.x * tg.y);
    float z = max(q.z, 0.0), H = max(S.shape.x, S.shape.y);
    float bow = z * (.45 + .55 * z / H), slope = .45 + 1.1 * z / H;
    float3 pl = float3(xy + lean * bow, q.z - .5 * dot(lean, lean) * bow) * hs;
    float3 tl = float3(txy + lean * (slope * tg.z), tg.z * (1.0 - .5 * dot(lean, lean) * slope));
    float2 sxy = float2(rot.x * a6.x - rot.y * a6.y, rot.y * a6.x + rot.x * a6.y);
    float3 side = ea * sxy.x + no * sxy.y + up * a6.z;

    // each foot on the ground under it, not all on the level of the plant's middle
    float dz = 0.0;
    float far2 = dot(c.pos.xyz, c.pos.xyz);
    if (far2 < 144.0)
    {
        float3 root = to_local(c.pos.xyz - fr.anchor_rel.xyz);
        float2 under = root.xy + float2(rot.x * foot.x - rot.y * foot.y, rot.y * foot.x + rot.x * foot.y) * hs;
        if (kind == 1u) under = root.xy + pl.xy; // thatch lies on the slope
        dz = (grid_height(dot(fr.l2f.xy, under), dot(fr.l2f.zw, under)) - root.z) * (1.0 - smoothstep(8.0, 12.0, sqrt(far2)));
    }

    // wind: tillers bow from the foot, a stalk and its head together
    float shelter = float(asuint(c.pos.w) & 255u) / 255.0;
    float4 felt = wind_pair(fr.wind_field, c.pos.xyz, .12) * shelter;
    o.shine = honami(felt.xy, fr.wind_field[8].z * wind_exposure(fr.wind_field, c.pos.xyz) * shelter);
    float phase = stalk ? part : rnd;
    float give = kind == 1u ? .15 : stalk ? 1.3 : .8;
    float2x2 gust;
    [unroll] for (uint f = 0u; f < 2u; f++)
    {
        float2 air = f == 0u ? felt.xy : felt.zw;
        float beat = wind_beat(fr.wind_field, f, 1.6 + 1.5 * phase, phase).x;
        gust[f] = air * (give * .69 / (7.0 + length(air)) * (1.0 + .17 * beat));
    }
    float reach = z * hs * (.3 + .2 * z / H);
    float2 push = gust[0] * reach, was = gust[1] * reach;
    float fall = z > 0.0 ? .5 / (z * hs) : 0.0; // a bowed stem keeps its length
    pl += float3(push, -fall * dot(push, push));
    tl.xy += gust[0] * ((.3 + .4 * z / H) * tl.z);
    float3 moved = float3(was - push, fall * (dot(push, push) - dot(was, was)));

    // the walker's feet press the plant down and aside
    if (fr.trail[0].w > 0.0 && far2 < 36.0)
    {
        float3 here = c.pos.xyz + ea * pl.x + no * pl.y + up * dz;
        float press = 0.0;
        float2 away = float2(0.0);
        [loop] for (uint i = 0u; i < 32u; ++i)
        {
            float4 step = fr.trail[i];
            float3 d = here - step.xyz;
            float2 dxy = float2(dot(d, ea), dot(d, no));
            float force = step.w * (1.0 - smoothstep(.085, .30, length(dxy))) * (1.0 - smoothstep(.32, .68, abs(dot(d, up) - fr.snow.x)));
            press = max(press, saturate(force));
            away += force * dxy;
        }
        pl.xy += away / max(length(away), 1e-3) * (press * .5 * max(pl.z, 0.0));
        pl.z *= 1.0 - .93 * press;
        moved *= 1.0 - press;
    }

    float3 pc = c.pos.xyz + ea * pl.x + no * pl.y + up * (pl.z + dz - fr.snow.x);
    float3 axis = normalize(ea * tl.x + no * tl.y + up * tl.z + up * 1e-5);
    side = normalize(side - axis * dot(side, axis) + ea * 1e-4);

    // width: true width times the share of strips left out, seen from its side if flat
    bool round = kind == 2u || (kind < 2u && S.count.z != 0u);
    float width = nd.w * widen * lerp(1.0, hs, .5);
    float3 across = cross(axis, pc);
    float len2 = dot(across, across);
    float3 raster = len2 > 1e-10 ? across * rsqrt(len2) : side;
    if (!round && kind < 3u) width *= lerp(abs(dot(side, raster)), 1.0, .12);
    float fp = length(pc) / fr.anchor_rel.w;
    float wg = max(width, fp);
    float wd = wg + fp;
    float sgn = float(edge) * 2.0 - 1.0;
    float t = float(knot) / 5.0;
    o.aa = width / wg * a7.w * fade * explicit_weight(length(to_local(c.pos.xyz).xy));
    // nothing right in front of the lens
    o.aa *= smoothstep(.12, .35, length(pc));
    float3 p = pc + raster * (.5 * wd * sgn);
    o.pos = mul(fr.view_proj, float4(p, 1.0));
    o.motion = object_motion(fr.view_proj, p, p + ea * moved.x + no * moved.y + up * moved.z);
    o.rel = p;
    o.n = normalize(cross(axis, side));
    o.t = axis;
    o.hab = pl.z;
    float hf = saturate(pl.z / max(S.shape.x * hs, .05));

    // pigment
    float cure_bias = (float(c.info.x >> 24u) / 255.0 - 0.5) * PATCH_CURE;
    float delay = green_delay(fr.debug.w + dot(c.pos.xyz - fr.anchor_rel.xyz, up));
    float3 tint = drift_tint(cure_bias);
    float trans;
    float3 refl;
    if (stalk)
    {
        float3 head = lerp(S.head.rgb, S.green.rgb * 1.35, .79 * delay);
        refl = old ? float3(.150, .122, .086) : lerp(head, head * float3(1.06, .95, .84), tone * .8) * tint;
        refl *= .78 + .44 * hashf(hash4(asuint(part), c.info.z, 7u, 1u).x);
        if (kind == 2u)
            refl *= lerp(lerp(float3(.80, .62, .48), float3(.62, .80, .52), tone), float3(1.0), smoothstep(.0, .60, t));
        else
            refl *= lerp(float3(1.08, 1.05, 1.06), float3(1.0), delay) * (.85 + .3 * r8);
        trans = kind == 2u ? .15 : .45; // glumes and awns glow against the sun
    }
    else if (kind == 1u)
    {
        refl = lerp(WEATHERED * float3(.80, .82, .88), WEATHERED * float3(1.30, 1.20, 1.02), r11) * (.75 + .5 * r8);
        trans = .22;
    }
    else
    {
        bool cured = r7 < saturate(S.cured.w + cure_bias + tussock_cure(tone) - .55 * delay);
        float3 straw = S.cured.rgb * lerp(float3(.88, .79, .72), float3(1.12, 1.14, 1.20), r11 * .75 + .25 * tone) * tint;
        float3 live = S.green.rgb * lerp(float3(.76, .86, .66), float3(1.36, 1.18, .90), r11 * .7 + .3 * hashf(ch.z));
        refl = cured ? straw : live;
        trans = cured ? .35 : S.green.w;
        float tip = cured ? 0.0 : (.15 + .75 * r8) * (1.0 - .74 * delay);
        refl = lerp(refl, S.cured.rgb, smoothstep(1.0 - tip * .6, 1.001, t));
        refl *= .72 + .56 * r6;
        // sheaths and stubs of earlier years round the foot
        refl = lerp(refl, WEATHERED * (.70 + .35 * r11), .75 * age * (1.0 - smoothstep(.12, .42, t)));
        refl *= lerp(float3(.86, .74, .62), float3(1.0), smoothstep(.0, .22, t));
    }
    if (fr.snow.x > 0.0)
    {
        float grey = dot(refl, float3(.21, .72, .07));
        refl = lerp(refl, grey * float3(1.12, .96, .76), smoothstep(.0, .07, fr.snow.x) * (.25 + .52 * r7));
        float held = fr.plant_snow.x * (1.0 - fr.plant_snow.w) * (.58 + .42 * r6);
        o.load = smoothstep(.1, .78, held * (stalk ? smoothstep(.61, .90, t) : .18 + .78 * sin(PI * t))) * (stalk ? .45 : .9);
    }
    o.refl = refl;
    o.misc = float4(hf, trans, sgn * wd / wg, round ? 1.0 : 0.0);
    o.leaf = float4(t, rnd, 0.0, 0.0);
    o.ext = float4(.5 * wd * sgn, .5 * width, -1.0, t * a7.z); // z: a library strip
    return o;
}

[shader("vertex")]
BladeOut vs_t0(uint vid : SV_VulkanVertexID, uint inst : SV_VulkanInstanceID) { return tuft_vertex(0u, vid, inst); }
[shader("vertex")]
BladeOut vs_t1(uint vid : SV_VulkanVertexID, uint inst : SV_VulkanInstanceID) { return tuft_vertex(1u, vid, inst); }
[shader("vertex")]
BladeOut vs_t2(uint vid : SV_VulkanVertexID, uint inst : SV_VulkanInstanceID) { return tuft_vertex(2u, vid, inst); }
[shader("vertex")]
BladeOut vs_t3(uint vid : SV_VulkanVertexID, uint inst : SV_VulkanInstanceID) { return tuft_vertex(3u, vid, inst); }
[shader("vertex")]
BladeOut vs_t4(uint vid : SV_VulkanVertexID, uint inst : SV_VulkanInstanceID) { return tuft_vertex(4u, vid, inst); }
