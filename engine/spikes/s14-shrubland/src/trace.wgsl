// S14 shrubland tracer: one compute kernel, path traced, all LOD levels.
// Levels per plant (chosen from camera distance and the plant's integer LOD rank):
//   0 L0 every leaf, 1 L0m morph (keep(d), leaves scaled 1/sqrt(keep)), 2 L1 (1/4 kept, x2),
//   3 L2 crown medium, 4 skipped (inside the L3 stand material on the ground).

struct U {
  cam_pos: vec4f,   // xyz, w = focal px (perspective) or ortho half-height (m)
  cam_fwd: vec4f,   // w = 1 for orthographic
  cam_right: vec4f,
  cam_up: vec4f,
  sun: vec4f,       // unit vector to the sun, w = normal irradiance E
  sky: vec4f,       // rgb sky radiance (uniform sky)
  res: vec4u,       // width, height, spp this dispatch, sample offset
  mode: vec4u,      // force level (0..3, 9 auto), max path vertices, community (0 mixed, 1 sage, 2 oak), aux on
  lod: vec4f,       // D01a, D01b, D12a, D12b
  lod2: vec4f,      // D23a, D23b, slab top z, material on (1/0)
  grid: vec4f,      // origin x, origin y, cell, instance count
  gridn: vec4u,     // nx, ny, frame seed, unused
  pls: vec4u,       // placement layer seed state (ecology.shrub)
  base: vec4u,      // base level-18 i, j, clone threshold (24-bit), face
  rho_s: vec4f,
  tau_s: vec4f,
  rho_o: vec4f,
  tau_o: vec4f,
  rho_w: vec4f,
  gnd_s: vec4f,
  gnd_o: vec4f,
  lodc: vec4f,      // camera position used for LOD selection (= cam_pos except pop tests)
};

struct Prim { a: vec3f, kind: u32, b: vec3f, h: f32, c: vec3f, alb: f32, };
struct Node { mn: vec3f, a: u32, mx: vec3f, n: u32, };
struct Var {
  r0: u32, r1: u32, r2: u32, species: u32,
  bmin: vec3f, height: f32,
  bmax: vec3f, ell_a: f32,
  ell_c: vec3f, ell_b: f32,
  sig: f32, rad: f32, p1: f32, p2: f32,
};
struct Inst { pos: vec3f, yaw: f32, scale: f32, vr: u32, rank: u32, tint: f32, };

@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var<storage, read> prims: array<Prim>;
@group(0) @binding(2) var<storage, read> nodes: array<Node>;
@group(0) @binding(3) var<storage, read> vars: array<Var>;
@group(0) @binding(4) var<storage, read> insts: array<Inst>;
@group(0) @binding(5) var<storage, read> gstart: array<u32>;
@group(0) @binding(6) var<storage, read> gitems: array<u32>;
@group(0) @binding(7) var<storage, read> tabs: array<f32>;
@group(0) @binding(8) var<storage, read> mat: array<f32>;
@group(0) @binding(9) var<storage, read_write> accum: array<vec4f>;
@group(0) @binding(10) var<storage, read_write> aux: array<vec4f>;

const PI: f32 = 3.14159265;
const NMU: u32 = 16u;
const NPHI: u32 = 16u;
const K_NONE: u32 = 0u;
const K_SAGE: u32 = 1u; // leaf kinds are prim.kind + 1
const K_OAK: u32 = 2u;
const K_WOOD: u32 = 3u;
const K_MED: u32 = 4u;
const K_GND: u32 = 5u;

// ---- hashing (procgen-core pcg4d, bit-identical) -------------------------------------------
fn pcg4d(v0: vec4u) -> vec4u {
  var v = v0 * 1664525u + 1013904223u;
  v.x += v.y * v.w; v.y += v.z * v.x; v.z += v.x * v.y; v.w += v.y * v.z;
  v = v ^ (v >> vec4u(16u));
  v.x += v.y * v.w; v.y += v.z * v.x; v.z += v.x * v.y; v.w += v.y * v.z;
  return v;
}
fn rand01(s: u32) -> f32 { return f32(s >> 8u) * (1.0 / 16777216.0); }

struct Rng { s: vec4u, };
fn rnd(r: ptr<function, Rng>) -> f32 {
  (*r).s.w += 1u;
  return rand01(pcg4d((*r).s).x);
}
fn rndu(r: ptr<function, Rng>) -> u32 {
  (*r).s.w += 1u;
  return pcg4d((*r).s).y;
}

