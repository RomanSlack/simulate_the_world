// S8 scene shader (concatenated after epidermis.wgsl).
//
// Representations along the zoom, all reading the same surface function:
//  A. mesh + procedural shading: albedo and normals from the cell/vein height
//     field, each frequency band faded out as it drops below the pixel
//     footprint (prefiltering), guard cells and prickles folded into the
//     height field.
//  B. relief: the hero mesh's top face is a shell G.fx.w um above the surface;
//     each fragment ray-marches the height field in the blade's micrometre
//     tangent frame, with guard cells and prickle hairs as explicit SDF
//     geometry, plus a short sun-shadow march. Switched on below a camera
//     distance (cam.y).

struct Globals {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    sun: vec4<f32>,      // xyz direction to the sun (world), w irradiance
    cam: vec4<f32>,      // x pixel angle (rad), y relief on, z microscope blend, w relief footprint limit (um/px)
    lat: vec4<i32>,      // x A_u, y A_v (um lattice anchor), z seed, w max march steps
    fx: vec4<f32>,       // x DOF strength (px), y focus distance (m), z exposure, w relief shell height (um)
    res: vec4<f32>,
    ext: vec4<f32>,      // x SEM look blend
};
struct Draw {
    offset: vec4<f32>,   // anchor - camera (m)
    kind: vec4<u32>,     // x: 1 ground, 2 background blade, 3 hero blade
};
@group(0) @binding(0) var<uniform> G: Globals;
@group(1) @binding(0) var<uniform> D: Draw;
// Half-resolution relief prepass result: march distance t (um) per coarse pixel,
// 1e9 where there is no relief. Read only by fs_blade (G.ext.y > 0.5).
@group(2) @binding(0) var coarse_t: texture_2d<f32>;

struct VsIn {
    @location(0) pos: vec3<f32>,
    @location(1) nrm: vec3<f32>,
    @location(2) tng: vec3<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) face: f32,
};
struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) crel: vec3<f32>,
    @location(1) nrm: vec3<f32>,
    @location(2) tng: vec3<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) face: f32,
};
struct FsOut {
    @location(0) color: vec4<f32>,
    @location(1) depth: f32,
};

@vertex
fn vs(v: VsIn) -> VsOut {
    var o: VsOut;
    // hero top face: the relief shell floats G.fx.w um above the surface
    // (kept below the camera, see main.rs)
    let shell = select(0.0, G.fx.w * 1e-6, D.kind.x == 3u && v.face > 0.0);
    o.crel = v.pos + v.nrm * shell + D.offset.xyz;
    o.clip = G.view_proj * vec4<f32>(o.crel, 1.0);
    o.nrm = v.nrm;
    o.tng = v.tng;
    o.uv = v.uv;
    o.face = v.face;
    return o;
}

// ---- lighting --------------------------------------------------------------

const SKY_ZEN: vec3<f32> = vec3<f32>(0.16, 0.28, 0.62);
const SKY_HOR: vec3<f32> = vec3<f32>(0.62, 0.70, 0.80);

fn sun_rad() -> vec3<f32> { return vec3<f32>(1.0, 0.94, 0.86) * G.sun.w; }
fn sky_amb(n_up: f32) -> vec3<f32> { return mix(vec3<f32>(0.08, 0.08, 0.07), vec3<f32>(0.26, 0.36, 0.55), 0.5 + 0.5 * n_up); }

fn ggx(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, rough: f32, f0: f32) -> f32 {
    let h = normalize(v + l);
    let nh = max(dot(n, h), 0.0);
    let nv = max(dot(n, v), 1e-3);
    let nl = max(dot(n, l), 0.0);
    let a2 = rough * rough * rough * rough;
    let dd = nh * nh * (a2 - 1.0) + 1.0;
    let dist = a2 / (PI * dd * dd);
    let k = rough * rough * 0.5;
    let vis = 1.0 / ((nv * (1.0 - k) + k) * (nl * (1.0 - k) + k));
    let fr = f0 + (1.0 - f0) * pow(1.0 - max(dot(v, h), 0.0), 5.0);
    return dist * vis * fr * 0.25 * nl;
}

