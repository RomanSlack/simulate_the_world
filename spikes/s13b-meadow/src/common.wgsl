// S13 shared module: one meadow generator read by every representation.
// Blades are addressed by integer keys (level k, cell ci, cj, slot n) on nested
// lattices; everything else is a pure function of (key, seed, fields, time).

const PI: f32 = 3.14159265;
const S0: f32 = 0.125;      // finest placement cell (m)
const TC: f32 = 0.25;       // traversal cell for ray casting (m), >= REACH + max half width
const KMAX: u32 = 6u;       // coarsest pruning level
const HTOP: f32 = 0.42;     // canopy slab top (m)
const REACH: f32 = 0.235;   // max horizontal reach of a blade from its root (m)
const OVS: f32 = 1.6;       // slot oversubscription (clump field peaks at 1.6)
const SEED: u32 = 0x5313u;
const NT: u32 = 12u;        // structure table: view zenith nodes 0..88 deg
const NF: u32 = 12u;        // azimuth nodes (relative to the wind direction), periodic
const ND: u32 = 5u;         // density nodes 0.2..1.0
const NB: u32 = 5u;         // bend nodes 0..0.6 rad
const NL: u32 = NLAY;       // canopy layers (NLAY injected by the host, s13b)
const NNB: u32 = 64u;       // leaf normal bins (8 zenith x 8 azimuth over the upper hemisphere)
const THMAX: f32 = 1.53589; // 88 deg
const BENDMAX: f32 = 0.6;
const NSZ: u32 = 6u;
const T_K: u32 = 0u;                               // K(view) = -cos(theta) ln P_gap / LAI   [ND][NB][NT][NF]
const T_LAD: u32 = T_K + ND * NB * NT * NF;        // leaf area fraction per layer            [NB][NL]
const T_LAI: u32 = T_LAD + NB * NL;                // LAI at density node                     [ND]
const T_NRM: u32 = T_LAI + ND;                     // leaf normal distribution weights per layer [NB][NL][NNB]
const T_REC: u32 = T_NRM + NB * NL * NNB;          // recollision probability                 [ND][NB]
const T_MISC: u32 = T_REC + ND * NB;               // hotspot: [0] l1 (m), [1] l2 (m), [2] weight of l1, [3] across/along length ratio
const T_VSKY: u32 = T_MISC + 8u;                   // runtime light input: sky visibility at layer boundaries [ND][NB][NL+1]
const T_VF: u32 = T_VSKY + ND * NB * (NL + 1u);    // runtime light input: sky irradiance on a face (normal z = -1 + k/4) per height [ND][NB][NL+1][9]
const T_VL: u32 = T_VF + ND * NB * (NL + 1u) * 9u; // runtime light input: sky irradiance on both faces of a layer's leaves [ND][NB][NL]
const T_SUNC: u32 = T_VL + ND * NB * NL;           // sunlit-fraction correction of blade surface vs the random-point model: [NSZ sun zeniths][NL]
const T_SIZE: u32 = T_SUNC + NSZ * NL;
const NEAR: f32 = 0.002;
fn cam_ray(pix: vec2f) -> vec3f {
    let asp = u.res.x / u.res.y;
    let x = (2.0 * pix.x / u.res.x - 1.0) * u.fwd.w * asp;
    let y = (1.0 - 2.0 * pix.y / u.res.y) * u.fwd.w;
    return normalize(u.fwd.xyz + x * u.right.xyz + y * u.up.xyz);
}

