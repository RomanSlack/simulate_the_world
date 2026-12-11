// Shared integer-lattice terrain height (identical to spike S1's generate.wgsl).
//
// Coordinates: integer "finest units" of 1/64 m (level 20 cell = 16384 / 2^20 m).
// Root tile = 8 cells of 16384 m = 131,072 m. A node at level L has 8x8 quads
// with cell size 2^(20-L) finest units. Noise octave o has wavelength
// 2^(23-o) finest units, so lattice coordinates are exact integer shifts.

const FINEST_M: f32 = 0.015625;
const MAX_LEVEL: u32 = 20u;
const N_OCT: u32 = 23u;

fn hash(x: u32, y: u32, o: u32) -> u32 {
    var h = (x * 0x8da6b343u) ^ (y * 0xd8163841u) ^ (o * 0xcb1ab31fu);
    h = (h ^ (h >> 16u)) * 0x7feb352du;
    h = (h ^ (h >> 15u)) * 0x846ca68bu;
    return h ^ (h >> 16u);
}

fn grad(h: u32, f: vec2<f32>) -> f32 {
    switch (h & 7u) {
        case 0u: { return f.x + f.y; }
        case 1u: { return f.x - f.y; }
        case 2u: { return -f.x + f.y; }
        case 3u: { return -f.x - f.y; }
        case 4u: { return f.x * 1.4142; }
        case 5u: { return -f.x * 1.4142; }
        case 6u: { return f.y * 1.4142; }
        default: { return -f.y * 1.4142; }
    }
}

fn fade(t: vec2<f32>) -> vec2<f32> { return t * t * t * (t * (t * 6.0 - 15.0) + 10.0); }

fn noise(X: u32, Y: u32, o: u32) -> f32 {
    let s = 23u - o;
    let ix = X >> s;
    let iy = Y >> s;
    let mask = (1u << s) - 1u;
    let inv = 1.0 / f32(1u << s);
    let f = vec2<f32>(f32(X & mask) * inv, f32(Y & mask) * inv);
    let u = fade(f);
    let a = grad(hash(ix, iy, o), f);
    let b = grad(hash(ix + 1u, iy, o), f - vec2<f32>(1.0, 0.0));
    let c = grad(hash(ix, iy + 1u, o), f - vec2<f32>(0.0, 1.0));
    let d = grad(hash(ix + 1u, iy + 1u, o), f - vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn amp(o: u32) -> f32 {
    return 900.0 * exp2(-abs(f32(o) - 3.0));
}

// Height in metres from the octaves a node at `level` can represent (o <= level + 2).
fn height(X: u32, Y: u32, level: u32) -> f32 {
    let n_oct = min(level + 3u, N_OCT);
    var h = 0.0;
    for (var o = 0u; o < n_oct; o++) {
        var n = noise(X, Y, o);
        if (o >= 2u && o <= 7u) { n = 0.55 - abs(n); }
        h += amp(o) * n;
    }
    return h;
}

// Amplitude of the octaves a node at this level leaves out (bounds slack).
fn slack(level: u32) -> f32 {
    var s = 0.0;
    for (var o = min(level + 3u, N_OCT); o < N_OCT; o++) { s += amp(o); }
    return s;
}
