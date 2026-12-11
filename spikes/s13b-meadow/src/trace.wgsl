// S13 brute-force ray casting through every blade (no pruning, true widths),
// used for the reference renders and for measuring structure statistics.

@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var<storage, read> tab: array<f32>;
@group(0) @binding(2) var<storage, read_write> acc: array<atomic<u32>>;
@group(0) @binding(3) var<storage, read_write> outb: array<vec4f>;

struct Hit { t: f32, kind: u32, n: vec3f, rho: vec3f, tau: vec3f, id: u32 };

fn seg_d2(p: vec2f, a: vec2f, b: vec2f) -> f32 {
    let ab = b - a;
    let l2 = dot(ab, ab);
    var h = 0.0;
    if (l2 > 1e-12) { h = clamp(dot(p - a, ab) / l2, 0.0, 1.0); }
    let d = p - a - ab * h;
    return dot(d, d);
}

fn test_blade(b: Blade, o: vec3f, d: vec3f, best: ptr<function, Hit>) -> bool {
    let a = o - b.root;
    let es = vec2f(-b.eu.y, b.eu.x);
    let au = dot(a.xy, b.eu);
    let asd = dot(a.xy, es);
    let du = dot(d.xy, b.eu);
    let ds = dot(d.xy, es);
    let dd = du * du + d.z * d.z;
    if (dd < 1e-10) { return false; }
    let nl = vec2f(-d.z, du);
    let qa = dot(nl, b.q2 - 2.0 * b.q1);
    let qb = dot(nl, 2.0 * b.q1);
    let qc = -dot(nl, vec2f(au, a.z));
    var s0 = -1.0;
    var s1 = -1.0;
    if (abs(qa) < 1e-9) {
        if (abs(qb) > 1e-12) { s0 = -qc / qb; }
    } else {
        let disc = qb * qb - 4.0 * qa * qc;
        if (disc < 0.0) { return false; }
        let q = -0.5 * (qb + select(-1.0, 1.0, qb >= 0.0) * sqrt(disc));
        s0 = q / qa;
        if (abs(q) > 1e-14) { s1 = qc / q; }
    }
    var hit = false;
    for (var r = 0u; r < 2u; r++) {
        let s = select(s0, s1, r == 1u);
        if (s < 0.0 || s > 1.0) { continue; }
        let p = bez(b, s);
        let t = dot(p - vec2f(au, a.z), vec2f(du, d.z)) / dd;
        if (t <= 1e-5 || t >= (*best).t) { continue; }
        if (abs(asd + t * ds) > b.hw * taper(s)) { continue; }
        (*best).t = t;
        (*best).kind = 1u;
        (*best).n = blade_normal(b, s);
        (*best).rho = b.rho;
        (*best).tau = b.tau;
        (*best).id = b.id;
        hit = true;
    }
    return hit;
}

