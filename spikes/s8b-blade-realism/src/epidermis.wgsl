// S8 epidermis: deterministic cell layout and surface height of a grass blade
// (adaxial surface of a flat cool-season grass blade; dimensions and sources in
// ../README.md, mostly Festuca pratensis after Dani and Kovacs 2011).
//
// Coordinates are micrometres on the blade surface: u along the blade (from the
// base), v across (from the midrib). u is split into an integer lattice anchor
// g_au (CPU, exact) plus a small f32 remainder r, so slot indices and phases stay
// exact at 300,000 um from the base (nested local frame, ARCHITECTURE.md s5).
//
// Every discrete decision (which slot has a wall, a stoma, a prickle) is an
// integer hash of (seed, file id, slot index, stream). layout.rs mirrors this
// file bit for bit for the discrete parts; keep them in sync.
//
// One vein period (270 um, vein at v = 0, furrow at +-135) has 21 cell files:
//   bulliform | long | STOMATAL | long long | near-vein long x3 | costal x5 | ... mirrored
// File k lies between wall k and wall k+1 (wall 21 = next period's wall 0).

var<private> g_au: i32;
var<private> g_seed: u32;
var<private> g_s1: u32;            // lowbias32(g_seed)
// Hash chains with constant streams, precomputed once per invocation by
// set_seed (bit-identical to h3: h3(a, b, c) = lowbias32(a ^ lowbias32(b ^ kc(c)))).
var<private> g_c11: u32;
var<private> g_c12: u32;
var<private> g_c21: u32;
var<private> g_c23: u32;
var<private> g_c31: u32;
var<private> g_c32: u32;
var<private> g_c13: u32;
var<private> g_c22: u32;
var<private> g_c24: u32;
var<private> g_c33: u32;
var<private> g_c34: u32;
var<private> g_c26: u32;
var<private> g_c27: u32;
var<private> g_c4: u32;
var<private> g_w1: u32;
var<private> g_w2: u32;
var<private> g_w3: u32;
var<private> g_w5: u32;
var<private> g_w6: u32;
// Prefilter fades, set per fragment from the pixel footprint: cell relief and
// tint (g_cf), ribs (g_rf), prickle hairs (g_pf). 1 = full detail.
var<private> g_cf: f32 = 1.0;
var<private> g_rf: f32 = 1.0;
var<private> g_pf: f32 = 1.0;
var<private> g_fp: f32 = 0.0;   // pixel footprint (um), widens the wall grooves

const PI: f32 = 3.14159265;
const TAU: f32 = 6.2831853;
const VEIN_P: f32 = 270.0;     // interveinal distance (um)
const VEIN_H: f32 = 135.0;
const NW: i32 = 21;            // walls (and files) per vein period
const RIB_H: f32 = 24.0;       // adaxial rib relief, crest to furrow (um, unverified)
const H_MAX: f32 = 40.0;       // shell height above the reference surface (um)
const H_MIN: f32 = -16.0;      // deepest point (substomatal cavity)

// Cell kinds
const K_LONG: u32 = 0u;        // intercostal long cell
const K_COSTAL: u32 = 1u;      // costal long cell (over a vein)
const K_SILICA: u32 = 2u;
const K_STOMA: u32 = 4u;       // stomatal complex (guard + subsidiary cells)
const K_INTERST: u32 = 5u;     // interstomatal long cell
const K_PRICKLE: u32 = 6u;     // prickle hair base (replaces a silica cell)
const K_BULLIFORM: u32 = 7u;   // furrow cells

// Slot lengths along u (um)
const S_LONG: i32 = 90;        // long cells: wall in a slot with p = 0.25, forced every 4th
const S_COST: i32 = 150;       // costal: one silica cell (or prickle) per slot
const S_STOM: i32 = 96;        // stomatal: one stoma per slot with p = 0.9, forced every 5th
const L_STOMA: f32 = 34.0;     // stomatal complex length
const L_SILICA: f32 = 10.0;

