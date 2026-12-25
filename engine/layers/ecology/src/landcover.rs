//! Ground cover of gentle land as four shares per level-18 cell (35 m), for the standing steppe
//! that `materials` draws beyond the grass (ADR 0103): what the community field and the river
//! network say about shrubs, moisture and salt at a place.
//!
//! The shares are estimates per community from its BpS description (README "Species and
//! structure"; UNVERIFIED against plots until ecology-0007), not measured cover.

use rayon::prelude::*;

use crate::pages::PageSet;
use crate::table::communities;
use crate::{PAGE, field::unpack_state};

/// RGBA8 texels over the bounding rectangle of the pages: r shrub cover, g moisture,
/// b salt, a share of the cell that is steppe at all.
pub struct LandCover {
    pub face: u32,
    /// Level-18 cell of texel (0, 0).
    pub origin: [u32; 2],
    pub size: [u32; 2],
    pub rgba: Vec<u8>,
}

/// A stretch of channel: level-18 cell coordinates and the half width (cells) of the ground it
/// waters.
pub struct Wet {
    pub at: [f64; 2],
    pub reach: f64,
}

/// (shrub, moisture, salt, steppe) of a community by its BpS name. `steppe` is 1 where open
/// ground with bunchgrass and low shrubs is what grows there, 0 for forest, woodland, chaparral,
/// alpine ground and rock, which other layers draw.
pub fn shares(name: &str) -> [f32; 4] {
    let n = name.to_lowercase();
    let has = |s: &str| n.contains(s);
    if has("riparian") {
        [0.90, 0.90, 0.0, 1.0]
    } else if has("meadow") || has("marsh") {
        [0.05, 0.90, 0.0, 1.0]
    } else if has("greasewood") {
        [0.36, 0.25, 0.60, 1.0]
    } else if has("salt desert") {
        [0.28, 0.05, 0.75, 1.0]
    } else if has("montane sagebrush") {
        [0.45, 0.30, 0.0, 1.0]
    } else if has("sagebrush") {
        [0.50, 0.15, 0.05, 1.0]
    } else if has("semi-desert grassland") || has("semi-desert shrub-steppe") {
        [0.22, 0.10, 0.10, 1.0]
    } else if has("grassland") {
        [0.08, 0.45, 0.0, 1.0]
    } else if has("gambel oak") {
        [0.08, 0.30, 0.0, 1.0] // the grass between the clumps; shrubs draws the oak
    } else {
        [0.0; 4]
    }
}