const CULL: f32 = 0.24;
fn trace(o: vec3f, d: vec3f, tlim: f32, anyhit: bool, tw: f32, skip: u32) -> Hit {
    var best: Hit;
    best.t = tlim;
    best.kind = 0u;
    best.id = 0u;
    if (d.z < -1e-7) {
        let tg = -o.z / d.z;
        if (tg > 1e-6 && tg < best.t) { best.t = tg; best.kind = 2u; best.n = vec3f(0.0, 0.0, 1.0); }
    }
    var t0 = 0.0;
    var t1 = best.t;
    if (abs(d.z) < 1e-7) {
        if (o.z < 0.0 || o.z > HTOP) { return best; }
    } else {
        let ta = -o.z / d.z;
        let tb = (HTOP - o.z) / d.z;
        t0 = max(t0, min(ta, tb));
        t1 = min(t1, max(ta, tb));
    }
    if (t1 <= t0) { return best; }
    let p0 = o.xy + d.xy * t0;
    var cell = vec2i(floor(p0 / TC));
    let stp = vec2i(select(-1, 1, d.x >= 0.0), select(-1, 1, d.y >= 0.0));
    let inv = vec2f(1.0 / max(abs(d.x), 1e-12), 1.0 / max(abs(d.y), 1e-12));
    let nb = vec2f(cell + max(stp, vec2i(0)));
    var tn = t0 + vec2f(abs(nb.x * TC - p0.x), abs(nb.y * TC - p0.y)) * inv;
    let tdl = TC * inv;
    var tc0 = t0;
    var bl: Blade;
    // s13b: with --refmax the reference also caps each ray at 512 cells (128 m inside the canopy layer); a
    // near-horizontal secondary ray could otherwise walk 4096 cells of blade tests and outlive the driver's
    // context-switch timeout (Xid 109). A ray that crosses 128 m of meadow without a hit is vanishingly rare.
    let glim = select(4096u, 512u, u.ovr.z > 0.0);
    for (var guard = 0u; guard < glim; guard++) {
        let tc1 = min(min(tn.x, tn.y), t1);
        let a = o.xy + d.xy * tc0;
        let b = o.xy + d.xy * tc1;
        for (var c9 = 0u; c9 < 36u; c9++) {
            let fi = 2 * (cell.x + i32(c9 % 6u) / 2 - 1) + i32(c9 % 2u);
            let fj = 2 * (cell.y + i32(c9 / 6u) / 2 - 1) + i32((c9 / 6u) % 2u);
            let cc = (vec2f(f32(fi), f32(fj)) + 0.5) * S0;
            if (seg_d2(cc, a, b) > (CULL + 0.0884) * (CULL + 0.0884)) { continue; }
            for (var k = 0u; k <= KMAX; k++) {
                let ci = fi >> k;
                let cj = fj >> k;
                let ch = cell_hash(k, ci, cj);
                let sm = (1 << k) - 1;
                let q = u32(fi & sm) | (u32(fj & sm) << k);
                let r = pfwd(q, k, ch);
                let st = 1u << (2u * k);
                let mk = mslots(k);
                for (var n = r; n < mk; n += st) {
                    let hj = h4(n, ch, 0x1234u, k);
                    let root = (vec2f(f32(fi), f32(fj)) + vec2f(u01(hj), u01(lb(hj ^ 0x51u)))) * S0;
                    if (seg_d2(root, a, b) > CULL * CULL) { continue; }
                    if (!slot_blade(k, n, ch, root, tw, &bl)) { continue; }
                    if (bl.id == skip) { continue; }
                    if (test_blade(bl, o, d, &best) && anyhit) { return best; }
                }
            }
        }
        if ((best.kind == 1u && best.t <= tc1) || tc1 >= t1) { break; }
        if (tn.x < tn.y) { cell.x += stp.x; tn.x += tdl.x; } else { cell.y += stp.y; tn.y += tdl.y; }
        tc0 = tc1;
    }
    return best;
}

// ---- random numbers ---------------------------------------------------------------------
var<private> rs: u32;
fn rnd() -> f32 { rs = lb(rs + 0x9E3779B9u); return u01(rs); }
fn basis(n: vec3f) -> mat3x3f {
    let a = select(vec3f(1.0, 0.0, 0.0), vec3f(0.0, 1.0, 0.0), abs(n.x) > 0.7);
    let t = normalize(cross(a, n));
    return mat3x3f(t, cross(n, t), n);
}
fn cos_dir(n: vec3f) -> vec3f {
    let r1 = rnd();
    let r2 = rnd();
    let r = sqrt(r1);
    let ph = 6.2831853 * r2;
    return basis(n) * vec3f(r * cos(ph), r * sin(ph), sqrt(max(1.0 - r1, 0.0)));
}
fn sun_dir() -> vec3f {
    // uniform over the solar disc
    let r = u.sun.w * sqrt(rnd());
    let ph = 6.2831853 * rnd();
    return normalize(basis(u.sun.xyz) * vec3f(r * cos(ph), r * sin(ph), 1.0));
}
const EPS: f32 = 2e-5;