struct U {
    cam: vec4f,     // camera position (origin frame), w = time (s)
    right: vec4f,
    up: vec4f,
    fwd: vec4f,     // w = tan(half vertical fov)
    lodcam: vec4f,  // position used for LOD decisions, w = px per radian
    sun: vec4f,     // unit vector to the sun, w = sun angular radius (rad)
    esun: vec4f,    // sun irradiance at normal incidence (rgb)
    skyz: vec4f,    // sky radiance at the zenith
    skyh: vec4f,    // sky radiance at the horizon
    esky: vec4f,    // sky irradiance on a horizontal plane
    rho: vec4f,     // leaf-area-weighted mean leaf reflectance (rgb)
    tau: vec4f,     // mean leaf transmittance
    soil: vec4f,    // soil albedo, w = exposure
    res: vec4f,     // width, height, 1/width, 1/height
    lod: vec4f,     // d0 (m), l0, l1 (E0 to E1 blend, footprint metres), crop scale
    ctl: vec4u,     // x flags, y sample/frame index, z spp, w extra
    wind: vec4f,    // direction xy, gust speed (m/s), flutter amplitude (rad)
    ovr: vec4f,     // x density override (<0: field), y bend override (<0: field)
    smc: vec4f,     // shadow map centre (origin frame), w half extent (m)
    sml: vec4f,     // light-space right, w = shadow map weight
    smu: vec4f,     // light-space up
    crop: vec4u,    // reference: x0, y0 of the rendered tile, tile w, h
    lvl: array<vec4i, 7>, // generation grid per level: base cell x, y, size, active
};

const F_E0: u32 = 1u;
const F_E1: u32 = 2u;
const F_SM: u32 = 4u;
const F_ONLY0: u32 = 8u;
const F_ONLY1: u32 = 16u;
const F_NOHOT: u32 = 32u;
const F_NOMS: u32 = 64u;   // diagnostic: single scattering only (engine and reference)

// ---- hashing -------------------------------------------------------------------
fn lb(x0: u32) -> u32 {
    var x = x0;
    x ^= x >> 16u; x *= 0x7feb352du;
    x ^= x >> 15u; x *= 0x846ca68bu;
    x ^= x >> 16u;
    return x;
}
fn h4(a: u32, b: u32, c: u32, d: u32) -> u32 { return lb(a ^ lb(b ^ lb(c ^ lb(d ^ SEED)))); }
fn u01(h: u32) -> f32 { return f32(h >> 8u) * (1.0 / 16777216.0); }
fn hs(x: u32, y: u32, s: u32) -> f32 { return f32(h4(x, y, s, 0x9u) >> 8u) * (2.0 / 16777215.0) - 1.0; }

// bijection over 2k bits (sub-cell <-> slot residue); x ^ (x >> k) is self-inverse on 2k bits
const PA1: u32 = 0x2C1B3C6Du;
const PA2: u32 = 0x297A2D39u;
fn pfwd(x0: u32, k: u32, h: u32) -> u32 {
    if (k == 0u) { return 0u; }
    let m = (1u << (2u * k)) - 1u;
    var x = (x0 ^ h) & m;
    x = (x * PA1) & m; x ^= x >> k;
    x = (x * PA2) & m; x ^= x >> k;
    return x;
}
fn pinv(y0: u32, k: u32, h: u32) -> u32 {
    if (k == 0u) { return 0u; }
    let m = (1u << (2u * k)) - 1u;
    var x = y0 & m;
    x ^= x >> k; x = (x * PA2I) & m;
    x ^= x >> k; x = (x * PA1I) & m;
    return (x ^ h) & m;
}
// slots per level-k cell: 72 * 1.6 * 2^(k-1) for k < 6, 72 * 1.6 * 2^6 for k = 6
fn mslots(k: u32) -> u32 {
    if (k == KMAX) { return 7373u; }
    return u32(round(57.6 * f32(1u << k)));
}

