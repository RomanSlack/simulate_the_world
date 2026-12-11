// S9 passes. Each entry point is compiled from (common.wgsl + this file) with
// only its own section enabled by the Rust side (string split on "//@pass").

//@pass bg
// Background: planet (flat albedo) and clear sky with the atmosphere stand-in.
// Not part of the clouds budget; timed separately.
@group(0) @binding(10) var bg_o: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8)
fn bg(@builtin(global_invocation_id) id: vec3u) {
    if (f32(id.x) >= u.res.z || f32(id.y) >= u.res.w) { return; }
    let uv = (vec2f(id.xy) + 0.5) / u.res.zw;
    let dir = ray_dir(uv);
    let g = sphere_roots(dot(dir, u.zen.xyz), 0.0);
    var col = vec3f(0.0);
    var tmax = 1e12;
    if (g.z > 0.5 && g.x > 0.0) {
        tmax = g.x;
        let p = dir * g.x;
        let n = local_up(p);
        let mu = dot(n, u.sun.xyz);
        let ts = sun_transmittance(0.0, mu);
        let alb = vec3f(0.16, 0.15, 0.11);
        let amb = vec3f(0.30, 0.45, 0.75) * 0.25 * clamp(mu * 2.0 + 0.2, 0.0, 1.0);
        col = alb * u.sun.w * (ts * max(mu, 0.0) + amb) / PI;
    } else if (dot(dir, u.sun.xyz) > 0.99999) {
        col = vec3f(40.0) * sun_transmittance(u.zen.w, dot(u.zen.xyz, u.sun.xyz));
    }
    let a = air(dir, tmax, 16);
    // a.a is luminance-weighted transmittance; good enough for the stand-in
    col = col * a.a + a.rgb;
    textureStore(bg_o, id.xy, vec4f(col, 1.0));
}

//@pass march
@group(0) @binding(7) var far_o: texture_storage_2d<rgba16float, write>;
@group(0) @binding(8) var near_o: texture_storage_2d<rgba16float, write>;
@group(0) @binding(9) var dep_o: texture_storage_2d<rg32float, write>;

struct Seg { L: vec3f, T: f32, dsum: f32, wsum: f32, steps: f32 };

fn light(p: vec3f, z: f32, c: Col, fp: f32, cos_s: f32, smax: f32) -> vec3f {
    // sun transmittance through cloud: exponentially spaced samples toward the sun
    let nl = select(2, i32(u.misc.w), fp < 1000.0);
    let base = max(30.0, fp);
    var tau = 0.0;
    var dist = 0.0;
    var ds = base;
    for (var k = 0; k < nl; k++) {
        let q = p + u.sun.xyz * (dist + 0.5 * ds);
        let zq = height(q);
        tau += density(q, zq, c, max(fp, ds)) * smax * ds;
        dist += ds;
        ds *= 2.0;
    }
    let up = local_up(p);
    let mu_s = dot(up, u.sun.xyz);
    let sun = u.sun.w * sun_transmittance(z, mu_s);
    // Wrenninge multiple-scattering octaves
    var a = 1.0;
    var b = 1.0;
    var cc = 1.0;
    var ms = 0.0;
    for (var n = 0; n < i32(u.ms.w); n++) {
        let g = 0.8 * cc;
        let ph = 0.75 * hg(cos_s, g) + 0.25 * hg(cos_s, -0.3 * cc);
        ms += a * ph * exp(-b * tau);
        a *= u.ms.x;
        b *= u.ms.y;
        cc *= u.ms.z;
    }
    let h01 = clamp((z - c.base) / c.thick, 0.0, 1.0);
    let sky = vec3f(0.30, 0.45, 0.75) * 0.25 * clamp(mu_s * 2.0 + 0.2, 0.0, 1.0);
    let ground = vec3f(0.16, 0.15, 0.11) * max(mu_s, 0.0) * 0.5;
    let amb = u.sun.w * mix(ground + sky * 0.5, sky, h01) / (4.0 * PI);
    return sun * ms + amb;
}