// radiance leaving a hit toward -d: sun + one sky ray, no further bounces (second vertex)
fn shade2(o: vec3f, d: vec3f, h: Hit, tw: f32) -> vec3f {
    let x = o + d * h.t;
    let v = -d;
    var nf = h.n;
    if (dot(nf, v) < 0.0) { nf = -nf; }
    var rho = h.rho;
    var tau = h.tau;
    if (h.kind == 2u) { rho = u.soil.xyz; tau = vec3f(0.0); }
    var l = vec3f(0.0);
    let s = sun_dir();
    let cs = dot(nf, s);
    if (cs > 0.0 || h.kind == 1u) {
        let f = leaf_bsdf_cos(nf, s, v, rho, tau);
        if (max(f.x, max(f.y, f.z)) > 0.0) {
            let side = select(-nf, nf, cs > 0.0);
            if (trace(x + side * EPS, s, 1e9, true, tw, h.id).kind == 0u) { l += u.esun.xyz * f; }
        }
    }
    // one sky ray, front or back face with probability 1/2 (blades), front only (ground)
    var front = true;
    var wgt = 1.0;
    if (h.kind == 1u) { front = rnd() < 0.5; wgt = 2.0; }
    let n2 = select(-nf, nf, front);
    let w = cos_dir(n2);
    if (w.z > 0.0 && trace(x + n2 * EPS, w, 1e9, true, tw, h.id).kind == 0u) {
        l += wgt * select(tau, rho, front) * sky(w); // (f/pi) * pi * L
    }
    return l;
}

// primary estimator: sun with shadow ray + one ray per face to second vertices
fn radiance(o: vec3f, d: vec3f, tw: f32) -> vec3f {
    let h = trace(o, d, 1e9, false, tw, 0u);
    if (h.kind == 0u) { return sky(d); }
    let x = o + d * h.t;
    let v = -d;
    var nf = h.n;
    if (dot(nf, v) < 0.0) { nf = -nf; }
    var rho = h.rho;
    var tau = h.tau;
    if (h.kind == 2u) { rho = u.soil.xyz; tau = vec3f(0.0); }
    var l = vec3f(0.0);
    let s = sun_dir();
    let cs = dot(nf, s);
    let f = leaf_bsdf_cos(nf, s, v, rho, tau);
    if (max(f.x, max(f.y, f.z)) > 0.0) {
        let side = select(-nf, nf, cs > 0.0);
        if (trace(x + side * EPS, s, 1e9, true, tw, h.id).kind == 0u) { l += u.esun.xyz * f; }
    }
    let nfaces = select(1u, 2u, h.kind == 1u);
    for (var fc = 0u; fc < nfaces; fc++) {
        let n2 = select(-nf, nf, fc == 0u);
        let w = cos_dir(n2);
        let alb = select(tau, rho, fc == 0u);
        let h2 = trace(x + n2 * EPS, w, 1e9, false, tw, h.id);
        if (h2.kind == 0u) {
            if (w.z > 0.0) { l += alb * sky(w); }
        } else if ((u.ctl.x & F_NOMS) == 0u) {
            l += alb * shade2(x + n2 * EPS, w, h2, tw);
        }
    }
    return l;
}

// ---- reference render: tile of the frame, u.lod.w full-res pixels per reference pixel ----
@compute @workgroup_size(8, 8)
fn refr(@builtin(global_invocation_id) gid: vec3u) {
    if (gid.x >= u.crop.z || gid.y >= u.crop.w) { return; }
    g_ovr = u.ovr.xy;
    let sc = u.lod.w;
    let idx = gid.y * u.crop.z + gid.x;
    var sum = vec3f(0.0);
    for (var s = 0u; s < u.ctl.z; s++) {
        rs = h4(gid.x + u.crop.x, gid.y + u.crop.y, u.ctl.y + s, 0xF00Du);
        let pix = (vec2f(f32(gid.x + u.crop.x), f32(gid.y + u.crop.y)) + vec2f(rnd(), rnd())) * sc;
        let d = cam_ray(pix);
        // s13b: --refmax skips pixels whose ground hit lies beyond u.ovr.z metres (horizon rays cross kilometres of
        // canopy; one such dispatch outlived the driver's context-switch timeout, Xid 109)
        if (u.ovr.z > 0.0 && (d.z > -1e-6 || -u.cam.z / d.z > u.ovr.z)) { return; }
        sum += radiance(u.cam.xyz, d, u.cam.w);
    }
    outb[idx] += vec4f(sum, f32(u.ctl.z));
}

