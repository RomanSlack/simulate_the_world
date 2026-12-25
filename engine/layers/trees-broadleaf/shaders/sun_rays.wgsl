// trees_broadleaf.sun_rays (ADR 0163): the share of the sun's disc seen past the near trees'
// real leaves and wood, by hardware ray query. WGSL and not Slang, because naga 31 reads no
// OpRayQuery from SPIR-V. Loops run a fixed count (ray queries end at the first hit).
enable wgpu_ray_query;

struct U {
    inv_view_proj: mat4x4<f32>, // camera-relative clip to ECEF offset
    to_trees: mat4x4<f32>,      // camera-relative ECEF to the placement's east, north, up (m)
    tree_sun: mat4x4<f32>,      // the sun map's projection: rays end where the map does
    sun: vec4<f32>,             // direction (east, north, up), tangent of the disc's radius
    info: vec4<u32>,            // rays per pixel, frame
    tune: vec4<f32>,            // longest ray (m), first hit on ground and wood (m), first hits on leaves (m)
}

@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var depth_map: texture_depth_2d;
@group(0) @binding(2) var plants: texture_2d<f32>;
@group(0) @binding(3) var trees: acceleration_structure;

const WOOD = 1u;
const LEAVES = 2u;
const FIRST_HIT = 0x05u; // opaque, end at the first hit
const FRONT_ONLY = 0x15u; // and skip back faces

@vertex
fn full_vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32((i << 1u) & 2u) * 2.0 - 1.0, f32(i & 2u) * 2.0 - 1.0, 0.0, 1.0);
}

fn blocked(o: vec3<f32>, d: vec3<f32>, near: f32, far: f32, mask: u32, flags: u32) -> bool {
    var q: ray_query;
    rayQueryInitialize(&q, trees, RayDesc(flags, mask, near, far, o, d));
    rayQueryProceed(&q);
    return rayQueryGetCommittedIntersection(&q).kind != 0u;
}

// Jimenez 2014, interleaved gradient noise: neighbours differ as much as they can.
fn gradient_noise(p: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(p, vec2<f32>(0.06711056, 0.00583715))));
}

@fragment
fn sun_rays_fs(@builtin(position) pos: vec4<f32>) -> @location(0) f32 {
    let px = vec2<i32>(pos.xy);
    let depth = textureLoad(depth_map, px, 0);
    if (depth <= 0.0) {
        return 1.0;
    }
    let size = vec2<f32>(textureDimensions(depth_map));
    let ndc = vec2<f32>(pos.x / size.x * 2.0 - 1.0, 1.0 - pos.y / size.y * 2.0);
    let h = u.inv_view_proj * vec4<f32>(ndc, depth, 1.0);
    let p = h.xyz / h.w;
    // Past the sun map the rings of far_shadow.rs hold every tree.
    let m = abs((u.tree_sun * vec4<f32>(p, 1.0)).xy);
    let edge = smoothstep(0.84, 0.998, max(m.x, m.y));
    if (edge >= 1.0) {
        return 1.0;
    }
    let o = (u.to_trees * vec4<f32>(p, 1.0)).xyz;
    let on_plant = textureLoad(plants, px, 0).a >= 1.0;
    var wood = false;
    if (on_plant) {
        // A leaf holds the shade of the leaves beside it (crown.rs, 1.4 m); wood holds none.
        let view = normalize((u.to_trees * vec4<f32>(p, 0.0)).xyz);
        wood = blocked(o - view * 0.05, view, 0.0, 0.10, WOOD, FIRST_HIT);
    }
    let l = u.sun.xyz;
    let a = normalize(cross(l, select(vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(1.0, 0.0, 0.0), abs(l.z) > 0.9)));
    let b = cross(l, a);
    // Each pixel walks one even sequence over the frames (Roberts, R2). Neighbours start apart.
    let n0 = gradient_noise(pos.xy);
    let n1 = gradient_noise(pos.yx + vec2<f32>(47.0, 17.0));
    let first = (u.info.y & 1023u) * u.info.x;
    var seen = 0.0;
    for (var i = 0u; i < u.info.x; i++) {
        let k = f32(first + i);
        let r = sqrt(fract(n0 + 0.7548777 * k)) * u.sun.w;
        let t = 6.2831853 * fract(n1 + 0.5698403 * k);
        let d = normalize(l + (a * cos(t) + b * sin(t)) * r);
        var hit = false;
        if (wood) {
            // The drawn stem has fewer sides than the traced one: a point under the traced
            // bark leaves through its back.
            hit = blocked(o, d, u.tune.y, u.tune.x, WOOD, FRONT_ONLY);
            if (!hit) {
                hit = blocked(o, d, u.tune.y, u.tune.x, LEAVES, FIRST_HIT);
            }
        } else {
            let near = select(u.tune.y, mix(u.tune.z, u.tune.w, fract(n0 + n1 + 0.6180340 * k)), on_plant);
            hit = blocked(o, d, near, u.tune.x, WOOD | LEAVES, FIRST_HIT);
        }
        seen += select(1.0, 0.0, hit);
    }
    return mix(seen / f32(u.info.x), 1.0, edge);
}
