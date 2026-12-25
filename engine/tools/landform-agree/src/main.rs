//! The same random places through the Rust and the Slang of `site` and of each ported landform.
//! Integers must be equal bit for bit, heights within 1 mm. Then what a height page costs on both.
//!
//! Add a form: one `mod` line, one line in `FORMS`, and `shaders/landforms/<name>.slang` with
//! `namespace <name> { float raw(Site, uint4); float weight(Site); }`.
use std::time::Instant;
use wgpu::util::DeviceExt;

#[path = "../../../layers/terrain/src/landforms/site.rs"]
mod site;
#[path = "../../../layers/terrain/src/landforms/ledges.rs"]
#[allow(dead_code)]
mod ledges;
use site::*;

type Form = (&'static str, fn(&Site, [u32; 4]) -> f32, fn(&Site) -> f32);
const FORMS: &[Form] = &[("ledges", ledges::raw, ledges::weight)];

const SEED: [u32; 4] = [0x5EED, 54, 2026, 7];
const GROUNDS: [Ground; 10] = [Ground::Quartzite, Ground::Granite, Ground::Limestone, Ground::Shale, Ground::Till,
    Ground::Colluvium, Ground::Alluvium, Ground::LakeBeds, Ground::Playa, Ground::Sand];

/// Place `n`: anywhere on the six faces, one in eight at a face edge, one in eight at a cell corner.
fn place(n: u32) -> Site {
    let mut k = 0;
    let mut w = || { k += 1; pcg4d(pcg4d([n, k, 99, 1])) };
    let (a, b, c, d) = (w(), w(), w(), w());
    let r = |w: u32, lo: f32, hi: f32| lo + (hi - lo) * unit(w);
    let edge = |v: u32, how: u32| match how & 7 {
        0 => if v & 1 == 0 { v >> 17 } else { !(v >> 17) },
        1 => (v & 0xffff_c000).wrapping_add(v & 3).wrapping_sub(2),
        _ => v,
    };
    let (turn, open) = (r(a[2], 0.0, 6.283), r(a[3], 1.05, 2.09) * if d[3] & 1 == 0 { 1.0 } else { -1.0 });
    let (l, m) = (r(b[0], 26.0, 40.0), r(b[1], 26.0, 40.0));
    let (slope, fall) = (r(b[2], 0.0, 2.5), r(b[3], 0.0, 6.283));
    // three in four on rock, where most rock forms have a weight
    let ground = if d[1] & 3 > 0 { d[0] % 4 } else { d[0] % 10 };
    Site {
        face: (n % 6) as u8, i: edge(a[0], d[2]), j: edge(a[1], d[2] >> 3),
        metric: [[l * turn.cos(), l * turn.sin()], [m * (turn + open).cos(), m * (turn + open).sin()]],
        elev: r(c[0], 1200.0, 3600.0), grad: [slope * fall.cos(), slope * fall.sin()],
        curv: [r(c[1], -0.04, 0.04), r(c[2], -0.04, 0.04)], twist: r(a[0], -0.02, 0.02), area: r(c[3], 1.0, 1e5),
        above_channel: r(d[2], 0.0, 300.0), cliff_above: r(d[3], 0.0, 200.0),
        ground: GROUNDS[ground as usize], rock: r(d[1], 0.0, 1.0),
    }
}
fn words(sites: &[Site]) -> Vec<u32> {
    let mut v = vec![SEED[0], SEED[1], SEED[2], SEED[3], 0, 0, 0, 0];
    for s in sites {
        let f = |x: f32| x.to_bits();
        v.extend([u32::from(s.face), s.i, s.j, f(s.metric[0][0]), f(s.metric[0][1]), f(s.metric[1][0]), f(s.metric[1][1]),
            f(s.elev), f(s.grad[0]), f(s.grad[1]), f(s.curv[0]), f(s.curv[1]), f(s.twist), f(s.area), f(s.above_channel),
            f(s.cliff_above), s.ground as u32, f(s.rock)]);
    }
    v
}

struct Gpu { device: wgpu::Device, queue: wgpu::Queue }
impl Gpu {
    fn new() -> Gpu {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor { backends: wgpu::Backends::VULKAN, ..wgpu::InstanceDescriptor::new_without_display_handle() });
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance, compatible_surface: None, force_fallback_adapter: false, apply_limit_buckets: false,
        })).expect("no Vulkan adapter");
        println!("GPU: {}", adapter.get_info().name);
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            required_features: wgpu::Features::TIMESTAMP_QUERY, required_limits: adapter.limits(), ..Default::default()
        })).expect("device");
        Gpu { device, queue }
    }
    fn buffer(&self, words: &[u32]) -> wgpu::Buffer {
        self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(words),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC })
    }
    fn read(&self, src: &wgpu::Buffer) -> Vec<u32> {
        let to = self.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: src.size(),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(src, 0, &to, 0, src.size());
        self.queue.submit([enc.finish()]);
        to.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        self.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
        bytemuck::cast_slice(&to.slice(..).get_mapped_range().unwrap()).to_vec()
    }
    fn module(&self, form: Option<&str>) -> wgpu::ShaderModule {
        let out = std::env::temp_dir().join(format!("landform-agree-{}", form.unwrap_or("site")));
        std::fs::create_dir_all(&out).unwrap();
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../layers/terrain/shaders/landforms");
        let src = form.map_or(String::new(), |f| format!("#include \"{f}.slang\"\n#define FORM {f}\n")) + "#include \"agree.slang\"\n";
        std::fs::write(out.join("a.slang"), src).unwrap();
        let t = Instant::now();
        let r = std::process::Command::new(std::env::var("SLANGC").unwrap()).arg(out.join("a.slang"))
            .args(["-target", "spirv", "-O2", "-matrix-layout-column-major", "-fvk-use-entrypoint-name", "-I", dir, "-o"]).arg(out.join("a.spv")).output().unwrap();
        assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
        println!("  slangc {:.1} s", t.elapsed().as_secs_f32());
        self.device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::util::make_spirv(&std::fs::read(out.join("a.spv")).unwrap()) })
    }
    /// Runs `entry` `times` times and gives the nanoseconds of each.
    fn run(&self, module: &wgpu::ShaderModule, entry: &str, buffers: &[(u32, &wgpu::Buffer)], groups: [u32; 3], times: u32) -> Vec<f64> {
        let pipe = self.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some(entry), layout: None, module,
            entry_point: Some(entry), compilation_options: Default::default(), cache: None });
        let entries: Vec<_> = buffers.iter().map(|(k, b)| wgpu::BindGroupEntry { binding: *k, resource: b.as_entire_binding() }).collect();
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &pipe.get_bind_group_layout(0), entries: &entries });
        let set = self.device.create_query_set(&wgpu::QuerySetDescriptor { label: None, ty: wgpu::QueryType::Timestamp, count: 2 * times });
        let ticks = self.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: u64::from(times) * 16,
            usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
        let mut enc = self.device.create_command_encoder(&Default::default());
        for t in 0..times {
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: None, timestamp_writes: Some(wgpu::ComputePassTimestampWrites {
                query_set: &set, beginning_of_pass_write_index: Some(2 * t), end_of_pass_write_index: Some(2 * t + 1) }) });
            pass.set_pipeline(&pipe);
            pass.set_bind_group(0, &bind, &[]);
            pass.dispatch_workgroups(groups[0], groups[1], groups[2]);
        }
        enc.resolve_query_set(&set, 0..2 * times, &ticks, 0);
        self.queue.submit([enc.finish()]);
        let v: Vec<u64> = bytemuck::cast_slice(&self.read(&ticks)).to_vec();
        v.chunks(2).map(|c| (c[1] - c[0]) as f64 * f64::from(self.queue.get_timestamp_period())).collect()
    }
}

