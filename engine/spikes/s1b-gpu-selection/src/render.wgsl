// S1 spike: render generated clusters with vertex pulling.

struct PoolVertex { p: vec4<f32>, n: vec4<f32> };


struct Frame { view_proj: mat4x4<f32>, sun: vec4<f32>, params: vec4<f32> };
struct Instance { offset: vec4<f32>, info: vec4<f32> }; // offset.xyz = anchor - cam, info.x = anchor z, info.y = slot (bits)

@group(0) @binding(0) var<uniform> fr: Frame;
@group(0) @binding(1) var<storage, read> rpool: array<PoolVertex>;
@group(0) @binding(2) var<storage, read> inst: array<Instance>;

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) rel: vec3<f32>,
    @location(1) n: vec3<f32>,
    @location(2) h: f32,
};

@vertex
fn vs(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> VsOut {
    let it = inst[ii];
    let slot = bitcast<u32>(it.info.y);
    let v = rpool[slot * 81u + vi];
    var o: VsOut;
    o.rel = v.p.xyz + it.offset.xyz;
    o.clip = fr.view_proj * vec4<f32>(o.rel, 1.0);
    o.n = v.n.xyz;
    o.h = v.p.z + it.info.x;
    return o;
}

@fragment
fn fs(i: VsOut) -> @location(0) vec4<f32> {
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
    return vec4<f32>(mix(lit, sky, fog), 1.0);
}