// ---- fields ----------------------------------------------------------------------
fn vnoise(p: vec2f, salt: u32) -> f32 {
    let i = floor(p);
    let f = p - i;
    let w = f * f * (3.0 - 2.0 * f);
    let ix = bitcast<u32>(i32(i.x));
    let iy = bitcast<u32>(i32(i.y));
    let a = hs(ix, iy, salt);
    let b = hs(ix + 1u, iy, salt);
    let c = hs(ix, iy + 1u, salt);
    let d = hs(ix + 1u, iy + 1u, salt);
    return mix(mix(a, b, w.x), mix(c, d, w.x), w.y);
}
fn octw(fw: f32, lambda: f32) -> f32 { return 1.0 - smoothstep(0.25, 0.5, fw / lambda); }
// meadow density factor (fraction of max tiller density), footprint fw (m)
var<private> g_ovr: vec2f = vec2f(-1.0, -1.0);
fn dens_f(p: vec2f, fw: f32) -> f32 {
    if (g_ovr.x >= 0.0) { return g_ovr.x; }
    let a = 0.30 * octw(fw, 23.0) * vnoise(p / 23.0 + vec2f(17.3, 4.1), 11u);
    let b = 0.14 * octw(fw, 7.0) * vnoise(p / 7.0 + vec2f(-3.3, 8.8), 12u);
    return clamp(0.68 + a + b, 0.2, 1.0);
}
// gust bend (rad), advected with the wind; both octaves cut by footprint
fn bend_f(p: vec2f, t: f32, fw: f32) -> f32 {
    if (g_ovr.y >= 0.0) { return g_ovr.y; }
    let wd = u.wind.xy;
    let a = 0.65 * octw(fw, 13.0) * vnoise((p - wd * u.wind.z * t) / 13.0, 21u);
    let b = 0.35 * octw(fw, 4.7) * vnoise((p - wd * (1.3 * u.wind.z) * t) / 4.7, 22u);
    return BENDMAX * clamp(0.5 + 0.5 * (a + b) * 1.6, 0.0, 1.0);
}
fn clump_f(p: vec2f) -> f32 { return 1.0 + 0.6 * vnoise(p / 0.29 + vec2f(3.7, 9.2), 31u); }

// ---- species (Wasatch subalpine meadow mix, see README for sources) -------------
struct Sp { w: f32, len: f32, incl: f32, stiff: f32, tint: vec3f };
fn species(i: u32) -> Sp {
    switch i {
        case 0u: { return Sp(0.0060, 0.18, 0.78, 1.0, vec3f(1.10, 1.08, 0.95)); } // mountain brome
        case 1u: { return Sp(0.0035, 0.15, 0.70, 0.8, vec3f(1.00, 1.00, 1.12)); } // slender wheatgrass
        case 2u: { return Sp(0.0015, 0.16, 0.56, 0.6, vec3f(1.15, 1.05, 1.35)); } // Idaho fescue
        case 3u: { return Sp(0.0020, 0.18, 0.61, 0.7, vec3f(1.05, 1.00, 0.90)); } // needlegrass
        default: { return Sp(0.0040, 0.22, 0.87, 0.9, vec3f(0.92, 1.00, 0.92)); } // sedge
    }
}
fn pick_species(x: f32) -> u32 {
    if (x < 0.30) { return 0u; }
    if (x < 0.55) { return 1u; }
    if (x < 0.70) { return 2u; }
    if (x < 0.85) { return 3u; }
    return 4u;
}
const RHO0: vec3f = vec3f(0.040, 0.095, 0.038); // S8 hero blade optics
const TAU0: vec3f = vec3f(0.045, 0.120, 0.020);

struct Blade {
    root: vec3f,
    eu: vec2f,   // horizontal direction of the blade plane
    q1: vec2f,   // Bezier control point (u, z)
    q2: vec2f,   // tip (u, z)
    hw: f32,     // half width at the base
    len: f32,
    rho: vec3f,
    tau: vec3f,
    id: u32,
    dens: f32,   // density field at the root (s13b: carried per blade so the raster need not re-evaluate the noise)
    bend: f32,   // gust bend field at the root (rad)
};

fn cell_hash(k: u32, ci: i32, cj: i32) -> u32 { return h4(k, bitcast<u32>(ci), bitcast<u32>(cj), 0xC311u); }

// root of slot n in level-k cell (ci, cj), origin frame
fn slot_root(k: u32, ci: i32, cj: i32, n: u32, ch: u32) -> vec2f {
    let q = pinv(n, k, ch);
    let sm = (1u << k) - 1u;
    let sx = q & sm;
    let sy = q >> k;
    let hj = h4(n, ch, 0x1234u, k);
    let jit = vec2f(u01(hj), u01(lb(hj ^ 0x51u)));
    return vec2f(f32(ci), f32(cj)) * (S0 * f32(1u << k)) + (vec2f(f32(sx), f32(sy)) + jit) * S0;
}

