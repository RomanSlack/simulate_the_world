// S12 forest: shared traversal, the brute-force reference path tracer (ref_main) and the
// engine's LOD renderer (eng_main). Units: metres, world z up, ground plane z = 0.

struct U {
    cam_pos: vec4f,   // w = pixel angle (rad per px, observer)
    cam_fwd: vec4f,   // w = tan(vfov / 2)
    cam_right: vec4f, // w = aspect
    cam_up: vec4f,    // w = ortho half-height (0 = perspective)
    lod_pos: vec4f,   // camera position used for LOD selection; w = c (target element size in px)
    sun: vec4f,       // direction to the sun; w = cos(sun angular radius)
    sun_e: vec4f,     // normal irradiance rgb; w = sun angular radius (rad)
    sky: vec4f,       // sky radiance rgb (uniform upper hemisphere); w = canopy slab top (m)
    lodp: vec4f,      // x = forced level (<0 auto), y = F start distance m, z = F blend width m, w = mip bias
    misc: vec4u,      // x = width, y = height, z = flags, w = frame / sample index
    misc2: vec4f,     // x = max tree radius (scaled, m), y = step factor, z = n variants, w = needle width m
    atlas: vec4f,     // atlas size in texels (mip 0) xyz
}

struct Prim { a: vec3f, kind: u32, b: vec3f, h: f32, c: vec3f, alb: f32 }
struct Node { mn: vec3f, a: u32, mx: vec3f, n: u32 }
struct VInfo { bmin: vec4f, bmax: vec4f, root: vec4u, vol_org: vec4f, vol_tex: vec4u, k: array<vec4f, 12> }

@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var<storage, read> prims: array<Prim>;
@group(0) @binding(2) var<storage, read> nodes: array<Node>;
@group(0) @binding(3) var<storage, read> vinfo: array<VInfo>;
@group(0) @binding(4) var atlas: texture_3d<f32>;
@group(0) @binding(5) var samp: sampler;
@group(0) @binding(6) var phase: texture_3d<f32>;
@group(0) @binding(7) var<storage, read_write> accum: array<vec4f>;  // ref: 2 per pixel; eng: 2 per pixel
@group(0) @binding(8) var ftab: texture_3d<f32>;   // far-field stand BRF (mu_s, mu_v, dphi)
@group(0) @binding(9) var<storage, read> fmeta: array<vec4f>; // x = coverage C(mu_v) table etc.
@group(0) @binding(10) var vsamp: sampler; // atlas: nearest in space, linear across mips
@group(0) @binding(11) var<storage, read> stab: array<vec4f>; // visible-facet shading (sfit.rs)
// S12b light atlas: per variant voxel and mip, stand-context (sun transmittance, sky visibility)
// from the same cones as the per-pixel path, averaged over LK placements (light_main)
@group(0) @binding(12) var light: texture_3d<f32>;
@group(0) @binding(13) var<storage, read_write> lout: array<u32>;
// sun transmittance per voxel for 8 local sun azimuths (own-tree self-shadowing depends on where the
// sun is relative to the tree's rotation): bins 0..3 and 4..7; `light` keeps (sky V, mean sun T)
@group(0) @binding(15) var lightA: texture_3d<f32>;
@group(0) @binding(16) var lightB: texture_3d<f32>;
// S12b stand-level coverage fit (kstand): sigma scale per (mip, |cos zenith| bin) so that a stand of
// volume trees covers what a stand of G0 trees covers in orthographic tiles; 1 when not fitted
@group(0) @binding(14) var<storage, read> kst: array<vec4f, 12>;

const PI: f32 = 3.14159265;
const CELL: f32 = 2.5;
const SURVIVAL: f32 = 0.78;
const S0: f32 = 0.05;
const NMIP: f32 = 6.0;
const RHO_N: vec3f = vec3f(0.040, 0.085, 0.032);
const TAU_N: vec3f = vec3f(0.012, 0.045, 0.008);
const RHO_W: vec3f = vec3f(0.16, 0.13, 0.11);
const RHO_G: vec3f = vec3f(0.12, 0.10, 0.075);
const FLAG_NO_F: u32 = 1u;      // never use the far-field material
const FLAG_ALL_G0: u32 = 2u;    // engine: geometry G0 everywhere (debug)
const FLAG_ORTHO_TILE: u32 = 4u;
const NBIN: i32 = 4; // volume shading bins (sun and sky cones per bin)
const FLAG_NOCAL: u32 = 64u; // A/B: no V radiance calibration
const FLAG_NOCONTACT: u32 = 32u; // A/B: no geometry contact shadows
const FLAG_NOSHADOW: u32 = 16u; // diagnostic: sun visibility 1 everywhere
const FLAG_DIRECT_ONLY: u32 = 8u; // ref: sun NEE and sky seen directly from the first hit only
// S12b profiling flags (diagnostic, wrong images): skip one pass to measure its cost
const FLAG_NOSKY: u32 = 128u;   // sky visibility 1 (no sky cones)
const FLAG_NOVOL: u32 = 256u;   // no volume march
const FLAG_NOGEOM: u32 = 512u;  // no primary geometry trace
const FLAG_NOCTRACE: u32 = 1024u; // no contact-shadow ray (lit)
const FLAG_LATLAS: u32 = 2048u;  // S12b: lighting of volume samples and geometry hits from the light atlas (no cones)
const LK: i32 = 8;               // stand placements averaged per light-atlas voxel (sky)
const LKS: i32 = 4;              // stand placements per azimuth bin (sun)
const FLAG_SKIP: u32 = 8192u;    // S12b: empty-space skipping through coarse mip voxels in the eng2 march
const SKIPMIP: f32 = 4.0;
const FLAG_GSKY: u32 = 16384u;   // S12b: ground sky visibility = stand mean (fmeta[56].x) instead of 4 cones
const FLAG_AWIDEN: u32 = 4096u;  // S12b: survivors at full coarse width with opacity = area fraction (no geometric widening)

// ------------------------------------------------------------------ hashing (matches forest.rs)

fn pcg(v: u32) -> u32 {
    let s = v * 747796405u + 2891336453u;
    let w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
    return (w >> 22u) ^ w;
}
fn cell_hash(i: i32, j: i32, salt: u32) -> u32 {
    return pcg(pcg(pcg(bitcast<u32>(i) ^ 0x9e3779b9u) + bitcast<u32>(j)) ^ salt);
}
fn u01(h: u32) -> f32 { return f32(h >> 8u) / 16777216.0; }

struct Inst { exists: bool, pos: vec2f, variant: u32, cs: f32, sn: f32, scale: f32, key: u32 }

fn inst(i: i32, j: i32) -> Inst {
    var r: Inst;
    let h0 = cell_hash(i, j, 0x5a17u);
    r.exists = (h0 >> 8u) < u32(SURVIVAL * 16777216.0);
    let jx = (u01(cell_hash(i, j, 1u)) - 0.5) * 0.6;
    let jy = (u01(cell_hash(i, j, 2u)) - 0.5) * 0.6;
    r.variant = cell_hash(i, j, 3u) % u32(u.misc2.z);
    let rot = u01(cell_hash(i, j, 4u)) * 6.2831853;
    r.cs = cos(rot);
    r.sn = sin(rot);
    r.scale = 0.85 + 0.3 * u01(cell_hash(i, j, 5u));
    r.key = cell_hash(i, j, 6u);
    r.pos = vec2f((f32(i - ocell.x) + 0.5 + jx) * CELL, (f32(j - ocell.y) + 0.5 + jy) * CELL);
    if ovr.w != 0 && i == ovr.x && j == ovr.y {
        r.exists = true;
        r.variant = u32(ovr.z);
        if ovr.w == 2 {
            r.cs = ovr_rot.x;
            r.sn = ovr_rot.y;
        }
    }
    return r;
}
fn to_local_p(t: Inst, p: vec3f) -> vec3f {
    let q = vec2f(p.x - t.pos.x, p.y - t.pos.y);
    return vec3f(t.cs * q.x + t.sn * q.y, -t.sn * q.x + t.cs * q.y, p.z) / t.scale;
}
fn to_local_d(t: Inst, d: vec3f) -> vec3f {
    return vec3f(t.cs * d.x + t.sn * d.y, -t.sn * d.x + t.cs * d.y, d.z) / t.scale;
}
fn to_world_n(t: Inst, n: vec3f) -> vec3f {
    return normalize(vec3f(t.cs * n.x - t.sn * n.y, t.sn * n.x + t.cs * n.y, n.z));
}

// random numbers for the path tracer
var<private> rng: u32;
// origin cell: positions are relative to ocell * CELL (reference only rebases; engine keeps 0)
var<private> ocell: vec2<i32>;
// light-atlas bake: force a tree of variant z at cell (x, y) when w != 0
var<private> ovr: vec4<i32>;
var<private> ovr_rot: vec2f; // (cos, sin) of the forced rotation when ovr.w == 2
fn rnd() -> f32 {
    rng = pcg(rng);
    return f32(rng >> 8u) / 16777216.0;
}

// ------------------------------------------------------------------ intersection

fn box_t(o: vec3f, inv: vec3f, mn: vec3f, mx: vec3f) -> vec2f {
    let a = (mn - o) * inv;
    let b = (mx - o) * inv;
    let lo = min(a, b);
    let hi = max(a, b);
    return vec2f(max(max(lo.x, lo.y), lo.z), min(min(hi.x, hi.y), hi.z));
}

