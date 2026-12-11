// S9 shared header: uniforms, geometry, atmosphere stand-in, cloud density.
// Camera-relative f32 everywhere; the CPU reduces camera position modulo each
// noise period in f64 (u.off) so precision does not degrade at Earth radius.

struct U {
    right: vec4f, up: vec4f, fwd: vec4f,
    pright: vec4f, pup: vec4f, pfwd: vec4f,
    cam: vec4f,     // xyz camera ECEF (f32, only for lat/lon), w radius
    zen: vec4f,     // xyz local up at camera, w altitude above ground (m)
    sun: vec4f,     // xyz unit sun direction, w sun irradiance
    pdelta: vec4f,  // xyz cur - prev camera position (m), w history valid
    view: vec4f,    // tan(fov_y / 2), aspect, D_near (m), frame index
    ctl: vec4f,     // temporal alpha, mode (0 temporal, 1 accumulate, 2 none), n_far, n_near
    res: vec4f,     // march w, h, full w, h
    misc: vec4f,    // exposure, accumulation index, pixel angle at march res (rad), light samples
    ms: vec4f,      // Wrenninge a, b, c, octave count
    off: array<vec4f, 5>,   // xyz frac(rot_k * cam / P_k), w P_k
    rot: array<vec4f, 15>,  // rows of the 5 octave rotations
    thr: array<vec4f, 48>,  // coverage threshold tables, 3 x 64
    means: vec4f,           // mean of coverage noise, erosion 1, erosion 2
};

@group(0) @binding(0) var<uniform> u: U;

const PI: f32 = 3.14159265;
const R_E: f32 = 6371000.0;
const SHELL_BOT: f32 = 300.0;
const SHELL_TOP: f32 = 9000.0;
const ATM_TOP: f32 = 100000.0;
const SOFT: f32 = 0.06;
const AMP: vec3f = vec3f(0.55, 0.30, 0.15);
// atmosphere stand-in (Bruneton 2017 / Hillaire 2020 constants)
const BR: vec3f = vec3f(5.802e-6, 13.558e-6, 33.1e-6);
const HR: f32 = 8000.0;
const BMS: f32 = 3.996e-6;
const BME: f32 = 4.44e-6;
const HM: f32 = 1200.0;