fn lowbias32(x0: u32) -> u32 {
    var x = x0;
    x ^= x >> 16u;
    x *= 0x7feb352du;
    x ^= x >> 15u;
    x *= 0x846ca68bu;
    x ^= x >> 16u;
    return x;
}
fn h3(a: u32, b: u32, c: u32) -> u32 {
    return lowbias32(a ^ lowbias32(b ^ lowbias32(c ^ g_s1)));
}
fn hc(a: u32, b: u32, kc: u32) -> u32 { return lowbias32(a ^ lowbias32(b ^ kc)); }
fn set_seed(s: u32) {
    g_seed = s;
    g_s1 = lowbias32(s);
    g_c11 = lowbias32(0x11u ^ g_s1);
    g_c12 = lowbias32(0x12u ^ g_s1);
    g_c21 = lowbias32(0x21u ^ g_s1);
    g_c23 = lowbias32(0x23u ^ g_s1);
    g_c31 = lowbias32(0x31u ^ g_s1);
    g_c32 = lowbias32(0x32u ^ g_s1);
    g_c13 = lowbias32(0x13u ^ g_s1);
    g_c22 = lowbias32(0x22u ^ g_s1);
    g_c24 = lowbias32(0x24u ^ g_s1);
    g_c33 = lowbias32(0x33u ^ g_s1);
    g_c34 = lowbias32(0x34u ^ g_s1);
    g_c26 = lowbias32(0x26u ^ g_s1);
    g_c27 = lowbias32(0x27u ^ g_s1);
    g_c4 = lowbias32(4u ^ g_s1);
    g_w1 = lowbias32(0x57a11u ^ lowbias32(1u ^ g_s1));
    g_w2 = lowbias32(0x57a11u ^ lowbias32(2u ^ g_s1));
    g_w3 = lowbias32(0x57a11u ^ lowbias32(3u ^ g_s1));
    g_w5 = lowbias32(0x57a11u ^ lowbias32(5u ^ g_s1));
    g_w6 = lowbias32(0x57a11u ^ lowbias32(6u ^ g_s1));
}
fn rnd(h: u32) -> f32 { return f32(h >> 8u) * (1.0 / 16777216.0); }
fn ediv(a: i32, b: i32) -> i32 {
    var q = a / b;
    if (a % b < 0) { q -= 1; }
    return q;
}
fn emod(a: i32, b: i32) -> i32 { return a - ediv(a, b) * b; }

struct Slot { k: i32, x: f32 }
// Slot of length s (integer um) containing u = g_au + r, and the position in it.
fn split_u(r: f32, s: i32) -> Slot {
    let q = ediv(g_au, s);
    let x = f32(g_au - q * s) + r;
    let fl = floor(x / f32(s));
    return Slot(q + i32(fl), x - fl * f32(s));
}

const WN = array<f32, 24>(-153.0, -135.0, -117.0, -102.25, -86.25, -71.0, -55.75, -41.75, -27.75,
    -12.5, -7.5, -2.5, 2.5, 7.5, 12.5, 27.75, 41.75, 55.75, 71.0, 86.25, 102.25, 117.0, 135.0, 153.0);
fn wall_nom(k: i32) -> f32 { return WN[clamp(k + 1, 0, 23)]; }
// 0 long (incl. bulliform), 1 stomatal, 2 costal
fn file_type(k: i32) -> u32 {
    if (k == 2 || k == 18) { return 1u; }
    if (k >= 8 && k <= 12) { return 2u; }
    return 0u;
}

