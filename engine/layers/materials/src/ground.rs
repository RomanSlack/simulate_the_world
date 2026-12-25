//! Ground heights and plant densities on lattice nodes around the camera, for the standing steppe
//! (ADR 0103): a plant's foot is the same for every pixel. A worker thread evaluates the nodes that
//! come into range (a whole refill is about 450 ms); the frame only uploads finished ones, and the
//! shader draws plants no further than the nodes that have landed.

use std::cell::Cell;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use glam::{DVec2, DVec3};
use stw_ecology::landcover::LandCover;
use stw_render_core::GpuContext;

use crate::steppe;

/// Ground height (m above the ellipsoid) and normal at the finest-unit lattice point (face, I, J),
/// resolved to the given vertex level.
pub type GroundHeight = Box<dyn Fn(u8, u64, u64, u8) -> (f64, DVec3) + Send + Sync>;

/// Nodes per side of a grid (wrapped, so moving only fills the nodes that come in).
const N: i64 = 512;
/// Node spacing of the two grids, log2 of finest units: 2.2 m and 8.8 m.
const SHIFT: [u32; 2] = [10, 12];
/// Above this height over the ground (m) every plant is under a pixel.
const CEILING_M: f64 = 1500.0;
const MAX: u64 = (1 << 32) - 1;

/// The face a grid is on and its first node.
type Window = (u8, [i64; 2]);

/// Nodes that came into range, as one block that does not cross the texture's wrap.
struct Block {
    at: [i64; 2],
    size: [i64; 2],
    heights: Vec<f32>,
    plants: Vec<[u8; 4]>,
}

/// Everything grid `grid` lacked to move to `window`: applied in one frame, so the heights and
/// densities of a node always belong together.
struct Fill {
    grid: usize,
    window: Window,
    blocks: Vec<Block>,
}

struct Want {
    grid: usize,
    old: Option<[i64; 2]>,
    window: Window,
}

pub struct GroundGrid {
    height: Arc<GroundHeight>,
    tex: wgpu::Texture,
    /// Plant densities on the nodes of the coarser grid.
    density: wgpu::Texture,
    at: Cell<[Option<Window>; 2]>,
    busy: Cell<[bool; 2]>,
    want: Sender<Want>,
    done: Receiver<Fill>,
}

/// The blocks of window `new` that window `old` does not hold.
fn missing(new: [i64; 2], old: Option<[i64; 2]>) -> Vec<([i64; 2], [i64; 2])> {
    let mut strips = Vec::new();
    match old.filter(|p| (0..2).all(|k| (p[k] - new[k]).abs() < N)) {
        None => strips.push((new, [N, N])),
        Some(p) => {
            // rows that came in over the full width, then the columns beside the rows both hold
            let came = |k: usize| if new[k] > p[k] { (p[k] + N, new[k] - p[k]) } else { (new[k], p[k] - new[k]) };
            let ((y, h), (x, w)) = (came(1), came(0));
            strips.push(([new[0], y], [N, h]));
            strips.push(([x, new[1].max(p[1])], [w, N - h]));
        }
    }
    let split = |o: i64, n: i64| {
        let first = n.min(N - o.rem_euclid(N));
        [(o, first), (o + first, n - first)]
    };
    let mut blocks = Vec::new();
    for (o, s) in strips {
        for (y, h) in split(o[1], s[1]) {
            blocks.extend(split(o[0], s[0]).map(|(x, w)| ([x, y], [w, h])));
        }
    }
    blocks.retain(|(_, s)| s[0] > 0 && s[1] > 0);
    blocks
}

fn fill(height: &GroundHeight, cover: &LandCover, w: Want) -> Fill {
    let (shift, face) = (SHIFT[w.grid], w.window.0);
    let n = |v: i64| ((v.max(0) as u64) << shift).min(MAX);
    let blocks = missing(w.window.1, w.old).into_iter().map(|(at, size)| {
        let (mut heights, mut plants) = (Vec::with_capacity((size[0] * size[1]) as usize), Vec::new());
        for y in at[1]..at[1] + size[1] {
            for x in at[0]..at[0] + size[0] {
                let (h, normal) = height(face, n(x), n(y), 32 - shift as u8);
                heights.push(h as f32);
                if w.grid == 1 {
                    // the node's own up: against the camera's, plants would depend on the way here
                    let up = stw_planet_shape::cube::finest_to_normal(face, n(x), n(y));
                    plants.push(steppe::densities(cover, n(x) as u32, n(y) as u32, 1.0 - normal.dot(up) as f32));
                }
            }
        }
        Block { at, size, heights, plants }
    });
    Fill { grid: w.grid, window: w.window, blocks: blocks.collect() }
}

impl GroundGrid {
    pub fn new(height: GroundHeight, cover: Arc<LandCover>, tex: wgpu::Texture, density: wgpu::Texture) -> Self {
        let height = Arc::new(height);
        let ((want, wants), (out, done)) = (channel::<Want>(), channel());
        let h = height.clone();
        std::thread::Builder::new()
            .name("steppe-ground".into())
            .spawn(move || {
                // ends when the grid is dropped
                while let Ok(w) = wants.recv() {
                    if out.send(fill(&h, &cover, w)).is_err() {
                        return;
                    }
                }
            })
            .expect("steppe ground thread");
        GroundGrid { height, tex, density, at: Cell::new([None; 2]), busy: Cell::new([false; 2]), want, done }
    }

