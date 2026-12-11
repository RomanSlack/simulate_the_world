//! wgpu host for trace.wgsl: library upload, per-view scene buffers, accumulation renders and
//! timestamp-timed single-sample frames.

use crate::plants::{Library, NMU, NPHI, Node, Prim};
use crate::scene::{Grid, Inst};
use wgpu::util::DeviceExt;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable, Default)]
pub struct Uni {
    pub cam_pos: [f32; 4],
    pub cam_fwd: [f32; 4],
    pub cam_right: [f32; 4],
    pub cam_up: [f32; 4],
    pub sun: [f32; 4],
    pub sky: [f32; 4],
    pub res: [u32; 4],
    pub mode: [u32; 4],
    pub lod: [f32; 4],
    pub lod2: [f32; 4],
    pub grid: [f32; 4],
    pub gridn: [u32; 4],
    pub pls: [u32; 4],
    pub base: [u32; 4],
    pub rho_s: [f32; 4],
    pub tau_s: [f32; 4],
    pub rho_o: [f32; 4],
    pub tau_o: [f32; 4],
    pub rho_w: [f32; 4],
    pub gnd_s: [f32; 4],
    pub gnd_o: [f32; 4],
    pub lodc: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable, Default)]
struct VarG {
    r: [u32; 3],
    species: u32,
    bmin: [f32; 3],
    height: f32,
    bmax: [f32; 3],
    ell_a: f32,
    ell_c: [f32; 3],
    ell_b: f32,
    sig: f32,
    rad: f32,
    p: [f32; 2],
}

pub const MAT_PER: usize = NTH * NTH * 12;
/// L3 zenith bins (S14b: 9, adding 89 deg so the last 5 deg toward the horizon are not extrapolated)
pub const NTH: usize = 9;
pub const MAT_LEN: usize = (2 * 5 * MAT_PER + 2 * 5 * NTH) * 3;

const HEAT_WGSL: &str = r#"
@group(0) @binding(0) var<storage, read_write> b: array<f32>;
@group(0) @binding(1) var<uniform> it: vec4<u32>;
@compute @workgroup_size(256)
fn heat(@builtin(global_invocation_id) id: vec3<u32>) {
    var x = b[id.x];
    for (var i = 0u; i < it.x; i++) { x = sin(fma(x, 1.0001, 0.0001)); }
    b[id.x] = x;
}
"#;

pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pipe: wgpu::ComputePipeline,
    bgl: wgpu::BindGroupLayout,
    ubuf: wgpu::Buffer,
    prims: wgpu::Buffer,
    nodes: wgpu::Buffer,
    vars: wgpu::Buffer,
    tabs: wgpu::Buffer,
    pub mat: wgpu::Buffer,
    insts: wgpu::Buffer,
    gstart: wgpu::Buffer,
    gitems: wgpu::Buffer,
    pub n_inst: u32,
    pub grid: [f32; 4],
    pub gridn: [u32; 2],
    pub ztop: f32,
    qs: wgpu::QuerySet,
    ts_resolve: wgpu::Buffer,
    ts_read: wgpu::Buffer,
    ts_period: f64,
    heat: wgpu::ComputePipeline,
    heat_bg: wgpu::BindGroup,
    heat_ub: wgpu::Buffer,
    pub heat_iters: u32,
}

fn sbuf(device: &wgpu::Device, label: &str, data: &[u8]) -> wgpu::Buffer {
    let data: Vec<u8> = if data.len() < 64 { let mut v = data.to_vec(); v.resize(64, 0); v } else { data.to_vec() };
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents: &data,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
    })
}

