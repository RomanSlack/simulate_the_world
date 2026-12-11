// S13 real-time engine: E0 blades (all blades near, hash-pruned and widened farther),
// E1 canopy-layer material (runtime SAILH-type integral over measured structure).

@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var<storage, read> tab: array<f32>;

struct Rec { p: vec4f, q: vec4f, e: vec4u };   // root rel. camera + half width; q1, q2; eu (f32 bits), rho, tau packed
struct Bk { ns: u32, cap: u32, base: u32, pad: u32 };

// ---------------------------------------------------------------- generation (compute)
@group(0) @binding(2) var<storage, read_write> args: array<atomic<u32>>; // 5 x DrawIndirectArgs
@group(0) @binding(3) var<storage, read_write> recs: array<Rec>;          // all buckets, bucket b at caps[b] offset
// CAP0..CAP4 (bucket capacities) are injected by the host
fn bucket_base(b: u32) -> u32 {
    switch b {
        case 0u: { return 0u; }
        case 1u: { return CAP0; }
        case 2u: { return CAP0 + CAP1; }
        case 3u: { return CAP0 + CAP1 + CAP2; }
        default: { return CAP0 + CAP1 + CAP2 + CAP3; }
    }
}
fn bucket_cap(b: u32) -> u32 {
    switch b {
        case 0u: { return CAP0; }
        case 1u: { return CAP1; }
        case 2u: { return CAP2; }
        case 3u: { return CAP3; }
        default: { return CAP4; }
    }
}
fn rk(k: u32) -> f32 { return u.lod.x * f32(2u << k); }
fn fade_k(k: u32, d: f32) -> f32 {
    if (k == KMAX) { return 1.0; }
    let r = rk(k);
    return 1.0 - smoothstep(r, 1.3 * r, d);
}
fn kept_fraction(d: f32) -> f32 {
    var f = 1.0 / f32(1u << KMAX);
    for (var k = 0u; k < KMAX; k++) { f += fade_k(k, d) / f32(2u << k); }
    return f;
}
// footprint metres used for the E0/E1 blend (geometric mean of lateral and along-view footprint)
fn footprint(dist: f32, sing: f32) -> f32 { return dist / (u.lodcam.w * sqrt(max(sing, 0.02))); }
fn in_frustum(c: vec3f, r: f32) -> bool {
    let p = c - u.cam.xyz;
    let z = dot(p, u.fwd.xyz);
    if (z < -r) { return false; }
    let asp = u.res.x / u.res.y;
    let tx = u.fwd.w * asp;
    let ty = u.fwd.w;
    let x = dot(p, u.right.xyz);
    let y = dot(p, u.up.xyz);
    let kx = r * sqrt(1.0 + tx * tx);
    let ky = r * sqrt(1.0 + ty * ty);
    return abs(x) <= z * tx + kx && abs(y) <= z * ty + ky;
}
fn pack_blade(b: Blade, hw: f32) -> Rec {
    var r: Rec;
    r.p = vec4f(b.root - u.cam.xyz, hw);
    r.q = vec4f(b.q1, b.q2);
    r.e = vec4u(pack2x16float(b.eu), pack4x8unorm(vec4f(b.rho * 4.0, 0.0)), pack4x8unorm(vec4f(b.tau * 4.0, 0.0)), 0u);
    return r;
}
// width factor that gives an ns-segment tapered strip the leaf area of the true ribbon
// (a 1-segment strip is a triangle with about 60% of the area of the curved, 1 - s^3 tapered blade)
// strip vertex width: the mean of the true taper over the half segments around the vertex, so a coarse
// strip keeps the width distribution along the blade (a triangle would move the area down to the base,
// where neighbours hide it)
fn taper_v(i: u32, ns: u32) -> f32 {
    let h = 0.5 / f32(ns);
    let s = f32(i) / f32(ns);
    let a = max(s - h, 0.0);
    let b = min(s + h, 1.0);
    return 1.0 - (b * b * b * b - a * a * a * a) / (4.0 * (b - a));
}
fn strip_area(b: Blade, ns: u32) -> f32 {
    var a = 0.0;
    var p0 = bez(b, 0.0);
    var w0 = taper_v(0u, ns);
    for (var i = 1u; i <= ns; i++) {
        let s = f32(i) / f32(ns);
        let p1 = bez(b, s);
        let w1 = taper_v(i, ns);
        a += 0.5 * (w0 + w1) * length(p1 - p0);
        p0 = p1;
        w0 = w1;
    }
    return a;
}
fn with_area(r0: Rec, b: Blade, ns: u32) -> Rec {
    var r = r0;
    r.e.w = bitcast<u32>(strip_area(b, 32u) / max(strip_area(b, ns), 1e-9));
    return r;
}
fn emit(b: u32, r: Rec) {
    let i = atomicAdd(&args[b * 4u + 1u], 1u);
    if (i < bucket_cap(b)) { recs[bucket_base(b) + i] = r; }
}

