// Spike S10: natural ground from a measured sieve curve, 10 m to 1 mm.
//
// The ground is H(x, y) = T(x, y) + max(0, max_o w_o * h_o(x, y)):
//   T   base terrain, gradient-noise octaves with research 05's per-octave RMS
//   h_o one grain octave (b-axis size d_o): integer-keyed grains on a lattice
//       with cell >= d_o, so a point only needs the 4 cells of its quadrant
//   w_o pixel-footprint weight: grains smaller than C0 px are not geometry;
//       their effect is an analytic aggregate (cover, mean albedo, and the
//       self-calibrated shading factors K measured from this same shader)
// Every discrete choice (occupancy, size, shape, lithology) is an integer hash
// of (seed, octave, cell i, cell j, slot). Throwaway spike code.

struct Globals {
    cam_pos: vec4f,      // xyz camera position (m, target near origin), w = pixel angle (rad)
    cam_right: vec4f,    // xyz, w = tan(fov/2) * aspect
    cam_up: vec4f,       // xyz, w = tan(fov/2)
    cam_fwd: vec4f,      // xyz, w = lod scale (1 = normal, < 1 = finer reference)
    sun: vec4f,          // xyz toward sun, w = sun irradiance
    sky: vec4f,          // w = sky irradiance, x = exposure, y = slope tan, z = n_terrain octaves
    res: vec4f,          // w, h, 1/w, 1/h
    lod: vec4f,          // x = C0 px, y = C1 px, z = view elevation (rad, for K lookup), w = shadow steps
    iflags: vec4u,       // x = n_oct, y = seed, z = flags, w = spp (per axis)
    imode: vec4u,        // x = tail mode (0 cut, 1 avg, 2 ndf, 3 full), y = solo octave (calib) or 999, z = frame, w = out mode
    matrix: vec4f,       // rgb matrix albedo (linear), w = micro amp
    probe: vec4f,        // probe: x0, y0, spacing, n per row
};

struct Oct {
    a: vec4f,     // d, cell, occupancy per slot, cover f (measured effective cover after calibration)
    b: vec4f,     // h_ratio, angular, pe, kind
    c: vec4f,     // elong min, elong max, bury min, bury max
    alb: vec4f,   // mean albedo rgb of this octave's grains, w = slots
    ksun: vec4f,  // K_sun at view elevation 15, 35, 60, 90 deg
    kx: vec4f,    // K_sky, crust mask cover, hmax (m), K_ndf mean
};

struct Site {
    lith: array<vec4f, 4>,    // rgb, cumulative probability
    lithx: array<vec4f, 4>,   // x = speckle (granite), y = variation
    leaf: array<vec4f, 4>,    // leaf colours rgb
    terr: array<vec4f, 12>,   // x = wavelength m, y = amplitude (noise units)
    misc: vec4f,              // x = lichen cover, y = n lith, z = crust present, w = hmax all
    oct: array<Oct, 24>,
};

@group(0) @binding(0) var<uniform> G: Globals;
@group(0) @binding(1) var<storage, read> S: Site;
@group(0) @binding(2) var out_img: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(3) var<storage, read_write> probe_out: array<vec4f>;

const PI: f32 = 3.14159265;
const KIND_ROCK: u32 = 0u;
const KIND_SAND: u32 = 1u;
const KIND_LEAF: u32 = 2u;
const KIND_CRUST: u32 = 3u;
const KIND_TWIG: u32 = 4u;
const KIND_CRUMB: u32 = 5u;

const SAND_COAT: f32 = 0.0;   // keep equal to SAND_COAT in main.rs
const FLAG_NO_SHADOW: u32 = 1u;
const FLAG_NO_AO: u32 = 2u;
const FLAG_NO_SUN: u32 = 4u;
const FLAG_NO_SKY: u32 = 8u;
const FLAG_FLAT_T: u32 = 16u;
const FLAG_FORCE_W1: u32 = 32u;
const FLAG_ALBEDO_OUT: u32 = 64u;   // output linear albedo instead of radiance
const FLAG_COVER_OUT: u32 = 128u;   // output 1 where a grain of the solo octave is on top
const FLAG_NO_MICRO: u32 = 256u;
const FLAG_FBM_ONLY: u32 = 512u;    // alternative: no grains, fBm microrelief continues the spectrum

