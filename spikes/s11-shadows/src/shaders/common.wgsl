// S11 shared WGSL: frame uniforms, integer-lattice height field, hashes, contact shadows.
// Mirrors src/world.rs (height function) exactly in operation order.

fn pcg2d(v0: vec2<u32>) -> vec2<u32> {
    var v = v0 * 1664525u + 1013904223u;
    v.x += v.y * 1664525u;
    v.y += v.x * 1664525u;
    v = v ^ (v >> vec2<u32>(16u));
    v.x += v.y * 1664525u;
    v.y += v.x * 1664525u;
    v = v ^ (v >> vec2<u32>(16u));
    return v;
}

fn pcg3d(v0: vec3<u32>) -> vec3<u32> {
    var v = v0 * 1664525u + 1013904223u;
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    v = v ^ (v >> vec3<u32>(16u));
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    return v;
}

fn u01(h: u32) -> f32 {
    return f32(h >> 8u) * (1.0 / 16777216.0);
}

fn grad8(h: u32) -> vec2<f32> {
    switch (h & 7u) {
        case 0u: { return vec2<f32>(1.0, 0.0); }
        case 1u: { return vec2<f32>(-1.0, 0.0); }
        case 2u: { return vec2<f32>(0.0, 1.0); }
        case 3u: { return vec2<f32>(0.0, -1.0); }
        case 4u: { return vec2<f32>(0.70710678, 0.70710678); }
        case 5u: { return vec2<f32>(-0.70710678, 0.70710678); }
        case 6u: { return vec2<f32>(0.70710678, -0.70710678); }
        default: { return vec2<f32>(-0.70710678, -0.70710678); }
    }
}

fn corner(cx: i32, cy: i32, k: u32) -> vec2<f32> {
    let h = pcg2d(vec2<u32>(bitcast<u32>(cx) ^ (k * 0x9E3779B9u), bitcast<u32>(cy) + k * 0x85EBCA6Bu));
    return grad8(h.x);
}

fn fade(t: f32) -> f32 {
    return t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
}

// Gradient noise of octave k (wavelength 2^k units of 1/128 m) at integer position (ix, iy)
// plus a fraction (fx, fy) in units.
fn gnoise(ix: i32, iy: i32, fx: f32, fy: f32, k: u32) -> f32 {
    let cx = ix >> k;
    let cy = iy >> k;
    let inv = 1.0 / f32(1u << k);
    let sx = (f32(ix - (cx << k)) + fx) * inv;
    let sy = (f32(iy - (cy << k)) + fy) * inv;
    let g00 = corner(cx, cy, k);
    let g10 = corner(cx + 1, cy, k);
    let g01 = corner(cx, cy + 1, k);
    let g11 = corner(cx + 1, cy + 1, k);
    let n00 = g00.x * sx + g00.y * sy;
    let n10 = g10.x * (sx - 1.0) + g10.y * sy;
    let n01 = g01.x * sx + g01.y * (sy - 1.0);
    let n11 = g11.x * (sx - 1.0) + g11.y * (sy - 1.0);
    let u = fade(sx);
    let v = fade(sy);
    let a = n00 + (n10 - n00) * u;
    let b = n01 + (n11 - n01) * u;
    return a + (b - a) * v;
}

// Height (m) at units (ix + fx, iy + fy). Octaves k = 5..20: wavelengths 0.25 m to 8192 m.
fn height(ix: i32, iy: i32, fx: f32, fy: f32) -> f32 {
    var h = 0.0;
    for (var k = 5u; k <= 20u; k++) {
        let lambda = f32(1u << k) * (1.0 / 128.0);
        var a = 0.05;
        if (k >= 16u) {
            a = 0.12;
        }
        h += lambda * a * gnoise(ix, iy, fx, fy, k);
    }
    return h;
}