// n: shading normal, ng: face normal (towards the viewer's side), v: to camera.
// trans: leaf transmittance colour (light through the blade from behind).
fn shade(n: vec3<f32>, ng: vec3<f32>, v: vec3<f32>, alb: vec3<f32>, trans: vec3<f32>,
         rough: f32, ao: f32, shadow: f32, gloss: f32) -> vec3<f32> {
    let l = G.sun.xyz;
    let nl = dot(n, l);
    let gl = dot(ng, l);
    let lit = select(0.0, 1.0, gl > 0.0) * shadow;
    // diffuse with a little wrap (light scattered inside the epidermis)
    let diff = alb * clamp((nl + 0.25) / 1.25, 0.0, 1.0) * lit;
    // light entering the far side of the blade and diffusing through it
    let tr = trans * max(-gl, 0.0);
    let amb = alb * sky_amb(n.z) * ao;
    let spec = select(ggx(n, v, l, rough, 0.045) * lit * gloss, 0.0, (u32(G.ext.z) & 8u) != 0u);
    return (diff + tr + vec3<f32>(spec)) * sun_rad() + amb;
}

// ---- appearance per cell ----------------------------------------------------

// Linear albedo and transmittance of the blade: 10 to 15% reflectance and 5 to
// 15% transmittance in the green (unverified typical values, see README),
// slightly blue from the wax bloom.
const LEAF: vec3<f32> = vec3<f32>(0.040, 0.095, 0.038);
const LEAF_T: vec3<f32> = vec3<f32>(0.045, 0.120, 0.020);

fn vnoise(r: f32, v: f32, s: i32, st: u32) -> f32 {
    let a = split_u(r, s);
    let fv = v / f32(s);
    let j = floor(fv);
    let fy = fv - j;
    let fx = a.x / f32(s);
    let ji = bitcast<u32>(i32(j));
    let k0 = bitcast<u32>(a.k);
    let k1 = bitcast<u32>(a.k + 1);
    let n00 = rnd(h3(k0, ji, st));
    let n10 = rnd(h3(k1, ji, st));
    let n01 = rnd(h3(k0, ji + 1u, st));
    let n11 = rnd(h3(k1, ji + 1u, st));
    let sx = fx * fx * (3.0 - 2.0 * fx);
    let sy = fy * fy * (3.0 - 2.0 * fy);
    return mix(mix(n00, n10, sx), mix(n01, n11, sx), sy);
}

// Chloroplast-rich mesophyll cells seen through the clear epidermis: soft
// mottling at the 9 and 23 um scale (mean 1, fades with the cells).
fn meso_mottle(r: f32, v: f32) -> f32 {
    let m = vnoise(r, v, 9, 0x62u) * 0.6 + vnoise(r, v, 23, 0x63u) * 0.4;
    return mix(1.0, 0.72 + 0.56 * m, g_cf);
}

// Pale stripes over the veins (bundle sheath and sclerenchyma under the costal zone).
fn vein_zone(v: f32) -> f32 {
    let i = floor((v + VEIN_H) / VEIN_P);
    let loc = abs(v - i * VEIN_P);
    return 1.0 - smoothstep(10.0, 24.0, loc);
}

fn cell_albedo(c: Cell) -> vec3<f32> {
    var a = LEAF;
    switch c.ck {
        case 0u: { a = LEAF * (0.9 + 0.2 * c.rn); }
        case 7u: { a = LEAF * vec3<f32>(0.92, 0.96, 1.1) * (0.9 + 0.2 * c.rn); }
        case 1u: { a = LEAF * 1.15 * (0.92 + 0.16 * c.rn); }
        case 2u, 6u: { a = vec3<f32>(0.075, 0.11, 0.075); }
        case 4u: { a = LEAF * 1.05; }
        case 5u: { a = LEAF * (0.92 + 0.16 * c.rn); }
        default: { }
    }
    return mix(LEAF, a, g_cf);
}
// groove shading at the anticlinal walls (ambient occlusion stand-in)
fn wall_ao(c: Cell) -> f32 {
    let da = min(c.d_side, c.d_end);
    return mix(1.0, mix(0.55, 1.0, smoothstep(0.0, 1.4, da)), g_cf);
}