// ---- structure measurement (geometry only, no light) ---------------------------------------
fn dir_node(it: u32, ip: u32) -> vec3f {
    let th = f32(it) * THMAX / f32(NT - 1u);
    let ph = f32(ip) * 6.2831853 / f32(NF);
    let wd = u.wind.xy;
    let wp = vec2f(-wd.y, wd.x);
    let h = cos(ph) * wd + sin(ph) * wp;
    return vec3f(sin(th) * h, cos(th));
}
fn dens_node(i: u32) -> f32 { return 0.2 + 0.2 * f32(i); }
fn bend_node(i: u32) -> f32 { return 0.15 * f32(i); }
fn rand_xy() -> vec2f { return (vec2f(rnd(), rnd()) - 0.5) * 2000.0; }

// directional gap fraction from the ground through the whole canopy: acc[cell] += escaped
@compute @workgroup_size(64)
fn kgap(@builtin(global_invocation_id) gid: vec3u) {
    let nr = u.ctl.z;
    let cell = gi(gid) / nr;
    if (cell >= ND * NB * NT * NF) { return; }
    rs = h4(gi(gid), u.ctl.y, 0x6A9u, 1u);
    let ip = cell % NF;
    let it = (cell / NF) % NT;
    let ib = (cell / (NF * NT)) % NB;
    let id = cell / (NF * NT * NB);
    g_ovr = vec2f(dens_node(id), bend_node(ib));
    let w = dir_node(it, ip);
    let o = vec3f(rand_xy(), max(tab[T_K + cell], 1e-4)); // start height chosen by the host
    if (trace(o, w, 1e9, true, rnd() * 100.0, 0u).kind == 0u) { atomicAdd(&acc[cell], 1u); }
}

// leaf area profile and normal distribution per bend node: one thread per fine cell of 8 patches of 2 x 2 m
// acc layout: [NB][NL] area (1e-7 m^2 units), then [NB][NL][NNB] area by layer and normal bin, then [NB] blade count
@compute @workgroup_size(64)
fn stats(@builtin(global_invocation_id) gid: vec3u) {
    let per = 8u * 256u;
    let ib = gi(gid) / per;
    if (ib >= NB) { return; }
    let r = gi(gid) % per;
    let pch = r / 256u;
    let fc = r % 256u;
    g_ovr = vec2f(1.0, bend_node(ib));
    let fi = i32(fc % 16u) + i32(pch) * 1000;
    let fj = i32(fc / 16u) - i32(pch) * 700;
    var bl: Blade;
    for (var k = 0u; k <= KMAX; k++) {
        let ci = fi >> k;
        let cj = fj >> k;
        let ch = cell_hash(k, ci, cj);
        let sm = (1 << k) - 1;
        let q = u32(fi & sm) | (u32(fj & sm) << k);
        let st = 1u << (2u * k);
        let mk = mslots(k);
        for (var n = pfwd(q, k, ch); n < mk; n += st) {
            let hj = h4(n, ch, 0x1234u, k);
            let root = (vec2f(f32(fi), f32(fj)) + vec2f(u01(hj), u01(lb(hj ^ 0x51u)))) * S0;
            let tw = 37.0 + 50.0 * u01(lb(hj ^ 0x99u));
            if (!slot_blade(k, n, ch, root, tw, &bl)) { continue; }
            atomicAdd(&acc[NB * NL + NB * NL * NNB + ib], 1u);
            for (var j = 0u; j < 32u; j++) {
                let s = (f32(j) + 0.5) / 32.0;
                let tg = bezd(bl, s);
                let da = 2.0 * bl.hw * taper(s) * length(tg) / 32.0;
                let z = bez(bl, s).y;
                let li = min(u32(max(z, 0.0) / DZ), NL - 1u);
                let c = u32(round(da * 1e7));
                atomicAdd(&acc[ib * NL + li], c);
                var nn = blade_normal(bl, s);
                if (nn.z < 0.0) { nn = -nn; }
                let tb = min(u32(acos(clamp(nn.z, 0.0, 1.0)) / (PI * 0.5) * 8.0), 7u);
                var ph = atan2(nn.y, nn.x) / 6.2831853;
                if (ph < 0.0) { ph += 1.0; }
                let pb = min(u32(ph * 8.0), 7u);
                atomicAdd(&acc[NB * NL + (ib * NL + li) * NNB + tb * 8u + pb], c);
            }
        }
    }
}