struct Wall { v: f32, dv: f32, vs: f32 }  // sinuous position, slope, smooth position
fn wall_at(i_in: i32, k_in: i32, r: f32) -> Wall {
    var i = i_in;
    var k = k_in;
    if (k >= NW) { i += 1; k -= NW; }
    if (k < 0) { i -= 1; k += NW; }
    let id = bitcast<u32>(i * NW + k);
    let minw = min(wall_nom(k) - wall_nom(k - 1), wall_nom(k + 1) - wall_nom(k));
    let jit = (rnd(lowbias32(id ^ g_w1)) - 0.5) * 0.3 * minw;
    let lam_i = 9 + i32(lowbias32(id ^ g_w2) % 5u);
    let lam = f32(lam_i);
    let ph = rnd(lowbias32(id ^ g_w3)) * TAU;
    let sl = split_u(r, lam_i);
    let arg = TAU * sl.x / lam + ph;
    // intercostal long-cell walls are sinuous, costal walls nearly straight
    var amp = 0.10 * minw;
    if (k >= 8 && k <= 13) { amp = 0.02 * minw; }               // costal: nearly straight
    if (k == 2 || k == 3 || k == 18 || k == 19) { amp = 0.05 * minw; } // stomatal files
    amp *= 0.7 + 0.5 * rnd(lowbias32(id ^ g_w5));
    let ph2 = rnd(lowbias32(id ^ g_w6)) * TAU;   // second harmonic: irregular lobes
    // S8b R8: lobes swell and fade along the wall (Pooideae walls are weakly
    // and irregularly wavy): amplitude modulated over 58-70 um
    let lm_i = 31 + 3 * lam_i;
    let smod = split_u(r, lm_i);
    amp *= 0.2 + 0.8 * (0.5 + 0.5 * sin(TAU * smod.x / f32(lm_i) + ph2));
    let sn = split_u(r, 1024);
    let a0 = rnd(hc(id, bitcast<u32>(sn.k), g_c4));
    let a1 = rnd(hc(id, bitcast<u32>(sn.k + 1), g_c4));
    let f = sn.x / 1024.0;
    let sf = f * f * (3.0 - 2.0 * f);
    let drift = (mix(a0, a1, sf) - 0.5) * 0.3 * minw;
    let ddrift = (a1 - a0) * 6.0 * f * (1.0 - f) / 1024.0 * 0.3 * minw;
    let vs = f32(i) * VEIN_P + wall_nom(k) + jit + drift;
    return Wall(vs + amp * (sin(arg) + 0.3 * sin(2.0 * arg + ph2)),
                ddrift + amp * (cos(arg) + 0.6 * cos(2.0 * arg + ph2)) * TAU / lam, vs);
}

struct Cell {
    ck: u32,      // kind
    ckey: u32,    // hash of the cell's lattice coordinate (file, slot, part)
    cfile: u32,   // global file id
    fk: i32,      // file index inside the vein period
    pi: i32,      // vein period index
    d_end: f32,   // distance to nearest end wall (um)
    d_side: f32,  // distance to nearest side wall (um, perpendicular approx)
    d_sm: f32,    // distance to the nearest smoothed side wall (dome shape)
    vc: f32,      // file centre (absolute v), smoothed (no wall undulation)
    w: f32,       // file width
    fu: f32,      // u relative to the feature centre (stoma centre, prickle base)
    ks: i32,      // slot index
    sx: f32,      // position inside the slot
    rn: f32,      // per-cell random in [0,1)
    g_side: vec2<f32>, // gradient of d_side over (u, v) (S8b: cheap normals)
    s_sm: f32,    // d(d_sm)/dv
    s_end: f32,   // d(d_end)/du
}

fn bnd_l(f: u32, k: i32) -> f32 {
    let h = hc(f, bitcast<u32>(k), g_c11);
    if (emod(k, 4) != 0 && (h & 0xffffu) >= 16384u) { return -1.0; }
    return 10.0 + 70.0 * rnd(hc(f, bitcast<u32>(k), g_c12));
}
fn off_c(f: u32, k: i32) -> f32 { return 10.0 + 40.0 * rnd(hc(f, bitcast<u32>(k), g_c21)); }
// prickles live in the central costal file (k = 10) only, spanning the costal zone
fn has_prickle(fc: u32, k: i32) -> bool { return rnd(hc(fc, bitcast<u32>(k), g_c23)) < 0.6; }
fn has_st(f: u32, k: i32) -> bool { return emod(k, 5) == 0 || rnd(hc(f, bitcast<u32>(k), g_c31)) < 0.9; }
fn off_s(f: u32, k: i32) -> f32 { return 20.0 + 22.0 * rnd(hc(f, bitcast<u32>(k), g_c32)); }