// Brightfield transmitted-light look (microscope option): clear epidermal
// cells, thin dark walls, steep flanks darker (light refracted out of the
// aperture), chloroplasts in the guard cells, defocused green mesophyll below.
fn transmitted(c: Cell, r: f32, v: f32, n_ts: vec3<f32>, obj: u32, z: f32) -> vec3<f32> {
    let d = min(c.d_side, c.d_end);
    let wall = exp(-(d * d) / 0.16) * g_cf;
    let slope = 1.0 - clamp(n_ts.z, 0.0, 1.0);
    var od = 1.3 * wall + 0.9 * slope;
    var tint = vec3<f32>(1.0);
    if (obj == 1u) {
        let g = vnoise(r, v, 2, 0x61u);
        od += 0.4 + 0.8 * smoothstep(0.45, 0.75, g);
        tint = vec3<f32>(0.55, 0.85, 0.35);
    }
    if (obj == 2u) { od += 0.2; tint = vec3<f32>(0.95, 0.97, 0.9); }
    if (c.ck == K_SILICA || c.ck == K_PRICKLE) { od -= 0.1; }
    if (z < -6.0) { od = 0.2 + 0.5 * smoothstep(-6.0, -12.0, z); }
    let m = vnoise(r, v, 9, 0x62u) * 0.6 + vnoise(r, v, 23, 0x63u) * 0.4;
    let meso = exp(-(0.25 + 0.55 * m) * vec3<f32>(1.5, 0.35, 2.4));
    return 1.4 * exp(-od) * tint * meso;
}

// ---- relief march ------------------------------------------------------------

struct Hit {
    p: vec3<f32>,
    t: f32,
    obj: u32,     // 0 height field, 1 guard cell, 2 prickle
    c: Cell,
};

fn march(p0: vec3<f32>, d: vec3<f32>, eps: f32) -> Hit {
    var p = p0;
    var t = 0.0;
    let dxy = length(d.xy);
    var hit: Hit;
    hit.obj = 0u;
    // 1. cheap pre-march against the analytic upper bound (no cell lookups)
    let dnb = -d.z + BOUND_SLOPE * dxy;
    for (var it = 0; it < 24; it++) {
        let gb = p.z - h_bound(p.y);
        if (gb < 0.3) { break; }
        let st = gb / dnb;
        t += st;
        p += d * st;
    }
    // 2. march the cells, guard-cell and prickle SDFs
    // opt 2: tighter slope bound for the cone steps
    let denom = -d.z + select(2.5, 1.5, (u32(G.ext.w) & 2u) != 0u) * dxy;
    let nmax = G.lat.w;
    var c: Cell;
    for (var it = 0; it < nmax; it++) {
        let rb = rib(p.y);
        if (!cells_needed(p.y)) {
            // cells filtered out here: the surface is the rib profile alone
            let gap0 = p.z - rb;
            if (gap0 < eps) { c = cell_at(p.x, p.y); hit.obj = 0u; break; }
            let st0 = max(gap0 / (-d.z + 0.35 * dxy), eps * 0.7);
            t += st0;
            p += d * st0;
            continue;
        }
        c = cell_at(p.x, p.y);
        let hb = rb + cell_height(c, p.y, false);
        var hbound = hb;
        var gcd = 1e3;
        if (c.ck == K_STOMA) {
            hbound = max(hbound, rb + gc_top(c.fu, p.y - c.vc));
            gcd = gc_sdf(c.fu, p.y - c.vc, p.z - rb);
        }
        var prd = 1e3;
        if (file_type(c.fk) == 2u) {
            hbound = max(hbound, rb + prickles(c, p.y, 0.0, false));
            prd = prickles(c, p.y, p.z - rb, true);
        }
        let dob = min(gcd, prd);
        let gap = p.z - hb;
        if (gap < eps) { hit.obj = 0u; break; }
        if (dob < eps) { hit.obj = select(2u, 1u, gcd < prd); break; }
        // never step further than the height field allows: below the guard-cell
        // or prickle top stand-in, fall back to the gap to the cell surface
        let gb = p.z - hbound;
        var st = min(dob * 0.7, select(gap, gb, gb > 0.0) / denom);
        st = max(st, eps * 0.7);
        t += st;
        p += d * st;
        if (p.z < H_MIN - 2.0) { break; }
    }
    hit.p = p;
    hit.t = t;
    hit.c = c;
    return hit;
}

