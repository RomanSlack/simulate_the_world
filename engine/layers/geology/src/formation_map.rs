//! Which formation a cell of the rock field is (ADR 0253): the side file `F18.form` of
//! `tools/build_formation.py`, laid over the field when it is loaded.
//!
//! The cell word's bits 28 to 30 held a topographic code that has read 3 (factor 1) in every cell
//! since the field was built on corrected albedo. They now hold the formation within the lithology
//! class, 0 where none is known, so everything that reads only the class works as before.

use std::path::{Path, PathBuf};

use super::forms::{alta, granite, ophir};
use super::{PAGE, RockField};

const FORM_BITS: u32 = 7 << 28;
const LITH_BITS: u32 = 15 << 24;

/// `$STW_GEOLOGY_FORMATION` (`0`: none), else `$STW_DATA/derived/geology/formation/v1`.
pub fn default_dir() -> Option<PathBuf> {
    match std::env::var_os("STW_GEOLOGY_FORMATION") {
        Some(d) if d == "0" => None,
        Some(d) => Some(d.into()),
        None => Some(std::env::var_os("STW_DATA").map(PathBuf::from).unwrap_or_else(|| "/data/stw".into()).join("derived/geology/formation/v1")),
    }
}

/// Clears the old code, then writes the formations of `dir` at level 18 and their most common
/// value in the coarser levels. Without a file every formation is 0.
pub fn apply(field: &mut RockField, dir: Option<&Path>) -> Result<(), String> {
    for w in &mut field.cells {
        *w &= !FORM_BITS;
    }
    let Some(file) = dir.map(|d| d.join("F18.form")).filter(|f| f.exists()) else { return Ok(()) };
    let bytes = std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let u = |o: usize| u32::from_le_bytes(bytes[o..o + 4].try_into().unwrap());
    let cells = PAGE * PAGE;
    if bytes.len() < 12 || &bytes[..8] != b"STWFRM01" || bytes.len() != 12 + u(8) as usize * (12 + cells) {
        return Err(format!("{}: bad header or size", file.display()));
    }
    let n = u(8) as usize;
    for k in 0..n {
        let Some(slot) = slot(field, 18, u(12 + 12 * k), u(16 + 12 * k), u(20 + 12 * k)) else { continue };
        for (w, &code) in field.cells[slot * cells..][..cells].iter_mut().zip(&bytes[12 + 12 * n + k * cells..]) {
            if code != 0 {
                *w = *w & !LITH_BITS | (code as u32 & 0x7f) << 24;
            }
        }
    }
    for level in (0..18).rev() {
        coarsen(field, level);
    }
    Ok(())
}

/// Rock colours of whole classes the field has wrong or not at all, from measured rows. They are
/// linear Rec.709, not satellite bands.
/// - granitic: the index holds the median of 30 m cells with grass and shade in them, darker and
///   yellower than ten measured granites. A blind review of one Little Cottonwood wall preferred the
///   stock's row (place-granite, 2026-12-25);
/// - shale and metamorphic (`all`): no colour, so such cells draw no rock at all. Not judged yet.
pub fn class_colours(end_members: &mut [[f32; 4]; 9], all: bool) {
    let mut set = |class: usize, row: &super::formation::Formation| {
        let [r, g, b] = row.mean_rgb();
        end_members[class] = [r, g, b, 1.0];
    };
    set(5, &granite::FORMATION);
    if all {
        set(4, &ophir::FORMATION);
        set(7, &alta::LITTLE_WILLOW);
    }
}

fn slot(field: &RockField, level: usize, face: u32, pi: u32, pj: u32) -> Option<usize> {
    let l = field.levels[level].as_ref().filter(|l| l.face == face)?;
    let (x, y) = (pi.checked_sub(l.pi0)?, pj.checked_sub(l.pj0)?);
    let s = (x < l.npi && y < l.npj).then(|| l.slots[(y * l.npi + x) as usize])?;
    (s != u32::MAX).then_some(s as usize)
}

