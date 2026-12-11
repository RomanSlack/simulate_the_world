// Live generation: terrain pages (65 x 65 vertices, 64 x 64 quads = 64 clusters of 128 triangles)
// and grass blades (7 vertices, 5 triangles), both from the integer-lattice height field.
// Prepended: common.wgsl.

struct GenParams {
    n_jobs: u32,
    blade_count: u32,
    n_rows: u32,
    pad0: u32,
    grass_cell: vec4<i32>,  // camera blade cell (x, y), unused, unused
    grass_info: vec4<f32>,  // origin z (m), wind time (s), unused, unused
};

@group(0) @binding(0) var<uniform> G: GenParams;
@group(0) @binding(1) var<storage, read> jobs: array<vec4<i32>>;   // origin x units, origin y units, level, slot
@group(0) @binding(2) var<storage, read_write> page_verts: array<f32>;
@group(0) @binding(3) var<storage, read> rows: array<vec4<i32>>;  // start index, dy, dx start, length
@group(0) @binding(4) var<storage, read_write> grass_verts: array<f32>;

const PAGE_VERTS: u32 = 4225u;

@compute @workgroup_size(64)
fn gen_pages(@builtin(workgroup_id) wg: vec3<u32>, @builtin(local_invocation_index) li: u32) {
    let job = jobs[wg.x];
    let step = 1 << u32(job.z);
    let s_m = f32(step) * (1.0 / 128.0);
    let base = u32(job.w) * PAGE_VERTS;
    for (var v = li; v < PAGE_VERTS; v += 64u) {
        let i = i32(v % 65u);
        let j = i32(v / 65u);
        let h = height(job.x + i * step, job.y + j * step, 0.0, 0.0);
        let o = (base + v) * 3u;
        page_verts[o] = f32(i) * s_m;
        page_verts[o + 1u] = f32(j) * s_m;
        page_verts[o + 2u] = h;
    }
}

const BLADE_CELL: i32 = 4; // units of 1/128 m: 3.125 cm cells, 1,024 blades per m^2

@compute @workgroup_size(256)
fn gen_grass(@builtin(global_invocation_id) gid: vec3<u32>) {
    let b = gid.x;
    if (b >= G.blade_count) {
        return;
    }
    // Row lookup: largest r with rows[r].x <= b.
    var lo = 0u;
    var hi = G.n_rows - 1u;
    while (lo < hi) {
        let mid = (lo + hi + 1u) / 2u;
        if (u32(rows[mid].x) <= b) {
            lo = mid;
        } else {
            hi = mid - 1u;
        }
    }
    let row = rows[lo];
    let dx = row.z + i32(b - u32(row.x));
    let dy = row.y;
    let cx = G.grass_cell.x + dx;
    let cy = G.grass_cell.y + dy;
    let h0 = pcg3d(vec3<u32>(bitcast<u32>(cx), bitcast<u32>(cy), 0x51u));
    let h1 = pcg3d(h0 ^ vec3<u32>(0x9E3779B9u, 0x7F4A7C15u, 0x2545F491u));
    let jx = u01(h0.x) * f32(BLADE_CELL);
    let jy = u01(h0.y) * f32(BLADE_CELL);
    let ix = cx * BLADE_CELL + i32(floor(jx));
    let iy = cy * BLADE_CELL + i32(floor(jy));
    let fx = fract(jx);
    let fy = fract(jy);
    let ground = height(ix, iy, fx, fy) - G.grass_info.x;
    // Position relative to the grass origin (the camera blade cell corner).
    let px = (f32(dx * BLADE_CELL) + jx) * (1.0 / 128.0);
    let py = (f32(dy * BLADE_CELL) + jy) * (1.0 / 128.0);
    let tall = 0.12 + 0.28 * u01(h0.z);
    let width = 0.003 + 0.002 * u01(h1.x);
    let yaw = 6.2831853 * u01(h1.y);
    let lean = 0.15 + 0.35 * u01(h1.z);
    let side = vec2<f32>(-sin(yaw), cos(yaw));
    let bend = vec2<f32>(cos(yaw), sin(yaw));
    // Wind: pure function of (position, time), gusts travel along +x.
    let t = G.grass_info.y;
    let phase = 0.8 * (px + f32(G.grass_cell.x) * 0.03125) + 0.3 * (py + f32(G.grass_cell.y) * 0.03125);
    let gust = 0.5 + 0.5 * sin(1.7 * t - phase) ;
    let sway = 0.25 * tall * (0.6 * gust + 0.4 * sin(5.3 * t + 6.2831853 * u01(h0.x ^ h1.y)));
    let wind = vec2<f32>(0.94, 0.34) * sway;
    let o = b * 21u;
    for (var k = 0u; k < 4u; k++) {
        let s = f32(k) / 3.0;
        let off = bend * (lean * tall * s * s) + wind * (s * s);
        let c = vec3<f32>(px + off.x, py + off.y, ground + tall * s * (1.0 - 0.25 * lean * s));
        let w = width * (1.0 - s);
        if (k < 3u) {
            let l = c - vec3<f32>(side * w, 0.0);
            let r = c + vec3<f32>(side * w, 0.0);
            let q = o + k * 6u;
            grass_verts[q] = l.x;
            grass_verts[q + 1u] = l.y;
            grass_verts[q + 2u] = l.z;
            grass_verts[q + 3u] = r.x;
            grass_verts[q + 4u] = r.y;
            grass_verts[q + 5u] = r.z;
        } else {
            grass_verts[o + 18u] = c.x;
            grass_verts[o + 19u] = c.y;
            grass_verts[o + 20u] = c.z;
        }
    }
}