// Prickle heights without a cell lookup (any point of the costal zone).
fn prickles_direct(r: f32, v: f32) -> f32 {
    var c: Cell;
    c.pi = i32(floor((v + VEIN_H) / VEIN_P));
    c.fk = 10;
    let sl = split_u(r, S_COST);
    c.ks = sl.k;
    c.sx = sl.x;
    return prickles(c, v, 0.0, false);
}

fn sun_shadow(p: vec3<f32>, ls: vec3<f32>, c0: Cell, use_c0: bool) -> f32 {
    if (ls.z <= 0.02) { return 0.0; }
    // opt 1: cell-scale relief leaves the shadow march once its shadows
    // (about 1.5 um) are about a pixel; ribs and prickles stay
    let gsc = select(1.0, 1.0 - smoothstep(0.3, 0.6, g_fp), (u32(G.ext.w) & 1u) != 0u);
    var occ = 1.0;
    var t = 0.3;
    for (var i = 0; i < 14; i++) {
        let q = p + ls * t;
        if (q.z > h_bound(q.y)) { break; }
        var hs: f32;
        // opt 8: samples still well inside the hit cell reuse it (no lookup)
        let c1 = cell_shift(c0, q.x - p.x, q.y - p.y);
        let inside = use_c0 && (u32(G.ext.w) & 8u) != 0u && c1.d_side > 1.5 && c1.d_end > 1.5
            && c0.d_side + dot(c0.g_side, vec2<f32>(q.x - p.x, q.y - p.y)) > 1.5;
        if (gsc >= 1.0 && inside) {
            hs = rib(q.y) + cell_height(c1, q.y, true);
        } else if (gsc >= 1.0) {
            hs = surf(q.x, q.y, true);
        } else {
            var hc = 0.0;
            if (gsc > 0.0 && cells_needed(q.y)) { hc = gsc * cell_height(cell_at(q.x, q.y), q.y, false); }
            if (g_pf > 0.0 && prickle_zone(q.y) > 0.0) { hc = max(hc, prickles_direct(q.x, q.y)); }
            hs = rib(q.y) + hc;
        }
        // penumbra widened by 1.5 pixel footprints (prefiltered shadow edges);
        // the footprint part is one-sided so the surface right next to the
        // receiver does not shadow it (reduces to S8's (q.z - hs) / 0.2t + 0.5)
        let pw = 1.5 * g_fp;
        occ = min(occ, clamp((q.z - hs + 0.5 * pw) / (0.2 * t + pw) + 0.5, 0.0, 1.0));
        if (occ <= 0.0) { break; }
        t *= 1.5;
    }
    return occ;
}