// prim filter: needles accepted if h in [lo, hi), width scaled by ws about the centre line;
// wood: mode 0 skip, 1 all, 2 h < whi
struct Filt { lo: f32, hi: f32, ws: f32, wood: u32, whi: f32, fw: f32, wfw: f32, amul: f32 }
// S12b fades: a needle with hash h has opacity clamp((hi - h) / fw + 0.5, 0, 1) when fw > 0 (else
// h < hi); wood in mode 2 the same with (whi, wfw). Cook et al. 2007 fade each element over a
// hash window instead of switching it at one threshold.
fn fade_a(hi: f32, fw: f32, h: f32) -> f32 {
    if fw <= 0.0 { return select(0.0, 1.0, h < hi); }
    return clamp((hi - h) / fw + 0.5, 0.0, 1.0);
}
fn filt_a(f: Filt, p: Prim) -> f32 {
    if p.kind == 0u { return f.amul * fade_a(f.hi, f.fw, p.h); }
    if f.wood == 2u { return fade_a(f.whi, f.wfw, p.h); }
    return 1.0;
}
// integral of the fade ramp: P(s) = int_{-inf}^{s} clamp(x / w + 0.5, 0, 1) dx
fn ramp_int(s: f32, w: f32) -> f32 {
    if w <= 0.0 { return max(s, 0.0); }
    if s <= -0.5 * w { return 0.0; }
    if s >= 0.5 * w { return s; }
    let q = s + 0.5 * w;
    return q * q / (2.0 * w);
}

fn hit_prim(p: Prim, o: vec3f, d: vec3f, tmax: f32, f: Filt) -> vec4f {
    // returns (t, n.xyz) with t < 0 for miss; n is the geometric normal (local)
    if p.kind == 0u {
        if p.h < f.lo || fade_a(f.hi, f.fw, p.h) <= 0.0 { return vec4f(-1.0); }
        let e1 = p.b;
        let e2 = p.c * f.ws;
        let a = p.a + p.c * (0.5 - 0.5 * f.ws);
        let n = cross(e1, e2);
        let den = dot(d, n);
        if abs(den) < 1e-20 { return vec4f(-1.0); }
        let t = dot(a - o, n) / den;
        if t <= 1e-5 || t >= tmax { return vec4f(-1.0); }
        let q = o + d * t - a;
        let uu = dot(q, e1) / dot(e1, e1);
        let vv = dot(q, e2) / dot(e2, e2);
        if uu < 0.0 || uu > 1.0 || vv < 0.0 || vv > 1.0 { return vec4f(-1.0); }
        return vec4f(t, normalize(n));
    }
    if f.wood == 0u || (f.wood == 2u && fade_a(f.whi, f.wfw, p.h) <= 0.0) { return vec4f(-1.0); }
    let ba = p.b - p.a;
    let r = p.c.x;
    // Solve from the ray's closest approach to the segment midpoint: from a far origin the
    // quadratic's k0 = |ba|^2 |oc|^2 - (ba.oc)^2 - r^2 |ba|^2 cancels catastrophically in f32
    // (|oc| = 30 m, r = 1 mm twig: rounding 100x larger than the r^2 term), which made twig hits
    // essentially random beyond about 10 m (e15). The CPU version runs in f64.
    let tm = max(dot((p.a + p.b) * 0.5 - o, d) / dot(d, d), 0.0);
    let o1 = o + d * tm;
    let oc = o1 - p.a;
    let baba = dot(ba, ba);
    let bard = dot(ba, d);
    let baoc = dot(ba, oc);
    let k2 = baba * dot(d, d) - bard * bard;
    let k1 = baba * dot(oc, d) - baoc * bard;
    let k0 = baba * dot(oc, oc) - baoc * baoc - r * r * baba;
    let h = k1 * k1 - k2 * k0;
    if h < 0.0 || k2 < 1e-30 { return vec4f(-1.0); }
    let t1 = (-k1 - sqrt(h)) / k2;
    let t = tm + t1;
    let y = baoc + t1 * bard;
    if t <= 1e-5 || t >= tmax || y <= 0.0 || y >= baba { return vec4f(-1.0); }
    let n = (oc + t1 * d - ba * y / baba) / r;
    return vec4f(t, normalize(n));
}

struct LHit { t: f32, n: vec3f, prim: u32, a: f32 }

// closest (or any) hit in one tree's BVH, local space; d is not normalized (t in world units)
fn trace_bvh(root: u32, o: vec3f, d: vec3f, tmax_in: f32, f: Filt, any: bool) -> LHit {
    var res: LHit;
    res.t = tmax_in;
    res.prim = 0xffffffffu;
    res.a = 1.0;
    let inv = 1.0 / d;
    var stack: array<u32, 40>;
    var sp = 0u;
    var ni = root;
    loop {
        let nd = nodes[ni];
        if nd.n > 0u {
            for (var k = 0u; k < nd.n; k++) {
                let pi = nd.a + k;
                let pr = prims[pi];
                let hh = hit_prim(pr, o, d, res.t, f);
                if hh.x > 0.0 {
                    res.t = hh.x;
                    res.n = hh.yzw;
                    res.prim = pi;
                    res.a = filt_a(f, pr);
                    if any { return res; }
                }
            }
        } else {
            let l = nodes[nd.a];
            let r = nodes[nd.a + 1u];
            let tl = box_t(o, inv, l.mn, l.mx);
            let tr = box_t(o, inv, r.mn, r.mx);
            let hl = tl.x <= tl.y && tl.y > 0.0 && tl.x < res.t;
            let hr = tr.x <= tr.y && tr.y > 0.0 && tr.x < res.t;
            if hl && hr {
                if tl.x <= tr.x {
                    if sp < 40u { stack[sp] = nd.a + 1u; sp++; }
                    ni = nd.a;
                } else {
                    if sp < 40u { stack[sp] = nd.a; sp++; }
                    ni = nd.a + 1u;
                }
                continue;
            } else if hl {
                ni = nd.a;
                continue;
            } else if hr {
                ni = nd.a + 1u;
                continue;
            }
        }
        if sp == 0u { break; }
        sp--;
        ni = stack[sp];
    }
    return res;
}

// ------------------------------------------------------------------ LOD

// continuous level of a tree seen from the LOD camera:
//   [0,1) G0->G1, [1,2) G1->G2, [2,3) G2->V (explicit elements hashed out, volume holds the rest), >= 3 V
fn tree_level(t: Inst) -> f32 {
    if u.lodp.x >= 0.0 { return u.lodp.x; }
    if (u.misc.z & FLAG_ALL_G0) != 0u { return 0.0; }
    let vi = vinfo[t.variant];
    let r = vi.bmax.w * t.scale;
    let c = vec3f(t.pos, clamp(u.lod_pos.z, 0.0, vi.bmin.w * t.scale));
    let dxy = max(length(u.lod_pos.xy - t.pos) - r, 0.0);
    let dist = max(length(vec2f(dxy, u.lod_pos.z - c.z)), 1e-3);
    let fp = dist * u.cam_pos.w; // footprint (m per px)
    // element width in px target c: keep fraction 4^-level
    return clamp(log2(u.lod_pos.w * fp / u.misc2.w) * 0.5, 0.0, 3.0);
}

// geometry part of a tree at level lv: up to two BVH traversals with complementary filters
// that keep total needle area constant (Cook et al. 2007 with an integer-hash ordering).
fn tree_geom(t: Inst, lv: f32, o: vec3f, d: vec3f, tmax: f32, any: bool) -> LHit {
    let vi = vinfo[t.variant];
    var best: LHit;
    best.t = tmax;
    best.prim = 0xffffffffu;
    best.a = 1.0;
    if lv >= 3.0 { return best; }
    let fr = u.atlas.w; // S12b fade window, relative to the hash range of the transition (0: abrupt, S12)
    if lv < 2.0 {
        let k = floor(lv);
        let b = lv - k;
        let keep_hi = select(0.25, 0.0625, k >= 1.0);   // survivors' hash bound at the coarser level
        let keep_lo = select(1.0, 0.25, k >= 1.0);
        let L = keep_lo - keep_hi;
        let fw = fr * L;
        // fade threshold runs from keep_lo + fw/2 (all in) to keep_hi - fw/2 (all out)
        let thr = keep_hi - 0.5 * fw + (L + fw) * (1.0 - b);
        // fine needle area present (hash units); survivors widen to keep the total (S12: (1 + 3b) / 4)
        let I = ramp_int(thr - keep_hi, fw) - ramp_int(thr - keep_lo, fw);
        // coarse BVH (level k+1, widened 4x relative to level k): survivors at width 1 - I / keep_lo of stored
        var f1: Filt;
        f1.lo = 0.0; f1.hi = keep_hi; f1.ws = 1.0 - I / keep_lo; f1.wood = 0u; f1.whi = 0.0; f1.fw = 0.0; f1.wfw = 0.0; f1.amul = 1.0;
        if (u.misc.z & FLAG_AWIDEN) != 0u { f1.amul = f1.ws; f1.ws = 1.0; }
        let h1 = trace_bvh(vi.root[u32(k) + 1u], o, d, best.t, f1, any);
        if h1.t < best.t { best = h1; if any { return best; } }
        // fine BVH (level k): non-survivors fade out by hash, wood always here
        var f0: Filt;
        f0.lo = keep_hi; f0.hi = thr; f0.ws = 1.0; f0.wood = 1u; f0.whi = 0.0; f0.fw = fw; f0.wfw = 0.0; f0.amul = 1.0;
        let h0 = trace_bvh(vi.root[u32(k)], o, d, best.t, f0, any);
        if h0.t < best.t { best = h0; }
        return best;
    }
    // G2 -> V: explicit fraction e = 3 - lv, by hash, no widening (the volume holds the rest)
    let e = 3.0 - lv;
    var f2: Filt;
    let fw2 = fr * 0.0625;
    f2.lo = 0.0; f2.hi = -0.5 * fw2 + (0.0625 + fw2) * e; f2.ws = 1.0; f2.wood = 2u; f2.fw = fw2;
    f2.wfw = fr; f2.whi = -0.5 * fr + (1.0 + fr) * e; f2.amul = 1.0;
    return trace_bvh(vi.root[2], o, d, best.t, f2, any);
}