// full blade; false if the slot does not survive the density and clump fields
fn slot_blade(k: u32, n: u32, ch: u32, root: vec2f, t: f32, b: ptr<function, Blade>) -> bool {
    let hb = h4(n, ch, 0x77u, k ^ 0x5u);
    let dens = dens_f(root, 0.0);
    if (u01(hb) * OVS >= dens * clump_f(root)) { return false; }
    let sp = species(pick_species(u01(lb(hb ^ 1u))));
    let r2 = u01(lb(hb ^ 2u));
    let r3 = u01(lb(hb ^ 3u));
    let r4 = u01(lb(hb ^ 4u));
    let r5 = u01(lb(hb ^ 5u));
    let r6 = u01(lb(hb ^ 6u));
    let len = sp.len * (0.6 + 0.8 * r2);
    let hw = 0.5 * sp.w * (0.75 + 0.5 * r3);
    let th = sp.incl * (0.6 + 0.8 * r4);
    let az = 6.2831853 * r5;
    let flex = (len / 0.18) * sp.stiff;
    let bend = bend_f(root, t, 0.0);
    let beta = bend * flex + u.wind.w * sin(t * 6.2831853 * (1.5 + r6) + 6.2831853 * r2);
    var lam = sin(th) * vec2f(cos(az), sin(az)) + beta * u.wind.xy;
    let m = length(lam);
    var eu = vec2f(cos(az), sin(az));
    if (m > 1e-4) { eu = lam / m; }
    let thp = asin(min(m, 0.98));
    let t1 = 0.5 * thp;
    let t2 = min(1.7 * thp, 1.75);
    var q1 = 0.5 * len * vec2f(sin(t1), cos(t1));
    var q2 = q1 + 0.5 * len * vec2f(sin(t2), cos(t2));
    if (q2.x > REACH) { let s = REACH / q2.x; q1.x *= s; q2.x *= s; }
    let a = 0.8 + 0.4 * r6;
    (*b).root = vec3f(root, 0.0);
    (*b).eu = eu;
    (*b).q1 = q1;
    (*b).q2 = q2;
    (*b).hw = hw;
    (*b).len = len;
    (*b).rho = RHO0 * sp.tint * a;
    (*b).tau = TAU0 * sp.tint * a;
    (*b).id = hb;
    (*b).dens = dens;
    (*b).bend = bend;
    return true;
}

fn taper(s: f32) -> f32 { return 1.0 - s * s * s; }
fn bez(b: Blade, s: f32) -> vec2f { return s * (2.0 * b.q1) + s * s * (b.q2 - 2.0 * b.q1); }
fn bezd(b: Blade, s: f32) -> vec2f { return 2.0 * b.q1 + 2.0 * s * (b.q2 - 2.0 * b.q1); }
fn side_of(b: Blade) -> vec3f { return vec3f(-b.eu.y, b.eu.x, 0.0); }
fn blade_point(b: Blade, s: f32) -> vec3f { let q = bez(b, s); return b.root + vec3f(b.eu * q.x, q.y); }
fn blade_normal(b: Blade, s: f32) -> vec3f {
    let d = bezd(b, s);
    return normalize(cross(vec3f(b.eu * d.x, d.y), side_of(b)));
}

// ---- light -----------------------------------------------------------------------------
fn sky(d: vec3f) -> vec3f {
    let z = max(d.z, 0.0);
    return mix(u.skyh.xyz, u.skyz.xyz, sqrt(z));
}
fn ggx_spec(n: vec3f, l: vec3f, v: vec3f) -> f32 {
    // cuticle: GGX alpha 0.35, F0 0.04 (n = 1.5), separable Smith G
    let h = normalize(l + v);
    let nh = max(dot(n, h), 0.0);
    let nl = max(dot(n, l), 1e-4);
    let nv = max(dot(n, v), 1e-4);
    let a2 = 0.35 * 0.35;
    let dd = nh * nh * (a2 - 1.0) + 1.0;
    let D = a2 / (PI * dd * dd);
    let f = 0.04 + 0.96 * pow(1.0 - max(dot(l, h), 0.0), 5.0);
    let gl = 2.0 * nl / (nl + sqrt(a2 + (1.0 - a2) * nl * nl));
    let gv = 2.0 * nv / (nv + sqrt(a2 + (1.0 - a2) * nv * nv));
    return D * f * gl * gv / (4.0 * nl * nv);
}
// leaf BSDF times cosine for light l, viewer v, geometric normal n (either side)
fn leaf_bsdf_cos(n: vec3f, l: vec3f, v: vec3f, rho: vec3f, tau: vec3f) -> vec3f {
    let nv = dot(n, v);
    let nf = select(-n, n, nv >= 0.0);
    let c = dot(nf, l);
    if (c > 0.0) { return c * (rho / PI + vec3f(ggx_spec(nf, l, v))); }
    return -c * tau / PI;
}