fn end2(a: f32, b: f32) -> vec2<f32> { return vec2<f32>(min(a, b), select(-1.0, 1.0, a < b)); }
// The same cell seen from a point (du, dv) away: distances moved along their
// gradients, no lookups (S8b opt 4: normals by finite differences without
// re-running cell_at; exact inside the cell, approximate across a wall).
fn cell_shift(c: Cell, du: f32, dv: f32) -> Cell {
    var o = c;
    o.d_end = max(c.d_end + c.s_end * du, 0.0);
    o.d_side = max(c.d_side + dot(c.g_side, vec2<f32>(du, dv)), 0.0);
    o.d_sm = max(c.d_sm + c.s_sm * dv, 0.0);
    o.fu = c.fu + du;
    o.sx = c.sx + du;
    return o;
}
fn cell_at(r: f32, v: f32) -> Cell {
    // file: nominal guess, then correct by at most one using the real walls
    let i = i32(floor((v + VEIN_H) / VEIN_P));
    let loc = v - f32(i) * VEIN_P;
    var k = 0;
    for (var j = 1; j < NW; j++) { k += select(0, 1, WN[j + 1] <= loc); }
    var lo = wall_at(i, k, r);
    var hi = wall_at(i, k + 1, r);
    if (v < lo.v) { hi = lo; k -= 1; lo = wall_at(i, k, r); }
    else if (v >= hi.v) { lo = hi; k += 1; hi = wall_at(i, k + 1, r); }
    var pi = i;
    if (k < 0) { k += NW; pi -= 1; }
    if (k >= NW) { k -= NW; pi += 1; }
    let f = bitcast<u32>(pi * NW + k);

    var c: Cell;
    c.cfile = f;
    c.fk = k;
    c.pi = pi;
    c.vc = 0.5 * (lo.vs + hi.vs);
    c.d_sm = min(abs(v - lo.vs), abs(v - hi.vs));
    c.s_sm = select(sign(v - hi.vs), sign(v - lo.vs), abs(v - lo.vs) < abs(hi.vs - v));
    c.w = hi.v - lo.v;
    let dlo = (v - lo.v) * inverseSqrt(1.0 + lo.dv * lo.dv);
    let dhi = (hi.v - v) * inverseSqrt(1.0 + hi.dv * hi.dv);
    c.d_side = max(min(dlo, dhi), 0.0);
    let klo = inverseSqrt(1.0 + lo.dv * lo.dv);
    let khi = inverseSqrt(1.0 + hi.dv * hi.dv);
    c.g_side = select(vec2<f32>(hi.dv * khi, -khi), vec2<f32>(-lo.dv * klo, klo), dlo < dhi);
    c.fu = 0.0;
    let ft = file_type(k);
    if (ft == 0u) {
        let s = split_u(r, S_LONG);
        let sl = f32(S_LONG);
        c.ks = s.k;
        c.sx = s.x;
        var prev = -1e9;
        var pk = s.k;
        for (var j = 0; j <= 4; j++) {
            let b = bnd_l(f, s.k - j);
            if (b >= 0.0 && b - f32(j) * sl <= s.x) { prev = b - f32(j) * sl; pk = s.k - j; break; }
        }
        var next = 1e9;
        for (var j = 0; j <= 4; j++) {
            let b = bnd_l(f, s.k + j);
            if (b >= 0.0 && b + f32(j) * sl > s.x) { next = b + f32(j) * sl; break; }
        }
        let e2_1 = end2(s.x - prev, next - s.x); c.d_end = e2_1.x; c.s_end = e2_1.y;
        c.ckey = hc(f, bitcast<u32>(pk), g_c13);
        c.ck = select(K_LONG, K_BULLIFORM, k == 0 || k == 20);
    } else if (ft == 2u) {
        let s = split_u(r, S_COST);
        let sl = f32(S_COST);
        c.ks = s.k;
        c.sx = s.x;
        let o = off_c(f, s.k);
        if (s.x < o) {
            let pe = off_c(f, s.k - 1) + L_SILICA - sl;
            let e2_2 = end2(s.x - pe, o - s.x); c.d_end = e2_2.x; c.s_end = e2_2.y;
            c.ckey = hc(f, bitcast<u32>(s.k), g_c22);
            c.ck = K_COSTAL;
        } else if (s.x < o + L_SILICA) {
            let e2_3 = end2(s.x - o, o + L_SILICA - s.x); c.d_end = e2_3.x; c.s_end = e2_3.y;
            c.ckey = hc(f, bitcast<u32>(s.k), g_c24);
            c.ck = select(K_SILICA, K_PRICKLE, k == 10 && has_prickle(f, s.k));
            c.fu = s.x - (o + 0.5 * L_SILICA);
        } else {
            let ns = off_c(f, s.k + 1) + sl;
            let e2_4 = end2(s.x - o - L_SILICA, ns - s.x); c.d_end = e2_4.x; c.s_end = e2_4.y;
            c.ckey = hc(f, bitcast<u32>(s.k + 1), g_c22);
            c.ck = K_COSTAL;
        }
    } else {
        let s = split_u(r, S_STOM);
        let sl = f32(S_STOM);
        c.ks = s.k;
        c.sx = s.x;
        let st0 = has_st(f, s.k);
        let o0 = off_s(f, s.k);
        if (st0 && s.x >= o0 && s.x < o0 + L_STOMA) {
            c.ck = K_STOMA;
            c.fu = s.x - (o0 + 0.5 * L_STOMA);
            let e2_5 = end2(s.x - o0, o0 + L_STOMA - s.x); c.d_end = e2_5.x; c.s_end = e2_5.y;
            c.ckey = hc(f, bitcast<u32>(s.k), g_c33);
        } else {
            var prev = -1e9;
            var pk = s.k;
            if (st0 && s.x >= o0 + L_STOMA) { prev = o0 + L_STOMA; }
            else {
                for (var j = 1; j <= 5; j++) {
                    if (has_st(f, s.k - j)) { prev = off_s(f, s.k - j) + L_STOMA - f32(j) * sl; pk = s.k - j; break; }
                }
            }
            var next = 1e9;
            if (st0 && s.x < o0) { next = o0; }
            else {
                for (var j = 1; j <= 5; j++) {
                    if (has_st(f, s.k + j)) { next = off_s(f, s.k + j) + f32(j) * sl; break; }
                }
            }
            let e2_6 = end2(s.x - prev, next - s.x); c.d_end = e2_6.x; c.s_end = e2_6.y;
            c.ckey = hc(f, bitcast<u32>(pk), g_c34);
            c.ck = K_INTERST;
        }
    }
    c.rn = rnd(c.ckey);
    return c;
}