// fraction of a G2 -> V tree held by the volume: 1 - explicit needle area (S12: lv - 2)
fn vol_frac(lv: f32) -> f32 {
    let fr = u.atlas.w;
    if fr <= 0.0 { return clamp(lv - 2.0, 0.0, 1.0); }
    if lv >= 3.0 { return 1.0; }
    let e = 3.0 - lv;
    let fw2 = fr * 0.0625;
    let thr = -0.5 * fw2 + (0.0625 + fw2) * e;
    return clamp(1.0 - (ramp_int(thr, fw2) - ramp_int(thr - 0.0625, fw2)) / 0.0625, 0.0, 1.0);
}

// volume density of a tree at a world point; returns (sigma along d, wood fraction, inside)
fn kget(v: u32, i: u32) -> f32 { return vinfo[v].k[i / 4u][i % 4u]; }

// coverage fit (kfit.rs): sigma scale per mip and |cos zenith| bin, bilinear
fn kfit(v: u32, mip: f32, mu: f32) -> f32 {
    let m0 = u32(floor(mip));
    let m1 = min(m0 + 1u, 5u);
    let fm = mip - f32(m0);
    let x = clamp(mu * 8.0 - 0.5, 0.0, 7.0);
    let b0 = u32(floor(x));
    let b1 = min(b0 + 1u, 7u);
    let fb = x - f32(b0);
    let k0 = mix(kget(v, m0 * 8u + b0), kget(v, m0 * 8u + b1), fb);
    let k1 = mix(kget(v, m1 * 8u + b0), kget(v, m1 * 8u + b1), fb);
    return mix(k0, k1, fm);
}

fn kst_get(i: u32) -> f32 { return kst[i / 4u][i % 4u]; }
fn kstand(mip: f32, mu: f32) -> f32 {
    let m0 = u32(floor(mip));
    let m1 = min(m0 + 1u, 5u);
    let fm = mip - f32(m0);
    let x = clamp(mu * 8.0 - 0.5, 0.0, 7.0);
    let b0 = u32(floor(x));
    let b1 = min(b0 + 1u, 7u);
    let fb = x - f32(b0);
    let k0 = mix(kst_get(m0 * 8u + b0), kst_get(m0 * 8u + b1), fb);
    let k1 = mix(kst_get(m1 * 8u + b0), kst_get(m1 * 8u + b1), fb);
    return mix(k0, k1, fm);
}

fn tree_sigma(t: Inst, lp: vec3f, mip: f32, dz: f32) -> vec3f {
    let vi = vinfo[t.variant];
    if any(lp < vi.bmin.xyz) || any(lp > vi.bmax.xyz) { return vec3f(0.0); }
    let tc = (vec3f(vi.vol_tex.xyz) + (lp - vi.vol_org.xyz) / S0) / u.atlas.xyz;
    let s = textureSampleLevel(atlas, vsamp, tc, mip);
    // SGGX with diagonal S (Heitz et al. 2015): sigma(w) = sqrt(sh^2 (1 - wz^2) + sv^2 wz^2)
    let sg = sqrt(s.x * s.x * (1.0 - dz * dz) + s.y * s.y * dz * dz) / t.scale;
    return vec3f(sg * kfit(t.variant, mip, abs(dz)) * kstand(mip, abs(dz)), s.z, s.w);
}

// empty-space skip for one tree: 0 if its coarse (SKIPMIP) voxel at lp holds density, else the
// world distance along the ray to that voxel's exit (local voxel grid of the tree's atlas slot)
fn tree_skip(t: Inst, lp: vec3f, ld: vec3f) -> f32 {
    let vi = vinfo[t.variant];
    let q = vec3f(vi.vol_tex.xyz) + (lp - vi.vol_org.xyz) / S0;  // mip-0 texel coordinates
    let s = textureSampleLevel(atlas, vsamp, q / u.atlas.xyz, SKIPMIP);
    if s.x + s.y > 0.0 { return 0.0; }
    let vs = exp2(SKIPMIP);
    let q5 = q / vs;
    let f = q5 - floor(q5);
    let dist = select(f, 1.0 - f, ld > vec3f(0.0)) * vs * S0;  // local metres to the boundary per axis
    let a = abs(ld) + vec3f(1e-12);
    return min(min(dist.x / a.x, dist.y / a.y), dist.z / a.z) + 1e-3;
}

fn tree_light(t: Inst, lp: vec3f, mip: f32) -> vec2f {
    let vi = vinfo[t.variant];
    let tc = (vec3f(vi.vol_tex.xyz) + (lp - vi.vol_org.xyz) / S0) / u.atlas.xyz;
    let m = max(mip, 1.0); // mip 0 is not baked (mip 1 values, 10 cm)
    let c = textureSampleLevel(light, samp, tc, m).xy;
    // local sun azimuth -> two of 8 bins
    let ls = to_local_d(t, u.sun.xyz);
    let x = fract(atan2(ls.y, ls.x) / 6.2831853 + 1.0) * 8.0;
    let b0 = u32(floor(x)) % 8u;
    let b1 = (b0 + 1u) % 8u;
    let a = textureSampleLevel(lightA, samp, tc, m);
    let b = textureSampleLevel(lightB, samp, tc, m);
    let arr = array<f32, 8>(a.x, a.y, a.z, a.w, b.x, b.y, b.z, b.w);
    return vec2f(mix(arr[b0], arr[b1], fract(x)), c.x);
}

// ------------------------------------------------------------------ cell walk

struct Walk { i: i32, j: i32, si: i32, sj: i32, tx: f32, ty: f32, dx: f32, dy: f32, t: f32 }

fn walk_init(o: vec3f, d: vec3f, t0: f32) -> Walk {
    var w: Walk;
    let p = o + d * t0;
    w.i = i32(floor(p.x / CELL)) + ocell.x;
    w.j = i32(floor(p.y / CELL)) + ocell.y;
    w.si = select(-1, 1, d.x >= 0.0);
    w.sj = select(-1, 1, d.y >= 0.0);
    let nx = (f32(w.i - ocell.x) + select(0.0, 1.0, d.x >= 0.0)) * CELL;
    let ny = (f32(w.j - ocell.y) + select(0.0, 1.0, d.y >= 0.0)) * CELL;
    w.dx = select(1e30, CELL / abs(d.x), abs(d.x) > 1e-12);
    w.dy = select(1e30, CELL / abs(d.y), abs(d.y) > 1e-12);
    w.tx = select(1e30, (nx - o.x) / d.x, abs(d.x) > 1e-12);
    w.ty = select(1e30, (ny - o.y) / d.y, abs(d.y) > 1e-12);
    w.t = t0;
    return w;
}
fn walk_exit(w: Walk) -> f32 { return min(w.tx, w.ty); }
fn walk_step(w: ptr<function, Walk>) {
    if (*w).tx < (*w).ty {
        (*w).t = (*w).tx; (*w).tx += (*w).dx; (*w).i += (*w).si;
    } else {
        (*w).t = (*w).ty; (*w).ty += (*w).dy; (*w).j += (*w).sj;
    }
}

fn slab_t(o: vec3f, d: vec3f, tmax: f32) -> vec2f {
    let top = u.sky.w;
    var t0 = 0.0;
    var t1 = tmax;
    if abs(d.z) < 1e-12 {
        if o.z < 0.0 || o.z > top { return vec2f(1.0, 0.0); }
    } else {
        let a = (0.0 - o.z) / d.z;
        let b = (top - o.z) / d.z;
        t0 = max(t0, min(a, b));
        t1 = min(t1, max(a, b));
    }
    return vec2f(t0, t1);
}

fn tree_box_t(t: Inst, o: vec3f, d: vec3f) -> vec2f {
    let vi = vinfo[t.variant];
    let r = vi.bmax.w * t.scale;
    let mn = vec3f(t.pos - vec2f(r), 0.0);
    let mx = vec3f(t.pos + vec2f(r), vi.bmin.w * t.scale);
    return box_t(o, 1.0 / d, mn, mx);
}

// ------------------------------------------------------------------ geometry trace (all trees)

struct Hit { t: f32, n: vec3f, kind: u32, alb: f32, key: u32, ci: i32, cj: i32, a: f32 }