// ---- community: Gambel oak clone test, same integer decisions as scene.rs -----------------
// seed4 of ObjectKey words [face<<8|18, i, j, layer 40, index 0] with stream 1.
fn clone_seed(i: u32, j: u32) -> vec4u {
  var s = u.pls;
  s = pcg4d(s ^ vec4u((u.base.w << 8u) | 18u, i, j, 40u));
  s = pcg4d(s ^ vec4u(0u, 1u, 0u, 0u));
  return pcg4d(s);
}
const UNIT: f32 = 0.0021;
const C18: f32 = 34.4064;
fn is_oak(p: vec2f) -> bool {
  if (u.mode.z == 1u) { return false; }
  if (u.mode.z == 2u) { return true; }
  let ci = i32(floor(p.x / C18));
  let cj = i32(floor(p.y / C18));
  for (var dj = -1; dj <= 1; dj++) {
    for (var di = -1; di <= 1; di++) {
      let li = ci + di;
      let lj = cj + dj;
      let s = clone_seed(u32(i32(u.base.x) + li), u32(i32(u.base.y) + lj));
      if ((s.z >> 8u) >= u.base.z) { continue; }
      let cx = (f32(li) * 16384.0 + f32(s.x & 16383u)) * UNIT;
      let cy = (f32(lj) * 16384.0 + f32(s.y & 16383u)) * UNIT;
      let a = pcg4d(s);
      let r = 3.6 + 5.4 * rand01(a.x);
      let d = length(p - vec2f(cx, cy));
      if (d < r) { return true; }
    }
  }
  return false;
}

// ---- leaf outlines (plants.rs mirrors) ------------------------------------------------------
fn sage_inside(uu: f32, v: f32) -> bool {
  if (uu < 0.0 || uu > 1.0) { return false; }
  let hw = 0.5 * (0.18 + 0.82 * min(uu / 0.82, 1.0));
  let tip = 0.82 + 0.18 * (0.5 + 0.5 * cos(6.0 * PI * v));
  return abs(v) <= hw && uu <= tip;
}
fn oak_inside(uu: f32, v: f32) -> bool {
  if (uu < 0.0 || uu > 1.0) { return false; }
  if (uu < 0.08) { return abs(v) <= 0.02; }
  let w = (uu - 0.08) / 0.92;
  let env = 0.5 * pow(sin(PI * w), 0.7) * (0.6 + 0.4 * w);
  let sinus = 0.5 - 0.5 * cos(2.0 * PI * 3.5 * w);
  return abs(v) <= env * max(1.0 - 0.55 * sinus, 0.08);
}

// returns t (or -1)
fn hit_prim(p: Prim, o: vec3f, d: vec3f, tmax: f32, s: f32) -> f32 {
  if (p.kind == 2u) {
    let ab = p.b - p.a;
    let ao = o - p.a;
    let ab2 = dot(ab, ab);
    let a = dot(d, d) - dot(d, ab) * dot(d, ab) / ab2;
    let bq = dot(d, ao) - dot(d, ab) * dot(ao, ab) / ab2;
    let c = dot(ao, ao) - dot(ao, ab) * dot(ao, ab) / ab2 - p.c.x * p.c.x;
    let disc = bq * bq - a * c;
    if (disc < 0.0 || a < 1e-12) { return -1.0; }
    let t = (-bq - sqrt(disc)) / a;
    if (t <= 1e-5 || t >= tmax) { return -1.0; }
    let y = dot(ao + d * t, ab) / ab2;
    if (y < 0.0 || y > 1.0) { return -1.0; }
    return t;
  }
  let cen = p.a + p.b * 0.5;
  let e1 = p.b * s;
  let e2 = p.c * s;
  let org = cen - e1 * 0.5;
  let n = cross(e1, e2);
  let dn = dot(d, n);
  if (abs(dn) < 1e-14) { return -1.0; }
  let t = dot(org - o, n) / dn;
  if (t <= 1e-5 || t >= tmax) { return -1.0; }
  let q = o + d * t - org;
  let uu = dot(q, e1) / dot(e1, e1);
  let v = dot(q, e2) / dot(e2, e2);
  var inside = false;
  if (p.kind == 0u) { inside = sage_inside(uu, v); } else { inside = oak_inside(uu, v); }
  if (inside) { return t; }
  return -1.0;
}

fn aabb(mn: vec3f, mx: vec3f, o: vec3f, inv: vec3f, tmax: f32) -> bool {
  let a = (mn - o) * inv;
  let b = (mx - o) * inv;
  let t0 = max(max(min(a.x, b.x), min(a.y, b.y)), max(min(a.z, b.z), 0.0));
  let t1 = min(min(max(a.x, b.x), max(a.y, b.y)), min(max(a.z, b.z), tmax));
  return t0 <= t1;
}