// ---- surface height ------------------------------------------------------

fn rib(v: f32) -> f32 {
    let i = floor((v + VEIN_H) / VEIN_P);
    let loc = v - i * VEIN_P;
    let c = 0.5 + 0.5 * cos(loc * PI / VEIN_H);
    return g_rf * RIB_H * (pow(c, 1.3) - 0.5);
}
// 1 over the costal zone (where prickles stand), smooth falloff
fn prickle_zone(v: f32) -> f32 {
    let i = floor((v + VEIN_H) / VEIN_P);
    let loc = abs(v - i * VEIN_P);
    return 1.0 - smoothstep(16.0, 30.0, loc);
}
// Cheap upper bound of the whole surface (rib + cells + guard cells + prickles).
fn h_bound(v: f32) -> f32 {
    return rib(v) + 4.8 * g_cf + 44.0 * g_pf * prickle_zone(v);
}
const BOUND_SLOPE: f32 = 3.5;

fn dome(d: f32, r: f32) -> f32 {
    let q = clamp(d / r, 0.0, 1.0);
    return 1.0 - (1.0 - q) * (1.0 - q);
}
fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = clamp(0.5 + 0.5 * (b - a) / k, 0.0, 1.0);
    return mix(b, a, h) - k * h * (1.0 - h);
}