@compute @workgroup_size(64)
fn gen(@builtin(workgroup_id) wg: vec3u, @builtin(local_invocation_index) li: u32) {
    g_ovr = u.ovr.xy;
    let flat = i32(wg.y * 65535u + wg.x);
    var k = 0u;
    var start = 0;
    for (var j = 0u; j <= KMAX; j++) {
        let g = u.lvl[j].z;
        if (flat < start + g * g) { k = j; break; }
        start += g * g;
        k = 99u;
    }
    if (k > KMAX) { return; }
    let g = u.lvl[k].z;
    let c = flat - start;
    let ci = u.lvl[k].x + c % g;
    let cj = u.lvl[k].y + c / g;
    let sk = S0 * f32(1u << k);
    let lo = vec2f(f32(ci), f32(cj)) * sk - REACH;
    let hi = lo + sk + 2.0 * REACH;
    // cell culling: distance band of this level, E1-only region, frustum
    let lc = u.lodcam.xyz;
    let cp = clamp(lc, vec3f(lo, 0.0), vec3f(hi, HTOP));
    let dmin = length(cp - lc);
    if (k < KMAX && dmin > 1.3 * rk(k)) { return; }
    if (footprint(dmin, (lc.z - HTOP) / max(dmin, 1e-3)) > u.lod.z && lc.z > HTOP) { return; }
    let ctr = vec3f(0.5 * (lo + hi), 0.5 * HTOP);
    let rad = length(vec3f(hi - lo, HTOP)) * 0.5;
    let smr = u.smc.w + 0.3 + HTOP * length(u.sun.xy) / max(u.sun.z, 0.2);
    let shadow = (u.ctl.x & F_SM) != 0u && all(abs(ctr.xy - u.smc.xy) <= vec2f(smr + rad));
    if (!in_frustum(ctr, rad) && !shadow) { return; }
    let ch = cell_hash(k, ci, cj);
    let mk = mslots(k);
    var bl: Blade;
    for (var n = li; n < mk; n += 64u) {
        let root = slot_root(k, ci, cj, n, ch);
        let d = length(vec3f(root, 0.12) - lc);
        let fd = fade_k(k, d);
        if (fd <= 0.0) { continue; }
        let sing = (lc.z - 0.12) / max(d, 1e-3);
        if (footprint(d, sing) > u.lod.z && lc.z > HTOP) { continue; }
        if (!slot_blade(k, n, ch, root, u.cam.w, &bl)) { continue; }
        let hw = bl.hw * fd / kept_fraction(d);
        let mid = bl.root + 0.5 * vec3f(bl.eu * bl.q2.x, bl.q2.y);
        let r = pack_blade(bl, hw);
        if (shadow && all(abs(root - u.smc.xy) <= vec2f(smr))) { emit(4u, with_area(r, bl, 7u)); }
        if (!in_frustum(mid, 0.5 * bl.len + hw)) { continue; }
        let dc = max(length(mid - u.cam.xyz) - 0.5 * bl.len, 1e-3);
        let px = bl.len * u.lodcam.w / dc;
        var bk = 0u;
        if (px > 4.0) { bk = 1u; }
        if (px > 24.0) { bk = 2u; }
        if (px > 200.0) { bk = 3u; }
        emit(bk, with_area(r, bl, select((2u << bk) - 1u, NS0, bk == 0u)));
    }
}

// ---------------------------------------------------------------- blade rasterization
@group(0) @binding(10) var<storage, read> rin: array<Rec>;
@group(0) @binding(11) var<uniform> bk: Bk;
@group(0) @binding(4) var smap: texture_depth_2d;
@group(0) @binding(5) var smp: sampler_comparison;