/// Class and formation of each cell of `level`: the most common of its four children's, the
/// smaller code where two tie.
fn coarsen(field: &mut RockField, level: usize) {
    let Some(l) = field.levels[level].clone() else { return };
    for (g, &s) in l.slots.iter().enumerate().filter(|(_, s)| **s != u32::MAX) {
        let (pi, pj) = (l.pi0 + g as u32 % l.npi, l.pj0 + g as u32 / l.npi);
        for c in 0..(PAGE * PAGE) as u32 {
            let (ci, cj) = (2 * (pi * PAGE as u32 + c % PAGE as u32), 2 * (pj * PAGE as u32 + c / PAGE as u32));
            let child = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(a, b)| field.word(level + 1, l.face, ci + a, cj + b).map_or(0, |w| w >> 24 & 0x7f));
            let count = |x: u32| child.iter().filter(|c| **c == x).count();
            let best = child.into_iter().max_by_key(|&x| (count(x), std::cmp::Reverse(x))).unwrap_or(0);
            if best != 0 {
                let w = &mut field.cells[s as usize * PAGE * PAGE + c as usize];
                *w = *w & !(LITH_BITS | FORM_BITS) | best << 24;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Level, MAX_LEVEL, decode};

    fn field() -> RockField {
        let mut levels = vec![None; MAX_LEVEL + 1];
        levels[18] = Some(Level { face: 4, pi0: 10, pj0: 20, npi: 1, npj: 1, slots: vec![0] });
        levels[17] = Some(Level { face: 4, pi0: 5, pj0: 10, npi: 1, npj: 1, slots: vec![1] });
        let word = 200 | 0xFFFF << 8 | (2 | 3 << 4 | 1 << 7) << 24;
        RockField {
            dir: PathBuf::new(),
            levels,
            cells: vec![word; 2 * PAGE * PAGE],
            mask_base: vec![u32::MAX; 2],
            masks: Vec::new(),
            cover_base: vec![u32::MAX; 2],
            cover: Vec::new(),
            end_members: [[0.0; 4]; 9],
        }
    }

    #[test]
    fn formations_lie_over_the_field() {
        let dir = std::env::temp_dir().join(format!("stw-formation-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut b = b"STWFRM01".to_vec();
        for x in [1u32, 4, 10, 20] {
            b.extend(x.to_le_bytes());
        }
        let mut codes = vec![0u8; PAGE * PAGE];
        codes[..2].copy_from_slice(&[2 | 2 << 4, 2 | 2 << 4]); // two of the first parent's children
        codes[PAGE] = 4 | 1 << 4; // the third
        b.extend(codes);
        std::fs::write(dir.join("F18.form"), &b).unwrap();
        let mut f = field();
        apply(&mut f, Some(&dir)).unwrap();
        let at = |f: &RockField, l, i, j| decode(f.word(l, 4, i, j).unwrap());
        let c = at(&f, 18, 640, 1280);
        assert_eq!((c.lith, c.form, c.stand_on_rock, c.mask), (2, 2, true, None));
        assert_eq!(c.f, 200.0 / 255.0);
        let c = at(&f, 18, 640, 1281);
        assert_eq!((c.lith, c.form), (4, 1));
        let c = at(&f, 18, 650, 1290); // no map: the field's class, no formation, the old code gone
        assert_eq!((c.lith, c.form), (2, 0));
        let c = at(&f, 17, 320, 640);
        assert_eq!((c.lith, c.form), (2, 2));
        b.pop();
        std::fs::write(dir.join("F18.form"), &b).unwrap();
        assert!(apply(&mut field(), Some(&dir)).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn without_a_file_the_class_stays() {
        let mut f = field();
        apply(&mut f, None).unwrap();
        assert!(f.cells.iter().all(|w| *w == 200 | 0xFFFF << 8 | (2 | 1 << 7) << 24));
    }
}
