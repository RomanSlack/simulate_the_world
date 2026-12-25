//! Cottonwood and willow belt along the regenerated river. The plants are trees-broadleaf's:
//! here only the community they grow in is written into its copy of ecology's field, whose own
//! riparian strip follows the baked course.
//!
//! Cottonwoods and willows seed on fresh, moist bars, so the belt is wide and close to the
//! water inside a bend, thin on the eroding side, and rings old loops (Scott, Friedman and
//! Auble 1996; Merigliano 1998, "Cottonwood and willow demography on a young island").

use stw_ecology::{CommunityField, LEAF_LEVEL, PAGE, communities, field::{pack_state, unpack_state}};
use stw_planet_shape::{normal_from_geodetic, normal_to_key};
use stw_water_rivers::planform::Plane;

use crate::field::{TILE_M, Wet, WetField, noise, smooth};

/// Share of the riparian community at a plane point, 0 to 1.
pub fn share(w: &Wet, e: f64, n: f64) -> f32 {
    if w.sd < 0.0 || w.still < 0.0 {
        return 0.0;
    }
    let cut = w.cut();
    // Plants start above the bare part of a bar, and a step back from a crumbling edge.
    let from = 0.45 * w.run * (1.0 - cut) + (w.width() + 1.0) * cut;
    let to = 90.0 - 52.0 * cut;
    let river = smooth(from - 2.0, from + 3.0, w.sd) * (1.0 - smooth(0.55 * to, to, w.sd));
    let loops = 0.8 * smooth(1.0, 4.0, w.still) * (1.0 - smooth(12.0, 32.0, w.still));
    // Cohorts of seedlings that took: stands of 40 to 100 m with open meadow between.
    let stand = 0.62 * noise(e / 74.0, n / 74.0, 985) + 0.38 * noise(e / 29.0, n / 29.0, 986);
    let stand = smooth(0.27 + 0.12 * cut, 0.43 + 0.12 * cut, stand as f32);
    river.max(loops) * stand * (1.0 - w.marsh)
}

/// Writes the belt into the leaf level of `field`. Returns the cells changed.
pub fn plant(field: &mut CommunityField, wet: &WetField, plane: &Plane) -> usize {
    let name = "Inter-Mountain Basins Montane Riparian";
    let Some(id) = communities().iter().position(|c| c.name.contains(name)) else { return 0 };
    let Some(leaf) = field.state.get_mut(&LEAF_LEVEL) else { return 0 };
    let mut changed = 0;
    for (k, &slot) in wet.slots.iter().enumerate() {
        if slot == 0 {
            continue;
        }
        let (i, j) = ((k % wet.cols) as i32 + wet.i0, (k / wet.cols) as i32 + wet.j0);
        let (e0, n0) = (f64::from(i) * TILE_M, f64::from(j) * TILE_M);
        // The lattice is affine over a tile to within millimetres.
        let key = |e: f64, n: f64| {
            let (lat, lon) = plane.geodetic(e, n);
            let (k, sub) = normal_to_key(normal_from_geodetic(lat.to_radians(), lon.to_radians()), LEAF_LEVEL);
            (k, [k.i as f64 + sub.x, k.j as f64 + sub.y])
        };
        let (c, o) = key(e0, n0);
        let (x, y) = (key(e0 + TILE_M, n0).1, key(e0, n0 + TILE_M).1);
        let (ax, ay) = ([x[0] - o[0], x[1] - o[1]], [y[0] - o[0], y[1] - o[1]]);
        let det = ax[0] * ay[1] - ax[1] * ay[0];
        let corners = [o, x, y, [x[0] + ay[0], x[1] + ay[1]]];
        let range = |a: usize| {
            let v = corners.map(|c| c[a]);
            (v.iter().copied().fold(f64::MAX, f64::min).floor() as u32, v.iter().copied().fold(f64::MIN, f64::max).ceil() as u32)
        };
        let ((i0, i1), (j0, j1)) = (range(0), range(1));
        for cj in j0..=j1 {
            for ci in i0..=i1 {
                let d = [f64::from(ci) + 0.5 - o[0], f64::from(cj) + 0.5 - o[1]];
                let (u, v) = ((d[0] * ay[1] - d[1] * ay[0]) / det, (ax[0] * d[1] - ax[1] * d[0]) / det);
                if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
                    continue;
                }
                let (e, n) = (e0 + u * TILE_M, n0 + v * TILE_M);
                let Some(w) = wet.at(e, n) else { continue };
                let s = (share(&w, e, n) * 255.0) as u32;
                if s < 8 {
                    continue;
                }
                let Some(page) = leaf.page_index(c.face as u32, ci / PAGE, cj / PAGE) else { continue };
                let at = page * leaf.page_words() + (((cj % PAGE) * PAGE + ci % PAGE) * leaf.words) as usize;
                let (id0, id1, w0) = unpack_state(leaf.data[at]);
                // The larger of the two communities that were there keeps the rest.
                let old = if w0 >= 128 { id0 } else { id1 };
                let rest = if old >= stw_ecology::field::W_WATER { id as u32 } else { old };
                // The dominant community comes first.
                leaf.data[at] = if s >= 128 { pack_state(id as u32, rest, s) } else { pack_state(rest, id as u32, 255 - s) };
                changed += 1;
            }
        }
    }
    changed
}