/// `None` without pages, or when they span more than a texture holds. Only the face of the first
/// page is covered: the area of interest lies on one.
pub fn land_cover(state: &PageSet, water: &[Wet]) -> Option<LandCover> {
    assert_eq!(state.level, 18);
    let table: Vec<[f32; 4]> = communities().iter().map(|c| shares(&c.name)).collect();
    let of = |id: u32| table.get(id as usize).copied().unwrap_or([0.0; 4]); // water and no data: nothing stands
    let face = state.keys.first()?.0;
    let (mut lo, mut hi) = ([u32::MAX; 2], [0u32; 2]);
    for k in state.keys.iter().filter(|k| k.0 == face) {
        lo = [lo[0].min(k.1), lo[1].min(k.2)];
        hi = [hi[0].max(k.1), hi[1].max(k.2)];
    }
    let origin = [lo[0] * PAGE, lo[1] * PAGE];
    let size = [(hi[0] - lo[0] + 1) * PAGE, (hi[1] - lo[1] + 1) * PAGE];
    if size[0].max(size[1]) > 8192 {
        return None;
    }
    let (w, h) = (size[0] as usize, size[1] as usize);
    let n = PAGE as usize;
    // One band per row of pages, each on its own: the channels are sorted into the bands they reach.
    let mut channels: Vec<Vec<([f64; 2], f64)>> = vec![Vec::new(); h / n];
    for p in water {
        let c = [p.at[0] - origin[0] as f64, p.at[1] - origin[1] as f64];
        let r = (2.0 * p.reach).ceil();
        let rows = (c[1] - r).max(0.0) as usize..((c[1] + r + 1.0).max(0.0) as usize).min(h);
        if !rows.is_empty() {
            channels[rows.start / n..=(rows.end - 1) / n].iter_mut().for_each(|b| b.push((c, p.reach)));
        }
    }
    let mut rgba = vec![0u8; w * h * 4];
    rgba.par_chunks_mut(w * n * 4).zip(&channels).enumerate().for_each(|(band, (out, water))| {
        let mut v = vec![[0.0f32; 4]; w * n];
        for (k, page) in state.keys.iter().zip(state.data.chunks_exact(n * n)).filter(|(k, _)| k.0 == face && (k.2 - lo[1]) as usize == band) {
            let x0 = (k.1 - lo[0]) as usize * n;
            for (c, &word) in page.iter().enumerate() {
                let (id0, id1, w0) = unpack_state(word);
                let t = w0 as f32 / 255.0;
                let (a, b) = (of(id0), of(id1));
                v[c / n * w + x0 + c % n] = std::array::from_fn(|q| a[q] * t + b[q] * (1.0 - t));
            }
        }
        // Ground watered by a channel: wet meadow, fading to the community's own cover. The nearest
        // channel counts, by squared distance over its squared reach.
        let mut near = vec![f64::INFINITY; w * n];
        for &(c, reach) in water {
            let r = (2.0 * reach).ceil();
            let y0 = band * n;
            for y in ((c[1] - r).max(0.0) as usize).max(y0)..((c[1] + r + 1.0) as usize).min(y0 + n) {
                for x in (c[0] - r).max(0.0) as usize..((c[0] + r + 1.0).max(0.0) as usize).min(w) {
                    let d2 = (x as f64 + 0.5 - c[0]).powi(2) + (y as f64 + 0.5 - c[1]).powi(2);
                    let q = &mut near[(y - y0) * w + x];
                    *q = q.min(d2 / (reach * reach));
                }
            }
        }
        for ((t, &q), px) in v.iter_mut().zip(&near).zip(out.chunks_exact_mut(4)) {
            let s = (-q).exp() as f32;
            t[0] += (0.80 * t[3] - t[0]).max(0.0) * s * s; // willow and rose along the bank
            t[1] += (0.95 * t[3] - t[1]).max(0.0) * s;
            t[2] *= 1.0 - 0.9 * s;
            for (o, x) in px.iter_mut().zip(*t) {
                *o = (x.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            }
        }
    });
    Some(LandCover { face, origin, size, rgba })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack_state;

    #[test]
    fn channel_waters_its_banks_only() {
        let id = communities().iter().find(|c| c.name.contains("Greasewood")).unwrap().id as u32;
        let n = (PAGE * PAGE) as usize;
        let s = PageSet { level: 18, words: 1, keys: vec![(4, 3, 5)], data: vec![pack_state(id, id, 255); n] };
        let at = [3.0 * 64.0 + 32.0, 5.0 * 64.0 + 32.0];
        let c = land_cover(&s, &[Wet { at, reach: 3.0 }]).unwrap();
        assert_eq!((c.origin, c.size), ([192, 320], [64, 64]));
        let px = |x: usize, y: usize| &c.rgba[(y * 64 + x) * 4..][..4];
        assert!(px(32, 32)[1] > 230 && px(32, 32)[2] < 30, "{:?}", px(32, 32));
        let dry = shares("Greasewood").map(|x| (x * 255.0 + 0.5) as u8);
        assert_eq!(px(2, 2), dry);
        assert!(land_cover(&PageSet { level: 18, words: 1, keys: vec![], data: vec![] }, &[]).is_none());
    }


    /// The bands are built apart: a channel on the line between two waters both alike.
    #[test]
    fn channel_waters_both_sides_of_a_page_edge() {
        let id = communities().iter().find(|c| c.name.contains("Greasewood")).unwrap().id as u32;
        let s = PageSet { level: 18, words: 1, keys: vec![(4, 3, 5), (4, 3, 6)], data: vec![pack_state(id, id, 255); (2 * PAGE * PAGE) as usize] };
        let c = land_cover(&s, &[Wet { at: [3.0 * 64.0 + 32.0, 6.0 * 64.0], reach: 3.0 }]).unwrap();
        assert_eq!(c.size, [64, 128]);
        let row = |y: usize| &c.rgba[y * 256..][..256];
        for d in 0..8 {
            assert_eq!(row(63 - d), row(64 + d), "{d}");
        }
        assert_ne!(row(64), row(80));
    }
    #[test]
    fn forest_water_and_no_data_carry_no_steppe() {
        assert_eq!(shares("Rocky Mountain Aspen Forest and Woodland"), [0.0; 4]);
        for id in [1022u32, 1023] {
            let s = PageSet { level: 18, words: 1, keys: vec![(4, 3, 5)], data: vec![pack_state(id as _, id as _, 255); (PAGE * PAGE) as usize] };
            assert!(land_cover(&s, &[]).unwrap().rgba.iter().all(|&x| x == 0));
        }
    }
}