// Guard cells: dumbbell tubes along u, mirrored about the pore (dv = 0).
// Total guard-cell length about 28.5 um (S8b: complex 34 um, in the 24-37 range), 3.2 um wide at the centre, pore about 12 um long
// and 2.5 um wide (Brachypodium ratios, Festuca sizes; see README). As cells are
// filtered out (g_cf -> 0) the guard cells sink into the surface.
const GC_S: f32 = 11.4;   // guard cells about 28.5 um long in a 34 um complex
fn gc_bulb(s: f32) -> f32 { return smoothstep(4.8, 8.6, abs(s)); }
fn gc_r(s: f32) -> f32 { return 1.6 + 1.2 * gc_bulb(s); }
fn gc_g(s: f32) -> f32 { return 2.85 - 0.15 * gc_bulb(s); }
// S8b S4: guard cells (3 um tubes) fade by their own size, 1.2 to 3 um/px
fn stoma_fade() -> f32 { return min(g_cf, 1.0 - smoothstep(1.2, 3.0, g_fp)); }
fn gc_z() -> f32 { return -0.6 - 4.5 * (1.0 - stoma_fade()); }
fn gc_sdf(fu: f32, dv: f32, z: f32) -> f32 {
    let s = clamp(fu, -GC_S, GC_S);
    let q = vec3<f32>(fu - s, abs(dv) - gc_g(s), z - gc_z());
    return length(q) - gc_r(s);
}
// Top of the same tubes, seen from above (the heightfield stand-in).
fn gc_top(fu: f32, dv: f32) -> f32 {
    let s = clamp(fu, -GC_S, GC_S);
    let r = gc_r(s);
    let a = fu - s;
    let b = abs(dv) - gc_g(s);
    let q2 = r * r - a * a - b * b;
    return select(-1e3, gc_z() + sqrt(max(q2, 0.0)), q2 > 0.0);
}

// Prickle hair: round cone from its base, leaning 40 degrees towards the tip.
// 30 to 60 um long, base 10 to 16 um wide (Festuca pratensis upper surface 27-62 x 10-26 um).
// Filtered out by shrinking (g_pf), identically in both representations.
// Prickle fade by its own width (10 to 16 um): starts at about 2 px across.
const PR_F0: f32 = 3.0;
const PR_F1: f32 = 10.0;
const PR_CA: f32 = 0.766;  // cos 40
const PR_SA: f32 = 0.643;  // sin 40
fn pr_len(fc: u32, k: i32) -> f32 { return g_pf * (30.0 + 30.0 * rnd(hc(fc, bitcast<u32>(k), g_c26))); }
fn pr_rad(fc: u32, k: i32) -> f32 { return max(g_pf * (5.0 + 3.0 * rnd(hc(fc, bitcast<u32>(k), g_c27))), 0.31); }
fn sd_round_cone(q: vec2<f32>, r1: f32, r2: f32, h: f32) -> f32 {
    let b = (r1 - r2) / h;
    let a = sqrt(1.0 - b * b);
    let k = dot(q, vec2<f32>(-b, a));
    if (k < 0.0) { return length(q) - r1; }
    if (k > a * h) { return length(q - vec2<f32>(0.0, h)) - r2; }
    return dot(q, vec2<f32>(a, b)) - r1;
}
fn prickle_sdf1(fu: f32, dv: f32, z: f32, len: f32, rb: f32) -> f32 {
    let p = vec3<f32>(fu, dv, z + 0.3 * rb);
    let ax = vec3<f32>(PR_CA, 0.0, PR_SA);
    let y = dot(p, ax);
    let x = length(p - ax * y);
    return sd_round_cone(vec2<f32>(x, y), rb, 0.3, max(len, 0.62));
}
fn prickle_top1(fu: f32, dv: f32, len: f32, rb: f32) -> f32 {
    let lx = max(len, 0.62) * PR_CA;
    let t = clamp(fu / lx, 0.0, 1.0);
    let rr = mix(rb, 0.3, t) / PR_CA;
    let za = -0.3 * rb + clamp(fu, 0.0, lx) * PR_SA / PR_CA;
    let du = min(fu, 0.0);
    let q2 = rr * rr - dv * dv - du * du;
    return select(-1e3, za + sqrt(max(q2, 0.0)) * PR_CA, q2 > 0.0);
}
// Prickles reach into the next slot, so check this slot's and the previous one.
// Any point of the costal zone (files 8 to 12) looks up the central file's prickles.
fn prickles(c: Cell, v: f32, z: f32, want_sdf: bool) -> f32 {
    var best = 1e3;
    var top = -1e3;
    if (file_type(c.fk) == 2u && g_pf > 0.0) {
        let fc = bitcast<u32>(c.pi * NW + 10);
        let vc = f32(c.pi) * VEIN_P;
        for (var j = 0; j <= 1; j++) {
            let k = c.ks - j;
            if (!has_prickle(fc, k)) { continue; }
            let fu = c.sx + f32(j * S_COST) - (off_c(fc, k) + 0.5 * L_SILICA);
            let len = pr_len(fc, k);
            let rb = pr_rad(fc, k);
            if (want_sdf) { best = min(best, prickle_sdf1(fu, v - vc, z, len, rb)); }
            else { top = max(top, prickle_top1(fu, v - vc, len, rb)); }
        }
    }
    return select(top, best, want_sdf);
}

