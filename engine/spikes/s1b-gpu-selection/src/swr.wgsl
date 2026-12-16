// S1b part 2: compute rasterizer for tiny triangles into a 64-bit visibility
// buffer (depth bits high, cluster/triangle id low, atomicMax with reversed Z),
// then a full-screen resolve that shades visible software-rasterized pixels and
// composites them against the hardware depth buffer via frag_depth.

const W: u32 = 1920u;
const H: u32 = 1080u;
const MAX_INST: u32 = 262144u;
const SUB: i32 = 256;      // subpixel steps per pixel (8 bits)
const MAX_BB: i32 = 64;    // larger triangles are dropped and counted

struct PoolVertex { p: vec4<f32>, n: vec4<f32> };
struct Frame { view_proj: mat4x4<f32>, sun: vec4<f32>, params: vec4<f32>, inv_view_proj: mat4x4<f32> };
struct Inst { offset: vec4<f32>, info: vec4<f32> };

@group(0) @binding(0) var<uniform> fr: Frame;
@group(0) @binding(1) var<storage, read> rpool: array<PoolVertex>;
@group(0) @binding(2) var<storage, read> sw_inst: array<Inst>;
@group(0) @binding(3) var<storage, read> sw_args: array<u32, 4>;
@group(0) @binding(4) var<storage, read_write> vis: array<atomic<u64>>;
@group(0) @binding(5) var<storage, read_write> stats: array<atomic<u32>, 4>;
// Clear and resolve view the same buffer without atomics.
@group(0) @binding(6) var<storage, read_write> vis_clear: array<vec2<u32>>;
@group(0) @binding(7) var<storage, read> vis_read: array<vec2<u32>>;

@compute @workgroup_size(256)
fn clear(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>) {
    let i = gid.y * nwg.x * 256u + gid.x;
    if (i < W * H) { vis_clear[i] = vec2<u32>(0u, 0u); }
}

var<workgroup> sp: array<vec3<f32>, 81>;
var<workgroup> wn: u32;

fn tri_idx(t: u32) -> vec3<u32> {
    let q = t >> 1u;
    let a = (q >> 3u) * 9u + (q & 7u);
    if ((t & 1u) == 0u) { return vec3<u32>(a, a + 1u, a + 10u); }
    return vec3<u32>(a, a + 10u, a + 9u);
}