fn tmap(x: f32, ta: f32, len: f32, k: f32, ek: f32) -> f32 {
    if (k < 1e-3) { return ta + len * x; }
    return ta + len * (exp(k * x) - 1.0) / ek;
}

fn march_seg(dir: vec3f, ta: f32, tb: f32, nmax: f32, j: f32) -> Seg {
    var s = Seg(vec3f(0.0), 1.0, 0.0, 0.0, 0.0);
    if (tb <= ta) { return s; }
    let len = tb - ta;
    let pa = u.misc.z;
    // step about one footprint, at least 4 and at most nmax steps
    let n = clamp(ceil(len / max(max(ta, 1.0) * pa, 1.0)), 4.0, nmax);
    let base = max(ta, 50.0);
    let k = log(1.0 + len / base);
    let ek = len / base;
    let cos_s = dot(dir, u.sun.xyz);
    var c = Col(0.0, 0.0, 0.0, 0.0);
    var c_at = -1e30;
    for (var i = 0.0; i < n; i += 1.0) {
        let t0 = tmap(i / n, ta, len, k, ek);
        let t1 = tmap((i + 1.0) / n, ta, len, k, ek);
        let t = mix(t0, t1, j);
        let dt = t1 - t0;
        let p = dir * t;
        let z = height(p);
        s.steps += 1.0;
        if (z < SHELL_BOT || z > SHELL_TOP) { continue; }
        // weather column: refetch when the ray has moved more than 2 km
        if (abs(t - c_at) > 2000.0) { c = col_of(weather(p)); c_at = t; }
        let fp = t * pa;
        let d = density(p, z, c, fp);
        if (d <= 0.0) { continue; }
        let smax = sigma_max(c);
        let sig = smax * d;
        let li = light(p, z, c, fp, cos_s, smax);
        let tr = exp(-sig * dt);
        let w = s.T * (1.0 - tr);
        s.L += li * w;
        s.dsum += t * w;
        s.wsum += w;
        s.T *= tr;
        if (s.T < 0.01) { break; }
    }
    return s;
}

@compute @workgroup_size(8, 8)
fn march(@builtin(global_invocation_id) id: vec3u) {
    if (f32(id.x) >= u.res.x || f32(id.y) >= u.res.y) { return; }
    let uv = (vec2f(id.xy) + 0.5) / u.res.xy;
    let dir = ray_dir(uv);
    let mu = dot(dir, u.zen.xyz);
    let h = u.zen.w;
    let top = sphere_roots(mu, SHELL_TOP);
    let bot = sphere_roots(mu, SHELL_BOT);
    let gnd = sphere_roots(mu, 0.0);
    var ta = 0.0;
    var tb = -1.0;
    if (h > SHELL_TOP) {
        if (top.z > 0.5 && top.y > 0.0) {
            ta = max(top.x, 0.0);
            tb = select(top.y, bot.x, bot.z > 0.5 && bot.x > 0.0);
        }
    } else if (h >= SHELL_BOT) {
        tb = select(top.y, bot.x, bot.z > 0.5 && bot.x > 0.0);
    } else {
        // below the layer: up through it unless the ray hits the ground first
        if (!(gnd.z > 0.5 && gnd.x > 0.0)) {
            ta = bot.y;
            tb = top.y;
        }
    }
    // interleaved gradient noise, golden-ratio step per frame
    let j = fract(52.9829189 * fract(0.06711056 * f32(id.x) + 0.00583715 * f32(id.y)) + 0.61803399 * u.view.w);
    let dn = u.view.z;
    let nr = march_seg(dir, ta, min(tb, dn), u.ctl.w, j);
    let fr = march_seg(dir, max(ta, dn), tb, u.ctl.z, j);
    textureStore(near_o, id.xy, vec4f(nr.L, nr.T));
    textureStore(far_o, id.xy, vec4f(fr.L, fr.T));
    let df = select(1e30, fr.dsum / fr.wsum, fr.wsum > 1e-4);
    let dnr = select(1e30, nr.dsum / nr.wsum, nr.wsum > 1e-4);
    textureStore(dep_o, id.xy, vec4f(df, dnr, nr.steps + fr.steps, 0.0));
}