// ---------------------------------------------------------------- hashing ----
fn lowbias32(x0: u32) -> u32 {
    var x = x0;
    x ^= x >> 16u; x *= 0x7feb352du; x ^= x >> 15u; x *= 0x846ca68bu; x ^= x >> 16u;
    return x;
}
fn hash4(a: u32, b: i32, c: i32, d: u32) -> u32 {
    return lowbias32(a ^ lowbias32(bitcast<u32>(b) ^ lowbias32(bitcast<u32>(c) ^ lowbias32(d))));
}
fn u01(h: u32) -> f32 { return f32(h >> 8u) * (1.0 / 16777216.0); }
fn rnd(h: u32, k: u32) -> f32 { return u01(lowbias32(h ^ (k * 0x9E3779B9u))); }

// gradient noise on an integer lattice (seed per use), value in about [-0.7, 0.7]
fn gnoise(p: vec2f, seed: u32) -> f32 {
    let i = floor(p);
    let f = p - i;
    let ii = vec2i(i);
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    var r = 0.0;
    let g00 = rnd(hash4(seed, ii.x, ii.y, 7u), 0u) * 2.0 * PI;
    let g10 = rnd(hash4(seed, ii.x + 1, ii.y, 7u), 0u) * 2.0 * PI;
    let g01 = rnd(hash4(seed, ii.x, ii.y + 1, 7u), 0u) * 2.0 * PI;
    let g11 = rnd(hash4(seed, ii.x + 1, ii.y + 1, 7u), 0u) * 2.0 * PI;
    let n00 = dot(vec2f(cos(g00), sin(g00)), f);
    let n10 = dot(vec2f(cos(g10), sin(g10)), f - vec2f(1.0, 0.0));
    let n01 = dot(vec2f(cos(g01), sin(g01)), f - vec2f(0.0, 1.0));
    let n11 = dot(vec2f(cos(g11), sin(g11)), f - vec2f(1.0, 1.0));
    return mix(mix(n00, n10, u.x), mix(n01, n11, u.x), u.y);
}
fn vnoise(p: vec2f, seed: u32) -> f32 {
    let i = floor(p);
    let f = p - i;
    let ii = vec2i(i);
    let u = f * f * (3.0 - 2.0 * f);
    let a = rnd(hash4(seed, ii.x, ii.y, 3u), 0u);
    let b = rnd(hash4(seed, ii.x + 1, ii.y, 3u), 0u);
    let c = rnd(hash4(seed, ii.x, ii.y + 1, 3u), 0u);
    let d = rnd(hash4(seed, ii.x + 1, ii.y + 1, 3u), 0u);
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn wfoot(size: f32, foot: f32) -> f32 {
    if ((G.iflags.z & FLAG_FORCE_W1) != 0u) { return 1.0; }
    return smoothstep(G.lod.x * foot, G.lod.y * foot, size);
}

// ---------------------------------------------------------------- terrain ----
fn terrain(p: vec2f, foot: f32) -> f32 {
    var h = G.sky.y * p.x;
    if ((G.iflags.z & FLAG_FLAT_T) != 0u) { return h; }
    let n = u32(G.sky.z);
    for (var k = 0u; k < n; k++) {
        let t = S.terr[k];
        let w = wfoot(t.x, foot);
        if (w <= 0.0) { break; }
        h += w * t.y * gnoise(p / t.x + vec2f(f32(k) * 17.3, f32(k) * 5.1), G.iflags.y ^ (k * 0x1234567u));
    }
    return h;
}

// ------------------------------------------------------------------ grains ---
struct Grain {
    h: f32,      // height above T (m), < 0: no grain
    id: u32,     // grain hash (identity)
    uv: vec2f,   // local normalized coordinates
    hz: f32,     // height scale (m)
};

// Grain random parameters: one 32-bit hash per 4 bytes (bit slicing keeps the
// hash count per grain at 4 instead of 18).
fn b8(h: u32, k: u32) -> f32 { return f32((h >> (8u * k)) & 255u) * (1.0 / 255.0); }

const FACET_DIRS = array<vec2f, 5>(vec2f(1.0, 0.0), vec2f(0.309, 0.951), vec2f(-0.809, 0.588), vec2f(-0.809, -0.588), vec2f(0.309, -0.951));

fn grain_shape(kind: u32, gh: u32, h2: u32, q: vec2f, od: Oct) -> f32 {
    // shape height in units of hz; < -1 means outside the grain
    let h3 = lowbias32(gh ^ 0x68E31DA4u);
    if (kind == KIND_LEAF) {
        // lobed oak leaf: q.x along the midrib in [-1, 1], q.y across (not normalized by elongation)
        let e = mix(od.c.x, od.c.y, b8(h2, 2u));
        // Gambel oak: 5 to 9 rounded lobes in total (3 or 4 per side), sinuses about
        // half way to the midrib; lobe phase differs per side
        let lobes = 3.0 + floor(b8(h3, 0u) * 1.99);
        let env = sqrt(max(0.0, 1.0 - q.x * q.x)) * (0.85 - 0.25 * q.x);
        let ph = b8(h3, 1u) * 6.28 + select(0.0, 1.7, q.y < 0.0);
        let lobe = 0.5 + 0.5 * cos(lobes * PI * (q.x + 1.0) + ph);
        let wdt = e * env * (0.45 + 0.75 * sqrt(lobe));
        let ay = abs(q.y);
        if (ay >= wdt || abs(q.x) >= 1.0) { return -2.0; }
        let s = ay / max(wdt, 1e-4);
        // dry leaves cup and curl: lobe tips lift
        return 0.12 + 0.88 * b8(h3, 2u) + b8(h3, 3u) * s * s * 0.6 + 0.15 * (1.0 - q.x * q.x);
    }
    if (kind == KIND_TWIG) {
        let e = mix(od.c.x, od.c.y, b8(h2, 2u));
        let ay = abs(q.y) / e;
        if (ay >= 1.0 || abs(q.x) >= 1.0) { return -2.0; }
        return b8(h3, 2u) * 0.6 + e * 10.0 * sqrt(1.0 - ay * ay);
    }
    let e = mix(od.c.x, od.c.y, b8(h2, 2u));
    let v = vec2f(q.x, q.y / e);
    let s = 1.0 - dot(v, v);
    if (s <= 0.0) { return -2.0; }
    var dome = pow(s, od.b.z);
    let ang = od.b.y;
    if (ang > 0.0) {
        // convex block: tilted top face and facet planes (min of planes = convex polyhedron);
        // directions are fixed in the grain's own rotated frame, so no trig per grain
        let h4 = lowbias32(gh ^ 0x2C1B3C6Du);
        var hp = 0.92 + 0.3 * ((b8(h3, 0u) - 0.5) * v.x + (b8(h3, 1u) - 0.5) * v.y);
        let nf = select(5u, 2u, kind != KIND_ROCK);
        for (var k = 0u; k < nf; k++) {
            let g = 0.9 + 1.6 * b8(h4, k & 3u);
            let t = 0.85 + 0.3 * b8(h3, (k + 2u) & 3u);
            hp = min(hp, t + g * 0.25 - g * dot(v, FACET_DIRS[k]));
        }
        dome = mix(dome, min(dome * 1.25, hp), ang);
    }
    if (kind == KIND_CRUMB) {
        dome *= 0.85 + 0.15 * (v.x * (b8(h3, 0u) - 0.5) + v.y * (b8(h3, 1u) - 0.5)) * 4.0;
    }
    return dome;
}

// One octave at point p: best grain among the 4 quadrant cells x slots.
// thr: height (m) already reached by coarser octaves; grains that cannot beat
// it are skipped before their shape is evaluated.
fn octave_eval(o: u32, p: vec2f, thr: f32) -> Grain {
    let od = S.oct[o];
    var best = Grain(thr, 0u, vec2f(0.0), 0.0);
    var found = false;
    let cell = od.a.y;
    let q = p / cell;
    let ci = vec2i(floor(q));
    let fr = q - floor(q);
    let ox = select(0, -1, fr.x < 0.5);
    let oy = select(0, -1, fr.y < 0.5);
    let kind = u32(od.b.w);
    let slots = u32(od.alb.w);
    if (kind == KIND_CRUST) {
        // patchy biological crust: low-frequency mask at the given cover
        let m = vnoise(p / 0.35, G.iflags.y ^ 0xC0457u) * 0.6 + vnoise(p / 0.11, G.iflags.y ^ 0xC0458u) * 0.4;
        if (m >= od.kx.y) { return Grain(-1.0, 0u, vec2f(0.0), 0.0); }
    }
    let shmax = select(1.3, 1.5, kind == KIND_LEAF || kind == KIND_TWIG);
    for (var j = 0; j < 2; j++) {
        for (var i = 0; i < 2; i++) {
            let cc = ci + vec2i(ox + i, oy + j);
            for (var s = 0u; s < slots; s++) {
                let gh = hash4(G.iflags.y ^ (o * 0x51ED27u), cc.x, cc.y, s);
                if (u01(gh) >= od.a.z) { continue; }
                let h1 = lowbias32(gh ^ 0x9E3779B9u);
                let h2 = lowbias32(gh ^ 0x85EBCA6Bu);
                let d = od.a.x * exp2(-b8(h2, 0u));          // log-uniform in [d/2, d]
                let hz = od.b.x * d;
                let bury = mix(od.c.z, od.c.w, b8(h2, 1u));
                if (hz * (shmax - bury) <= best.h) { continue; }
                let a = 0.5 * d;
                let ctr = (vec2f(cc) + vec2f(f32(h1 & 65535u), f32(h1 >> 16u)) * (1.0 / 65536.0)) * cell;
                let rel = p - ctr;
                if (dot(rel, rel) >= a * a) { continue; }
                // rotation from two hash bytes (no trig)
                let rv = vec2f(b8(h2, 3u) - 0.5, b8(gh, 1u) - 0.5) + vec2f(1e-3, 0.0);
                let cs = normalize(rv);
                let lq = vec2f(cs.x * rel.x + cs.y * rel.y, -cs.y * rel.x + cs.x * rel.y) / a;
                let sh = grain_shape(kind, gh, h2, lq, od);
                if (sh < -1.0) { continue; }
                let h = hz * (sh - bury);
                if (h > best.h) { best = Grain(h, gh, lq, hz); found = true; }
            }
        }
    }
    if (!found) { best.h = -1.0; }
    return best;
}

fn active_oct(o: u32) -> bool {
    let solo = G.imode.y;
    return solo >= 999u || solo == o;
}

// Height with an early out: once z_ray is above everything the remaining
// (finer) octaves could reach, stop. Returns H, or a value <= H bound that is
// still below z_ray (enough for marching).
fn height(p: vec2f, foot: f32, zray: f32) -> f32 {
    let t = terrain(p, foot);
    if ((G.iflags.z & FLAG_FBM_ONLY) != 0u) { return t + fbm_micro(p, foot); }
    var m = 0.0;
    let n = G.iflags.x;
    for (var o = 0u; o < n; o++) {
        let od = S.oct[o];
        let w = wfoot(od.a.x, foot);
        if (w <= 0.0) { break; }
        // remaining octaves are finer; their max height is at most od.kx.z (sorted by d)
        if (zray - t > max(m, od.kx.z * 1.05) ) { return t + max(m, od.kx.z * 1.05); }
        if (!active_oct(o)) { continue; }
        let g = octave_eval(o, p, m / w);
        m = max(m, w * g.h);
    }
    return t + m;
}

// Alternative representation for comparison: continue the terrain spectrum
// below 0.5 m with fBm (beta from research 05) instead of grains.
fn fbm_micro(p: vec2f, foot: f32) -> f32 {
    var h = 0.0;
    var lam = 0.25;
    var amp = G.matrix.w;   // amplitude at 0.25 m set by host from beta(1-4 m)
    for (var k = 0u; k < 14u; k++) {
        let w = wfoot(lam, foot);
        if (w <= 0.0) { break; }
        h += w * amp * gnoise(p / lam + vec2f(f32(k) * 3.1, 1.7), G.iflags.y ^ (0xF0F0u + k));
        lam *= 0.5;
        amp *= S.misc.w;     // per-octave amplitude ratio 2^-(beta-2)/2
    }
    return h;
}

struct Surf {
    h: f32,
    top: i32,       // octave index of the top grain, -1 = matrix
    g: Grain,
};

fn surface(p: vec2f, foot: f32) -> Surf {
    let t = terrain(p, foot);
    var best = Surf(t, -1, Grain(-1.0, 0u, vec2f(0.0), 0.0));
    if ((G.iflags.z & FLAG_FBM_ONLY) != 0u) { best.h = t + fbm_micro(p, foot); return best; }
    var m = 0.0;
    let n = G.iflags.x;
    for (var o = 0u; o < n; o++) {
        let od = S.oct[o];
        let w = wfoot(od.a.x, foot);
        if (w <= 0.0) { break; }
        if (!active_oct(o)) { continue; }
        let g = octave_eval(o, p, m / w);
        if (w * g.h > m) { m = w * g.h; best.top = i32(o); best.g = g; }
    }
    best.h = t + m;
    return best;
}

// ---------------------------------------------------------------- albedo -----
fn rock_albedo(g: Grain, p: vec2f, foot: f32, od: Oct) -> vec3f {
    let u = rnd(g.id, 70u);
    var li = 0u;
    let nl = u32(S.misc.y);
    for (var k = 0u; k < nl; k++) { if (u >= S.lith[k].w) { li = k + 1u; } }
    li = min(li, nl - 1u);
    let fresh = S.lith[li].rgb;
    let yl = dot(fresh, vec3f(0.2126, 0.7152, 0.0722));
    let rv = S.lithx[1].w;
    var c = (yl + (fresh - yl) * S.lithx[1].y) * S.lithx[1].z * (1.0 - 0.5 * rv + rv * rnd(g.id, 71u));
    // mineral speckle (granite): 2.5 mm crystals, prefiltered to the mean below 2 px
    let sp = S.lithx[li].x;
    if (sp > 0.0) {
        let cs = 0.0025;
        let wsp = smoothstep(1.0 * foot, 3.0 * foot, cs);
        if (wsp > 0.0) {
            let cq = vec2i(floor(p / cs));
            let r = rnd(hash4(g.id, cq.x, cq.y, 9u), 0u);
            let m = select(select(1.25, 0.9, r > 0.55), 0.2, r > 0.86);   // feldspar, quartz, biotite (mean 1.0)
            c *= mix(1.0, m / 1.0, wsp * sp);
        }
    }
    // crustose lichen patches (black and yellow-green), prefiltered by footprint
    let lc = S.misc.x;
    if (lc > 0.0) {
        let sc = g.hz * 1.2;
        let n1 = vnoise(p / sc + vec2f(f32(g.id & 255u)), g.id) * 0.65 + vnoise(p / (sc * 0.3), g.id ^ 5u) * 0.35;
        let cover = smoothstep(1.0 - lc - 0.06, 1.0 - lc + 0.06, n1);
        let lcol = select(vec3f(0.035, 0.035, 0.03), vec3f(0.30, 0.33, 0.10), rnd(g.id, 72u) > 0.5);
        c = mix(c, lcol, cover);
    }
    return c;
}

fn grain_albedo(o: u32, g: Grain, p: vec2f, foot: f32) -> vec3f {
    let od = S.oct[o];
    let kind = u32(od.b.w);
    if (kind == KIND_ROCK) { return rock_albedo(g, p, foot, od); }
    if (kind == KIND_LEAF) {
        let li = u32(rnd(g.id, 80u) * 3.999);
        var c = S.leaf[li].rgb * (0.8 + 0.4 * rnd(g.id, 81u));
        // midrib and lateral veins, faded below 2 px
        let vw = 0.03;
        let wv = smoothstep(1.0 * foot, 3.0 * foot, vw * g.hz * 20.0);
        let mid = 1.0 - smoothstep(0.0, vw, abs(g.uv.y));
        c *= 1.0 + 0.25 * mid * wv;
        // decay spots
        let sp = vnoise(g.uv * 6.0, g.id ^ 77u);
        c *= mix(1.0, 0.55, smoothstep(0.72, 0.8, sp));
        return c;
    }
    if (kind == KIND_TWIG) { return vec3f(0.085, 0.07, 0.055) * (0.8 + 0.4 * rnd(g.id, 82u)); }
    if (kind == KIND_CRUST) { return vec3f(0.028, 0.027, 0.020) * (0.8 + 0.5 * rnd(g.id, 83u)); }
    if (kind == KIND_SAND) {
        let r = rnd(g.id, 84u);
        // quartz/feldspar (light), lithic (dark)
        let mineral = select(vec3f(0.42, 0.38, 0.32), vec3f(0.10, 0.09, 0.08), r > 0.8) * (0.8 + 0.4 * rnd(g.id, 85u));
        return mix(mineral, S.lithx[0].yzw, SAND_COAT);   // humus/clay-coated grains
    }
    // crumb (soil aggregate): matrix colour with variation
    return G.matrix.rgb * (0.75 + 0.5 * rnd(g.id, 86u));
}

fn kview(od: Oct) -> f32 {
    // interpolate K_sun over view elevation 25, 40, 60, 90 deg
    let e = degrees(G.lod.z);
    if (e <= 25.0) { return od.ksun.x; }
    if (e <= 40.0) { return mix(od.ksun.x, od.ksun.y, (e - 25.0) / 15.0); }
    if (e <= 60.0) { return mix(od.ksun.y, od.ksun.z, (e - 40.0) / 20.0); }
    return mix(od.ksun.z, od.ksun.w, min(1.0, (e - 60.0) / 30.0));
}

// Hierarchical composite: from the finest octave up, each octave is either
// point-sampled geometry (w = 1), its analytic aggregate (w = 0), or a blend.
// Returns albedo for sun (x3) and sky (x3) lighting.
fn composite(s: Surf, p: vec2f, foot: f32) -> array<vec3f, 2> {
    var rs = G.matrix.rgb;
    var rk = G.matrix.rgb;
    let n = G.iflags.x;
    let mode = G.imode.x;
    var top_alb = vec3f(0.0);
    var tvar = vec3f(0.0);
    if (s.top >= 0) { top_alb = grain_albedo(u32(s.top), s.g, p, foot); }
    for (var oi = 0; oi < i32(n); oi++) {
        let o = u32(i32(n) - 1 - oi);
        if (!active_oct(o)) { continue; }
        let od = S.oct[o];
        let w = wfoot(od.a.x, foot);
        if (w >= 1.0 && s.top != i32(o)) { continue; }   // resolved and not on top: point sample keeps R
        var ks = 1.0;
        var kk = 1.0;
        if (mode == 2u) { ks = od.kx.w; }
        if (mode == 3u) { ks = kview(od); kk = od.kx.x; }
        var f = od.a.w;
        if (mode == 0u) { f = 0.0; }
        let avs = ks * mix(rs, od.alb.rgb, f);
        let avk = kk * mix(rk, od.alb.rgb, f);
        var pts = rs;
        var ptk = rk;
        if (s.top == i32(o)) {
            pts = top_alb;
            ptk = top_alb;
            tvar *= (1.0 - w) * (1.0 - w);   // the top grain hides the finer octaves
        }
        // count fluctuation of this unresolved octave inside one footprint cell: the
        // covered fraction of a cell of side L has variance f (1 - f) A / L^2
        // (Boolean model, grains much smaller than L); stored as (alb - R)^2 f (1-f) A
        if (G.probe.z > 0.0 && w < 1.0) {
            let dlt = od.alb.rgb - rs;
            let ag = 0.27 * od.a.x * od.a.x;   // mean grain area of the octave (as in main.rs)
            tvar += (1.0 - w) * (1.0 - w) * dlt * dlt * (f * (1.0 - f) * ag);
        }
        rs = mix(avs, pts, w);
        rk = mix(avk, ptk, w);
    }
    if (G.probe.z > 0.0 && any(tvar > vec3f(0.0))) {
        // one uniform unit-variance draw per world cell of side L = 2^k >= footprint,
        // blended across the two levels around the footprint (no popping)
        let lf = log2(max(foot, 1e-7));
        let k0 = floor(lf) + 1.0;     // levels 2^k0 and 2^(k0+1), both >= footprint
        let fr = lf + 1.0 - k0;       // 0 -> all weight on 2^k0, 1 -> all on 2^(k0+1): continuous
        // per level: lognormal gain with mean exactly 1 and the Boolean-model variance
        // (counts of a few grains per cell are skewed: rare bright or dark grains, never
        // negative); the two levels are blended in linear, so the mean stays exact
        var g = vec3f(0.0);
        for (var j = 0; j < 2; j++) {
            let L = exp2(k0 + f32(j));
            let c = vec2i(floor(p / L));
            let h = hash4(G.iflags.y ^ 0x7A11u, c.x, c.y, u32(i32(k0) + j + 64));
            let n = (b8(h, 0u) + b8(h, 1u) + b8(h, 2u) - 1.5) * 2.0;   // about N(0, 1)
            let cv = G.probe.z * sqrt(tvar) / (L * max(rs, vec3f(1e-4)));
            let sl = sqrt(log(vec3f(1.0) + cv * cv));
            let wt = select(1.0 - fr, fr, j == 1);
            g += wt * exp(sl * n - 0.5 * sl * sl);
        }
        rs *= g;
        rk *= g;
    }
    return array<vec3f, 2>(rs, rk);
}

// ------------------------------------------------------------------ march ----
struct Hit { t: f32, ok: bool, steps: u32 };

fn march(ro: vec3f, rd: vec3f, pixang: f32) -> Hit {
    var t = 0.0;
    var tprev = 0.0;
    var hit = false;
    var steps = 0u;
    let lods = G.cam_fwd.w;
    let tmax = 1e4;
    let sa = max(-rd.z, 0.0);
    let kst = 1.0 / (sa + 3.0 * sqrt(max(1.0 - sa * sa, 0.0)) + 1e-3);
    for (var i = 0u; i < 160u; i++) {
        steps++;
        let p = ro + rd * t;
        let foot = max(t, 1e-7) * pixang * lods;
        var h = height(p.xy, foot, p.z);
        var dz = p.z - h;
        if (dz < 0.25 * foot) {
            // the early-out returns a bound, not H: confirm with an exact evaluation
            h = height(p.xy, foot, -1e9);
            dz = p.z - h;
            if (dz < 0.0) { hit = true; break; }
            if (dz < 0.25 * foot) { hit = true; tprev = t; break; }
        }
        tprev = t;
        t += max(dz * kst, 0.4 * foot);
        if (t > tmax) { break; }
    }
    if (!hit) {
        // iteration budget spent on a grazing ray that is still below the bound: the
        // surface is within a few steps, so accept the current point instead of sky
        if (t < tmax && rd.z < 0.0) { return Hit(t, true, steps); }
        return Hit(t, false, steps);
    }
    var a = tprev;
    var b = t;
    for (var k = 0u; k < 7u; k++) {
        let m = 0.5 * (a + b);
        let p = ro + rd * m;
        let foot = max(m, 1e-7) * pixang * lods;
        if (p.z - height(p.xy, foot, -1e9) < 0.0) { b = m; } else { a = m; }
    }
    return Hit(b, true, steps);
}

fn sun_vis(p: vec3f, n: vec3f, foot: f32) -> f32 {
    if ((G.iflags.z & FLAG_NO_SHADOW) != 0u) { return 1.0; }
    let l = G.sun.xyz;
    var t = 0.6 * foot;
    var vis = 1.0;
    let ns = u32(G.lod.w);
    let hmax = S.misc.w;
    for (var i = 0u; i < ns; i++) {
        let q = p + n * foot * 0.35 + l * t;
        let h = height(q.xy, foot, q.z);
        let dz = q.z - h;
        if (dz < -0.05 * foot) { return 0.0; }
        // binary: dz may be a conservative bound (early out), so no penumbra estimate from it
        t += max(dz * 0.7, 0.5 * foot);
        if (dz > hmax + 0.5 && t > 4.0) { break; }
    }
    return clamp(vis, 0.0, 1.0);
}

fn ambient_occ(p: vec3f, h0: f32, foot: f32) -> f32 {
    if ((G.iflags.z & FLAG_NO_AO) != 0u) { return 1.0; }
    var occ = 0.0;
    let rot = rnd(lowbias32(bitcast<u32>(p.x * 1e5) ^ bitcast<u32>(p.y * 1e5)), 3u) * 0.0;   // fixed directions (no noise)
    for (var k = 0u; k < 4u; k++) {
        let r = foot * select(6.0, 30.0, (k & 1u) == 1u);
        let a = (f32(k) + 0.5 + rot) * (PI * 0.5);
        let q = p.xy + r * vec2f(cos(a), sin(a));
        let dh = height(q, foot, -1e9) - h0;
        occ += clamp(dh / r, 0.0, 1.5);
    }
    return 1.0 / (1.0 + G.probe.w * occ);
}

fn shade(ro: vec3f, rd: vec3f, pixang: f32) -> vec3f {
    let hit = march(ro, rd, pixang);
    if (!hit.ok) { return vec3f(-1.0); }   // miss marker (sky)
    let p = ro + rd * hit.t;
    let lods = G.cam_fwd.w;
    let foot = max(hit.t, 1e-7) * pixang * lods;
    let s = surface(p.xy, foot);
    let e = foot;
    let hx = height(p.xy + vec2f(e, 0.0), foot, -1e9) - height(p.xy - vec2f(e, 0.0), foot, -1e9);
    let hy = height(p.xy + vec2f(0.0, e), foot, -1e9) - height(p.xy - vec2f(0.0, e), foot, -1e9);
    var n = normalize(vec3f(-hx / (2.0 * e), -hy / (2.0 * e), 1.0));
    let alb = composite(s, p.xy, foot);
    let fl = G.iflags.z;
    if ((fl & FLAG_ALBEDO_OUT) != 0u) { return alb[1]; }
    if ((fl & FLAG_COVER_OUT) != 0u) { return select(vec3f(0.0), vec3f(1.0), s.top >= 0); }
    let ps = vec3f(p.xy, s.h);
    var c = vec3f(0.0);
    if ((fl & FLAG_NO_SUN) == 0u) {
        let ndl = max(dot(n, G.sun.xyz), 0.0);
        var vis = 1.0;
        if (ndl > 0.0) { vis = sun_vis(ps, n, foot); }
        c += alb[0] * G.sun.w * ndl * vis * vec3f(1.0, 0.97, 0.92);
    }
    if ((fl & FLAG_NO_SKY) == 0u) {
        let ao = ambient_occ(ps, s.h, foot);
        c += alb[1] * G.sky.w * ao * (0.5 + 0.5 * n.z) * vec3f(0.82, 0.9, 1.0);
    }
    return c;
}

fn tonemap(c: vec3f) -> vec3f {
    let x = c * G.sky.x;
    // ACES fit (Narkowicz 2015), then sRGB encode
    let a = (x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14);
    let y = clamp(a, vec3f(0.0), vec3f(1.0));
    return select(1.055 * pow(y, vec3f(1.0 / 2.4)) - 0.055, y * 12.92, y <= vec3f(0.0031308));
}

@compute @workgroup_size(8, 8)
fn main_img(@builtin(global_invocation_id) gid: vec3u) {
    let w = u32(G.res.x);
    let h = u32(G.res.y);
    if (gid.x >= w || gid.y >= h) { return; }
    let spp = max(G.iflags.w, 1u);
    var acc = vec3f(0.0);
    let pixang = G.cam_pos.w;
    for (var sy = 0u; sy < spp; sy++) {
        for (var sx = 0u; sx < spp; sx++) {
            let jit = (vec2f(f32(sx), f32(sy)) + 0.5) / f32(spp);
            let ndc = vec2f((f32(gid.x) + jit.x) * G.res.z * 2.0 - 1.0, 1.0 - (f32(gid.y) + jit.y) * G.res.w * 2.0);
            let rd = normalize(G.cam_fwd.xyz + ndc.x * G.cam_right.w * G.cam_right.xyz + ndc.y * G.cam_up.w * G.cam_up.xyz);
            acc += shade(G.cam_pos.xyz, rd, pixang / f32(spp));
        }
    }
    acc /= f32(spp * spp);
    var outc: vec4f;
    if (G.imode.w == 1u) {
        // linear float output for measurements; alpha 0 marks sky
        let miss = acc.x < 0.0;
        probe_out[gid.y * w + gid.x] = select(vec4f(acc, 1.0), vec4f(0.0), miss);
        outc = vec4f(0.0);
    } else {
        let sky = vec3f(0.5, 0.6, 0.8) * G.sun.w * 0.25;
        outc = vec4f(tonemap(select(acc, sky, acc.x < 0.0)), 1.0);
    }
    textureStore(out_img, vec2i(gid.xy), outc);
}

// Probe: heights (and top octave) on a grid, for spectra, target placement and determinism.
@compute @workgroup_size(64)
fn main_probe(@builtin(global_invocation_id) gid: vec3u) {
    let n = u32(G.probe.w);
    if (gid.x >= n * n) { return; }
    let ix = gid.x % n;
    let iy = gid.x / n;
    let p = vec2f(G.probe.x + f32(ix) * G.probe.z, G.probe.y + f32(iy) * G.probe.z);
    let foot = G.probe.z * G.cam_fwd.w;
    let s = surface(p, foot);
    probe_out[gid.x] = vec4f(s.h, f32(s.top), bitcast<f32>(s.g.id), 0.0);
}