struct VO {
    @builtin(position) pos: vec4f,
    @location(0) wp: vec3f,
    @location(1) n: vec3f,
    @location(2) @interpolate(flat) rt: vec2u,
};
fn unpack_rec(r: Rec) -> Blade {
    var b: Blade;
    b.root = r.p.xyz;
    b.hw = r.p.w;
    b.q1 = r.q.xy;
    b.q2 = r.q.zw;
    b.eu = unpack2x16float(r.e.x);
    return b;
}
fn clip_of(p: vec3f) -> vec4f {
    let asp = u.res.x / u.res.y;
    let x = dot(p, u.right.xyz) / (u.fwd.w * asp);
    let y = dot(p, u.up.xyz) / u.fwd.w;
    let z = dot(p, u.fwd.xyz);
    return vec4f(x, y, NEAR, z);
}
fn blade_vertex(vi: u32, ii: u32) -> VO {
    var o: VO;
    if (ii >= bk.cap) { o.pos = vec4f(0.0, 0.0, -1.0, 1.0); return o; }
    let r = rin[bk.base + ii];
    var b = unpack_rec(r);
    b.hw *= bitcast<f32>(r.e.w);
    let seg = vi / 2u;
    let sd = f32(vi & 1u) * 2.0 - 1.0;
    let s = f32(seg) / f32(bk.ns);
    let q = bez(b, s);
    let es = side_of(b);
    let p = b.root + vec3f(b.eu * q.x, q.y) + es * (b.hw * taper_v(seg, bk.ns) * sd);
    o.wp = p;
    o.n = blade_normal(b, s);
    o.rt = r.e.yz;
    o.pos = clip_of(p);
    return o;
}
@vertex
fn vs_blade(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> VO { return blade_vertex(vi, ii); }

fn sm_vis(w: vec3f) -> vec2f {
    // (visibility, weight) from the near-field shadow map
    if ((u.ctl.x & F_SM) == 0u || u.sml.w <= 0.0) { return vec2f(1.0, 0.0); }
    let rel = w - u.smc.xyz;
    let lu = dot(rel, u.sml.xyz) / u.smc.w;
    let lv = dot(rel, u.smu.xyz) / u.smc.w;
    let m = max(abs(rel.x), abs(rel.y)) / u.smc.w;
    let wgt = u.sml.w * (1.0 - smoothstep(0.75, 0.95, m));
    if (wgt <= 0.0) { return vec2f(1.0, 0.0); }
    let uv = vec2f(lu * 0.5 + 0.5, 0.5 - lv * 0.5);
    let z = 0.5 - dot(rel, u.sun.xyz) / 12.0 - 0.00002;
    var v = 0.0;
    let ts = 1.0 / 4096.0;
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            v += textureSampleCompareLevel(smap, smp, uv + vec2f(f32(i), f32(j)) * ts, z);
        }
    }
    return vec2f(v / 9.0, wgt);
}

struct Stat { dn: DB, bn: DB, lai: f32, kv: f32, ks: f32 };
fn stat_at(w: vec3f, v: vec3f, fw: f32) -> Stat {
    var st: Stat;
    st.dn = dnode(dens_f(w.xy, fw));
    st.bn = bnode(bend_f(w.xy, u.cam.w, fw));
    st.lai = lai_at(st.dn);
    st.kv = kdir(v, st.dn, st.bn);
    st.ks = kdir(u.sun.xyz, st.dn, st.bn);
    return st;
}

@fragment
fn fs_blade(i: VO) -> @location(0) vec4f {
    g_ovr = u.ovr.xy;
    let w = u.cam.xyz + i.wp;
    let v = -normalize(i.wp);
    var nf = normalize(i.n);
    if (dot(nf, v) < 0.0) { nf = -nf; }
    let rho = unpack4x8unorm(i.rt.x).xyz * 0.25;
    let tau = unpack4x8unorm(i.rt.y).xyz * 0.25;
    let s = u.sun.xyz;
    let st = stat_at(w, v, 0.0);
    let z = max(w.z, 0.0);
    let g = gaps(z, v, s, st.kv, st.ks, st.lai, st.bn);
    var vis = g.y / max(g.x, 1e-6) * sunc_z(s, z);
    // normal-offset lookup (2 texels toward the lit face): a blade must not shadow itself through the
    // 3x3 filter footprint, which spans its own width
    let sm = sm_vis(w + select(-nf, nf, dot(nf, s) > 0.0) * 0.0015);
    vis = mix(vis, sm.x, sm.y);
    var l = u.esun.xyz * leaf_bsdf_cos(nf, s, v, rho, tau) * vis;
    // sky on the visible face (reflected) and on the far face (transmitted), through the canopy above
    l += (rho * vface_at(st.dn, st.bn, z, nf.z) + tau * vface_at(st.dn, st.bn, z, -nf.z)) * u.esky.xyz / PI;
    l *= 1.0 + (rho + tau) * recoll(st.dn, st.bn);
    return vec4f(l, 1.0);
}