fn ray_dir(uv: vec2f) -> vec3f {
    let ndc = vec2f(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    return normalize(u.fwd.xyz + ndc.x * u.view.x * u.view.y * u.right.xyz + ndc.y * u.view.x * u.up.xyz);
}

// Roots of |cam + t dir| = R_E + zs, cancellation-free. (t_near, t_far, hit)
fn sphere_roots(mu: f32, zs: f32) -> vec3f {
    let h = u.zen.w;
    let rc = R_E + h;
    let b = rc * mu;
    let c = (h - zs) * (2.0 * R_E + h + zs);
    let disc = b * b - c;
    if (disc < 0.0) { return vec3f(0.0, 0.0, 0.0); }
    let sq = sqrt(disc);
    let q = -(b + select(-sq, sq, b >= 0.0));
    let t1 = q;
    let t2 = select(c / q, -b, abs(q) < 1e-6);
    return vec3f(min(t1, t2), max(t1, t2), 1.0);
}

// Height above the ground sphere of the camera-relative point p.
fn height(p: vec3f) -> f32 {
    let h = u.zen.w;
    let rc = R_E + h;
    let pz = dot(p, u.zen.xyz);
    let num = h * (2.0 * R_E + h) + 2.0 * rc * pz + dot(p, p);
    let r = sqrt(max(rc * rc + 2.0 * rc * pz + dot(p, p), 0.0));
    return num / (r + R_E);
}

fn local_up(p: vec3f) -> vec3f {
    return normalize(u.cam.xyz + p);
}

// ---- atmosphere stand-in: transmittance LUT (CPU-integrated) + analytic sky light ----

@group(0) @binding(4) var tr_t: texture_2d<f32>;
@group(0) @binding(6) var s_clamp: sampler;

fn sun_transmittance(h: f32, mu_s: f32) -> vec3f {
    let x = sqrt(clamp(h / ATM_TOP, 0.0, 1.0));
    let y = mu_s * 0.5 + 0.5;
    return textureSampleLevel(tr_t, s_clamp, vec2f(x, y), 0.0).rgb;
}

fn hg(c: f32, g: f32) -> f32 {
    let g2 = g * g;
    return (1.0 - g2) / (4.0 * PI * pow(max(1.0 + g2 - 2.0 * g * c, 1e-4), 1.5));
}

// Single scattering of the clear air along dir over [0, tmax] (n steps).
// Returns in-scattered radiance (rgb) and mean transmittance (a).
fn air(dir: vec3f, tmax: f32, n: i32) -> vec4f {
    let top = sphere_roots(dot(dir, u.zen.xyz), ATM_TOP);
    var ta = 0.0;
    var tb = tmax;
    if (u.zen.w > ATM_TOP) {
        if (top.z < 0.5 || top.y < 0.0) { return vec4f(0.0, 0.0, 0.0, 1.0); }
        ta = max(top.x, 0.0);
        tb = min(tb, top.y);
    } else if (top.z > 0.5) {
        tb = min(tb, top.y);
    }
    if (tb <= ta) { return vec4f(0.0, 0.0, 0.0, 1.0); }
    let dt = (tb - ta) / f32(n);
    let c = dot(dir, u.sun.xyz);
    let pr = 3.0 / (16.0 * PI) * (1.0 + c * c);
    let pm = hg(c, 0.8);
    var tau = vec3f(0.0);
    var L = vec3f(0.0);
    for (var i = 0; i < n; i++) {
        let t = ta + (f32(i) + 0.5) * dt;
        let p = dir * t;
        let h = max(height(p), 0.0);
        let dr = exp(-h / HR);
        let dm = exp(-h / HM);
        let ext = BR * dr + BME * dm;
        let ts = sun_transmittance(h, dot(local_up(p), u.sun.xyz));
        let tv = exp(-(tau + 0.5 * ext * dt));
        L += tv * ts * (BR * dr * pr + BMS * dm * pm) * dt;
        tau += ext * dt;
    }
    let T = exp(-tau);
    return vec4f(L * u.sun.w, dot(T, vec3f(0.2126, 0.7152, 0.0722)));
}

// ---- cloud density ----

@group(0) @binding(1) var shape_t: texture_3d<f32>;
@group(0) @binding(2) var detail_t: texture_3d<f32>;
@group(0) @binding(3) var wx_t: texture_2d<f32>;
@group(0) @binding(5) var s_rep: sampler;

fn oct_uvw(k: u32, p: vec3f) -> vec3f {
    let q = vec3f(dot(u.rot[3u * k].xyz, p), dot(u.rot[3u * k + 1u].xyz, p), dot(u.rot[3u * k + 2u].xyz, p));
    return u.off[k].xyz + q / u.off[k].w;
}

// octave included when its wavelength exceeds 2 x footprint, faded in over one octave
fn fadew(lambda: f32, fp: f32) -> f32 {
    return clamp(lambda / (2.0 * fp) - 1.0, 0.0, 1.0);
}

fn thr_at(s: u32, f: f32) -> f32 {
    let x = clamp(f, 0.0, 1.0) * 63.0;
    let i = min(u32(x), 62u);
    let fr = x - f32(i);
    let j = s * 64u + i;
    let a = u.thr[j >> 2u][j & 3u];
    let b = u.thr[(j + 1u) >> 2u][(j + 1u) & 3u];
    return mix(a, b, fr);
}

fn weather(p: vec3f) -> vec4f {
    let n = local_up(p);
    let lat = asin(clamp(n.z, -1.0, 1.0));
    let lon = atan2(n.y, n.x);
    return textureSampleLevel(wx_t, s_rep, vec2f(lon / (2.0 * PI) + 0.5, clamp(0.5 - lat / PI, 0.0007, 0.9993)), 0.0);
}

struct Col { cover: f32, ty: f32, base: f32, thick: f32 };

fn col_of(w: vec4f) -> Col {
    return Col(w.r, w.g, w.b * 6000.0, w.a * 8000.0);
}

// Normalized density [0, 1] at camera-relative p, height z, footprint fp (m).
// cheap = true skips work once the coverage upper bound says "empty".
fn density(p: vec3f, z: f32, c: Col, fp: f32) -> f32 {
    if (z < c.base || z > c.base + c.thick || c.cover < 0.004) { return 0.0; }
    let m = u.means.x;
    let w2 = fadew(u.off[1].w * 0.25, fp);
    let w3 = fadew(u.off[2].w * 0.25, fp);
    let n1 = textureSampleLevel(shape_t, s_rep, oct_uvw(0u, p), 0.0).r;
    var n2 = m;
    if (w2 > 0.0) { n2 = mix(m, textureSampleLevel(shape_t, s_rep, oct_uvw(1u, p), 0.0).r, w2); }
    let part = AMP.x * n1 + AMP.y * n2;
    var thr: f32;
    if (w3 > 0.0) { thr = mix(thr_at(1u, c.cover), thr_at(2u, c.cover), w3); }
    else { thr = mix(thr_at(0u, c.cover), thr_at(1u, c.cover), w2); }
    // empty-space skip: upper bound over the unfetched octave
    if (part + AMP.z * (w3 + (1.0 - w3) * m) <= thr) { return 0.0; }
    var n3 = m;
    if (w3 > 0.0) { n3 = mix(m, textureSampleLevel(shape_t, s_rep, oct_uvw(2u, p), 0.0).r, w3); }
    let dc = clamp((part + AMP.z * n3 - thr) / SOFT, 0.0, 1.0);
    if (dc <= 0.0) { return 0.0; }
    let h = (z - c.base) / c.thick;
    let strat = clamp(h / 0.15, 0.0, 1.0) * clamp((1.0 - h) / 0.2, 0.0, 1.0);
    let cu = clamp(h / 0.08, 0.0, 1.0) * clamp((sqrt(dc) * 1.1 - h) / 0.25, 0.0, 1.0);
    let d0 = dc * mix(strat, cu, c.ty);
    if (d0 <= 0.0) { return 0.0; }
    let we1 = fadew(u.off[3].w * 0.25, fp);
    let we2 = fadew(u.off[4].w * 0.25, fp);
    var e1 = u.means.y;
    if (we1 > 0.0) {
        let s = textureSampleLevel(shape_t, s_rep, oct_uvw(3u, p), 0.0);
        e1 = mix(e1, 0.625 * s.g + 0.25 * s.b + 0.125 * s.a, we1);
    }
    var e2 = u.means.z;
    if (we2 > 0.0) {
        let s = textureSampleLevel(detail_t, s_rep, oct_uvw(4u, p), 0.0);
        e2 = mix(e2, 0.625 * s.r + 0.25 * s.g + 0.125 * s.b, we2);
    }
    let ke = (0.35 + 0.2 * c.ty) * (0.7 * e1 + 0.3 * e2);
    return clamp((d0 - ke) / (1.0 - ke), 0.0, 1.0);
}

fn sigma_max(c: Col) -> f32 {
    return 0.03 + 0.02 * c.ty;
}