// ---- structure tables (measured from the blades, no lighting) -----------------------------
fn tk(id: u32, ib: u32, it: u32, ip: u32) -> f32 { return tab[T_K + ((id * NB + ib) * NT + it) * NF + (ip % NF)]; }
struct DB { i0: u32, i1: u32, f: f32 };
fn node(x: f32, n: u32) -> DB {
    let c = clamp(x, 0.0, f32(n - 1u) - 1e-4);
    let i = u32(floor(c));
    return DB(i, min(i + 1u, n - 1u), c - f32(i));
}
fn dnode(d: f32) -> DB { return node((d - 0.2) / 0.2, ND); }
fn bnode(b: f32) -> DB { return node(b / 0.15, NB); }
// effective extinction K(omega) = G * Omega for direction w (pointing away from the surface)
fn kdir(w: vec3f, dn: DB, bn: DB) -> f32 {
    let th = acos(clamp(abs(w.z), 0.0, 1.0));
    let tn = node(th / (THMAX / f32(NT - 1u)), NT);
    let wd = u.wind.xy;
    let ph = atan2(wd.x * w.y - wd.y * w.x, dot(w.xy, wd)); // azimuth of w counter-clockwise from the wind direction
    var pf = ph / (6.2831853 / f32(NF));
    if (pf < 0.0) { pf += f32(NF); }
    let p0 = u32(floor(pf)) % NF;
    let p1 = (p0 + 1u) % NF;
    let fp = pf - floor(pf);
    var acc = 0.0;
    for (var c = 0u; c < 4u; c++) {
        let id = select(dn.i0, dn.i1, (c & 1u) == 1u);
        let ib = select(bn.i0, bn.i1, (c & 2u) == 2u);
        let wgt = select(1.0 - dn.f, dn.f, (c & 1u) == 1u) * select(1.0 - bn.f, bn.f, (c & 2u) == 2u);
        let a = mix(tk(id, ib, tn.i0, p0), tk(id, ib, tn.i0, p1), fp);
        let b = mix(tk(id, ib, tn.i1, p0), tk(id, ib, tn.i1, p1), fp);
        acc += wgt * mix(a, b, tn.f);
    }
    return acc;
}
fn lai_at(dn: DB) -> f32 { return mix(tab[T_LAI + dn.i0], tab[T_LAI + dn.i1], dn.f); }
fn lad_frac(bn: DB, i: u32) -> f32 { return mix(tab[T_LAD + bn.i0 * NL + i], tab[T_LAD + bn.i1 * NL + i], bn.f); }
fn recoll(dn: DB, bn: DB) -> f32 {
    if ((u.ctl.x & F_NOMS) != 0u) { return 0.0; }
    let a = mix(tab[T_REC + dn.i0 * NB + bn.i0], tab[T_REC + dn.i1 * NB + bn.i0], dn.f);
    let b = mix(tab[T_REC + dn.i0 * NB + bn.i1], tab[T_REC + dn.i1 * NB + bn.i1], dn.f);
    return mix(a, b, bn.f);
}
fn vsky_at(dn: DB, bn: DB, z: f32) -> f32 {
    let zn = node(z / (HTOP / f32(NL)), NL + 1u);
    var acc = 0.0;
    for (var c = 0u; c < 4u; c++) {
        let id = select(dn.i0, dn.i1, (c & 1u) == 1u);
        let ib = select(bn.i0, bn.i1, (c & 2u) == 2u);
        let wgt = select(1.0 - dn.f, dn.f, (c & 1u) == 1u) * select(1.0 - bn.f, bn.f, (c & 2u) == 2u);
        let o = T_VSKY + (id * NB + ib) * (NL + 1u);
        acc += wgt * mix(tab[o + zn.i0], tab[o + zn.i1], zn.f);
    }
    return acc;
}
const DZ: f32 = HTOP / f32(NL);
// leaf area above height z (per unit ground area)
fn area_above(lai: f32, bn: DB, z: f32) -> f32 {
    var a = 0.0;
    for (var i = 0u; i < NL; i++) {
        let z0 = f32(i) * DZ;
        let fr = clamp((z0 + DZ - z) / DZ, 0.0, 1.0);
        a += fr * lad_frac(bn, i);
    }
    return a * lai;
}
// horizontal separation per unit height of the view and sun rays, with the across-sun-azimuth component
// scaled by the measured anisotropy of the correlation (tab[T_MISC + 3] = across / along length)
fn sep_eff(v: vec3f, s: vec3f, tv: f32, ts: f32) -> f32 {
    let sh = normalize(s.xy + vec2f(1e-9, 0.0));
    let vh = normalize(v.xy + vec2f(1e-9, 0.0));
    let d = tv * vh - ts * sh;
    let dpar = dot(d, sh);
    let dperp = (d.x * sh.y - d.y * sh.x) / max(tab[T_MISC + 3u], 1e-3);
    return sqrt(dpar * dpar + dperp * dperp);
}
// sun-and-view statistics at height z: (P_v, J) with the Kuusk/SAILH correlated-gap hotspot
fn gaps(z: f32, v: vec3f, s: vec3f, kv: f32, ks: f32, lai: f32, bn: DB) -> vec2f {
    let mv = max(abs(v.z), 0.035);
    let ms = max(s.z, 0.035);
    let kav = kv / mv;
    let kas = ks / ms;
    let tv = sqrt(max(1.0 - v.z * v.z, 0.0)) / mv;
    let ts = sqrt(max(1.0 - s.z * s.z, 0.0)) / ms;
    let dso = sep_eff(v, s, tv, ts);
    let l1 = tab[T_MISC];
    let l2 = tab[T_MISC + 1u];
    let ha = tab[T_MISC + 2u];
    var aa = 0.0;
    var corr = 0.0;
    for (var i = 0u; i < NL; i++) {
        let z0 = f32(i) * DZ;
        let lo = max(z0, z);
        let hi = z0 + DZ;
        if (hi <= lo) { continue; }
        let da = lai * lad_frac(bn, i) * (hi - lo) / DZ;
        aa += da;
        let x = dso * (0.5 * (lo + hi) - z);
        corr += da * (ha * exp(-x / l1) + (1.0 - ha) * exp(-x / l2));
    }
    var lnj = -(kav + kas) * aa;
    if ((u.ctl.x & F_NOHOT) == 0u) { lnj += sqrt(kav * kas) * corr; }
    return vec2f(exp(-kav * aa), exp(lnj));
}