// Shadows of the vein ribs alone: the 1D rib profile is cheap to march, so the
// shaded band gets the same large-scale self-shadowing as the relief band.
fn rib_shadow(p: vec3<f32>, ls: vec3<f32>) -> f32 {
    if (ls.z <= 0.02) { return 0.0; }
    var occ = 1.0;
    var t = 1.0;
    for (var i = 0; i < 12; i++) {
        let q = p + ls * t;
        if (q.z > rib(q.y) + 0.5 * RIB_H) { break; }
        occ = min(occ, clamp((q.z - rib(q.y)) / (0.2 * t) + 0.5, 0.0, 1.0));
        t *= 1.6;
    }
    return occ;
}

// ---- blade fragment ----------------------------------------------------------

@fragment
fn fs_blade(i: VsOut, @builtin(front_facing) ff: bool) -> FsOut {
    let hero = D.kind.x == 3u;
    let bid = select(0u, u32(abs(i.face)), !hero);
    set_seed(bitcast<u32>(G.lat.z) ^ (bid * 0x9e3779b9u));
    g_au = select(0, G.lat.x, hero);
    let av = select(0.0, f32(G.lat.y), hero);
    // derivatives first, in uniform control flow
    let fp = max(max(length(dpdx(i.uv)), length(dpdy(i.uv))), 1e-4);

    var n = normalize(i.nrm);
    var face = sign(i.face);
    if (!ff && !hero) { n = -n; face = -face; }
    let tg = normalize(i.tng - n * dot(i.tng, n));
    let bt = cross(n, tg) * face;
    let vd = normalize(i.crel);
    let vv = -vd;
    let r = i.uv.x;
    let v = av + i.uv.y;
    let top = face > 0.0;
    let dist = length(i.crel);

    // prefiltering: each band fades out as it shrinks below a few pixels
    g_cf = 1.0 - smoothstep(3.0, 9.0, fp);
    g_fp = fp;
    g_pf = 1.0 - smoothstep(PR_F0, PR_F1, fp);
    // debug switches (G.ext.z bits, diagnostics only): 1 no cells, 2 no prickles
    let dbg = u32(G.ext.z);
    if ((dbg & 1u) != 0u) { g_cf = 0.0; }
    if ((dbg & 2u) != 0u) { g_pf = 0.0; }
    g_rf = select(0.25, 1.0, top) * (1.0 - smoothstep(60.0, 200.0, fp));
    let zf = 1.0 - smoothstep(120.0, 400.0, fp);  // pale vein stripes

    var col = vec3<f32>(0.0);
    var depth = dist;
    let relief = hero && top && G.cam.y > 0.5 && fp < G.cam.w;
    if (relief) {
        let d = normalize(vec3<f32>(dot(vd, tg), dot(vd, bt), dot(vd, n)));
        let eps = max(0.006, 0.3 * fp);
        var t0 = 0.0;
        if (G.ext.y > 0.5) {
            // start at the nearest hit of the 3x3 coarse neighbourhood, backed
            // off by a few pixel footprints along the ray
            let cp = vec2<i32>(i.clip.xy * 0.5);
            let cd = vec2<i32>(textureDimensions(coarse_t)) - 1;
            var tm = 1e9;
            for (var dy = -1; dy <= 1; dy++) {
                for (var dx = -1; dx <= 1; dx++) {
                    tm = min(tm, textureLoad(coarse_t, clamp(cp + vec2<i32>(dx, dy), vec2<i32>(0), cd), 0).x);
                }
            }
            if (tm < 1e8) { t0 = max(tm - 3.0 * fp / max(-d.z, 0.2) - 0.5, 0.0); }
        }
        var h = march(vec3<f32>(r, v, G.fx.w) + d * t0, d, eps);
        h.t += t0;
        let c = h.c;
        let rb = rib(h.p.y);
        var nts: vec3<f32>;
        let e = max(0.05, 0.7 * fp);
        if ((u32(G.ext.z) & 16u) != 0u) {
            nts = vec3<f32>(0.0, 0.0, 1.0);
        } else if (h.obj == 0u && (u32(G.ext.w) & 4u) != 0u) {
            let h0 = rb + cell_height(c, h.p.y, false);
            let hu = rb + cell_height(cell_shift(c, e, 0.0), h.p.y, false);
            let hv = rib(h.p.y + e) + cell_height(cell_shift(c, 0.0, e), h.p.y + e, false);
            nts = normalize(vec3<f32>(-(hu - h0) / e, -(hv - h0) / e, 1.0));
        } else if (h.obj == 0u) {
            let h0 = rb + cell_height(c, h.p.y, false);
            let hu = surf(h.p.x + e, h.p.y, false);
            let hv = surf(h.p.x, h.p.y + e, false);
            nts = normalize(vec3<f32>(-(hu - h0) / e, -(hv - h0) / e, 1.0));
        } else {
            let pz = h.p.z - rb;
            let dv = h.p.y - c.vc;
            var g0: f32; var gx: f32; var gy: f32; var gz: f32;
            if (h.obj == 1u) {
                g0 = gc_sdf(c.fu, dv, pz);
                gx = gc_sdf(c.fu + e, dv, pz);
                gy = gc_sdf(c.fu, dv + e, pz);
                gz = gc_sdf(c.fu, dv, pz + e);
            } else {
                g0 = prickles(c, h.p.y, pz, true);
                var c2 = c; c2.sx += e;
                gx = prickles(c2, h.p.y, pz, true);
                gy = prickles(c, h.p.y + e, pz, true);
                gz = prickles(c, h.p.y, pz + e, true);
            }
            nts = normalize(vec3<f32>(gx - g0, gy - g0, gz - g0));
        }
        let nw = normalize(tg * nts.x + bt * nts.y + n * nts.z);
        let ls = vec3<f32>(dot(G.sun.xyz, tg), dot(G.sun.xyz, bt), dot(G.sun.xyz, n));
        var sh = 1.0;
        if ((u32(G.ext.z) & 4u) == 0u) { sh = sun_shadow(h.p + vec3<f32>(0.0, 0.0, 0.05), ls, c, h.obj == 0u && cells_needed(h.p.y)); }
        var alb = cell_albedo(c) * mix(1.0, 1.2, vein_zone(h.p.y) * zf) * meso_mottle(h.p.x, h.p.y);
        var gloss = 1.0;
        var rough = 0.48;
        var ao = wall_ao(c);
        if (h.obj == 1u) { alb = vec3<f32>(0.03, 0.075, 0.022); ao = 1.0; rough = 0.32; }
        if (h.obj == 2u) { alb = vec3<f32>(0.14, 0.18, 0.13); ao = 1.0; rough = 0.25; gloss = 1.5; }
        let zr = (h.p.z - rb) / max(g_cf, 0.01);
        if (h.obj == 0u && zr < -4.0) {
            // into the pore: the substomatal cavity swallows light (faded with
            // the cells, like the shaded band's pore_cover)
            let k = smoothstep(-4.0, -11.0, zr) * g_cf;
            alb *= mix(1.0, 0.08, k);
            ao *= mix(1.0, 0.15, k);
            gloss *= 1.0 - k;
        }
        // epicuticular wax platelets (0.3 to 0.7 um): sub-micrometre roughness up close
        let wax = vnoise(h.p.x * 2.0, h.p.y * 2.0, 1, 0x71u);
        rough = mix(rough, rough + 0.2 * wax, 1.0 - smoothstep(0.05, 0.3, fp));
        let sunlit = shade(nw, n, vv, alb, LEAF_T, rough, ao, sh, gloss);
        let tl = transmitted(c, h.p.x, h.p.y, nts, h.obj, zr);
        col = mix(sunlit, tl, G.cam.z);
        if (G.ext.x > 0.0) {
            // SEM look (evaluation only, for comparison with SEM micrographs):
            // secondary-electron yield rises with the secant of the beam incidence
            // (beam = view ray), a side-mounted detector shadows faces turned away,
            // cavities trap electrons.
            let cb = clamp(dot(nw, vv), 0.08, 1.0);
            let ldt = normalize(vec3<f32>(0.45, 0.35, 0.82));
            let ldw = normalize(tg * ldt.x + bt * ldt.y + n * ldt.z);
            let shd = sun_shadow(h.p + vec3<f32>(0.0, 0.0, 0.05), ldt, c, h.obj == 0u && cells_needed(h.p.y));
            let y = min(0.22 / pow(cb, 0.9), 1.6);
            let det = 0.5 + 0.5 * shd * clamp(0.5 + 0.5 * dot(nw, ldw), 0.0, 1.0);
            let sem = y * det * mix(1.0, ao, 0.8);
            col = mix(col, vec3<f32>(sem), G.ext.x);
        }
        depth = dist + h.t * 1e-6;
    } else {
        // representation A: procedural shading on the mesh
        var nts = vec3<f32>(0.0, 0.0, 1.0);
        var alb = LEAF;
        var ao = 0.92;
        if (g_cf > 0.0 || g_pf > 0.0 || g_rf > 0.0) {
            var c: Cell;
            if (g_cf > 0.0) { c = cell_at(r, v); }
            let e = max(0.5 * fp, 0.1);
            let h0 = surf(r, v, true);
            let hu = surf(r + e, v, true);
            let hv = surf(r, v + e, true);
            nts = normalize(vec3<f32>(-(hu - h0) / e, -(hv - h0) / e, 1.0));
            if (g_cf > 0.0) {
                alb = cell_albedo(c);
                ao = mix(0.92, wall_ao(c), g_cf);
                if (c.ck == K_STOMA && gc_top(c.fu, v - c.vc) > h0 - rib(v) - 0.01) {
                    alb = mix(alb, vec3<f32>(0.03, 0.075, 0.022), g_cf);
                    ao = mix(ao, 1.0, g_cf);
                } else if (c.ck == K_STOMA) {
                    // pore: area-filtered cavity darkening (same shape as the floor)
                    let dv = v - c.vc;
                    let e = (c.fu / 7.7) * (c.fu / 7.7) + (dv / 1.8) * (dv / 1.8);
                    let cov = (1.0 - smoothstep(0.6, 1.3 + fp * 0.5, e)) * g_cf;
                    alb *= mix(1.0, 0.08, cov);
                    ao *= mix(1.0, 0.15, cov);
                }
            }
        }
        alb *= mix(1.0, 1.2, vein_zone(v) * zf);
        if (g_cf > 0.0) { alb *= meso_mottle(r, v); }
        if (!hero) { alb *= 0.8 + 0.4 * rnd(h3(bid, 7u, 7u)); }
        let nw = normalize(tg * nts.x + bt * nts.y + n * nts.z);
        // normals filtered away widen the highlight (Toksvig-style)
        let rough = sqrt(0.48 * 0.48 + (1.0 - g_cf) * 0.2 * 0.2);
        var sh = 1.0;
        if (hero && top && g_rf > 0.0) {
            let ls = vec3<f32>(dot(G.sun.xyz, tg), dot(G.sun.xyz, bt), dot(G.sun.xyz, n));
            sh = rib_shadow(vec3<f32>(r, v, rib(v) + 0.05), ls);
        }
        let sunlit = shade(nw, n, vv, alb, LEAF_T, rough, ao, sh, 1.0);
        var tl = vec3<f32>(0.0);
        if (G.cam.z > 0.0) {
            let c = cell_at(r, v);
            tl = transmitted(c, r, v, nts, 0u, 0.0);
        }
        col = mix(sunlit, tl, G.cam.z);
    }
    var o: FsOut;
    o.color = vec4<f32>(col, 1.0);
    o.depth = depth;
    return o;
}