// recollision probability: first collision of a diffuse incoming photon, then one diffuse scatter
// acc[(id*NB+ib)*2] += trials, [+1] += hit another blade
@compute @workgroup_size(64)
fn recol(@builtin(global_invocation_id) gid: vec3u) {
    let nr = u.ctl.z;
    let cell = gi(gid) / nr;
    if (cell >= ND * NB) { return; }
    rs = h4(gi(gid), u.ctl.y, 0x7EC0u, 2u);
    g_ovr = vec2f(dens_node(cell / NB), bend_node(cell % NB));
    let tw = rnd() * 100.0;
    let w0 = -cos_dir(vec3f(0.0, 0.0, 1.0));
    let o = vec3f(rand_xy(), HTOP + 0.01) - w0 * (0.01 / max(-w0.z, 0.01));
    let h = trace(o, w0, 1e9, false, tw, 0u);
    if (h.kind != 1u) { return; }
    let x = o + w0 * h.t;
    let n2 = select(-h.n, h.n, rnd() < 0.5);
    let w = cos_dir(n2);
    let h2 = trace(x + n2 * EPS, w, 1e9, true, tw, h.id);
    atomicAdd(&acc[cell * 2u], 1u);
    if (h2.kind == 1u) { atomicAdd(&acc[cell * 2u + 1u], 1u); }
}

// joint gap at the ground for the hotspot fit: sun fixed (u.sun), view offset by delta_j in the
// principal plane; acc[j*4] trials, +1 sun gap, +2 view gap, +3 both
@compute @workgroup_size(64)
fn hotj(@builtin(global_invocation_id) gid: vec3u) {
    let nr = u.ctl.z;
    let j = gi(gid) / nr;
    if (j >= 32u) { return; }
    rs = h4(gi(gid), u.ctl.y, 0x4075u, 3u);
    g_ovr = u.ovr.xy;
    let tw = rnd() * 100.0;
    let s = u.sun.xyz;
    let ths = acos(s.z);
    var v: vec3f;
    if (j < 16u) {
        // principal plane: view zenith offset by dl
        let dl = select(0.0, 0.0087266 * pow(2.0, f32(j) * 0.5 - 1.0), j > 0u);
        let az = normalize(s.xy);
        let thv = ths + dl;
        v = vec3f(sin(thv) * az, cos(thv));
    } else {
        // cross plane: same zenith, azimuth offset by 1 deg x 2^((j - 16) / 2), at most 180 deg
        let dp = min(0.0174533 * pow(2.0, f32(j - 16u) * 0.5), 3.14159265);
        let a0 = atan2(s.y, s.x) + dp;
        v = vec3f(sin(ths) * cos(a0), sin(ths) * sin(a0), cos(ths));
    }
    let o = vec3f(rand_xy(), 1e-4);
    let a = trace(o, s, 1e9, true, tw, 0u).kind == 0u;
    let b = trace(o, v, 1e9, true, tw, 0u).kind == 0u;
    atomicAdd(&acc[j * 4u], 1u);
    if (a) { atomicAdd(&acc[j * 4u + 1u], 1u); }
    if (b) { atomicAdd(&acc[j * 4u + 2u], 1u); }
    if (a && b) { atomicAdd(&acc[j * 4u + 3u], 1u); }
}