// closest geometry hit through the forest. ref: every tree at G0 (lv = 0).
// For the engine, trees at lv >= 3 have no geometry (volume only).
fn trace_geom(o: vec3f, d: vec3f, tmax: f32, any: bool, use_lod: bool) -> Hit {
    var h: Hit;
    h.t = tmax;
    h.kind = 99u;
    let sl = slab_t(o, d, tmax);
    if sl.x >= sl.y { return h; }
    var w = walk_init(o, d, sl.x);
    var seen: array<u32, 12>;
    for (var k = 0; k < 12; k++) { seen[k] = 0xffffffffu; }
    var sk = 0u;
    for (var it = 0; it < 4096; it++) {
        let tex = min(walk_exit(w), sl.y);
        for (var dj = -1; dj <= 1; dj++) {
            for (var di = -1; di <= 1; di++) {
                let ci = w.i + di;
                let cj = w.j + dj;
                let id = (bitcast<u32>(ci) * 73856093u) ^ (bitcast<u32>(cj) * 19349663u);
                var dup = false;
                for (var k = 0; k < 12; k++) { if seen[k] == id { dup = true; } }
                if dup { continue; }
                seen[sk % 12u] = id;
                sk++;
                let t = inst(ci, cj);
                if !t.exists { continue; }
                let bt = tree_box_t(t, o, d);
                if bt.x > bt.y || bt.y < 0.0 || bt.x > h.t { continue; }
                var lv = 0.0;
                if use_lod { lv = tree_level(t); }
                if lv >= 3.0 { continue; }
                let lo = to_local_p(t, o);
                let ld = to_local_d(t, d);
                let r = tree_geom(t, lv, lo, ld, h.t, any);
                if r.t < h.t {
                    h.t = r.t;
                    let p = prims[r.prim];
                    h.kind = p.kind;
                    h.alb = p.alb;
                    h.n = to_world_n(t, r.n);
                    h.key = t.key;
                    h.ci = ci;
                    h.cj = cj;
                    h.a = r.a;
                    if any { return h; }
                }
            }
        }
        if h.t <= tex || tex >= sl.y { break; }
        walk_step(&w);
    }
    return h;
}

// ------------------------------------------------------------------ reference path tracer

fn cos_hemi(n: vec3f) -> vec3f {
    let r1 = rnd();
    let r2 = rnd();
    let phi = 6.2831853 * r1;
    let s = sqrt(r2);
    let up = select(vec3f(1.0, 0.0, 0.0), vec3f(0.0, 0.0, 1.0), abs(n.x) > 0.5);
    let t = normalize(cross(up, n));
    let b = cross(n, t);
    return normalize(t * (cos(phi) * s) + b * (sin(phi) * s) + n * sqrt(max(0.0, 1.0 - r2)));
}
fn sun_sample() -> vec3f {
    // uniform direction in the sun's cone
    let cmax = u.sun.w;
    let c = 1.0 - rnd() * (1.0 - cmax);
    let s = sqrt(max(0.0, 1.0 - c * c));
    let phi = 6.2831853 * rnd();
    let n = u.sun.xyz;
    let up = select(vec3f(1.0, 0.0, 0.0), vec3f(0.0, 0.0, 1.0), abs(n.x) > 0.5);
    let t = normalize(cross(up, n));
    let b = cross(n, t);
    return normalize(t * (cos(phi) * s) + b * (sin(phi) * s) + n * c);
}

fn camera_ray(px: vec2f) -> array<vec3f, 2> {
    let w = f32(u.misc.x);
    let h = f32(u.misc.y);
    let ndc = vec2f(px.x / w * 2.0 - 1.0, 1.0 - px.y / h * 2.0);
    if u.cam_up.w > 0.0 {
        let o = u.cam_pos.xyz + u.cam_right.xyz * (ndc.x * u.cam_up.w * u.cam_right.w) + u.cam_up.xyz * (ndc.y * u.cam_up.w);
        return array<vec3f, 2>(o, u.cam_fwd.xyz);
    }
    let d = normalize(u.cam_fwd.xyz + u.cam_right.xyz * (ndc.x * u.cam_fwd.w * u.cam_right.w) + u.cam_up.xyz * (ndc.y * u.cam_fwd.w));
    return array<vec3f, 2>(u.cam_pos.xyz, d);
}

// ground (z = 0) distance along a ray, or 1e30
// Precise primary hit point for the reference. Far from the origin, o + d t carries an f32
// error of about |p| x 1e-7 (1.6 mm at 16 km, more than a needle is wide and well over the
// 0.2 mm shadow-ray offset), so shadow rays self-intersect and far views come out too dark
// (e14). Rebase the world origin to the hit's placement cell (integer, so placement hashes are
// unchanged), then re-trace a 4 cm segment starting 2 cm before the hit: the new origin is
// small, so the hit point is exact to microns. The rebased ray is shifted sideways by the
// rounding of the far origin (mm), which only picks a neighbouring ray. Returns the rebased
// origin of the primary ray in .o.
struct RHit { h: Hit, p: vec3f, o: vec3f }
fn refine(o: vec3f, d: vec3f, h: Hit, tg: f32) -> RHit {
    var r: RHit;
    r.h = h;
    r.o = o;
    let t = select(tg, h.t, h.kind != 99u);
    r.p = o + d * t;
    if t >= 1e29 || t < 20.0 { return r; }
    let pa = o + d * t;
    ocell = vec2<i32>(i32(floor(pa.x / CELL)), i32(floor(pa.y / CELL)));
    r.o = o - vec3f(vec2f(ocell) * CELL, 0.0);
    r.p = r.o + d * t;
    if h.kind == 99u { return r; }
    let o2 = r.o + d * (t - 0.02);
    let h2 = trace_geom(o2, d, 0.04, false, false);
    if h2.kind != 99u {
        r.h = h2;
        r.h.t = t - 0.02 + h2.t;
        r.p = o2 + d * h2.t;
    }
    return r;
}

fn ground_t(o: vec3f, d: vec3f) -> f32 {
    if d.z >= 0.0 { return 1e30; }
    return -o.z / d.z;
}

@compute @workgroup_size(8, 8)
fn ref_main(@builtin(global_invocation_id) gid: vec3u) {
    let W = u.misc.x;
    let H = u.misc.y;
    if gid.x >= W || gid.y >= H { return; }
    let pix = gid.y * W + gid.x;
    rng = pcg(pix * 9781u + pcg(u.misc.w * 6271u + 17u));
    let cr = camera_ray(vec2f(f32(gid.x) + rnd(), f32(gid.y) + rnd()));
    var o = cr[0];
    var d = cr[1];
    var thr = vec3f(1.0);
    var rad = vec3f(0.0);
    var cov = 0.0;
    var jvis = 0.0;
    var gnd = 0.0;
    for (var depth = 0u; depth < 12u; depth++) {
        let tg = ground_t(o, d);
        let h0 = trace_geom(o, d, min(tg, 1e29), false, false);
        var rh: RHit;
        rh.h = h0;
        rh.p = o + d * select(tg, h0.t, h0.kind != 99u);
        if depth == 0u {
            rh = refine(o, d, h0, tg); // rebases the origin (primary ray only)
            o = rh.o;
        }
        let h = rh.h;
        var n: vec3f;
        var rho: vec3f;
        var tau = vec3f(0.0);
        var p: vec3f;
        if h.kind == 99u {
            if tg >= 1e29 {
                if depth > 0u { rad += thr * u.sky.xyz; }
                break;
            }
            if depth > 0u && (u.misc.z & FLAG_DIRECT_ONLY) != 0u { break; }
            p = rh.p;
            n = vec3f(0.0, 0.0, 1.0);
            rho = RHO_G;
            if depth == 0u { gnd = 1.0; }
        } else {
            if depth > 0u && (u.misc.z & FLAG_DIRECT_ONLY) != 0u { break; }
            p = rh.p;
            n = h.n;
            if h.kind == 0u { rho = RHO_N * h.alb; tau = TAU_N * h.alb; } else { rho = RHO_W; }
            if depth == 0u { cov = 1.0; }
        }
        // face the normal toward the incoming ray
        if dot(n, d) > 0.0 { n = -n; }
        let po = p + n * 2e-4;
        // next-event estimation: sun disc
        let l = sun_sample();
        let nl = dot(n, l);
        let side_ok = nl > 0.0 || (h.kind == 0u);
        if side_ok {
            var vis = 1.0;
            let ps = select(p - n * 2e-4, po, nl > 0.0);
            let sh = trace_geom(ps, l, 1e29, true, false);
            if sh.kind != 99u { vis = 0.0; }
            let f = select(tau, rho, nl > 0.0) / PI;
            rad += thr * f * abs(nl) * u.sun_e.rgb * vis;
            if depth == 0u && h.kind == 99u { jvis = vis; }
        }
        // continue: reflection or transmission (cosine-weighted)
        let pr = dot(rho, vec3f(1.0)) / max(dot(rho + tau, vec3f(1.0)), 1e-6);
        var nd: vec3f;
        if rnd() < pr {
            nd = cos_hemi(n);
            thr *= rho / pr;
            o = po;
        } else {
            nd = cos_hemi(-n);
            thr *= tau / (1.0 - pr);
            o = p - n * 2e-4;
        }
        d = nd;
        if depth >= 2u {
            let q = max(max(thr.x, thr.y), thr.z);
            if q < 1e-4 || rnd() > min(q * 4.0, 0.95) { break; }
            thr /= min(q * 4.0, 0.95);
        }
    }
    let i0 = pix * 2u;
    accum[i0] += vec4f(rad, 1.0);
    accum[i0 + 1u] += vec4f(cov, jvis, gnd, 0.0);
}