struct BHit { t: f32, prim: u32, };
// nearest hit; any = true returns at the first hit (shadow rays)
fn trace_bvh(root: u32, o: vec3f, d: vec3f, tmax0: f32, s: f32, keep: f32, any: bool) -> BHit {
  var res = BHit(tmax0, 0xffffffffu);
  let inv = 1.0 / d;
  var st: array<u32, 40>;
  var sp = 1;
  st[0] = root;
  while (sp > 0) {
    sp -= 1;
    let nd = nodes[st[sp]];
    if (!aabb(nd.mn, nd.mx, o, inv, res.t)) { continue; }
    if (nd.n > 0u) {
      for (var i = nd.a; i < nd.a + nd.n; i++) {
        let p = prims[i];
        if (p.kind != 2u && p.h >= keep) { continue; }
        let t = hit_prim(p, o, d, res.t, s);
        if (t > 0.0) {
          res.t = t; res.prim = i;
          if (any) { return res; }
        }
      }
    } else if (sp < 38) {
      st[sp] = nd.a; st[sp + 1] = nd.a + 1u; sp += 2;
    }
  }
  return res;
}

// ---- levels ---------------------------------------------------------------------------------
struct Lv { l: u32, s: f32, keep: f32, };
fn lblend(d: f32, a: f32, b: f32) -> f32 {
  return clamp((log(d) - log(a)) / (log(b) - log(a)), 0.0, 1.0);
}
fn level_of(it: Inst) -> Lv {
  let f = u.mode.x;
  if (f == 0u) { return Lv(0u, 1.0, 2.0); }
  if (f == 1u) { return Lv(2u, 1.0, 2.0); }
  if (f == 2u) { return Lv(3u, 1.0, 2.0); }
  if (f == 3u) { return Lv(4u, 1.0, 2.0); }
  let d = distance(it.pos, u.lodc.xyz);
  let r = rand01(it.rank);
  if (r < lblend(d, u.lod2.x, u.lod2.y)) { return Lv(4u, 1.0, 2.0); }
  if (r < lblend(d, u.lod.z, u.lod.w)) { return Lv(3u, 1.0, 2.0); }
  if (d < u.lod.x) { return Lv(0u, 1.0, 2.0); }
  if (d < u.lod.y) {
    let t = lblend(d, u.lod.x, u.lod.y);
    let keep = exp(t * log(0.25));
    return Lv(1u, inverseSqrt(keep), keep);
  }
  return Lv(2u, 1.0, 2.0);
}
// material weight of a ground point (fraction of plants handed to the stand material)
fn mat_weight(p: vec3f) -> f32 {
  if (u.lod2.w < 0.5) { return 0.0; }
  let f = u.mode.x;
  if (f == 3u) { return 1.0; }
  if (f != 9u) { return 0.0; }
  return lblend(distance(p, u.lodc.xyz), u.lod2.x, u.lod2.y);
}

fn rotz(v: vec3f, c: f32, s: f32) -> vec3f { return vec3f(c * v.x - s * v.y, s * v.x + c * v.y, v.z); }

fn gn(sp: u32, mu: f32) -> f32 {
  let x = clamp((mu + 1.0) * 0.5 * f32(NMU) - 0.5, 0.0, f32(NMU) - 1.001);
  let i = u32(x);
  let fr = x - f32(i);
  let o = sp * 2u * NMU;
  return mix(tabs[o + i], tabs[o + min(i + 1u, NMU - 1u)], fr);
}
// scattering per unit sr per unit leaf-area density: wi, wo propagation directions
fn sct(sp: u32, wi: vec3f, wo: vec3f, m: vec3f) -> vec3f {
  let i = min(u32((wi.z + 1.0) * 0.5 * f32(NMU)), NMU - 1u);
  let j = min(u32((wo.z + 1.0) * 0.5 * f32(NMU)), NMU - 1u);
  let hi = wi.xy; let ho = wo.xy;
  let li = length(hi); let lo = length(ho);
  var cphi = 1.0;
  if (li > 1e-6 && lo > 1e-6) { cphi = clamp(dot(hi, ho) / (li * lo), -1.0, 1.0); }
  let k = min(u32(acos(cphi) / PI * f32(NPHI)), NPHI - 1u);
  let base = 4u * NMU + sp * 3u * NMU * NMU * NPHI;
  let ix = (i * NMU + j) * NPHI + k;
  let s0 = tabs[base + ix];
  let s1 = tabs[base + NMU * NMU * NPHI + ix];
  let s2 = tabs[base + 2u * NMU * NMU * NPHI + ix];
  var rho = u.rho_s.xyz; var tau = u.tau_s.xyz;
  if (sp == 1u) { rho = u.rho_o.xyz; tau = u.tau_o.xyz; }
  return rho * (s0 * m.x) + tau * (s1 * m.y) + u.rho_w.xyz * (s2 * m.z);
}