//@pass reconstruct
@group(0) @binding(7) var far_c: texture_2d<f32>;
@group(0) @binding(8) var near_c: texture_2d<f32>;
@group(0) @binding(9) var dep_c: texture_2d<f32>;
@group(0) @binding(11) var hist_in: texture_2d<f32>;
@group(0) @binding(12) var hist_o: texture_storage_2d<rgba16float, write>;
@group(0) @binding(13) var rad_o: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8)
fn reconstruct(@builtin(global_invocation_id) id: vec3u) {
    if (f32(id.x) >= u.res.x || f32(id.y) >= u.res.y) { return; }
    let px = vec2i(id.xy);
    let cur = textureLoad(far_c, px, 0);
    let dep = textureLoad(dep_c, px, 0).xy;
    let uv = (vec2f(id.xy) + 0.5) / u.res.xy;
    let dir = ray_dir(uv);
    var acc = cur;
    let mode = u.ctl.y;
    if (mode > 0.5 && mode < 1.5) {
        acc = mix(textureLoad(hist_in, px, 0), cur, 1.0 / (u.misc.y + 1.0));
    } else if (mode < 0.5 && u.pdelta.w > 0.5) {
        var q = dir;
        if (dep.x < 1e29) { q = dir * dep.x + u.pdelta.xyz; }
        let zc = dot(q, u.pfwd.xyz);
        if (zc > 0.0) {
            let ndc = vec2f(dot(q, u.pright.xyz) / (zc * u.view.x * u.view.y), dot(q, u.pup.xyz) / (zc * u.view.x));
            let puv = vec2f(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
            if (all(puv >= vec2f(0.0)) && all(puv <= vec2f(1.0))) {
                var hcol = textureSampleLevel(hist_in, s_clamp, puv, 0.0);
                var mn = cur;
                var mx = cur;
                let lim = vec2i(u.res.xy) - 1;
                for (var dy = -1; dy <= 1; dy++) {
                    for (var dx = -1; dx <= 1; dx++) {
                        let c = textureLoad(far_c, clamp(px + vec2i(dx, dy), vec2i(0), lim), 0);
                        mn = min(mn, c);
                        mx = max(mx, c);
                    }
                }
                hcol = clamp(hcol, mn, mx);
                acc = mix(hcol, cur, u.ctl.x);
            }
        }
    }
    textureStore(hist_o, px, acc);
    let nr = textureLoad(near_c, px, 0);
    var L = nr.rgb + nr.a * acc.rgb;
    let T = nr.a * acc.a;
    if (T < 0.999) {
        let d = select(dep.x, dep.y, nr.a < 0.5);
        if (d < 1e29) {
            let a = air(dir, d, 6);
            L = L * a.a + a.rgb * (1.0 - T);
        }
    }
    textureStore(rad_o, px, vec4f(L, T));
}

//@pass composite
@group(0) @binding(7) var rad_t: texture_2d<f32>;
@group(0) @binding(8) var bg_t: texture_2d<f32>;
@group(0) @binding(9) var out_o: texture_storage_2d<rgba8unorm, write>;

fn aces(x: vec3f) -> vec3f {
    return clamp(x * (2.51 * x + 0.03) / (x * (2.43 * x + 0.59) + 0.14), vec3f(0.0), vec3f(1.0));
}

fn srgb(c: vec3f) -> vec3f {
    return select(1.055 * pow(c, vec3f(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3f(0.0031308));
}

@compute @workgroup_size(8, 8)
fn composite(@builtin(global_invocation_id) id: vec3u) {
    if (f32(id.x) >= u.res.z || f32(id.y) >= u.res.w) { return; }
    let uv = (vec2f(id.xy) + 0.5) / u.res.zw;
    let c = textureSampleLevel(rad_t, s_clamp, uv, 0.0);
    let bg = textureLoad(bg_t, vec2i(id.xy), 0).rgb;
    let col = (bg * c.a + c.rgb) * u.misc.x;
    textureStore(out_o, id.xy, vec4f(srgb(aces(col)), 1.0));
}
