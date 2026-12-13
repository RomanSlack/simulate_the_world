//! Persistent understory support from the same crown cells consumed by the
//! stand. Rebuild only at placement handoff or a 16 m field shift.
use glam::{DVec3, IVec3};
use stw_grass::Woodland;
use stw_trees_conifer_stand::pass::HandoverSlot;

pub struct Floor {
    handover: HandoverSlot,
    cells: Vec<[i32; 3]>,
    anchor: IVec3,
    grid: Woodland,
}

impl Floor {
    pub fn new(handover: HandoverSlot) -> Self {
        Self { handover, cells: Vec::new(), anchor: IVec3::MAX, grid: Woodland::default() }
    }

    /// Called before Stand::set_frame takes the handover. The stem list
    /// covers at least 800 m, well beyond the edges of our 256 m grid.
    pub fn update(&mut self, eye: DVec3) -> Woodland {
        if let Some((_, _, _, cells)) = self.handover.lock().unwrap().as_ref() {
            self.cells.clone_from(cells);
            self.anchor = IVec3::MAX;
        }
        let unit = 4.0 * f64::from(stw_trees_conifer_stand::CROWN_CELL_M);
        let anchor = (eye / unit).floor().as_ivec3() - IVec3::splat(8);
        if anchor != self.anchor {
            self.anchor = anchor;
            self.grid = raster(&self.cells, anchor);
        }
        let offset = eye / unit - anchor.as_dvec3();
        self.grid.offset = offset.as_vec3().extend(if self.cells.is_empty() { 0.0 } else { (1.0 / unit) as f32 }).to_array();
        self.grid
    }
}

// Each 4 m crown centre falls at an odd eighth of a 16 m cell. Integer
// trilinear weights sum to 512. Saturating addition is order independent.
fn raster(cells: &[[i32; 3]], anchor: IVec3) -> Woodland {
    let mut counts = [0u16; 4096];
    for &cell in cells {
        let p = IVec3::from_array(cell) - anchor * 4;
        if p.min_element() < -4 || p.max_element() > 63 {
            continue;
        }
        for i in 0..8 {
            let corner = IVec3::new(i & 1, (i >> 1) & 1, i >> 2);
            let q = (p >> 2u32) + corner;
            if q.min_element() < 0 || q.max_element() > 15 {
                continue;
            }
            let f = (p & IVec3::splat(3)) * 2 + IVec3::ONE;
            let w = (f + IVec3::splat(8) * (corner - IVec3::ONE)).abs();
            let index = (q.x + 16 * q.y + 256 * q.z) as usize;
            counts[index] = counts[index].saturating_add((w.x * w.y * w.z) as u16);
        }
    }
    let mut grid = Woodland::default();
    for (index, count) in counts.into_iter().enumerate() {
        let byte = (u32::from(count) + 4) / 8;
        grid.packed[index / 16][(index / 4) % 4] |= byte.min(255) << ((index % 4) * 8);
    }
    grid
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(g: &Woodland, x: usize, y: usize, z: usize) -> u32 {
        let k = x + 16 * y + 256 * z;
        g.packed[k / 16][(k / 4) % 4] >> (8 * (k % 4)) & 255
    }

    #[test]
    fn one_crown_rounds_to_nearest_byte() {
        let g = raster(&[[10, 11, 12]], IVec3::ZERO);
        assert_eq!(sample(&g, 3, 3, 3), 31);
        assert_eq!(sample(&g, 2, 2, 4), 0);
        let sum = g.packed.iter().flatten().flat_map(|w| w.to_le_bytes()).map(u32::from).sum::<u32>();
        assert!(sum.abs_diff(64) <= 4);
    }

    #[test]
    fn moving_the_window_and_reordering_stems_preserve_overlap() {
        let mut cells = vec![[-5, 6, 8], [8, 10, 6], [12, 10, 11], [16, 14, 15]];
        cells.extend([[-2, 12, 11]; 32]);
        let base = IVec3::new(-4, 0, 1);
        let g = raster(&cells, base);
        cells.reverse();
        let h = raster(&cells, base + IVec3::ONE);
        for x in 1..16 {
            for y in 1..16 {
                for z in 1..16 {
                    assert_eq!(sample(&g, x, y, z), sample(&h, x - 1, y - 1, z - 1));
                }
            }
        }
    }
}