// ---- S14b: gap correlation (hotspot) and clump correction tables -------------------------
const NDEL: u32 = 20u;
const OFF_C: u32 = 4u * NMU + 2u * 3u * NMU * NMU * NPHI;
const OFF_M: u32 = OFF_C + 2u * 2u * NDEL;
const MNT: u32 = 19u;
const MNX: u32 = 16u;
const MT_PER: u32 = 3u * MNT * MNT * MNX;
fn delta_of(i: u32) -> f32 { return 0.002 * pow(1000.0, f32(i) / f32(NDEL - 1u)); }
// integral of c(delta) over [0, x]: c piecewise linear, c(0) = 1 (corr.rs cint)
fn cint(sp: u32, x: f32) -> f32 {
  let o = OFF_C + sp * 2u * NDEL;
  if (x <= 0.0) { return 0.0; }
  let fi = log(x / 0.002) / log(1000.0) * f32(NDEL - 1u);
  if (fi < 0.0) {
    let cx = 1.0 + (tabs[o] - 1.0) * x / 0.002;
    return 0.5 * (1.0 + cx) * x;
  }
  if (fi >= f32(NDEL - 1u)) {
    return tabs[o + 2u * NDEL - 1u] + tabs[o + NDEL - 1u] * (x - delta_of(NDEL - 1u));
  }
  let i = u32(fi);
  let d0 = delta_of(i);
  let d1 = delta_of(i + 1u);
  let c0 = tabs[o + i];
  let cx = c0 + (tabs[o + i + 1u] - c0) * (x - d0) / (d1 - d0);
  return tabs[o + NDEL + i] + 0.5 * (c0 + cx) * (x - d0);
}
fn mth_bin(th: f32) -> f32 {
  if (th < 85.0) { return max(th, 0.0) / 5.0; }
  return min(17.0 + (th - 85.0) / 4.0, 18.0);
}
fn mxi_bin(x: f32) -> f32 {
  var b = array<f32, 16>(0.0, 1.0, 2.0, 4.0, 8.0, 16.0, 24.0, 32.0, 45.0, 60.0, 75.0, 90.0, 110.0, 130.0, 155.0, 180.0);
  for (var i = 0u; i < 15u; i++) {
    if (x < b[i + 1u]) { return f32(i) + (x - b[i]) / (b[i + 1u] - b[i]); }
  }
  return 15.0;
}
// clump correction of single scattering (leaf reflection, leaf transmission, wood) for light
// arriving from ws and leaving toward wv (both unit, away from the crown)
fn mlook(sp: u32, ws: vec3f, wv: vec3f) -> vec3f {
  let fs = mth_bin(degrees(acos(clamp(abs(ws.z), 0.0, 1.0))));
  let fv = mth_bin(degrees(acos(clamp(wv.z, -1.0, 1.0))));
  let fx = mxi_bin(degrees(acos(clamp(dot(ws, wv), -1.0, 1.0))));
  let is0 = min(u32(fs), MNT - 2u); let a = clamp(fs - f32(is0), 0.0, 1.0);
  let iv0 = min(u32(fv), MNT - 2u); let b = clamp(fv - f32(iv0), 0.0, 1.0);
  let ix0 = min(u32(fx), MNX - 2u); let c = clamp(fx - f32(ix0), 0.0, 1.0);
  var acc = vec3f(0.0);
  for (var da = 0u; da < 2u; da++) {
    for (var db = 0u; db < 2u; db++) {
      for (var dc = 0u; dc < 2u; dc++) {
        let w = select(1.0 - a, a, da == 1u) * select(1.0 - b, b, db == 1u) * select(1.0 - c, c, dc == 1u);
        let base = OFF_M + sp * MT_PER + ((is0 + da) * MNT + iv0 + db) * MNX + ix0 + dc;
        acc += w * vec3f(tabs[base], tabs[base + MNT * MNT * MNX], tabs[base + 2u * MNT * MNT * MNX]);
      }
    }
  }
  return acc;
}

fn ray_ell(o: vec3f, d: vec3f, a: f32, b: f32) -> vec2f {
  let sc = vec3f(1.0 / a, 1.0 / a, 1.0 / b);
  let os = o * sc; let ds = d * sc;
  let qa = dot(ds, ds); let qb = dot(os, ds); let qc = dot(os, os) - 1.0;
  let disc = qb * qb - qa * qc;
  if (disc <= 0.0) { return vec2f(1.0, -1.0); }
  let sq = sqrt(disc);
  return vec2f((-qb - sq) / qa, (-qb + sq) / qa);
}

// ---- scene traversal ------------------------------------------------------------------------
struct Hit { t: f32, kind: u32, n: vec3f, inst: u32, alb: f32, };