// Epidermal relief of one cell (um, relative to the cell-free reference): a
// smooth dome per cell (outer periclinal wall) plus a narrow groove along the
// real, sinuous anticlinal walls. `with_gc` adds guard cells and prickles as
// heightfield (shaded band); the relief band ray-marches their SDFs instead.
fn cell_height(c: Cell, v: f32, with_gc: bool) -> f32 {
    let dd = smin(c.d_sm, c.d_end, 1.5);
    let da = min(c.d_side, c.d_end);
    var hh = 0.0;
    var rr = 5.0;
    switch c.ck {
        // S8b R7: long cells arch across their whole width (convex outer
        // periclinal walls, walls in the valleys between them), as in SEM images
        case 0u: { hh = 2.0 + 0.8 * c.rn; rr = max(0.5 * c.w, 3.0); }
        case 7u: { hh = 3.0 + 0.8 * c.rn; rr = max(0.5 * c.w, 3.0); }
        case 1u: { hh = 1.2 + 0.3 * c.rn; rr = 2.2; }
        case 2u, 6u: { hh = 3.0 + 0.6 * c.rn; rr = 2.6; }
        case 5u: { hh = 1.8 + 0.5 * c.rn; rr = max(0.5 * c.w, 3.0); }
        default: { hh = 0.0; }
    }
    // wall groove 0.6 um wide; once a pixel is wider, widen it to the pixel and
    // keep its area (depth x width) so walls neither alias nor vanish
    let gw = max(0.6, g_fp);
    let groove = 0.7 * (0.6 / gw) * exp(-(da * da) / (gw * gw));
    var h = hh * dome(dd, rr) - groove;
    if (c.ck == K_STOMA) {
        let dv = v - c.vc;
        let adv = abs(dv);
        // subsidiary cells: low domes beside the guard cells
        let ds = min(min(c.d_sm, c.d_end), adv - 5.0);
        let sub = 1.5 * dome(ds, 2.0) - groove;
        // floor under the guard cells, with the pore leading to the cavity
        let e = (c.fu / 7.7) * (c.fu / 7.7) + (dv / 1.8) * (dv / 1.8);
        let flr = mix(H_MIN + 2.0, -2.2, smoothstep(0.6, 1.3, e));
        h = select(flr, sub, adv > 5.0);
    }
    // S8b S4: each cell's relief fades by its own width (2 to 4 px across),
    // stomata by the guard-cell size
    var wf = 1.0 - smoothstep(0.25 * c.w, 0.5 * c.w, g_fp);
    if (c.ck == K_STOMA) { wf = stoma_fade(); }
    h *= g_cf * wf;
    if (with_gc && c.ck == K_STOMA) { h = max(h, gc_top(c.fu, v - c.vc)); }
    if (with_gc && file_type(c.fk) == 2u) {
        h = max(h, prickles(c, v, 0.0, false));
    }
    return h;
}

// Full surface height (with the fades in g_cf, g_rf, g_pf).
// Skips the cell lookup where every cell-scale feature is filtered out.
fn cells_needed(v: f32) -> bool {
    return g_cf > 0.0 || (g_pf > 0.0 && prickle_zone(v) > 0.0);
}
fn surf(r: f32, v: f32, with_gc: bool) -> f32 {
    var h = rib(v);
    if (cells_needed(v)) {
        let c = cell_at(r, v);
        h += cell_height(c, v, with_gc);
    }
    return h;
}