// ---------------------------------------------------------------- shadow map (depth only)
@vertex
fn vs_shadow(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> @builtin(position) vec4f {
    let o = blade_vertex(vi, ii);
    if (ii >= bk.cap) { return o.pos; }
    let rel = u.cam.xyz + o.wp - u.smc.xyz;
    return vec4f(dot(rel, u.sml.xyz) / u.smc.w, dot(rel, u.smu.xyz) / u.smc.w, 0.5 - dot(rel, u.sun.xyz) / 12.0, 1.0);
}

// ---------------------------------------------------------------- ground (soil under the blades)
struct GO { @builtin(position) pos: vec4f };
@vertex
fn vs_full(@builtin(vertex_index) vi: u32) -> GO {
    var o: GO;
    let xy = vec2f(f32((vi << 1u) & 2u), f32(vi & 2u)) * 2.0 - 1.0;
    o.pos = vec4f(xy, 0.0, 1.0);
    return o;
}
struct FO { @location(0) c: vec4f, @builtin(frag_depth) depth: f32 };
fn soil_radiance(w: vec3f, v: vec3f, st: Stat, vis_override: vec2f) -> vec3f {
    let s = u.sun.xyz;
    let g = gaps(0.0, v, s, st.kv, st.ks, st.lai, st.bn);
    var vis = g.y / max(g.x, 1e-6);
    vis = mix(vis, vis_override.x, vis_override.y);
    let ps = exp(-st.ks / max(s.z, 0.035) * st.lai);
    let om = u.rho.xyz + u.tau.xyz;
    let edown = u.esky.xyz * vsky_at(st.dn, st.bn, 0.0) + 0.5 * om * u.esun.xyz * select(1.0, 0.0, (u.ctl.x & F_NOMS) != 0u) * max(s.z, 0.0) * (1.0 - ps);
    return u.soil.xyz / PI * (u.esun.xyz * max(s.z, 0.0) * vis + edown);
}
@fragment
fn fs_ground(i: GO) -> FO {
    g_ovr = u.ovr.xy;
    var o: FO;
    let d = cam_ray(i.pos.xy);
    if (d.z > -1e-6) { discard; }
    let t = -u.cam.z / d.z;
    let w = u.cam.xyz + d * t;
    let dl = length(w - u.lodcam.xyz);
    if (footprint(dl, -d.z) > u.lod.z && (u.ctl.x & F_ONLY0) == 0u) { discard; }
    let st = stat_at(w, -d, 0.0);
    o.c = vec4f(soil_radiance(w, -d, st, sm_vis(w + vec3f(0.0, 0.0, 0.003))), 1.0);
    o.depth = NEAR / max(t * dot(d, u.fwd.xyz), NEAR);
    return o;
}

// ---------------------------------------------------------------- E1 canopy layer + composite
@group(0) @binding(6) var e0tex: texture_2d<f32>;
@group(0) @binding(7) var<storage, read_write> lin: array<vec4f>;
@group(0) @binding(8) var ldr: texture_storage_2d<rgba8unorm, write>;

// Per-frame leaf scattering LUT (runtime light input, rebuilt from the structure tables for the current
// sun every frame; no level stores lighting): for bend node b, layer i and view direction node (theta, phi):
// rgb = Gamma_i(sun, view) = sum over normal bins nd_i(n) f(n, sun, view) |n.view|, w = G_i(view)
@group(0) @binding(12) var<storage, read_write> glut: array<vec4f>;
const LT: u32 = 16u;  // view zenith nodes 0..88 deg
const LP: u32 = 32u;  // view azimuth nodes (world, from +x, counter-clockwise)
fn lut_dir(it: u32, ip: u32) -> vec3f {
    let th = f32(it) * THMAX / f32(LT - 1u);
    let ph = f32(ip) * 6.2831853 / f32(LP);
    return vec3f(sin(th) * cos(ph), sin(th) * sin(ph), cos(th));
}
@compute @workgroup_size(64)
fn glut_build(@builtin(global_invocation_id) gid: vec3u) {
    let e = gid.x;
    if (e >= NB * NL * LT * LP) { return; }
    let ip = e % LP;
    let it = (e / LP) % LT;
    let li = (e / (LP * LT)) % NL;
    let ib = e / (LP * LT * NL);
    let v = lut_dir(it, ip);
    let s = u.sun.xyz;
    var gam = vec3f(0.0);
    var gv = 0.0;
    var nzs = 0.0;
    let o = T_NRM + (ib * NL + li) * NNB;
    for (var b = 0u; b < NNB; b++) {
        let wt = tab[o + b];
        if (wt <= 0.0) { continue; }
        let th = (f32(b / 8u) + 0.5) * (PI / 16.0);
        let ph = (f32(b % 8u) + 0.5) * (6.2831853 / 8.0);
        let n = vec3f(sin(th) * cos(ph), sin(th) * sin(ph), cos(th));
        let pv = abs(dot(n, v));
        gam += wt * leaf_bsdf_cos(n, s, v, u.rho.xyz, u.tau.xyz) * pv;
        gv += wt * pv;
        // z of the face normal turned towards the viewer (the face that reflects to the eye)
        nzs += wt * pv * select(-n.z, n.z, dot(n, v) >= 0.0);
    }
    glut[e] = vec4f(gam, gv);
    glut[e + NB * NL * LT * LP] = vec4f(nzs / max(gv, 1e-9), 0.0, 0.0, 0.0);
}
struct LutAt { i00: u32, i01: u32, i10: u32, i11: u32, ft: f32, fp: f32 };
fn lut_at(v: vec3f) -> LutAt {
    let th = acos(clamp(v.z, 0.0, 1.0));
    let tn = node(th / (THMAX / f32(LT - 1u)), LT);
    var pf = atan2(v.y, v.x) / (6.2831853 / f32(LP));
    if (pf < 0.0) { pf += f32(LP); }
    let p0 = u32(floor(pf)) % LP;
    let p1 = (p0 + 1u) % LP;
    return LutAt(tn.i0 * LP + p0, tn.i0 * LP + p1, tn.i1 * LP + p0, tn.i1 * LP + p1, tn.f, pf - floor(pf));
}
fn lut_get(la: LutAt, ib: u32, li: u32) -> vec4f { return lut_get_o(la, ib, li, 0u); }
fn lut_get_o(la: LutAt, ib: u32, li: u32, half: u32) -> vec4f {
    let o = (ib * NL + li) * LT * LP + half * NB * NL * LT * LP;
    let a = mix(glut[o + la.i00], glut[o + la.i01], la.fp);
    let b = mix(glut[o + la.i10], glut[o + la.i11], la.fp);
    return mix(a, b, la.ft);
}
fn logmean(a: f32, b: f32) -> f32 {
    let la = log(max(a, 1e-30));
    let lb2 = log(max(b, 1e-30));
    if (abs(la - lb2) < 1e-4) { return 0.5 * (a + b); }
    return (a - b) / (la - lb2);
}
fn canopy(w: vec3f, v: vec3f, fw: f32) -> vec3f {
    let st = stat_at(w, v, fw);
    let s = u.sun.xyz;
    let scn = sz_node(s);
    let mv = max(v.z, 0.035);
    // Per layer: leaf area da_i, sun-and-view gap J_i and view gap P_i, integrated exactly over the layer
    // (log-mean of the boundary values; a midpoint rule is far off at grazing views where one layer is
    // optically thick). The leaf normal distribution is measured per layer (drooping tips at the top are
    // flatter than the bases), so the visible-weighted normal histograms are accumulated first and the
    // leaf BSDF is evaluated once per normal bin.
    let la = lut_at(v);
    var gam = vec3f(0.0);
    var gvp = 0.0;
    var sp = 0.0;
    var sky_l = vec3f(0.0);
    let ga = gaps_all(v, s, st.kv, st.ks, st.lai, st.bn);
    for (var i = 0u; i < NL; i++) {
        let da = st.lai * lad_frac(st.bn, i);
        if (da <= 0.0) { continue; }
        let jm = da * logmean(ga[i + 1u].y, ga[i].y) * sunc_l(scn, i);
        let pm = da * logmean(ga[i + 1u].x, ga[i].x);
        let g = mix(lut_get(la, st.bn.i0, i), lut_get(la, st.bn.i1, i), st.bn.f);
        gam += jm * g.rgb;
        gvp += pm * g.w;
        sp += pm;
        // sky: reflected from the face turned to the viewer, transmitted from the other face, each with
        // the sky it sees through the canopy above (face-resolved table at the layer centre)
        let nzs = mix(lut_get_o(la, st.bn.i0, i, 1u).x, lut_get_o(la, st.bn.i1, i, 1u).x, st.bn.f);
        let zc = (f32(i) + 0.5) * DZ;
        sky_l += pm * (u.rho.xyz * vface_at(st.dn, st.bn, zc, nzs) + u.tau.xyz * vface_at(st.dn, st.bn, zc, -nzs));
    }
    // clumping: measured extinction over the projection of the leaves the view actually reaches
    let om_v = st.kv * sp / max(gvp, 1e-6);
    var l = u.esun.xyz * om_v * gam / mv;
    l += (st.kv / mv) * sky_l * u.esky.xyz / PI;
    l *= 1.0 + (u.rho.xyz + u.tau.xyz) * recoll(st.dn, st.bn);
    let g0 = ga[0];
    let ps = exp(-st.ks / max(s.z, 0.035) * st.lai);
    let om = u.rho.xyz + u.tau.xyz;
    let edown = u.esky.xyz * vsky_at(st.dn, st.bn, 0.0) + 0.5 * om * u.esun.xyz * select(1.0, 0.0, (u.ctl.x & F_NOMS) != 0u) * max(s.z, 0.0) * (1.0 - ps);
    l += u.soil.xyz / PI * (u.esun.xyz * max(s.z, 0.0) * g0.y + g0.x * edown);
    return l;
}
fn aces(x: vec3f) -> vec3f { return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3f(0.0), vec3f(1.0)); }
fn srgb(c: vec3f) -> vec3f { return select(1.055 * pow(c, vec3f(1.0 / 2.4)) - 0.055, 12.92 * c, c <= vec3f(0.0031308)); }