// Half-resolution prepass: the same relief march, distance only. Footprints are
// taken at full resolution (half the coarse pixel) so the fades match fs_blade.
@fragment
fn fs_pre(i: VsOut) -> @location(0) vec4<f32> {
    set_seed(bitcast<u32>(G.lat.z));
    g_au = G.lat.x;
    let v = f32(G.lat.y) + i.uv.y;
    let fp = 0.5 * max(max(length(dpdx(i.uv)), length(dpdy(i.uv))), 1e-4);
    if (!(i.face > 0.0 && G.cam.y > 0.5 && fp < G.cam.w)) { return vec4<f32>(1e9); }
    let n = normalize(i.nrm);
    let tg = normalize(i.tng - n * dot(i.tng, n));
    let bt = cross(n, tg);
    let vd = normalize(i.crel);
    g_cf = 1.0 - smoothstep(3.0, 9.0, fp);
    g_fp = fp;
    g_pf = 1.0 - smoothstep(PR_F0, PR_F1, fp);
    // debug switches (G.ext.z bits, diagnostics only): 1 no cells, 2 no prickles
    let dbg = u32(G.ext.z);
    if ((dbg & 1u) != 0u) { g_cf = 0.0; }
    if ((dbg & 2u) != 0u) { g_pf = 0.0; }
    g_rf = 1.0 - smoothstep(60.0, 200.0, fp);
    let d = normalize(vec3<f32>(dot(vd, tg), dot(vd, bt), dot(vd, n)));
    let eps = max(0.006, 0.3 * fp);
    let h = march(vec3<f32>(i.uv.x, v, G.fx.w), d, eps);
    return vec4<f32>(h.t);
}