    /// Asks for the nodes that came into range and uploads those that are ready. Returns how far
    /// the 2.2 m and the 8.8 m grid reach around lattice point `c`, in their own nodes (0: not at
    /// all), or `None` when the camera is too high to need them. `wait`: do not return before
    /// everything in range has landed (stills and benches: the same frame every time).
    pub fn update(&self, gpu: &GpuContext, face: u8, c: DVec2, cam_h: f64, wait: bool) -> Option<[f32; 2]> {
        let unit = |x: f64| x.clamp(0.0, MAX as f64) as u64;
        if cam_h - (self.height)(face, unit(c.x), unit(c.y), 18).0 > CEILING_M {
            return None;
        }
        let window = |l: usize| (face, [(c.x as i64 >> SHIFT[l]) - N / 2, (c.y as i64 >> SHIFT[l]) - N / 2]);
        loop {
            while let Ok(f) = self.done.try_recv() {
                self.land(gpu, f);
            }
            let (at, mut busy) = (self.at.get(), self.busy.get());
            // the coarse grid first: plants need its densities, and it covers the near ground too
            for l in [1, 0] {
                let old = at[l].filter(|a| a.0 == face).map(|a| a.1);
                if !busy[l] && at[l] != Some(window(l)) {
                    busy[l] = self.want.send(Want { grid: l, old, window: window(l) }).is_ok();
                }
            }
            self.busy.set(busy);
            if !wait || busy == [false; 2] {
                break;
            }
            match self.done.recv() {
                Ok(f) => self.land(gpu, f),
                Err(_) => break,
            }
        }
        let at = self.at.get();
        Some([0, 1].map(|l| {
            let Some((_, o)) = at[l].filter(|a| a.0 == face) else { return 0.0 };
            let side = |c: f64, o: i64| {
                let x = c / (1u64 << SHIFT[l]) as f64 - o as f64;
                x.min(N as f64 - x)
            };
            side(c.x, o[0]).min(side(c.y, o[1])).ceil().max(0.0) as f32
        }))
    }

    fn land(&self, gpu: &GpuContext, f: Fill) {
        for b in &f.blocks {
            let write = |tex: &wgpu::Texture, z: u32, data: &[u8]| {
                gpu.queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: tex,
                        mip_level: 0,
                        origin: wgpu::Origin3d { x: b.at[0].rem_euclid(N) as u32, y: b.at[1].rem_euclid(N) as u32, z },
                        aspect: wgpu::TextureAspect::All,
                    },
                    data,
                    wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(b.size[0] as u32 * 4), rows_per_image: Some(b.size[1] as u32) },
                    wgpu::Extent3d { width: b.size[0] as u32, height: b.size[1] as u32, depth_or_array_layers: 1 },
                );
            };
            write(&self.tex, f.grid as u32, bytemuck::cast_slice(&b.heights));
            if f.grid == 1 {
                write(&self.density, 0, bytemuck::cast_slice(&b.plants));
            }
        }
        let (mut at, mut busy) = (self.at.get(), self.busy.get());
        at[f.grid] = Some(f.window);
        busy[f.grid] = false;
        self.at.set(at);
        self.busy.set(busy);
    }
}

/// `layers` wrapped grids of N x N nodes, 4 bytes each.
pub fn texture(gpu: &GpuContext, label: &str, layers: u32, format: wgpu::TextureFormat) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: N as u32, height: N as u32, depth_or_array_layers: layers },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The blocks are exactly the new window's nodes the old one lacks, each once, none across the wrap.
    #[test]
    fn blocks_cover_what_came_in() {
        let p = [1000, -300];
        for d in [[0, 0], [1, 0], [0, -1], [3, 2], [-7, 5], [-511, -511], [511, -1], [512, 0], [0, 600], [-5000, 9000]] {
            let new = [p[0] + d[0], p[1] + d[1]];
            let mut seen = std::collections::HashSet::new();
            for (at, s) in missing(new, Some(p)) {
                assert!((0..2).all(|k| at[k].rem_euclid(N) + s[k] <= N), "{d:?} {at:?} {s:?} crosses the wrap");
                for y in at[1]..at[1] + s[1] {
                    for x in at[0]..at[0] + s[0] {
                        assert!(seen.insert((x, y)), "{d:?} ({x}, {y}) twice");
                    }
                }
            }
            let has = |o: [i64; 2], x: i64, y: i64| (o[0]..o[0] + N).contains(&x) && (o[1]..o[1] + N).contains(&y);
            for y in new[1]..new[1] + N {
                for x in new[0]..new[0] + N {
                    assert_eq!(seen.contains(&(x, y)), !has(p, x, y), "{d:?} ({x}, {y})");
                }
            }
            assert!(seen.iter().all(|&(x, y)| has(new, x, y)));
        }
        assert_eq!(missing(p, None).iter().map(|b| b.1[0] * b.1[1]).sum::<i64>(), N * N);
    }
}