// mode 0: nearest hit (media sampled with rng seed rs); mode 1: transmittance (returns in t)
// wv, tb (shadow rays): direction back toward the viewer from the shadow-ray origin and the
// length of that view segment; the sun path through each crown is correlated with it (S14b).
fn walk(o: vec3f, d: vec3f, tmax0: f32, rs: u32, shadow: bool, wv: vec3f, tb: f32) -> Hit {
  var h = Hit(tmax0, K_NONE, vec3f(0.0, 0.0, 1.0), 0u, 1.0);
  var trans = 1.0;
  let ztop = u.lod2.z;
  // slab [0, ztop]
  var t0 = 0.0; var t1 = tmax0;
  if (abs(d.z) > 1e-9) {
    let a = (0.0 - o.z) / d.z; let b = (ztop - o.z) / d.z;
    t0 = max(t0, min(a, b)); t1 = min(t1, max(a, b));
  } else if (o.z < 0.0 || o.z > ztop) { t1 = -1.0; }
  let ninst = u32(u.grid.w);
  if (ninst == 0u || t0 > t1) { h.alb = trans; return h; }
  // 2-D DDA over the instance grid
  let cell = u.grid.z;
  let org = u.grid.xy;
  let nx = i32(u.gridn.x); let ny = i32(u.gridn.y);
  // clip to grid rectangle
  let gmin = org; let gmax = org + vec2f(f32(nx), f32(ny)) * cell;
  var dx = d.x; if (abs(dx) < 1e-9) { dx = 1e-9; }
  var dy = d.y; if (abs(dy) < 1e-9) { dy = 1e-9; }
  let ax = (gmin.x - o.x) / dx; let bx = (gmax.x - o.x) / dx;
  let ay = (gmin.y - o.y) / dy; let by = (gmax.y - o.y) / dy;
  t0 = max(t0, max(min(ax, bx), min(ay, by)));
  t1 = min(t1, min(max(ax, bx), max(ay, by)));
  if (t0 > t1) { h.alb = trans; return h; }
  let p0 = o.xy + d.xy * (t0 + 1e-6);
  var ix = clamp(i32(floor((p0.x - org.x) / cell)), 0, nx - 1);
  var iy = clamp(i32(floor((p0.y - org.y) / cell)), 0, ny - 1);
  let stx = select(-1, 1, dx > 0.0); let sty = select(-1, 1, dy > 0.0);
  let tdx = abs(cell / dx); let tdy = abs(cell / dy);
  var tnx = (org.x + f32(ix + select(0, 1, dx > 0.0)) * cell - o.x) / dx;
  var tny = (org.y + f32(iy + select(0, 1, dy > 0.0)) * cell - o.y) / dy;
  var tc = t0;
  for (var guard = 0; guard < 4096; guard++) {
    let tce = min(min(tnx, tny), t1);
    let cid = u32(iy * nx + ix);
    for (var k = gstart[cid]; k < gstart[cid + 1u]; k++) {
      let ii = gitems[k];
      let it = insts[ii];
      let lv = level_of(it);
      if (lv.l == 4u) { continue; }
      let vr = vars[it.vr];
      // bounding sphere-ish reject: vertical cylinder radius rad*scale
      let rel = o - it.pos;
      let rr = vr.rad * it.scale;
      {
        let qa = dot(d.xy, d.xy);
        let qb = dot(rel.xy, d.xy);
        let qc = dot(rel.xy, rel.xy) - rr * rr;
        if (qa < 1e-12) {
          if (qc > 0.0) { continue; }
        } else if (qb * qb - qa * qc < 0.0) { continue; }
      }
      let cy = cos(it.yaw); let sy = sin(it.yaw);
      let lo = rotz(rel, cy, -sy) / it.scale;
      let ld = rotz(d, cy, -sy) / it.scale;
      if (lv.l == 3u) {
        let e = ray_ell(lo - vr.ell_c, ld, vr.ell_a, vr.ell_b);
        // clip the chord to this cell's segment (each cell owns its piece exactly once)
        let a = max(max(e.x, tc), 0.0);
        let b = min(min(e.y, tce), h.t);
        if (a >= b) { continue; }
        let sig = vr.sig / it.scale * gn(vr.species, d.z / length(d));
        if (shadow) {
          var lt = -sig * (b - a);
          if ((u.gridn.w & 1u) != 0u && tb > 0.0) {
            // Kuusk (1985) bidirectional gap: the sun path shares gaps with the view path where
            // the two are closer than the clump scale, c(delta) measured on L1 (corr.rs)
            let ldv = rotz(wv, cy, -sy) / it.scale;
            let ev = ray_ell(lo - vr.ell_c, ldv, vr.ell_a, vr.ell_b);
            let x1 = max(a, max(ev.x, 0.0));
            let x2 = min(b, min(ev.y, tb));
            if (x2 > x1) {
              let sv = vr.sig / it.scale * gn(vr.species, -wv.z);
              let sb = sqrt(sig * sv);
              let k = length(wv - d);
              if (k > 1e-5) { lt += sb * (cint(vr.species, k * x2) - cint(vr.species, k * x1)) / k; }
              else { lt += sb * (x2 - x1); }
            }
          }
          trans *= exp(min(lt, 0.0));
        } else {
          let r = pcg4d(vec4u(rs, ii, cid, 7u));
          let ts = a - log(max(rand01(r.x), 1e-7)) / sig;
          if (ts < b) {
            h.t = ts; h.kind = K_MED; h.inst = ii; h.alb = it.tint;
            h.n = vec3f(f32(vr.species), 0.0, 0.0);
          }
        }
        continue;
      }
      var root = vr.r0;
      if (lv.l == 1u) { root = vr.r1; }
      if (lv.l == 2u) { root = vr.r2; }
      let bh = trace_bvh(root, lo, ld, h.t, lv.s, lv.keep, shadow);
      if (bh.prim != 0xffffffffu) {
        if (shadow) { h.alb = 0.0; h.t = bh.t; h.kind = K_WOOD; return h; }
        h.t = bh.t; h.inst = ii;
        let p = prims[bh.prim];
        if (p.kind == 2u) {
          h.kind = K_WOOD;
          let ab = p.b - p.a;
          let q = lo + ld * bh.t - p.a;
          let nl = normalize(q - ab * (dot(q, ab) / dot(ab, ab)));
          h.n = rotz(nl, cy, sy);
          h.alb = 1.0;
        } else {
          h.kind = p.kind + 1u;
          h.n = normalize(rotz(cross(p.b, p.c), cy, sy));
          h.alb = p.alb * it.tint;
        }
      }
    }
    if (tce >= t1 || tce >= h.t) { break; }
    tc = tce;
    if (tnx < tny) { ix += stx; tnx += tdx; if (ix < 0 || ix >= nx) { break; } }
    else { iy += sty; tny += tdy; if (iy < 0 || iy >= ny) { break; } }
  }
  if (shadow) { h.alb = trans; }
  return h;
}