// (P_v, J) at all layer boundaries z_j = j DZ, j = 0..NL, in one pass from the top: the same model as
// gaps(), with the correlation sums carried down recursively (exp(-dso (h - z) / l) is separable)
fn gaps_all(v: vec3f, s: vec3f, kv: f32, ks: f32, lai: f32, bn: DB) -> array<vec2f, NL + 1u> {
    var out: array<vec2f, NL + 1u>;
    let mv = max(abs(v.z), 0.035);
    let ms = max(s.z, 0.035);
    let kav = kv / mv;
    let kas = ks / ms;
    let tv = sqrt(max(1.0 - v.z * v.z, 0.0)) / mv;
    let ts = sqrt(max(1.0 - s.z * s.z, 0.0)) / ms;
    let dso = sep_eff(v, s, tv, ts);
    let l1 = tab[T_MISC];
    let l2 = tab[T_MISC + 1u];
    let ha = tab[T_MISC + 2u];
    let e1 = exp(-dso * DZ / l1);
    let e2 = exp(-dso * DZ / l2);
    let h1 = exp(-0.5 * dso * DZ / l1);
    let h2 = exp(-0.5 * dso * DZ / l2);
    var hot = sqrt(kav * kas);
    if ((u.ctl.x & F_NOHOT) != 0u) { hot = 0.0; }
    var a = 0.0;
    var c1 = 0.0;
    var c2 = 0.0;
    out[NL] = vec2f(1.0, 1.0);
    for (var jj = 0u; jj < NL; jj++) {
        let j = NL - 1u - jj;
        let da = lai * lad_frac(bn, j);
        a += da;
        c1 = c1 * e1 + da * h1;
        c2 = c2 * e2 + da * h2;
        out[j] = vec2f(exp(-kav * a), exp(-(kav + kas) * a + hot * (ha * c1 + (1.0 - ha) * c2)));
    }
    return out;
}