impl Gpu {
    pub fn new(lib: &Library) -> Gpu {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor { backends: wgpu::Backends::VULKAN, ..wgpu::InstanceDescriptor::new_without_display_handle() });
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .expect("no Vulkan adapter");
        let info = adapter.get_info();
        eprintln!("adapter: {} ({:?}, driver {})", info.name, info.backend, info.driver_info);
        let al = adapter.limits();
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("s14"),
            required_features: wgpu::Features::TIMESTAMP_QUERY,
            required_limits: wgpu::Limits {
                max_storage_buffers_per_shader_stage: 12,
                max_storage_buffer_binding_size: al.max_storage_buffer_binding_size,
                max_buffer_size: al.max_buffer_size,
                ..Default::default()
            },
            ..Default::default()
        }))
        .expect("device");
        let ts_period = queue.get_timestamp_period() as f64;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("trace"), source: wgpu::ShaderSource::Wgsl(include_str!("trace.wgsl").into()) });
        let pipe = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("render"),
            layout: None,
            module: &module,
            entry_point: Some("render"),
            compilation_options: Default::default(),
            cache: None,
        });
        let bgl = pipe.get_bind_group_layout(0);
        // library
        let mut prims: Vec<Prim> = vec![];
        let mut nodes: Vec<Node> = vec![];
        let mut vg: Vec<VarG> = vec![];
        for v in &lib.vars {
            let mut r = [0u32; 3];
            for l in 0..3 {
                let pb = prims.len() as u32;
                let nb = nodes.len() as u32;
                r[l] = nb;
                prims.extend_from_slice(&v.prims[l]);
                for n in &v.nodes[l] {
                    let mut m = *n;
                    m.a += if m.n > 0 { pb } else { nb };
                    nodes.push(m);
                }
            }
            let rad = [v.bmin[0].abs(), v.bmin[1].abs(), v.bmax[0].abs(), v.bmax[1].abs()].iter().cloned().fold(0.0f32, f32::max) * std::f32::consts::SQRT_2;
            vg.push(VarG {
                r,
                species: match v.species {
                    crate::plants::Species::Sage => 0,
                    crate::plants::Species::Oak => 1,
                },
                bmin: v.bmin,
                height: v.height,
                bmax: v.bmax,
                ell_a: v.ell_a,
                ell_c: v.ell_c,
                ell_b: v.ell_b,
                sig: v.sig,
                rad,
                p: [0.0; 2],
            });
        }
        let mut tabs: Vec<f32> = vec![];
        for o in &lib.optics {
            tabs.extend_from_slice(&o.gn);
            tabs.extend_from_slice(&o.leaf_frac);
        }
        for o in &lib.optics {
            assert_eq!(o.s.len(), 3 * NMU * NMU * NPHI);
            tabs.extend_from_slice(&o.s);
        }
        // S14b: gap correlation c(delta) and its running integral per species, then the clump
        // correction tables M (corr.rs). Missing files leave the S14 medium (c = 0, M = 1).
        let cs: Vec<Vec<f32>> = std::fs::read(crate::data_dir().join("corr-c.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_else(|| vec![vec![0.0; crate::corr::NDELTA]; 2]);
        for c in &cs {
            let c = crate::corr::clean_c(c);
            tabs.extend_from_slice(&c);
            let ci: Vec<f32> = (0..crate::corr::NDELTA).map(|i| crate::corr::cint(&c, crate::corr::delta_of(i))).collect();
            tabs.extend_from_slice(&ci);
        }
        // full table unless S14_MTAB=quick; falls back to the quick table, then to no correction (all 1)
        let load = |q: bool| {
            std::fs::read(crate::corr::mtab_path(q))
                .ok()
                .map(|b| bytemuck::pod_collect_to_vec(&b))
                .filter(|v: &Vec<f32>| v.len() == 2 * crate::corr::MT_PER)
        };
        let quick = std::env::var("S14_MTAB").is_ok_and(|v| v == "quick");
        let mt: Vec<f32> = (if quick { None } else { load(false) }).or_else(|| load(true)).unwrap_or_else(|| {
            eprintln!("warning: no clump correction table (run `s14 mtab`), M = 1");
            vec![1.0; 2 * crate::corr::MT_PER]
        });
        tabs.extend_from_slice(&mt);
        eprintln!("gpu library: {} prims ({:.0} MB), {} nodes ({:.0} MB)", prims.len(), prims.len() as f64 * 48e-6, nodes.len(), nodes.len() as f64 * 32e-6);
        let ubuf = device.create_buffer(&wgpu::BufferDescriptor { label: Some("u"), size: std::mem::size_of::<Uni>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let qs = device.create_query_set(&wgpu::QuerySetDescriptor { label: None, ty: wgpu::QueryType::Timestamp, count: 4 });
        let ts_resolve = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 32, usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
        let ts_read = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 32, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        // heat
        let hm = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("heat"), source: wgpu::ShaderSource::Wgsl(HEAT_WGSL.into()) });
        let heat = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some("heat"), layout: None, module: &hm, entry_point: Some("heat"), compilation_options: Default::default(), cache: None });
        let hb = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 256 * 256 * 4, usage: wgpu::BufferUsages::STORAGE, mapped_at_creation: false });
        let heat_ub = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 16, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let heat_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &heat.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: hb.as_entire_binding() }, wgpu::BindGroupEntry { binding: 1, resource: heat_ub.as_entire_binding() }],
        });
        let empty = vec![0u8; 16];
        Gpu {
            prims: sbuf(&device, "prims", bytemuck::cast_slice(&prims)),
            nodes: sbuf(&device, "nodes", bytemuck::cast_slice(&nodes)),
            vars: sbuf(&device, "vars", bytemuck::cast_slice(&vg)),
            tabs: sbuf(&device, "tabs", bytemuck::cast_slice(&tabs)),
            mat: sbuf(&device, "mat", bytemuck::cast_slice(&vec![0f32; MAT_LEN])),
            insts: sbuf(&device, "insts", &empty),
            gstart: sbuf(&device, "gstart", &empty),
            gitems: sbuf(&device, "gitems", &empty),
            n_inst: 0,
            grid: [0.0; 4],
            gridn: [1, 1],
            ztop: 0.0,
            device,
            queue,
            pipe,
            bgl,
            ubuf,
            qs,
            ts_resolve,
            ts_read,
            ts_period,
            heat,
            heat_bg,
            heat_ub,
            heat_iters: 2000,
        }
    }

    pub fn set_material(&self, m: &[f32]) {
        assert_eq!(m.len(), MAT_LEN);
        self.queue.write_buffer(&self.mat, 0, bytemuck::cast_slice(m));
    }

    pub fn set_scene(&mut self, lib: &Library, inst: &[Inst], grid: &Grid) {
        self.insts = sbuf(&self.device, "insts", bytemuck::cast_slice(inst));
        self.gstart = sbuf(&self.device, "gstart", bytemuck::cast_slice(&grid.start));
        self.gitems = sbuf(&self.device, "gitems", bytemuck::cast_slice(&grid.items));
        self.n_inst = inst.len() as u32;
        self.grid = [grid.origin[0], grid.origin[1], grid.cell, inst.len() as f32];
        self.gridn = grid.n;
        self.ztop = inst.iter().map(|it| lib.vars[it.var as usize].bmax[2] * it.scale).fold(0.0f32, f32::max) + 0.01;
    }

    fn bind(&self, acc: &wgpu::Buffer, aux: &wgpu::Buffer) -> wgpu::BindGroup {
        let bufs = [&self.ubuf, &self.prims, &self.nodes, &self.vars, &self.insts, &self.gstart, &self.gitems, &self.tabs, &self.mat, acc, aux];
        let entries: Vec<wgpu::BindGroupEntry> = bufs.iter().enumerate().map(|(i, b)| wgpu::BindGroupEntry { binding: i as u32, resource: b.as_entire_binding() }).collect();
        self.device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &self.bgl, entries: &entries })
    }

    fn fill(&self, u: &mut Uni) {
        u.grid = self.grid;
        u.gridn[0] = self.gridn[0];
        u.gridn[1] = self.gridn[1];
        u.lod2[2] = self.ztop;
    }

    /// Accumulate `spp` samples per pixel (in dispatches of `per` samples); returns
    /// (radiance mean rgb per pixel, aux mean per pixel).
    pub fn render(&self, u0: &Uni, spp: u32, per: u32) -> (Vec<[f32; 4]>, Vec<[f32; 4]>) {
        let (w, h) = (u0.res[0], u0.res[1]);
        let n = (w * h) as u64;
        let mk = |label: &str| self.device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: n * 16, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let acc = mk("acc");
        let aux = mk("aux");
        let bg = self.bind(&acc, &aux);
        let mut done = 0;
        while done < spp {
            let k = per.min(spp - done);
            let mut u = *u0;
            self.fill(&mut u);
            u.res[2] = k;
            u.res[3] = u0.res[3] + done;
            self.queue.write_buffer(&self.ubuf, 0, bytemuck::bytes_of(&u));
            let mut enc = self.device.create_command_encoder(&Default::default());
            {
                let mut cp = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("render"), timestamp_writes: None });
                cp.set_pipeline(&self.pipe);
                cp.set_bind_group(0, &bg, &[]);
                cp.dispatch_workgroups(w.div_ceil(8), h.div_ceil(8), 1);
            }
            self.queue.submit([enc.finish()]);
            self.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
            done += k;
        }
        let read = |b: &wgpu::Buffer| -> Vec<[f32; 4]> {
            let rb = self.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: n * 16, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
            let mut enc = self.device.create_command_encoder(&Default::default());
            enc.copy_buffer_to_buffer(b, 0, &rb, 0, n * 16);
            self.queue.submit([enc.finish()]);
            rb.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
            self.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
            let v: Vec<[f32; 4]> = bytemuck::cast_slice(&rb.slice(..).get_mapped_range().unwrap()).to_vec();
            v
        };
        let mut a = read(&acc);
        let mut x = read(&aux);
        for (p, q) in a.iter_mut().zip(x.iter_mut()) {
            let c = p[3].max(1.0);
            for k in 0..4 {
                p[k] /= c;
                q[k] /= c;
            }
        }
        (a, x)
    }

    /// One timed frame: optional heat pass, then a 1-sample render pass between timestamps.
    /// Returns (render ms, heat ms).
    pub fn timed(&mut self, u0: &Uni, acc_aux: &(wgpu::Buffer, wgpu::Buffer, wgpu::BindGroup), heat_target_ms: f64) -> (f64, f64) {
        let mut u = *u0;
        self.fill(&mut u);
        u.res[2] = 1;
        self.queue.write_buffer(&self.ubuf, 0, bytemuck::bytes_of(&u));
        self.queue.write_buffer(&self.heat_ub, 0, bytemuck::cast_slice(&[self.heat_iters, 0, 0, 0]));
        let mut enc = self.device.create_command_encoder(&Default::default());
        if heat_target_ms > 0.0 {
            let mut cp = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("heat"),
                timestamp_writes: Some(wgpu::ComputePassTimestampWrites { query_set: &self.qs, beginning_of_pass_write_index: Some(2), end_of_pass_write_index: Some(3) }),
            });
            cp.set_pipeline(&self.heat);
            cp.set_bind_group(0, &self.heat_bg, &[]);
            cp.dispatch_workgroups(256, 1, 1);
        }
        {
            let mut cp = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("shrubs"),
                timestamp_writes: Some(wgpu::ComputePassTimestampWrites { query_set: &self.qs, beginning_of_pass_write_index: Some(0), end_of_pass_write_index: Some(1) }),
            });
            cp.set_pipeline(&self.pipe);
            cp.set_bind_group(0, &acc_aux.2, &[]);
            cp.dispatch_workgroups(u.res[0].div_ceil(8), u.res[1].div_ceil(8), 1);
        }
        let nq = if heat_target_ms > 0.0 { 4 } else { 2 };
        enc.resolve_query_set(&self.qs, 0..nq, &self.ts_resolve, 0);
        enc.copy_buffer_to_buffer(&self.ts_resolve, 0, &self.ts_read, 0, 8 * nq as u64);
        self.queue.submit([enc.finish()]);
        self.ts_read.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        self.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
        let t: Vec<u64> = bytemuck::cast_slice::<u8, u64>(&self.ts_read.slice(..).get_mapped_range().unwrap()).to_vec();
        self.ts_read.unmap();
        let ms = |a: u64, b: u64| b.saturating_sub(a) as f64 * self.ts_period / 1e6;
        let r = ms(t[0], t[1]);
        let hm = if heat_target_ms > 0.0 { ms(t[2], t[3]) } else { 0.0 };
        if heat_target_ms > 0.0 && hm > 0.01 {
            let k = (heat_target_ms / hm).clamp(0.5, 2.0);
            self.heat_iters = ((self.heat_iters as f64 * k) as u32).clamp(16, 400_000);
        }
        (r, hm)
    }

    pub fn timing_buffers(&self, w: u32, h: u32) -> (wgpu::Buffer, wgpu::Buffer, wgpu::BindGroup) {
        let n = (w * h) as u64;
        let mk = || self.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: n * 16, usage: wgpu::BufferUsages::STORAGE, mapped_at_creation: false });
        let a = mk();
        let b = mk();
        let bg = self.bind(&a, &b);
        (a, b, bg)
    }
}