fn bumps(s: &Site, seed: [u32; 4]) -> f32 {
    s.around(20).iter().map(|&(x, y)| {
        let d = s.from_cell(20, x, y);
        let r = (1.0 - (d[0] * d[0] + d[1] * d[1]) / 64.0).max(0.0);
        r * r * unit(hash(seed, s.face, 20, x, y, 0)[0])
    }).sum()
}

fn base(g: &Gpu) -> bool {
    let sites: Vec<Site> = (0..1 << 16).map(place).collect();
    let (module, input) = (g.module(None), g.buffer(&words(&sites)));
    let out = g.buffer(&vec![0; sites.len() * 16]);
    g.run(&module, "base_main", &[(0, &input), (1, &out)], [sites.len() as u32 / 64, 1, 1], 1);
    let got = g.read(&out);
    let (mut wrong, mut worst) = ([0u32; 8], [0.0f32; 8]);
    for (n, s) in sites.iter().enumerate() {
        let level = 14 + n as u32 % 18;
        let c = s.around(level)[n % 9];
        let h = hash(SEED, s.face, level, c.0, c.1, n as u32);
        let p = s.moved((h[0] >> 17) as i32 - 16384, (h[1] >> 17) as i32 - 16384);
        let d = s.from_cell(level, c.0, c.1);
        for (k, v) in [c.0, c.1, h[0], h[1], h[2], h[3], p.i, p.j].into_iter().enumerate() { wrong[k] += u32::from(v != got[n * 16 + k]); }
        let f = [d[0], d[1], p.elev, p.grad[0], p.grad[1], s.face_fade(), s.width(level), zero_mean(s, |t| bumps(t, SEED))];
        for (k, v) in f.into_iter().enumerate() { worst[k] = worst[k].max((v - f32::from_bits(got[n * 16 + 8 + k])).abs()); }
    }
    println!("site: {} places, wrong integers (cell, hash, moved) {wrong:?}", sites.len());
    println!("  largest difference: from_cell {:.1e} {:.1e} m, moved elev {:.1e} m, grad {:.1e} {:.1e}, fade {:.1e}, width {:.1e} m, zero_mean {:.1e} m",
        worst[0], worst[1], worst[2], worst[3], worst[4], worst[5], worst[6], worst[7]);
    wrong == [0; 8] && worst.iter().all(|&w| w < 1e-3)
}