// ------------------------------------------------------------------ engine

// march density of every volume-level tree along a segment; returns transmittance.
// mip follows the cone radius r(t) = r0 + t * k (sun: penumbra; sky: wide cones).
fn cone_T(o: vec3f, d: vec3f, r0: f32, k: f32, tstart: f32) -> f32 {
    let sl = slab_t(o, d, 1e29);
    if sl.x >= sl.y { return 1.0; }
    var tau = 0.0;
    var w = walk_init(o, d, max(sl.x, tstart));
    for (var it = 0; it < 256; it++) {
        let ta = max(w.t, max(sl.x, tstart));
        let tb = min(walk_exit(w), sl.y);
        if tb > ta {
            // candidate trees overlapping this cell segment
            var cand: array<u32, 9>;
            var nc = 0u;
            for (var dj = -1; dj <= 1; dj++) {
                for (var di = -1; di <= 1; di++) {
                    let t = inst(w.i + di, w.j + dj);
                    if !t.exists { continue; }
                    let bt = tree_box_t(t, o, d);
                    if bt.x > tb || bt.y < ta || bt.x > bt.y { continue; }
                    cand[nc] = bitcast<u32>((w.i + di + 32768) | ((w.j + dj + 32768) << 16));
                    nc++;
                }
            }
            if nc > 0u {
                var tt = ta;
                for (var s = 0; s < 512; s++) {
                    let r = r0 + tt * k;
                    let mip = clamp(log2(max(2.0 * r, 1e-6) / S0), 0.0, NMIP - 1.0);
                    let stp = max(0.6 * S0 * exp2(mip), 0.02);
                    let tm = min(tt + stp * 0.5, tb);
                    let p = o + d * tm;
                    var sg = 0.0;
                    for (var c = 0u; c < nc; c++) {
                        let t = inst(i32(cand[c] & 0xffffu) - 32768, i32(cand[c] >> 16u) - 32768);
                        sg += tree_sigma(t, to_local_p(t, p), mip, d.z).x;
                    }
                    let ds = min(stp, tb - tt);
                    tau += sg * ds;
                    tt += ds;
                    if tt >= tb || tau > 12.0 { break; }
                }
            }
        }
        if tau > 12.0 || walk_exit(w) >= sl.y { break; }
        walk_step(&w);
    }
    return exp(-tau);
}

fn sun_vis(p: vec3f, r0: f32) -> f32 {
    if (u.misc.z & FLAG_NOSHADOW) != 0u { return 1.0; }
    // cone of the sun's angular radius; start one voxel out to skip the receiver's own voxel
    let k = u.sun_e.w;
    return cone_T(p, u.sun.xyz, r0, k, max(r0, S0));
}

fn sky_vis(p: vec3f, r0: f32) -> f32 {
    if (u.misc.z & FLAG_NOSKY) != 0u { return 1.0; }
    // 4 cones at 55 degrees elevation, half-angle 35 degrees: cosine-weighted hemisphere estimate
    var v = 0.0;
    let ce = cos(0.96);
    let se = sin(0.96);
    for (var a = 0; a < 4; a++) {
        let az = 0.785398 + f32(a) * 1.570796;
        let d = vec3f(ce * cos(az), ce * sin(az), se);
        v += cone_T(p, d, r0, 0.7, max(r0, S0));
    }
    return v * 0.25;
}

// visible-facet shading measured on G0 first hits (sfit.rs): (needle same side, needle opposite
// side, bark) mean |n.l| vis(d0) / pi, linear in mu_l, mu_v, dphi and log2(d0 / S0)
fn vshade(l: vec3f, v: vec3f, d0: f32) -> vec3f {
    let lh = normalize(vec2f(l.x, l.y) + vec2f(1e-9, 0.0));
    let vh = normalize(vec2f(v.x, v.y) + vec2f(1e-9, 0.0));
    let xp = acos(clamp(dot(lh, vh), -1.0, 1.0)) / PI * 4.0;
    let xl = clamp(clamp(l.z, 0.0, 1.0) * 8.0 - 0.5, 0.0, 7.0);
    let xv = clamp(abs(v.z) * 8.0 - 0.5, 0.0, 7.0);
    let xm = clamp(log2(d0 / S0), 0.0, 5.0);
    var acc = vec3f(0.0);
    for (var c = 0u; c < 16u; c++) {
        let bl = c & 1u; let bv = (c >> 1u) & 1u; let bp = (c >> 2u) & 1u; let bm = c >> 3u;
        let il = min(u32(floor(xl)) + bl, 7u);
        let iv = min(u32(floor(xv)) + bv, 7u);
        let ip = min(u32(floor(xp)) + bp, 4u);
        let im = min(u32(floor(xm)) + bm, 5u);
        let w = select(1.0 - fract(xl), fract(xl), bl == 1u) * select(1.0 - fract(xv), fract(xv), bv == 1u)
              * select(1.0 - fract(xp), fract(xp), bp == 1u) * select(1.0 - fract(xm), fract(xm), bm == 1u);
        acc += w * stab[il + 8u * (iv + 8u * (ip + 5u * im))].xyz;
    }
    return acc;
}

// sky factors of the visible facets per mu_v: (needle up-facing, needle down-facing, bark)
fn vsky(v: vec3f) -> vec3f {
    let xv = clamp(abs(v.z) * 8.0 - 0.5, 0.0, 7.0);
    let i0 = u32(floor(xv));
    let i1 = min(i0 + 1u, 7u);
    return mix(stab[1920u + i0].xyz, stab[1920u + i1].xyz, fract(xv));
}

fn phase_n(l: vec3f, v: vec3f) -> vec4f {
    // azimuth-averaged table: (needle R, needle T, wood R, G_needle) per projected area
    let lh = normalize(vec2f(l.x, l.y) + vec2f(1e-9, 0.0));
    let vh = normalize(vec2f(v.x, v.y) + vec2f(1e-9, 0.0));
    let dphi = acos(clamp(dot(lh, vh), -1.0, 1.0));
    let tc = vec3f(clamp(l.z, 0.0, 1.0), v.z * 0.5 + 0.5, dphi / PI);
    return textureSampleLevel(phase, samp, tc, 0.0);
}

// far-field stand material: radiance per unit sun irradiance from a BRF table baked by
// rendering the volume level over a tile (structure + optics only; sun is an input)
// V calibration (bake): G0 / V crown radiance per mip, rgb for the sun term (texture blocks 1..6
// of 9 dphi layers after the F table) and per mu_v for the sky term (fmeta[8 (1 + m) + i]);
// 1 when no bake is loaded. Linear between mips.
const NCALZ: f32 = 63.0; // 9 dphi layers x (F + 6 mips)
fn vcal_sun1(v: vec3f, m: f32) -> vec3f {
    let lh = normalize(vec2f(u.sun.x, u.sun.y) + vec2f(1e-9, 0.0));
    let vh = normalize(vec2f(v.x, v.y) + vec2f(1e-9, 0.0));
    let dphi = acos(clamp(dot(lh, vh), -1.0, 1.0));
    let tc = vec3f(clamp(u.sun.z, 0.0, 1.0), clamp(abs(v.z), 0.0, 1.0), (9.0 * (1.0 + m) + dphi / PI * 8.0 + 0.5) / NCALZ);
    return textureSampleLevel(ftab, samp, tc, 0.0).rgb;
}
fn vcal_sun(v: vec3f, mip: f32) -> vec3f {
    let m0 = floor(mip);
    return mix(vcal_sun1(v, m0), vcal_sun1(v, min(m0 + 1.0, NMIP - 1.0)), mip - m0);
}
fn vcal_sky1(v: vec3f, m: u32) -> vec3f {
    let fi = clamp(abs(v.z) * 8.0 - 0.5, 0.0, 7.0);
    let i0 = u32(floor(fi));
    let i1 = min(i0 + 1u, 7u);
    return mix(fmeta[8u * (1u + m) + i0].xyz, fmeta[8u * (1u + m) + i1].xyz, fi - f32(i0));
}
fn vcal_sky(v: vec3f, mip: f32) -> vec3f {
    let m0 = u32(floor(mip));
    return mix(vcal_sky1(v, m0), vcal_sky1(v, min(m0 + 1u, u32(NMIP) - 1u)), mip - floor(mip));
}

fn far_field(v: vec3f, sky: vec3f) -> vec4f {
    let lh = normalize(vec2f(u.sun.x, u.sun.y) + vec2f(1e-9, 0.0));
    let vh = normalize(vec2f(v.x, v.y) + vec2f(1e-9, 0.0));
    let dphi = acos(clamp(dot(lh, vh), -1.0, 1.0));
    let tc = vec3f(clamp(u.sun.z, 0.0, 1.0), clamp(v.z, 0.0, 1.0), (dphi / PI * 8.0 + 0.5) / NCALZ);
    let b = textureSampleLevel(ftab, samp, tc, 0.0);   // rgb = sun BRF/pi (radiance per irradiance), a = coverage
    // sky term: radiance per unit uniform sky radiance, per mu_v bin (8 bins), from fmeta
    let fi = clamp(v.z * 8.0 - 0.5, 0.0, 7.0);
    let i0 = u32(floor(fi));
    let i1 = min(i0 + 1u, 7u);
    let ws = mix(fmeta[i0].xyz, fmeta[i1].xyz, fi - f32(i0));
    return vec4f(b.rgb * u.sun_e.rgb * u.sun.z + ws * sky, b.a);
}