// sunlit fraction of the first-visible surface by height, measured vs the statistical model J / P_v
// (uncorrected). 36 geometries j: sun zenith node (0, 20, 40, 60, 75, 85 deg) x view zenith 40/70/85 x
// view azimuth 90/180 deg from the sun. acc[(j * (NL + 1) + layer) * 3]: hits, +1 sunlit, +2 sum of
// model J / P_v x 1e3; layer NL = soil.
@compute @workgroup_size(64)
fn sunlit(@builtin(global_invocation_id) gid: vec3u) {
    let nr = u.ctl.z;
    let j = gi(gid) / nr;
    if (j >= 36u) { return; }
    rs = h4(gi(gid), u.ctl.y, 0x5011u, 4u);
    g_ovr = u.ovr.xy;
    let tw = rnd() * 100.0;
    let ths = radians(array<f32, 6>(0.0, 20.0, 40.0, 60.0, 75.0, 85.0)[j / 6u]);
    let thv = radians(array<f32, 3>(40.0, 70.0, 85.0)[(j / 2u) % 3u]);
    let dp = radians(select(90.0, 180.0, (j % 2u) == 1u));
    let s = vec3f(sin(ths), 0.0, cos(ths));
    let v = vec3f(sin(thv) * cos(dp), sin(thv) * sin(dp), cos(thv));
    let o = vec3f(rand_xy(), 0.0) + v * ((HTOP + 0.01) / v.z);
    let h = trace(o, -v, 1e9, false, tw, 0u);
    if (h.kind == 0u) { return; }
    let x = o - v * h.t;
    var li = NL;
    var skip = 0u;
    var xs = x + vec3f(0.0, 0.0, 1e-4);
    if (h.kind == 1u) {
        li = min(u32(max(x.z, 0.0) / DZ), NL - 1u);
        skip = h.id;
        xs = x;
    }
    let lit = trace(xs, s, 1e9, true, tw, skip).kind == 0u;
    let dn = dnode(g_ovr.x);
    let bn = bnode(g_ovr.y);
    let g = gaps(max(x.z, 0.0), v, s, kdir(v, dn, bn), kdir(s, dn, bn), lai_at(dn), bn);
    let k = (j * (NL + 1u) + li) * 3u;
    atomicAdd(&acc[k], 1u);
    if (lit) { atomicAdd(&acc[k + 1u], 1u); }
    atomicAdd(&acc[k + 2u], u32(round(1e3 * clamp(g.y / max(g.x, 1e-6), 0.0, 1.0))));
}

// hero blade: u.ctl.w == 0: the tallest wide blade rooted within 0.5 m of the origin; else the blade with id u.ctl.w.
// outb[0..2] = (root, hw), (q1, q2), (eu, len, id)
@compute @workgroup_size(64)
fn pick(@builtin(global_invocation_id) gid: vec3u) {
    touch();
    g_ovr = u.ovr.xy;
    let fi = i32(gid.x % 8u) - 4;
    let fj = i32(gid.x / 8u) - 4;
    var bl: Blade;
    for (var ps2 = 0u; ps2 < 2u; ps2++) {
        for (var k = 0u; k <= KMAX; k++) {
            let ci = fi >> k;
            let cj = fj >> k;
            let ch = cell_hash(k, ci, cj);
            let sm = (1 << k) - 1;
            let q = u32(fi & sm) | (u32(fj & sm) << k);
            let st = 1u << (2u * k);
            for (var n = pfwd(q, k, ch); n < mslots(k); n += st) {
                let hj = h4(n, ch, 0x1234u, k);
                let root = (vec2f(f32(fi), f32(fj)) + vec2f(u01(hj), u01(lb(hj ^ 0x51u)))) * S0;
                if (!slot_blade(k, n, ch, root, u.cam.w, &bl)) { continue; }
                var hit = false;
                if (u.ctl.w != 0u) {
                    hit = ps2 == 1u && bl.id == u.ctl.w;
                } else {
                    let sc = u32(max(bl.q2.y, 0.0) * 1e5);
                    if (ps2 == 0u) {
                        if (bl.hw > 0.0025) { atomicMax(&acc[0], sc); }
                    } else {
                        hit = bl.hw > 0.0025 && sc == atomicLoad(&acc[0]);
                    }
                }
                if (hit) {
                    outb[0] = vec4f(bl.root, bl.hw);
                    outb[1] = vec4f(bl.q1, bl.q2);
                    outb[2] = vec4f(bl.eu, bl.len, bitcast<f32>(bl.id));
                }
            }
        }
        storageBarrier();
    }
}
fn gi(g: vec3u) -> u32 { return g.x + g.y * 4194240u + u.crop.x; }
fn touch() { _ = tab[0]; _ = atomicLoad(&acc[0]); _ = outb[0].x; }