fn transmit(o: vec3f, d: vec3f, tmax: f32, wv: vec3f, tb: f32) -> f32 {
  if (u.mode.w == 2u) { return 1.0; } // timing variant: primary visibility only
  return walk(o, d, tmax, 0u, true, wv, tb).alb;
}

fn trace(o: vec3f, d: vec3f, rs: u32) -> Hit {
  var tg = 1e30;
  if (d.z < 0.0) { tg = -o.z / d.z; }
  var h = walk(o, d, tg, rs, false, vec3f(0.0), 0.0);
  if (h.kind == K_NONE && d.z < 0.0) { h.kind = K_GND; h.t = tg; h.n = vec3f(0.0, 0.0, 1.0); h.alb = 1.0; }
  return h;
}

// ---- stand material (L3) --------------------------------------------------------------------
const NTH: u32 = 9u;
const NXI: u32 = 12u;
const NB: u32 = 5u;
fn th_bin(th: f32) -> f32 {
  var b = array<f32, 9>(0.0, 20.0, 35.0, 50.0, 60.0, 70.0, 78.0, 85.0, 89.0);
  if (th <= 0.0) { return 0.0; }
  for (var i = 0u; i < NTH - 1u; i++) {
    if (th < b[i + 1u]) { return f32(i) + (th - b[i]) / (b[i + 1u] - b[i]); }
  }
  return f32(NTH - 1u);
}
fn xi_bin(x: f32) -> f32 {
  var b = array<f32, 12>(0.0, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0, 32.0, 60.0, 90.0, 130.0, 180.0);
  for (var i = 0u; i < 11u; i++) {
    if (x < b[i + 1u]) { return f32(i) + (x - b[i]) / (b[i + 1u] - b[i]); }
  }
  return 11.0;
}
fn mat_sun(base: u32, fs: f32, fv: f32, fx: f32) -> vec3f {
  let is0 = min(u32(fs), NTH - 2u); let ws = fs - f32(is0);
  let iv0 = min(u32(fv), NTH - 2u); let wv = fv - f32(iv0);
  let ix0 = min(u32(fx), NXI - 2u); let wx = fx - f32(ix0);
  var acc = vec3f(0.0);
  for (var a = 0u; a < 2u; a++) {
    for (var b = 0u; b < 2u; b++) {
      for (var c = 0u; c < 2u; c++) {
        let w = select(1.0 - ws, ws, a == 1u) * select(1.0 - wv, wv, b == 1u) * select(1.0 - wx, wx, c == 1u);
        let o = (base + ((is0 + a) * NTH + (iv0 + b)) * NXI + ix0 + c) * 3u;
        acc += w * vec3f(mat[o], mat[o + 1u], mat[o + 2u]);
      }
    }
  }
  return acc;
}
fn mat_sky(base: u32, fv: f32) -> vec3f {
  let iv0 = min(u32(fv), NTH - 2u); let wv = fv - f32(iv0);
  let o0 = (base + iv0) * 3u; let o1 = (base + iv0 + 1u) * 3u;
  return mix(vec3f(mat[o0], mat[o0 + 1u], mat[o0 + 2u]), vec3f(mat[o1], mat[o1 + 1u], mat[o1 + 2u]), wv);
}
// R_sun and R_sky of the residual stand for density fraction w (tables at 0, .25, .5, .75, 1)
fn material(com: u32, w: f32, wo: vec3f) -> array<vec3f, 2> {
  let ths = degrees(acos(clamp(u.sun.z, -1.0, 1.0)));
  let thv = degrees(acos(clamp(wo.z, -1.0, 1.0)));
  let xi = degrees(acos(clamp(dot(wo, u.sun.xyz), -1.0, 1.0)));
  let fs = th_bin(ths); let fv = th_bin(thv); let fx = xi_bin(xi);
  let fb = w * f32(NB - 1u);
  let b0 = min(u32(fb), NB - 2u); let wb = fb - f32(b0);
  let per = NTH * NTH * NXI;
  let skyoff = 2u * NB * per;
  var rs = vec3f(0.0); var rk = vec3f(0.0);
  for (var k = 0u; k < 2u; k++) {
    let ww = select(1.0 - wb, wb, k == 1u);
    let cb = com * NB + b0 + k;
    rs += ww * mat_sun(cb * per, fs, fv, fx);
    rk += ww * mat_sky(skyoff + cb * NTH, fv);
  }
  return array<vec3f, 2>(rs, rk);
}