@compute @workgroup_size(8, 8)
fn eng_main(@builtin(global_invocation_id) gid: vec3u) {
    let W = u.misc.x;
    let H = u.misc.y;
    if gid.x >= W || gid.y >= H { return; }
    let pix = gid.y * W + gid.x;
    // sub-pixel jitter per frame (TAA-style accumulation is emulated by averaging frames)
    let jr = pcg(pix * 1973u + u.misc.w * 9277u);
    let jit = select(vec2f(0.5), vec2f(u01(jr), u01(pcg(jr))), u.misc.w > 0u);
    let cr = camera_ray(vec2f(f32(gid.x), f32(gid.y)) + jit);
    let o = cr[0];
    let d = cr[1];
    let v = -d;
    let pang = u.cam_pos.w;
    let tg = ground_t(o, d);

    // far field: beyond F start the ray ends on the stand material (blended over a range)
    var tmax = min(tg, 1e29);
    let fstart = u.lodp.y;
    let fw = u.lodp.z;
    var fblend = 0.0;
    if (u.misc.z & FLAG_NO_F) == 0u && tg < 1e29 {
        fblend = clamp((tg - fstart) / fw, 0.0, 1.0);
    }

    // geometry hit (trees at levels < 3)
    var g: Hit;
    g.kind = 99u;
    g.t = tmax;
    var gp = vec3f(0.0);
    if fblend < 1.0 && (u.misc.z & FLAG_NOGEOM) == 0u {
        g = trace_geom(o, d, tmax, false, true);
        gp = o + d * g.t;
    }
    let tend = select(tmax, g.t, g.kind != 99u);

    // volume march (trees at levels > 2, partially for 2..3) up to the geometry hit
    let lp = phase_n(u.sun.xyz, v);
    var T = 1.0;
    var wn = array<f32, NBIN>(0.0, 0.0, 0.0, 0.0);
    var ww = array<f32, NBIN>(0.0, 0.0, 0.0, 0.0);
    var tsum = array<f32, NBIN>(0.0, 0.0, 0.0, 0.0);
    var wsum = array<f32, NBIN>(0.0, 0.0, 0.0, 0.0);
    let latlas = (u.misc.z & FLAG_LATLAS) != 0u;
    var la = vec4f(0.0); // light atlas: (needle x sun, wood x sun, needle x sky, wood x sky) weights
    let sl = slab_t(o, d, tend);
    if sl.x < sl.y && fblend < 1.0 && (u.misc.z & FLAG_NOVOL) == 0u {
        var w = walk_init(o, d, sl.x);
        for (var it = 0; it < 4096; it++) {
            let ta = max(w.t, sl.x);
            let tb = min(walk_exit(w), sl.y);
            if tb > ta {
                var cand: array<u32, 9>;
                var cfac: array<f32, 9>;
                var nc = 0u;
                for (var dj = -1; dj <= 1; dj++) {
                    for (var di = -1; di <= 1; di++) {
                        let t = inst(w.i + di, w.j + dj);
                        if !t.exists { continue; }
                        let bt = tree_box_t(t, o, d);
                        if bt.x > tb || bt.y < ta || bt.x > bt.y { continue; }
                        let lv = tree_level(t);
                        if lv <= 2.0 { continue; }
                        cand[nc] = bitcast<u32>((w.i + di + 32768) | ((w.j + dj + 32768) << 16));
                        cfac[nc] = clamp(lv - 2.0, 0.0, 1.0);   // residual fraction held by the volume
                        nc++;
                    }
                }
                if nc > 0u {
                    var tt = ta;
                    for (var s = 0; s < 1024; s++) {
                        let fp = max(tt * pang, 1e-4);
                        let mip = clamp(log2(fp / S0) + u.lodp.w, 0.0, NMIP - 1.0);
                        let stp = max(u.misc2.y * S0 * exp2(mip), 0.01);
                        let ds = min(stp, tb - tt);
                        let p = o + d * (tt + 0.5 * ds);
                        var sg = 0.0;
                        var swf = 0.0;
                        var sal = 0.0;
                        var sls = 0.0;
                        var slk = 0.0;
                        for (var c = 0u; c < nc; c++) {
                            let t = inst(i32(cand[c] & 0xffffu) - 32768, i32(cand[c] >> 16u) - 32768);
                            let lpp = to_local_p(t, p);
                            let r = tree_sigma(t, lpp, mip, d.z);
                            sg += r.x * cfac[c];
                            swf += r.x * cfac[c] * r.y;
                            sal += r.x * cfac[c] * (1.0 - r.y) * r.z;
                            if latlas && r.x > 0.0 {
                                let lt = tree_light(t, lpp, mip);
                                sls += r.x * cfac[c] * lt.x;
                                slk += r.x * cfac[c] * lt.y;
                            }
                        }
                        if sg > 0.0 {
                            let a = 1.0 - exp(-sg * ds);
                            let wgt = T * a;
                            let bin = min(i32((1.0 - T) * f32(NBIN)), NBIN - 1); // opacity quantiles
                            let wf = swf / sg;
                            wn[bin] += wgt * sal / sg;   // needle share x mean needle albedo factor
                            ww[bin] += wgt * wf;
                            tsum[bin] += wgt * (tt + 0.5 * ds);
                            wsum[bin] += wgt;
                            if latlas {
                                let ls = sls / sg;
                                let lk = slk / sg;
                                la += vec4f(wgt * sal / sg * ls, wgt * wf * ls, wgt * sal / sg * lk, wgt * wf * lk);
                            }
                            T *= 1.0 - a;
                        }
                        tt += ds;
                        if tt >= tb || T < 0.004 { break; }
                    }
                }
            }
            if T < 0.004 || walk_exit(w) >= sl.y { break; }
            walk_step(&w);
        }
    }
    var col = vec3f(0.0);
    let skyL = u.sky.xyz;
    let sunE = u.sun_e.rgb;
    if latlas {
        let ws = wsum[0] + wsum[1] + wsum[2] + wsum[3];
        if ws > 0.0 {
            let tb = (tsum[0] + tsum[1] + tsum[2] + tsum[3]) / ws;
            let r0 = max(tb * pang * 0.5, S0 * 0.5);
            let q = vshade(u.sun.xyz, v, max(r0, S0));
            let a = vsky(v);
            var sunr = (RHO_N * q.x + TAU_N * q.y) * la.x + RHO_W * q.z * la.y;
            var amb = (RHO_N * a.x + TAU_N * a.y) * la.z + RHO_W * a.z * la.w;
            if (u.misc.z & FLAG_NOCAL) == 0u {
                let cm = clamp(log2(2.0 * r0 / S0) + u.lodp.w, 0.0, NMIP - 1.0);
                sunr *= vcal_sun(v, cm);
                amb *= vcal_sky(v, cm);
            }
            col += sunE * sunr + skyL * amb;
        }
    }
    for (var b = 0; b < NBIN; b++) {
        if latlas || wsum[b] <= 0.0 { continue; }
        let tb = tsum[b] / wsum[b];
        let p = o + d * tb;
        let r0 = max(tb * pang * 0.5, S0 * 0.5);
        let vs = sun_vis(p, r0);
        let vk = sky_vis(p, r0);
        var sunr = (RHO_N * lp.x + TAU_N * lp.y) * wn[b] + RHO_W * lp.z * ww[b];
        var amb = 0.5 * (RHO_N + TAU_N) * wn[b] + 0.5 * RHO_W * ww[b];
        if (u.misc.z & FLAG_NOCONTACT) == 0u {
            // measured visible-facet shading incl. sub-cone self-shadowing (replaces the facet
            // phase table, which assumes visible facets are a projected-area sample of all facets)
            let q = vshade(u.sun.xyz, v, max(r0, S0));
            let a = vsky(v);
            sunr = (RHO_N * q.x + TAU_N * q.y) * wn[b] + RHO_W * q.z * ww[b];
            amb = (RHO_N * a.x + TAU_N * a.y) * wn[b] + RHO_W * a.z * ww[b];
        }
        if (u.misc.z & FLAG_NOCAL) == 0u {
            let cm = clamp(log2(2.0 * r0 / S0) + u.lodp.w, 0.0, NMIP - 1.0); // footprint mip at the hit
            sunr *= vcal_sun(v, cm);
            amb *= vcal_sky(v, cm);
        }
        col += sunE * vs * sunr + skyL * vk * amb;
    }
    var cov = 1.0 - T;
    var jv = 0.0;
    // background: geometry hit, ground, or sky
    if g.kind != 99u {
        let p = gp;
        var n = g.n;
        if dot(n, d) > 0.0 { n = -n; }
        let r0 = max(g.t * pang * 0.5, S0 * 0.5);
        let nl = dot(n, u.sun.xyz);
        // contact shadow: geometry (at each tree's own level) up to where the cone starts, so
        // the sub-voxel scale is counted once, by geometry (ADR 0010 rule 3). FLAG_NOCONTACT: off.
        var vs = 0.0;
        var lit = true;
        if (u.misc.z & (FLAG_NOCONTACT | FLAG_NOCTRACE)) == 0u {
            let po = p + n * select(-1.0, 1.0, nl > 0.0) * 1e-4 + u.sun.xyz * 1e-4;
            lit = trace_geom(po, u.sun.xyz, max(r0, S0), true, true).kind == 99u;
        }
        var vk = 0.0;
        if latlas {
            let t = inst(g.ci, g.cj);
            let cm = clamp(log2(2.0 * r0 / S0), 0.0, NMIP - 1.0);
            let lt = tree_light(t, to_local_p(t, p), cm);
            if lit { vs = lt.x; }
            vk = lt.y;
        } else {
            if lit { vs = sun_vis(p, r0); }
            vk = sky_vis(p, r0);
        }
        var c = vec3f(0.0);
        if g.kind == 0u {
            let rho = RHO_N * g.alb;
            let tau = TAU_N * g.alb;
            c = select(tau, rho, nl > 0.0) / PI * abs(nl) * sunE * vs;
            c += (rho * (1.0 + n.z) * 0.5 + tau * (1.0 - n.z) * 0.5) * skyL * vk;
        } else {
            c = RHO_W / PI * max(nl, 0.0) * sunE * vs + RHO_W * (1.0 + n.z) * 0.5 * skyL * vk;
        }
        col += T * c;
        cov = 1.0;
    } else if tg < 1e29 {
        let p = o + d * tg;
        let r0 = max(tg * pang * 0.5, S0 * 0.5);
        var cg = vec3f(0.0);
        var fcov = 0.0;
        if fblend < 1.0 {
            let vs = sun_vis(p, r0);
            let vk = sky_vis(p, r0);
            cg = RHO_G / PI * max(u.sun.z, 0.0) * sunE * vs + RHO_G * skyL * vk;
            jv = T * vs;
        }
        if fblend > 0.0 {
            let ff = far_field(v, skyL);
            // linear blend of radiance and coverage over the F range (see README: violates
            // ADR 0010 rule 5; a hash-based tree-to-material handoff is the open item)
            col = mix(col + T * cg, ff.rgb, fblend);
            cov = mix(cov, ff.a, fblend);
            jv = mix(jv, 0.0, fblend);
        } else {
            col += T * cg;
        }
    } else {
        col += T * vec3f(0.0); // sky not part of the comparison (written as 0, mask by coverage)
    }
    let i0 = pix * 2u;
    if u.misc.w == 0u {
        accum[i0] = vec4f(col, 1.0);
        accum[i0 + 1u] = vec4f(cov, jv, select(0.0, 1.0, tg < 1e29 && g.kind == 99u), 0.0);
    } else {
        accum[i0] += vec4f(col, 1.0);
        accum[i0 + 1u] += vec4f(cov, jv, select(0.0, 1.0, tg < 1e29 && g.kind == 99u), 0.0);
    }
}


