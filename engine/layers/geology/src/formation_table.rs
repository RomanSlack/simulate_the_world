//! The one table of formation numbers (ADR 0253), by lithology class and formation, and its
//! Slang copy `shaders/formation.slang`. After a change of a row:
//! `STW_WRITE_FORMATION=1 cargo test -p stw-geology formation_table`.

use crate::formation::Formation;
use crate::forms::{big_cottonwood, granite, limestones, mineral_fork, mutual, ophir, tintic};

pub const CLASSES: usize = 9;
pub const FORMS: usize = 8;

/// One formation of the map. The codes are those of `tools/build_formation.py`.
pub struct Entry {
    pub class: usize,
    pub form: usize,
    pub name: &'static str,
    /// Cells of the rock field times their rock fraction (`formation.json`, "rock_cells").
    pub rock_cells: f32,
    /// Median June albedo of its cells over half rock (`tools/formation_colour.py`): the satellite's
    /// bands, with the plants and shadows of a 38 m cell in it, so only its ratio to others of
    /// the class is used.
    pub seen: [f32; 3],
    /// Measured numbers, where an agent has delivered them.
    pub row: Option<&'static Formation>,
}

const fn entry(class: usize, form: usize, name: &'static str, rock_cells: f32, seen: [f32; 3], row: Option<&'static Formation>) -> Entry {
    Entry { class, form, name, rock_cells, seen, row }
}

/// Formations with fewer than 40 cells over half rock are left out: they keep the class's colour.
pub static TABLE: &[Entry] = &[
    entry(2, 1, "Tintic Quartzite", 1465.1, [0.116, 0.104, 0.059], Some(&tintic::FORMATION)),
    entry(2, 2, "Mutual Formation", 1112.8, [0.096, 0.086, 0.049], Some(&mutual::FORMATION)),
    entry(2, 3, "Big Cottonwood Formation, quartzite", 6925.7, [0.116, 0.103, 0.060], Some(&big_cottonwood::FORMATION)),
    // class 4 has no rock colour in the field, so this argillite stays in class 2
    entry(2, 4, "Big Cottonwood Formation, argillite", 3085.3, [0.108, 0.091, 0.054], Some(&big_cottonwood::FORMATION_ARGILLITE)),
    entry(2, 5, "Mineral Fork Tillite", 688.7, [0.105, 0.088, 0.052], Some(&mineral_fork::FORMATION)),
    entry(2, 6, "Weber Sandstone", 694.5, [0.084, 0.085, 0.046], None),
    entry(2, 7, "Nugget Sandstone", 981.7, [0.095, 0.086, 0.050], None),
    entry(3, 1, "Maxfield Limestone", 291.5, [0.129, 0.116, 0.073], Some(&limestones::FORMATIONS[2])),
    entry(3, 2, "Fitchville to Humbug limestones", 2414.5, [0.105, 0.097, 0.058], Some(&limestones::FORMATIONS[0])),
    entry(3, 3, "Round Valley Limestone", 184.8, [0.107, 0.108, 0.059], None),
    entry(3, 5, "Thaynes Formation", 608.0, [0.076, 0.081, 0.043], None),
    entry(3, 6, "Twin Creek Limestone", 277.8, [0.101, 0.100, 0.058], None),
    // without effect until class 4 has a rock colour of its own: one entry is its own mean
    entry(4, 1, "Ophir Formation", 25.9, [0.184, 0.151, 0.105], Some(&ophir::FORMATION)),
    entry(5, 1, "Little Cottonwood stock", 10532.8, [0.136, 0.127, 0.079], Some(&granite::FORMATION)),
    entry(5, 2, "Alta stock", 366.3, [0.145, 0.128, 0.078], None),
];

pub fn find(class: usize, form: usize) -> Option<&'static Entry> {
    TABLE.iter().find(|e| (e.class, e.form) == (class, form))
}

/// Colour of a formation over the mean of the named formations of its class, by rock area, so
/// that the class keeps the mean the satellite measured. 1 where the table has no entry.
pub fn tint(class: usize, form: usize) -> [f32; 3] {
    let Some(e) = find(class, form) else { return [1.0; 3] };
    let of = || TABLE.iter().filter(|x| x.class == class);
    let area: f32 = of().map(|x| x.rock_cells).sum();
    std::array::from_fn(|k| e.seen[k] * area / of().map(|x| x.seen[k] * x.rock_cells).sum::<f32>())
}

/// The Slang copy.
pub fn slang() -> String {
    let mut s = String::from("// Generated from src/formation_table.rs (ADR 0253): do not edit.\n");
    s += "// Colour of a rock formation over the mean of its lithology class, by the low 7 bits of\n";
    s += "// geology.rock's code: class | formation << 4.\n";
    s += &format!("static const float3 FORMATION_TINT[{}] = {{\n", CLASSES * FORMS);
    for class in 0..CLASSES {
        for form in 0..FORMS {
            let [r, g, b] = tint(class, form);
            let name = find(class, form).map_or(String::new(), |e| format!(" // {}", e.name));
            s += &format!("    float3({r:.3}, {g:.3}, {b:.3}),{name}\n");
        }
    }
    s += "};\n\nfloat3 formation_tint(uint code)\n{\n";
    s += &format!("    return FORMATION_TINT[min(code & 15u, {}u) * {FORMS}u + ((code >> 4u) & 7u)];\n}}\n", CLASSES - 1);
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_are_sound_and_the_class_mean_stays() {
        for e in TABLE {
            if let Some(f) = e.row {
                f.check().unwrap();
            }
            assert!((1..CLASSES).contains(&e.class) && (1..FORMS).contains(&e.form) && e.rock_cells > 0.0, "{}", e.name);
            assert_eq!(TABLE.iter().filter(|x| (x.class, x.form) == (e.class, e.form)).count(), 1, "{}", e.name);
            for k in 0..3 {
                let of = || TABLE.iter().filter(|x| x.class == e.class);
                let mean = of().map(|x| tint(x.class, x.form)[k] * x.rock_cells).sum::<f32>() / of().map(|x| x.rock_cells).sum::<f32>();
                assert!((mean - 1.0).abs() < 1e-3, "class {}: mean tint {mean}", e.class);
            }
        }
    }

    /// Olympus: the steep Mutual cliffs are darker than the Tintic slabs below them, and not greener.
    #[test]
    fn mutual_is_darker_than_tintic() {
        let (t, m) = (tint(2, 1), tint(2, 2));
        assert!((0.78..0.88).contains(&(m[1] / t[1])) && m[1] / m[0] < 1.01 * t[1] / t[0], "{t:?} {m:?}");
    }

    #[test]
    fn slang_copy_is_current() {
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/shaders/formation.slang");
        if std::env::var_os("STW_WRITE_FORMATION").is_some() {
            std::fs::write(file, slang()).unwrap();
        }
        assert_eq!(std::fs::read_to_string(file).unwrap(), slang(), "run with STW_WRITE_FORMATION=1");
    }
}