// ---- integrator -----------------------------------------------------------------------------
fn lum(c: vec3f) -> f32 { return dot(c, vec3f(0.2126, 0.7152, 0.0722)); }
fn onb(n: vec3f) -> mat3x3f {
  let s = select(-1.0, 1.0, n.z >= 0.0);
  let a = -1.0 / (s + n.z);
  let b = n.x * n.y * a;
  return mat3x3f(vec3f(1.0 + s * n.x * n.x * a, s * b, -s * n.x), vec3f(b, s + n.y * n.y * a, -n.y), n);
}
fn cosdir(n: vec3f, r: ptr<function, Rng>) -> vec3f {
  let r1 = rnd(r); let r2 = rnd(r);
  let ph = 2.0 * PI * r1;
  let sr = sqrt(r2);
  return normalize(onb(n) * vec3f(sr * cos(ph), sr * sin(ph), sqrt(max(1.0 - r2, 0.0))));
}
fn sphdir(r: ptr<function, Rng>) -> vec3f {
  let z = 1.0 - 2.0 * rnd(r);
  let ph = 2.0 * PI * rnd(r);
  let s = sqrt(max(1.0 - z * z, 0.0));
  return vec3f(s * cos(ph), s * sin(ph), z);
}

struct Sample { l: vec3f, tv: f32, j: f32, plant: f32, };