// ------------------------------------------------------------------ S12b light atlas bake
// One thread per voxel of mip m = atlas.w (z offset lodp.x, so a mip is baked in short dispatches):
// the voxel centre is placed in LK stand positions (the variant forced into cells far from the
// camera), and the per-pixel sun cone and 4 sky cones are evaluated there with the cone radius of
// that mip's footprint, then averaged. Output packed f16 (sun T, sky V), row pitch a multiple of 64.
@compute @workgroup_size(4, 4, 4)
fn light_main(@builtin(global_invocation_id) gid0: vec3u) {
    let m = u32(u.atlas.w);
    let W = u32(u.atlas.x) >> m;
    let H = u32(u.atlas.y) >> m;
    let D = u32(u.atlas.z) >> m;
    let gid = gid0 + vec3u(0u, 0u, u32(u.lodp.x));
    if gid.x >= W || gid.y >= H || gid.z >= D { return; }
    let pitch = (W + 63u) / 64u * 64u;
    let idx = gid.x + pitch * (gid.y + H * gid.z);
    let nv = u32(u.misc2.z);
    let slot0 = u32(u.atlas.x) / nv;
    let vs = f32(1u << m);
    let x0 = (vec3f(gid) + 0.5) * vs; // mip-0 texel coordinates of the voxel centre
    let v = min(u32(x0.x) / slot0, nv - 1u);
    let vi = vinfo[v];
    let lp = vi.vol_org.xyz + (x0 - vec3f(vi.vol_tex.xyz)) * S0;
    var sky = 1.0;
    var tb = array<f32, 8>(1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0);
    let pad = S0 * vs;
    if all(lp > vi.bmin.xyz - pad) && all(lp < vi.bmax.xyz + pad) {
        let r0 = 0.5 * S0 * vs;
        // sky (sun independent): LK placements with their hashed rotations
        var acc = 0.0;
        for (var k = 0; k < LK; k++) {
            ovr = vec4<i32>(400 + 7 * k, 300 + 5 * k, i32(v), 1);
            let t = inst(ovr.x, ovr.y);
            let q = lp * t.scale;
            let p = vec3f(t.pos + vec2f(t.cs * q.x - t.sn * q.y, t.sn * q.x + t.cs * q.y), q.z);
            acc += sky_vis(p, r0);
        }
        sky = acc / f32(LK);
        // sun per local azimuth bin: the tree is rotated so the sun sits at that local azimuth
        let phs = atan2(u.sun.y, u.sun.x);
        for (var b = 0; b < 8; b++) {
            let rot = phs - f32(b) * 0.78539816;
            ovr_rot = vec2f(cos(rot), sin(rot));
            var at = 0.0;
            for (var k = 0; k < LKS; k++) {
                ovr = vec4<i32>(400 + 7 * k, 300 + 5 * k, i32(v), 2);
                let t = inst(ovr.x, ovr.y);
                let q = lp * t.scale;
                let p = vec3f(t.pos + vec2f(t.cs * q.x - t.sn * q.y, t.sn * q.x + t.cs * q.y), q.z);
                at += sun_vis(p, r0);
            }
            tb[b] = at / f32(LKS);
        }
    }
    let n = pitch * H * D;
    var mean = 0.0;
    for (var b = 0; b < 8; b++) { mean += tb[b] * 0.125; }
    lout[idx] = pack2x16float(vec2f(sky, mean));
    lout[n + 2u * idx] = pack2x16float(vec2f(tb[0], tb[1]));
    lout[n + 2u * idx + 1u] = pack2x16float(vec2f(tb[2], tb[3]));
    lout[3u * n + 2u * idx] = pack2x16float(vec2f(tb[4], tb[5]));
    lout[3u * n + 2u * idx + 1u] = pack2x16float(vec2f(tb[6], tb[7]));
}

// ------------------------------------------------------------------ S12b engine: light atlas, fades
// Lighting from the light atlas everywhere except the ground (no cones in the volume or on geometry);
// fading needles are partly transparent, so up to NLAY geometry layers are composited in depth
// order with the volume march (the last layer found is taken as opaque).
const NLAY: u32 = 3u;
const GCONE_D: f32 = 10.0;

// geometry hit shading: contact transmittance through the trees' own LOD geometry up to the
// light-atlas cone start, then the atlas (stand-context sun T and sky V of the hit's own tree)
fn shade_geom(h: Hit, p: vec3f, d: vec3f, th: f32, pang: f32) -> vec3f {
    var n = h.n;
    if dot(n, d) > 0.0 { n = -n; }
    let r0 = max(th * pang * 0.5, S0 * 0.5);
    let nl = dot(n, u.sun.xyz);
    var ts = 1.0;
    if (u.misc.z & (FLAG_NOCONTACT | FLAG_NOCTRACE)) == 0u {
        let fades = u.atlas.w > 0.0 || (u.misc.z & FLAG_AWIDEN) != 0u;
        var po = p + n * select(-1.0, 1.0, nl > 0.0) * 1e-4 + u.sun.xyz * 1e-4;
        var rem = max(r0, S0);
        for (var k = 0; k < 3; k++) {
            let sh = trace_geom(po, u.sun.xyz, rem, !fades, true);
            if sh.kind == 99u { break; }
            ts *= 1.0 - select(1.0, sh.a, fades);
            if ts < 0.01 { ts = 0.0; break; }
            po = po + u.sun.xyz * (sh.t + 1e-4);
            rem -= sh.t + 1e-4;
            if rem <= 0.0 { break; }
        }
    }
    let t = inst(h.ci, h.cj);
    let cm = clamp(log2(2.0 * r0 / S0), 0.0, NMIP - 1.0);
    var lt = tree_light(t, to_local_p(t, p), cm);
    // --gcone: per-pixel cones for geometry hits nearer than GCONE_D. The atlas holds the mean stand
    // context of a variant; near, a few trees fill the screen and their own context (neighbour
    // distances) differs from the mean by up to 2x (b08)
    if (u.misc.z & 32768u) != 0u && th < GCONE_D { lt = vec2f(sun_vis(p, r0), sky_vis(p, r0)); }
    if (u.misc.z & 65536u) != 0u { return vec3f(lt.x, lt.y, ts); } // debug: visibility terms
    let vs = ts * lt.x;
    let vk = lt.y;
    let sunE = u.sun_e.rgb;
    let skyL = u.sky.xyz;
    if h.kind == 0u {
        let rho = RHO_N * h.alb;
        let tau = TAU_N * h.alb;
        return select(tau, rho, nl > 0.0) / PI * abs(nl) * sunE * vs + (rho * (1.0 + n.z) * 0.5 + tau * (1.0 - n.z) * 0.5) * skyL * vk;
    }
    return RHO_W / PI * max(nl, 0.0) * sunE * vs + RHO_W * (1.0 + n.z) * 0.5 * skyL * vk;
}