fn edge(a: vec2<i32>, b: vec2<i32>, p: vec2<i32>) -> i32 {
    return (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
}

// Antisymmetric tie rule: exactly one of (a->b) and (b->a) owns pixels on the edge.
fn owns(a: vec2<i32>, b: vec2<i32>) -> bool {
    let d = b - a;
    return d.y > 0 || (d.y == 0 && d.x < 0);
}

fn raster_tri(s0: vec3<f32>, s1i: vec3<f32>, s2i: vec3<f32>, id: u32) {
    var s1 = s1i;
    var s2 = s2i;
    // Fixed point relative to v0 keeps edge products inside i32 for small triangles.
    let o = vec2<i32>(round(s0.xy * f32(SUB)));
    var b = vec2<i32>(round(s1.xy * f32(SUB))) - o;
    var c = vec2<i32>(round(s2.xy * f32(SUB))) - o;
    let a = vec2<i32>(0, 0);
    let mn = min(a, min(b, c));
    let mx = max(a, max(b, c));
    if (mx.x - mn.x > MAX_BB * SUB || mx.y - mn.y > MAX_BB * SUB) {
        atomicAdd(&stats[0], 1u);
        return;
    }
    var area = edge(a, b, c);
    if (area == 0) { return; }
    if (area < 0) {
        let tb = b; b = c; c = tb;
        let ts = s1; s1 = s2; s2 = ts;
        area = -area;
    }
    // Pixel range whose centres (x * SUB + SUB/2, absolute) fall inside the bbox.
    let amin = mn + o - vec2<i32>(SUB / 2);
    let amax = mx + o - vec2<i32>(SUB / 2);
    let x0 = max((amin.x + SUB - 1) >> 8u, 0);
    let y0 = max((amin.y + SUB - 1) >> 8u, 0);
    let x1 = min(amax.x >> 8u, i32(W) - 1);
    let y1 = min(amax.y >> 8u, i32(H) - 1);
    let o0 = owns(b, c);
    let o1 = owns(c, a);
    let o2 = owns(a, b);
    let inv_area = 1.0 / f32(area);
    for (var y = y0; y <= y1; y++) {
        for (var x = x0; x <= x1; x++) {
            let p = vec2<i32>(x * SUB + SUB / 2, y * SUB + SUB / 2) - o;
            let w0 = edge(b, c, p);
            let w1 = edge(c, a, p);
            let w2 = edge(a, b, p);
            let in0 = w0 > 0 || (w0 == 0 && o0);
            let in1 = w1 > 0 || (w1 == 0 && o1);
            let in2 = w2 > 0 || (w2 == 0 && o2);
            if (in0 && in1 && in2) {
                let z = (f32(w0) * s0.z + f32(w1) * s1.z + f32(w2) * s2.z) * inv_area;
                let v = (u64(bitcast<u32>(z)) << 32u) | u64(id);
                atomicMax(&vis[u32(y) * W + u32(x)], v);
            }
        }
    }
}

@compute @workgroup_size(128)
fn raster(@builtin(workgroup_id) wg: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>, @builtin(local_invocation_index) li: u32) {
    if (li == 0u) { wn = min(sw_args[0], MAX_INST); }
    let n = workgroupUniformLoad(&wn);
    for (var k = wg.x; k < n; k += nwg.x) {
        let it = sw_inst[k];
        let slot = bitcast<u32>(it.info.y);
        if (li < 81u) {
            let v = rpool[slot * 81u + li];
            let c = fr.view_proj * vec4<f32>(v.p.xyz + it.offset.xyz, 1.0);
            let ndc = c.xyz / c.w;
            sp[li] = vec3<f32>((ndc.x * 0.5 + 0.5) * f32(W), (0.5 - ndc.y * 0.5) * f32(H), ndc.z);
        }
        workgroupBarrier();
        let t = tri_idx(li);
        raster_tri(sp[t.x], sp[t.y], sp[t.z], (k << 7u) | li);
        workgroupBarrier();
    }
}

// ---- resolve ---------------------------------------------------------------

struct VsOut { @builtin(position) pos: vec4<f32> };

@vertex
fn fs_tri(@builtin(vertex_index) vi: u32) -> VsOut {
    let uv = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
    var o: VsOut;
    o.pos = vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
    return o;
}

struct FragOut { @location(0) color: vec4<f32>, @builtin(frag_depth) depth: f32 };

fn shade(n: vec3<f32>, h: f32, rel: vec3<f32>) -> vec3<f32> {
    // Same as render.wgsl fs.
    let slope = 1.0 - n.z;
    let grass = vec3<f32>(0.22, 0.30, 0.12);
    let dry = vec3<f32>(0.50, 0.45, 0.30);
    let rock = vec3<f32>(0.42, 0.40, 0.38);
    let snow = vec3<f32>(0.92, 0.93, 0.96);
    var albedo = mix(grass, dry, smoothstep(-400.0, 300.0, h));
    albedo = mix(albedo, rock, smoothstep(0.25, 0.45, slope));
    albedo = mix(albedo, snow, smoothstep(1300.0, 1600.0, h) * (1.0 - smoothstep(0.3, 0.5, slope)));
    let sun = normalize(fr.sun.xyz);
    let lit = albedo * (max(dot(n, sun), 0.0) * vec3<f32>(1.0, 0.96, 0.88) + vec3<f32>(0.20, 0.25, 0.32));
    let sky = vec3<f32>(0.55, 0.68, 0.85);
    let fog = 1.0 - exp(-length(rel) * fr.params.x);
    return mix(lit, sky, fog);
}

@fragment
fn resolve(i: VsOut) -> FragOut {
    let px = vec2<u32>(i.pos.xy);
    let v = vis_read[px.y * W + px.x];
    if (v.y == 0u) { discard; }
    let k = v.x >> 7u;
    let t = tri_idx(v.x & 127u);
    let it = sw_inst[k];
    let base = bitcast<u32>(it.info.y) * 81u;
    let p0 = rpool[base + t.x];
    let p1 = rpool[base + t.y];
    let p2 = rpool[base + t.z];
    let r0 = p0.p.xyz + it.offset.xyz;
    let r1 = p1.p.xyz + it.offset.xyz;
    let r2 = p2.p.xyz + it.offset.xyz;
    let c0 = fr.view_proj * vec4<f32>(r0, 1.0);
    let c1 = fr.view_proj * vec4<f32>(r1, 1.0);
    let c2 = fr.view_proj * vec4<f32>(r2, 1.0);
    let sz = vec2<f32>(f32(W), f32(H));
    let s0 = (c0.xy / c0.w * vec2<f32>(0.5, -0.5) + 0.5) * sz;
    let s1 = (c1.xy / c1.w * vec2<f32>(0.5, -0.5) + 0.5) * sz;
    let s2 = (c2.xy / c2.w * vec2<f32>(0.5, -0.5) + 0.5) * sz;
    let p = i.pos.xy;
    let e = (s1.x - s0.x) * (s2.y - s0.y) - (s1.y - s0.y) * (s2.x - s0.x);
    var b = vec3<f32>(1.0 / 3.0);
    if (abs(e) > 1e-12) {
        let b1 = ((p.x - s0.x) * (s2.y - s0.y) - (p.y - s0.y) * (s2.x - s0.x)) / e;
        let b2 = ((s1.x - s0.x) * (p.y - s0.y) - (s1.y - s0.y) * (p.x - s0.x)) / e;
        b = clamp(vec3<f32>(1.0 - b1 - b2, b1, b2), vec3<f32>(0.0), vec3<f32>(1.0));
    }
    // Perspective-correct weights.
    let bw = b / vec3<f32>(c0.w, c1.w, c2.w);
    let pb = bw / (bw.x + bw.y + bw.z);
    let rel = pb.x * r0 + pb.y * r1 + pb.z * r2;
    let n = normalize(pb.x * p0.n.xyz + pb.y * p1.n.xyz + pb.z * p2.n.xyz);
    let h = pb.x * p0.p.z + pb.y * p1.p.z + pb.z * p2.p.z + it.info.x;
    var o: FragOut;
    o.color = vec4<f32>(shade(n, h, rel), 1.0);
    if (fr.params.y > 0.0) {
        // Debug: one colour per software-rasterized cluster, shaded by the terrain normal.
        let hc = (k * 0x9e3779b1u) ^ (k >> 15u);
        let col = vec3<f32>(f32(hc & 255u), f32((hc >> 8u) & 255u), f32((hc >> 16u) & 255u)) / 255.0;
        o.color = vec4<f32>(col * (0.35 + 0.65 * max(dot(n, normalize(fr.sun.xyz)), 0.0)), 1.0);
    }
    o.depth = bitcast<f32>(v.y);
    return o;
}