@compute @workgroup_size(8, 8)
fn composite(@builtin(global_invocation_id) gid: vec3u) {
    let wi = u32(u.res.x);
    let hi = u32(u.res.y);
    if (gid.x >= wi || gid.y >= hi) { return; }
    g_ovr = u.ovr.xy;
    let d = cam_ray(vec2f(gid.xy) + 0.5);
    var e0 = vec4f(0.0);
    if ((u.ctl.x & F_E0) != 0u) { e0 = textureLoad(e0tex, vec2i(gid.xy), 0); }
    let sk = sky(d);
    var c = e0.rgb + (1.0 - e0.a) * sk;
    if (d.z < -1e-6) {
        let t = -u.cam.z / d.z;
        let w = u.cam.xyz + d * t;
        let dl = length(w - u.lodcam.xyz);
        let fp = footprint(dl, -d.z);
        var tb = smoothstep(u.lod.y, u.lod.z, fp);
        if ((u.ctl.x & F_E0) == 0u || (u.ctl.x & F_ONLY1) != 0u) { tb = 1.0; }
        if ((u.ctl.x & F_ONLY0) != 0u) { tb = 0.0; }
        if (tb > 0.0) { c = mix(c, canopy(w, -d, fp), tb); }
    }
    lin[gid.y * wi + gid.x] = vec4f(c, 1.0);
    textureStore(ldr, vec2i(gid.xy), vec4f(srgb(aces(c * u.soil.w)), 1.0));
}

// ---------------------------------------------------------------- GPU heater (untimed, keeps clocks up)
@group(0) @binding(9) var<storage, read_write> hb: array<f32>;
@compute @workgroup_size(256)
fn heat(@builtin(global_invocation_id) id: vec3u) {
    var x = hb[id.x];
    for (var i = 0u; i < u.ctl.w; i++) { x = sin(fma(x, 1.0001, 0.0001)); }
    hb[id.x] = x;
}