/// Height added to the 68 x 68 cells of a level-23 page, as form-sum's `relief` does it.
fn page(f: &Form, sites: &[Site]) -> Vec<f32> {
    let at = |s: &Site, a: u32, b: u32| s.moved(a as i32 - (s.i & 0x3fff) as i32, b as i32 - (s.j & 0x3fff) as i32);
    let shown = |s: &Site| f.2(s) * f.1(s, SEED) * s.face_fade();
    let mean: Vec<f32> = sites.iter().map(|s| (0..64u32).map(|k|
        shown(&at(s, k << 8 | (k * 27 & 63) << 2 | 2, (k * 19 & 63) << 8 | (k * 45 & 63) << 2 | 2))).sum::<f32>() / 64.0).collect();
    (0..68 * 68u32).map(|c| {
        let (x, y) = (c % 68 + 30, c / 68 + 30);
        let n = (y / 32 * 4 + x / 32) as usize;
        (0..4).map(|q| {
            let s = at(&sites[n], x % 32 * 512 + 128 + (q & 1) * 256, y % 32 * 512 + 128 + (q >> 1) * 256);
            let k = s.uv(COARSE).map(|t| 30.0 * t * t * (1.0 - t) * (1.0 - t));
            shown(&s) - mean[n] * k[0] * k[1]
        }).sum::<f32>() / 4.0
    }).collect()
}
/// Differences as median, 99.9 percent, largest, and the share over 1 mm.
fn spread(mut d: Vec<f32>) -> String {
    d.sort_by(f32::total_cmp);
    let q = |p: f64| d[((d.len() - 1) as f64 * p) as usize] * 1000.0;
    format!("median {:.4}, 99.9 % {:.3}, largest {:.2} mm, over 1 mm {:.3} %", q(0.5), q(0.999), q(1.0),
        100.0 * d.iter().filter(|&&v| !(v < 0.001)).count() as f64 / d.len() as f64)
}
fn form(g: &Gpu, f: &Form) -> bool {
    println!("{}", f.0);
    let sites: Vec<Site> = (0..1 << 18).map(place).collect();
    let (module, input) = (g.module(Some(f.0)), g.buffer(&words(&sites)));
    let out = g.buffer(&vec![0; sites.len() * 2]);
    let groups = [sites.len() as u32 / 64, 1, 1];
    g.run(&module, "form_main", &[(0, &input), (1, &out)], groups, 1);
    let got: Vec<f32> = g.read(&out).iter().map(|&w| f32::from_bits(w)).collect();
    // heights where they are shown, and how far one bit of the elevation moves the Rust alone
    let (mut dh, mut dw, mut bit, mut sum) = (vec![], vec![], vec![], 0.0);
    for (n, s) in sites.iter().enumerate() {
        let (h, w) = (f.1(s, SEED), f.2(s));
        dw.push((w - got[2 * n + 1]).abs());
        if w > 0.0 && h != 0.0 {
            dh.push((h - got[2 * n]).abs());
            bit.push((h - f.1(&Site { elev: s.elev.next_up(), ..*s }, SEED)).abs());
            sum += f64::from(h * h);
        }
    }
    println!("  {} of {} places have relief, rms {:.2} m", dh.len(), sites.len(), (sum / dh.len() as f64).sqrt());
    println!("  GPU against CPU: {}", spread(dh.clone()));
    println!("  CPU against itself, elevation one bit up: {}", spread(bit));
    println!("  weight: largest difference {:.1e}", dw.iter().fold(0.0f32, |a, &b| a.max(b)));

    // pages on ground where the form is at home: neighbouring level-18 cells, one plane per page
    const PAGES: u32 = 256;
    let home: Vec<Site> = (0u32..).map(place).filter(|s| f.2(s) > 0.9 && f.1(s, SEED) != 0.0 && s.face_fade() == 1.0).take(PAGES as usize).collect();
    let cells: Vec<Site> = home.iter().flat_map(|s| (0..16).map(|k| s.moved((k % 4) << 14, (k / 4) << 14))).map(|s| Site { curv: [0.0; 2], twist: 0.0, ..s }).collect();
    let (input, means, out) = (g.buffer(&words(&cells)), g.buffer(&vec![0; cells.len() * 64]), g.buffer(&vec![0; (PAGES * 68 * 68) as usize]));
    // Fastest of the runs: the machines are shared, and a busy one only ever makes them slower.
    let best = |v: Vec<f64>| v.into_iter().fold(f64::MAX, f64::min) / 1000.0;
    let mut gpu = vec![];
    for n in [1, 8, PAGES] {
        let a = g.run(&module, "page_mean", &[(0, &input), (2, &means)], [16, n, 1], 40);
        let b = g.run(&module, "page_main", &[(0, &input), (1, &out), (2, &means)], [17, 17, n], 40);
        gpu.push((n, (best(a) + best(b)) / f64::from(n)));
    }
    let got = g.read(&out);
    let cpu: Vec<f32> = cells.chunks(16).flat_map(|c| page(f, c)).collect();
    let one = best((0..32).map(|k| { let t = Instant::now(); std::hint::black_box(page(f, &cells[k * 16..][..16])); t.elapsed().as_secs_f64() * 1e9 }).collect());
    println!("  pages: {}", spread(cpu.iter().zip(&got).map(|(a, &b)| (a - f32::from_bits(b)).abs()).collect()));
    let calls = 68.0 * 68.0 * 4.0 + 16.0 * 64.0;
    println!("  a page of 68 x 68 cells is {calls} calls: CPU one thread {one:.0} us ({:.0} ns a call)", one * 1000.0 / calls);
    for (n, us) in gpu { println!("    GPU, {n} pages at once: {us:.2} us a page ({:.2} ns a call), {:.0} times faster", us * 1000.0 / calls, one / us); }
    dh.iter().filter(|&&d| !(d < 0.001)).count() * 1000 < dh.len()
}

fn main() {
    let g = Gpu::new();
    let mut good = base(&g);
    for f in FORMS { good &= form(&g, f); }
    println!("{}", if good { "agree" } else { "DO NOT AGREE" });
    std::process::exit(i32::from(!good));
}