// sky irradiance (relative to the open-sky horizontal irradiance) on a face with normal z = nz at height z
fn vface_at(dn: DB, bn: DB, z: f32, nz: f32) -> f32 {
    let zn = node(z / (HTOP / f32(NL)), NL + 1u);
    let kn = node((nz + 1.0) * 4.0, 9u);
    var acc = 0.0;
    for (var c = 0u; c < 4u; c++) {
        let id = select(dn.i0, dn.i1, (c & 1u) == 1u);
        let ib = select(bn.i0, bn.i1, (c & 2u) == 2u);
        let wgt = select(1.0 - dn.f, dn.f, (c & 1u) == 1u) * select(1.0 - bn.f, bn.f, (c & 2u) == 2u);
        let o0 = T_VF + ((id * NB + ib) * (NL + 1u) + zn.i0) * 9u;
        let o1 = T_VF + ((id * NB + ib) * (NL + 1u) + zn.i1) * 9u;
        let a = mix(tab[o0 + kn.i0], tab[o0 + kn.i1], kn.f);
        let b = mix(tab[o1 + kn.i0], tab[o1 + kn.i1], kn.f);
        acc += wgt * mix(a, b, zn.f);
    }
    return acc;
}
fn vleaf_at(dn: DB, bn: DB, i: u32) -> f32 {
    var acc = 0.0;
    for (var c = 0u; c < 4u; c++) {
        let id = select(dn.i0, dn.i1, (c & 1u) == 1u);
        let ib = select(bn.i0, bn.i1, (c & 2u) == 2u);
        let wgt = select(1.0 - dn.f, dn.f, (c & 1u) == 1u) * select(1.0 - bn.f, bn.f, (c & 2u) == 2u);
        acc += wgt * tab[T_VL + (id * NB + ib) * NL + i];
    }
    return acc;
}

// Sun zenith nodes of the sunlit correction (degrees): 0, 20, 40, 60, 75, 85.
fn sz_node(s: vec3f) -> DB {
    let th = degrees(acos(clamp(s.z, 0.0, 1.0)));
    var x: f32;
    if (th < 60.0) { x = th / 20.0; } else { x = 3.0 + min((th - 60.0) / 15.0, 1.0) + max(th - 75.0, 0.0) / 10.0; }
    return node(x, NSZ);
}
// Measured ratio of the sunlit fraction of visible blade surface to the model J / P_v, per layer:
// blades sit in tussocks, so a point on a blade is shaded by its own tussock more than a random point
// at the same height. 0 in the table (not measured) reads as 1.
fn sunc_l(sn: DB, li: u32) -> f32 {
    let a = tab[T_SUNC + sn.i0 * NL + li];
    let b = tab[T_SUNC + sn.i1 * NL + li];
    return mix(select(a, 1.0, a <= 0.0), select(b, 1.0, b <= 0.0), sn.f);
}
fn sunc_z(s: vec3f, z: f32) -> f32 {
    let sn = sz_node(s);
    let x = clamp(z / DZ - 0.5, 0.0, f32(NL - 1u));
    let i = u32(floor(x));
    return mix(sunc_l(sn, i), sunc_l(sn, min(i + 1u, NL - 1u)), x - f32(i));
}
