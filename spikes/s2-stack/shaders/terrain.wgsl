// Spike S2: hand-written WGSL baseline of shaders/terrain.slang.
// Same algorithm, same operation order. See terrain.slang for comments.

struct Params {
    origin: vec2<i32>,
    seed: u32,
    size: u32,
}

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read_write> heights: array<f32>;

const OCTAVES: u32 = 8u;
const BASE_SHIFT: u32 = 10u;

fn hash3(x: u32, y: u32, s: u32) -> u32 {
    var h = (x * 0x8da6b343u) ^ (y * 0xd8163841u) ^ (s * 0xcb1ab31fu);
    h ^= h >> 16u;
    h *= 0x7feb352du;
    h ^= h >> 15u;
    h *= 0x846ca68bu;
    h ^= h >> 16u;
    return h;
}

fn gradient(h: u32) -> vec2<f32> {
    return vec2<f32>(f32(h & 0xffffu), f32(h >> 16u)) * (1.0 / 32767.5) - 1.0;
}

fn corner(cell: vec2<i32>, offs: vec2<i32>, f: vec2<f32>, seed: u32) -> f32 {
    let c = cell + offs;
    let g = gradient(hash3(bitcast<u32>(c.x), bitcast<u32>(c.y), seed));
    return dot(g, f - vec2<f32>(offs));
}

fn gradient_noise(cell: vec2<i32>, f: vec2<f32>, seed: u32) -> f32 {
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let n00 = corner(cell, vec2<i32>(0, 0), f, seed);
    let n10 = corner(cell, vec2<i32>(1, 0), f, seed);
    let n01 = corner(cell, vec2<i32>(0, 1), f, seed);
    let n11 = corner(cell, vec2<i32>(1, 1), f, seed);
    let nx0 = n00 + (n10 - n00) * u.x;
    let nx1 = n01 + (n11 - n01) * u.x;
    return nx0 + (nx1 - nx0) * u.y;
}

@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= params.size || id.y >= params.size) {
        return;
    }
    let p = params.origin + vec2<i32>(id.xy);
    var h = 0.0;
    var amp = 1.0;
    for (var o = 0u; o < OCTAVES; o++) {
        let shift = BASE_SHIFT - o;
        let period = 1i << shift;
        let cell = p >> vec2<u32>(shift); // arithmetic shift on i32 = floor division
        let f = vec2<f32>(p & vec2<i32>(period - 1)) / f32(period);
        h += amp * gradient_noise(cell, f, params.seed + o);
        amp *= 0.5;
    }
    heights[id.y * params.size + id.x] = h * 1500.0;
}