fn radiance(o0: vec3f, d0: vec3f, r: ptr<function, Rng>) -> Sample {
  var out = Sample(vec3f(0.0), 0.0, 0.0, 0.0);
  var o = o0; var d = d0;
  var thr = vec3f(1.0);
  let sun = u.sun.xyz; let es = u.sun.w;
  let maxv = u.mode.y;
  for (var depth = 0u; depth < maxv; depth++) {
    let h = trace(o, d, rndu(r));
    if (h.kind == K_NONE) { out.l += thr * u.sky.xyz; break; }
    let p = o + d * h.t;
    if (depth == 0u) {
      out.plant = select(1.0, 0.0, h.kind == K_GND);
      if (u.mode.w == 1u) {
        // directional coverage and joint visibility (expected values)
        var tg = 1e30;
        if (d.z < 0.0) { tg = -o.z / d.z; }
        let tv = transmit(o, d, tg, -d, 0.0);
        out.tv = tv;
        if (tv > 0.0) {
          let pg = o + d * tg;
          out.j = tv * transmit(pg + vec3f(0.0, 0.0, 1e-4), sun, 1e30, -d, tg);
        }
      }
    }
    if (h.kind == K_GND) {
      let oak = is_oak(p.xy);
      let w = mat_weight(p);
      if (w > 0.0) {
        let m = material(select(0u, 1u, oak), w, -d);
        let pe = p + vec3f(0.0, 0.0, 1e-4);
        var vs = 0.0;
        if (sun.z > 0.0) { vs = transmit(pe, sun, 1e30, -d, h.t); }
        let dk = cosdir(vec3f(0.0, 0.0, 1.0), r);
        let vk = transmit(pe, dk, 1e30, -d, h.t);
        out.l += thr * (es * max(sun.z, 0.0) / PI * m[0] * vs + u.sky.xyz * m[1] * vk);
        break;
      }
      let alb = select(u.gnd_s.xyz, u.gnd_o.xyz, oak);
      let n = vec3f(0.0, 0.0, 1.0);
      if (sun.z > 0.0) {
        let tsun = transmit(p + n * 1e-4, sun, 1e30, -d, h.t);
        out.l += thr * alb / PI * sun.z * es * tsun;
      }
      thr *= alb;
      o = p + n * 1e-4;
      d = cosdir(n, r);
      continue;
    }
    if (h.kind == K_MED) {
      let sp = u32(h.n.x);
      let sigd = gn(sp, d.z);
      if (sun.z > 0.0) {
        let tsun = transmit(p, sun, 1e30, -d, h.t);
        var m = vec3f(1.0);
        if ((u.gridn.w & 2u) != 0u) { m = mlook(sp, sun, -d); }
        out.l += thr * h.alb * sct(sp, -sun, -d, m) / sigd * es * tsun;
      }
      let wn = sphdir(r);
      var mb = vec3f(1.0);
      if ((u.gridn.w & 4u) != 0u && ((u.gridn.w & 8u) == 0u || wn.z > 0.0)) { mb = mlook(sp, wn, -d); }
      thr *= h.alb * 4.0 * PI * sct(sp, -wn, -d, mb) / sigd;
      o = p; d = wn;
      continue;
    }
    // surfaces
    var n = h.n;
    let wo = -d;
    if (h.kind == K_WOOD) {
      let rho = u.rho_w.xyz;
      if (dot(n, wo) < 0.0) { n = -n; }
      let cs = dot(n, sun);
      if (cs > 0.0) {
        out.l += thr * rho / PI * cs * es * transmit(p + n * 1e-4, sun, 1e30, -d, h.t);
      }
      thr *= rho;
      o = p + n * 1e-4;
      d = cosdir(n, r);
      continue;
    }
    var rho = u.rho_s.xyz; var tau = u.tau_s.xyz;
    if (h.kind == K_OAK) { rho = u.rho_o.xyz; tau = u.tau_o.xyz; }
    rho *= h.alb; tau *= h.alb;
    if (dot(n, wo) < 0.0) { n = -n; } // n faces the viewer
    let cs = dot(n, sun);
    if (abs(cs) > 0.0 && sun.z > 0.0) {
      let side = select(-1.0, 1.0, cs > 0.0);
      let f = select(tau, rho, cs > 0.0);
      out.l += thr * f / PI * abs(cs) * es * transmit(p + n * (1e-4 * side), sun, 1e30, -d, h.t);
    }
    let pr = lum(rho) / max(lum(rho) + lum(tau), 1e-6);
    if (rnd(r) < pr) {
      thr *= rho / pr;
      o = p + n * 1e-4;
      d = cosdir(n, r);
    } else {
      thr *= tau / (1.0 - pr);
      o = p - n * 1e-4;
      d = cosdir(-n, r);
    }
  }
  return out;
}

@compute @workgroup_size(8, 8)
fn render(@builtin(global_invocation_id) gid: vec3u) {
  let w = u.res.x; let hh = u.res.y;
  if (gid.x >= w || gid.y >= hh) { return; }
  let pix = gid.y * w + gid.x;
  var acc = vec4f(0.0);
  var ax = vec4f(0.0);
  for (var s = 0u; s < u.res.z; s++) {
    var r = Rng(vec4u(gid.x, gid.y, u.res.w + s, u.gridn.z * 4096u));
    let jx = rnd(&r); let jy = rnd(&r);
    let sx = (f32(gid.x) + jx) - 0.5 * f32(w);
    let sy = 0.5 * f32(hh) - (f32(gid.y) + jy);
    var o = u.cam_pos.xyz;
    var d = u.cam_fwd.xyz;
    if (u.cam_fwd.w > 0.5) {
      let sc = u.cam_pos.w / (0.5 * f32(hh));
      o = u.cam_pos.xyz + u.cam_right.xyz * (sx * sc) + u.cam_up.xyz * (sy * sc);
    } else {
      d = normalize(u.cam_fwd.xyz * u.cam_pos.w + u.cam_right.xyz * sx + u.cam_up.xyz * sy);
    }
    let smp = radiance(o, d, &r);
    acc += vec4f(smp.l, 1.0);
    ax += vec4f(smp.tv, smp.j, smp.plant, 0.0);
  }
  accum[pix] += acc;
  aux[pix] += ax;
}

