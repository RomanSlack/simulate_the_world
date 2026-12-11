// S7: S1's renderer (vertex pulling, same shading and fog) plus optional
// geomorphing and two extra outputs for the popping metric.

struct PoolVertex { a: vec4<f32>, b: vec4<f32> };
// params = (fog density, k_proj = (H/2)/tan(fov/2), target px, morph end ratio K; 0 = no morph)
struct Frame { view_proj: mat4x4<f32>, sun: vec4<f32>, params: vec4<f32> };
// offset.xyz = anchor - cam; info = (anchor z, slot bits, cell m, level)
struct Instance { offset: vec4<f32>, info: vec4<f32> };

@group(0) @binding(0) var<uniform> fr: Frame;
@group(0) @binding(1) var<storage, read> rpool: array<PoolVertex>;
@group(0) @binding(2) var<storage, read> inst: array<Instance>;

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) rel: vec3<f32>,
    @location(1) n: vec3<f32>,
    @location(2) h: f32,
    @location(3) @interpolate(flat) level: u32,
};

@vertex
fn vs(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> VsOut {
    let it = inst[ii];
    let slot = bitcast<u32>(it.info.y);
    let cell = it.info.z;
    let level = u32(it.info.w);
    let v = rpool[slot * 81u + vi];
    let xy = vec2<f32>(f32(vi % 9u) - 4.0, f32(vi / 9u) - 4.0) * cell;
    var z = v.a.x;
    var n = v.b.xyz;
    let k_morph = fr.params.w;
    if (k_morph > 0.0 && level > 0u) {
        // Morph factor from this vertex's projected parent cell size s: 0 at s <= target
        // (the parent's split threshold, so the split itself changes nothing), 1 at s >= K * target.
        let d = max(length(vec3<f32>(xy, z) + it.offset.xyz), 1e-3);
        let s = 2.0 * cell * fr.params.y / d;
        let m = clamp((s / fr.params.z - 1.0) / (k_morph - 1.0), 0.0, 1.0);
        z = mix(v.a.y, v.a.x, m);
        n = mix(vec3<f32>(v.a.z, v.a.w, v.b.w), v.b.xyz, m);
    }
    var o: VsOut;
    o.rel = vec3<f32>(xy, z) + it.offset.xyz;
    o.clip = fr.view_proj * vec4<f32>(o.rel, 1.0);
    o.n = n;
    o.h = z + it.info.x;
    o.level = level;
    return o;
}

struct FsOut {
    @location(0) color: vec4<f32>,
    @location(1) aux: vec4<f32>,
    @location(2) level: u32,
};

@fragment
fn fs(i: VsOut) -> FsOut {
    let n = normalize(i.n);
    let slope = 1.0 - n.z;
    let grass = vec3<f32>(0.22, 0.30, 0.12);
    let dry = vec3<f32>(0.50, 0.45, 0.30);
    let rock = vec3<f32>(0.42, 0.40, 0.38);
    let snow = vec3<f32>(0.92, 0.93, 0.96);
    var albedo = mix(grass, dry, smoothstep(-400.0, 300.0, i.h));
    albedo = mix(albedo, rock, smoothstep(0.25, 0.45, slope));
    albedo = mix(albedo, snow, smoothstep(1300.0, 1600.0, i.h) * (1.0 - smoothstep(0.3, 0.5, slope)));
    let sun = normalize(fr.sun.xyz);
    let lit = albedo * (max(dot(n, sun), 0.0) * vec3<f32>(1.0, 0.96, 0.88) + vec3<f32>(0.20, 0.25, 0.32));
    let sky = vec3<f32>(0.55, 0.68, 0.85);
    let fog = 1.0 - exp(-length(i.rel) * fr.params.x);
    var o: FsOut;
    o.color = vec4<f32>(mix(lit, sky, fog), 1.0);
    // Vertical-shift-to-depth factor (-r.n)/n.z for converting a depth change into a height change.
    let r = normalize(i.rel);
    o.aux = vec4<f32>(i.rel, max(-dot(r, n), 0.0) / max(n.z, 0.05));
    o.level = i.level + 1u;
    return o;
}