// ---- ground and sky ----------------------------------------------------------

@fragment
fn fs_ground(i: VsOut) -> FsOut {
    set_seed(0x5011u);
    g_au = 0;
    let p = i.uv;   // ground position in mm
    let n1 = vnoise(p.x, p.y, 7, 1u);
    let n2 = vnoise(p.x, p.y, 41, 2u);
    let n3 = vnoise(p.x, p.y, 230, 3u);
    var alb = vec3<f32>(0.075, 0.060, 0.045) * (0.8 + 0.25 * n1 + 0.15 * n2) * (0.8 + 0.4 * n3);
    // dry litter and lichen-grey patches
    let lit = smoothstep(0.7, 0.9, vnoise(p.x, p.y, 13, 4u));
    alb = mix(alb, vec3<f32>(0.12, 0.105, 0.075), lit * 0.5);
    let n = vec3<f32>(0.0, 0.0, 1.0);
    let col = shade(n, n, -normalize(i.crel), alb, vec3<f32>(0.0), 0.9, 0.9, 1.0, 0.3);
    var o: FsOut;
    o.color = vec4<f32>(col, 1.0);
    o.depth = length(i.crel);
    return o;
}

struct SkyOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) ndc: vec2<f32>,
};
@vertex
fn vs_sky(@builtin(vertex_index) vi: u32) -> SkyOut {
    let x = f32((vi << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(vi & 2u) * 2.0 - 1.0;
    var o: SkyOut;
    o.clip = vec4<f32>(x, y, 0.0, 1.0);
    o.ndc = vec2<f32>(x, y);
    return o;
}
@fragment
fn fs_sky(i: SkyOut) -> FsOut {
    let w = G.inv_view_proj * vec4<f32>(i.ndc, 1.0, 1.0);
    let d = normalize(w.xyz / w.w);
    let up = clamp(d.z, -1.0, 1.0);
    var c = mix(SKY_HOR, SKY_ZEN, pow(max(up, 0.0), 0.6)) * 1.1;
    if (up < 0.0) { c = vec3<f32>(0.12, 0.10, 0.08); }
    let sd = dot(d, G.sun.xyz);
    c += vec3<f32>(1.0, 0.9, 0.75) * (pow(max(sd, 0.0), 300.0) * 6.0 + pow(max(sd, 0.0), 8.0) * 0.25);
    var o: FsOut;
    o.color = vec4<f32>(c, 1.0);
    o.depth = 1e6;
    return o;
}