@compute @workgroup_size(8, 8)
fn eng2_main(@builtin(global_invocation_id) gid: vec3u) {
    let W = u.misc.x;
    let H = u.misc.y;
    if gid.x >= W || gid.y >= H { return; }
    let pix = gid.y * W + gid.x;
    let jr = pcg(pix * 1973u + u.misc.w * 9277u);
    let jit = select(vec2f(0.5), vec2f(u01(jr), u01(pcg(jr))), u.misc.w > 0u);
    let cr = camera_ray(vec2f(f32(gid.x), f32(gid.y)) + jit);
    let o = cr[0];
    let d = cr[1];
    let v = -d;
    let pang = u.cam_pos.w;
    let tg = ground_t(o, d);
    let tmax = min(tg, 1e29);
    var fblend = 0.0;
    if (u.misc.z & FLAG_NO_F) == 0u && tg < 1e29 {
        fblend = clamp((tg - u.lodp.y) / u.lodp.z, 0.0, 1.0);
    }

    // geometry layers
    var lt: array<f32, 3>;
    var lal: array<f32, 3>;
    var lc: array<vec3f, 3>;
    var nl = 0u;
    var opaque = false;
    if fblend < 1.0 && (u.misc.z & FLAG_NOGEOM) == 0u {
        var tcur = 0.0;
        for (var k = 0u; k < NLAY; k++) {
            let h = trace_geom(o + d * tcur, d, tmax - tcur, false, true);
            if h.kind == 99u { break; }
            let th = tcur + h.t;
            lt[k] = th;
            lal[k] = h.a;
            lc[k] = shade_geom(h, o + d * th, d, th, pang);
            nl++;
            if h.a >= 0.999 || k == NLAY - 1u {
                lal[k] = 1.0;
                opaque = true;
                break;
            }
            tcur = th + 1e-4;
        }
    }
    let tend = select(tmax, lt[max(nl, 1u) - 1u], opaque);

    var col = vec3f(0.0);
    var T = 1.0;
    var li = 0u;
    var la = vec4f(0.0);
    var tsum = 0.0;
    var wsum = 0.0;
    let sl = slab_t(o, d, tend);
    if sl.x < sl.y && fblend < 1.0 && (u.misc.z & FLAG_NOVOL) == 0u {
        var w = walk_init(o, d, sl.x);
        for (var it = 0; it < 4096; it++) {
            let ta = max(w.t, sl.x);
            let tb = min(walk_exit(w), sl.y);
            if tb > ta {
                var cand: array<u32, 9>;
                var cfac: array<f32, 9>;
                var cbox: array<vec2f, 9>;
                var nc = 0u;
                for (var dj = -1; dj <= 1; dj++) {
                    for (var di = -1; di <= 1; di++) {
                        let t = inst(w.i + di, w.j + dj);
                        if !t.exists { continue; }
                        let bt = tree_box_t(t, o, d);
                        if bt.x > tb || bt.y < ta || bt.x > bt.y { continue; }
                        let lv = tree_level(t);
                        if lv <= 2.0 { continue; }
                        cand[nc] = bitcast<u32>((w.i + di + 32768) | ((w.j + dj + 32768) << 16));
                        cfac[nc] = vol_frac(lv);
                        cbox[nc] = bt;
                        nc++;
                    }
                }
                if nc > 0u {
                    var tt = ta;
                    for (var s = 0; s < 1024; s++) {
                        let fp = max(tt * pang, 1e-4);
                        let mip = clamp(log2(fp / S0) + u.lodp.w, 0.0, NMIP - 1.0);
                        let stp = max(u.misc2.y * S0 * exp2(mip), 0.01);
                        let ds = min(stp, tb - tt);
                        let tm = tt + 0.5 * ds;
                        // geometry layers in front of this sample
                        while li < nl && lt[li] <= tm {
                            col += T * lal[li] * lc[li];
                            T *= 1.0 - lal[li];
                            li++;
                        }
                        let p = o + d * tm;
                        var sg = 0.0;
                        var swf = 0.0;
                        var sal = 0.0;
                        var sls = 0.0;
                        var slk = 0.0;
                        for (var c = 0u; c < nc; c++) {
                            let t = inst(i32(cand[c] & 0xffffu) - 32768, i32(cand[c] >> 16u) - 32768);
                            let lpp = to_local_p(t, p);
                            let r = tree_sigma(t, lpp, mip, d.z);
                            if r.x > 0.0 {
                                let x = r.x * cfac[c];
                                let l2 = tree_light(t, lpp, mip);
                                sg += x;
                                swf += x * r.y;
                                sal += x * (1.0 - r.y) * r.z;
                                sls += x * l2.x;
                                slk += x * l2.y;
                            }
                        }
                        var adv = ds;
                        if sg <= 0.0 && (u.misc.z & FLAG_SKIP) != 0u {
                            // every candidate empty here: jump to the nearest coarse-voxel exit or box entry
                            var sk = 1e30;
                            for (var c = 0u; c < nc; c++) {
                                let t = inst(i32(cand[c] & 0xffffu) - 32768, i32(cand[c] >> 16u) - 32768);
                                if tm < cbox[c].x {
                                    sk = min(sk, cbox[c].x - tm);
                                } else if tm <= cbox[c].y {
                                    sk = min(sk, tree_skip(t, to_local_p(t, p), to_local_d(t, d)));
                                }
                            }
                            adv = max(ds, min(sk + 0.5 * ds, tb - tt));
                        }
                        if sg > 0.0 {
                            let a = 1.0 - exp(-sg * ds);
                            let wgt = T * a;
                            let wf = swf / sg;
                            let ns = sal / sg;
                            let ls = sls / sg;
                            let lk = slk / sg;
                            la += wgt * vec4f(ns * ls, wf * ls, ns * lk, wf * lk);
                            tsum += wgt * tm;
                            wsum += wgt;
                            T *= 1.0 - a;
                        }
                        tt += adv;
                        if tt >= tb || T < 0.004 { break; }
                    }
                }
            }
            if T < 0.004 || walk_exit(w) >= sl.y { break; }
            walk_step(&w);
        }
    }
    // remaining geometry layers
    while li < nl {
        col += T * lal[li] * lc[li];
        T *= 1.0 - lal[li];
        li++;
    }
    let skyL = u.sky.xyz;
    let sunE = u.sun_e.rgb;
    if wsum > 0.0 {
        let tb = tsum / wsum;
        let r0 = max(tb * pang * 0.5, S0 * 0.5);
        let q = vshade(u.sun.xyz, v, max(r0, S0));
        let a = vsky(v);
        var sunr = (RHO_N * q.x + TAU_N * q.y) * la.x + RHO_W * q.z * la.y;
        var amb = (RHO_N * a.x + TAU_N * a.y) * la.z + RHO_W * a.z * la.w;
        if (u.misc.z & FLAG_NOCAL) == 0u {
            let cm = clamp(log2(2.0 * r0 / S0) + u.lodp.w, 0.0, NMIP - 1.0);
            sunr *= vcal_sun(v, cm);
            amb *= vcal_sky(v, cm);
        }
        col += sunE * sunr + skyL * amb;
    }
    var cov = 1.0 - T;
    var jv = 0.0;
    var gflag = 0.0;
    if opaque {
        cov = 1.0;
    } else if tg < 1e29 {
        gflag = select(0.0, 1.0, nl == 0u);
        let p = o + d * tg;
        let r0 = max(tg * pang * 0.5, S0 * 0.5);
        var cg = vec3f(0.0);
        if fblend < 1.0 {
            let vs = sun_vis(p, r0);
            var vk = fmeta[56].x;
            if (u.misc.z & FLAG_GSKY) == 0u { vk = sky_vis(p, r0); }
            cg = RHO_G / PI * max(u.sun.z, 0.0) * sunE * vs + RHO_G * skyL * vk;
            jv = T * vs;
        }
        if fblend > 0.0 {
            let ff = far_field(v, skyL);
            col = mix(col + T * cg, ff.rgb, fblend);
            cov = mix(cov, ff.a, fblend);
            jv = mix(jv, 0.0, fblend);
        } else {
            col += T * cg;
        }
    }
    let i0 = pix * 2u;
    if u.misc.w == 0u {
        accum[i0] = vec4f(col, 1.0);
        accum[i0 + 1u] = vec4f(cov, jv, gflag, 0.0);
    } else {
        accum[i0] += vec4f(col, 1.0);
        accum[i0 + 1u] += vec4f(cov, jv, gflag, 0.0);
    }
}

// S12b: stand-mean sky visibility of the ground, 4096 hashed ground points over 100 x 100 m far
// from the camera (sun independent), written as f32 bits to lout[0..4096]
@compute @workgroup_size(64)
fn gsky_main(@builtin(global_invocation_id) gid: vec3u) {
    if gid.x >= 4096u { return; }
    let h = pcg(gid.x * 7919u + 13u);
    let p = vec3f(1000.0 + 100.0 * u01(h), 750.0 + 100.0 * u01(pcg(h)), 0.0);
    lout[gid.x] = bitcast<u32>(sky_vis(p, S0 * 0.5));
}
