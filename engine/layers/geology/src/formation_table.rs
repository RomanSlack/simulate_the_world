//! The one table of formation numbers (ADR 0253), by lithology class and formation, and its
//! Slang copy `shaders/formation.slang`. After a change of a row:
//! `STW_WRITE_FORMATION=1 cargo test -p stw-geology formation_table`.

use crate::formation::{Formation, Shares};
use crate::forms::{big_cottonwood, limestones, ophir, tintic};

pub const CLASSES: usize = 9;
pub const FORMS: usize = 8;

/// A row and the bedrock it stands for: cells of the field times their rock fraction
/// (`tools/build_formation.py`, "rock_cells"), the weight of its colour in the class mean.
pub type Row = (Formation, f32);

/// Row of (class, formation), `None` where nothing is measured: those keep the class's look.
pub fn row(class: usize, form: usize) -> Option<&'static Row> {
    ROWS.iter().find(|r| r.0 == class && r.1 == form).map(|r| &r.2)
}

/// (class, formation, row). The codes are those of `tools/build_formation.py`.
pub static ROWS: &[(usize, usize, Row)] = &[
    (2, 1, (tintic::FORMATION, 1465.1)),
    (2, 2, (MUTUAL_INTERIM, 1112.8)),
    (2, 3, (big_cottonwood::FORMATION, 6925.7)),
    // class 4 has no rock colour in the field, so the argillite of a quartzite formation stays in class 2
    (2, 4, (big_cottonwood::FORMATION_ARGILLITE, 3085.3)),
    (3, 1, (limestones::FORMATIONS[2], 291.5)), // Maxfield
    (3, 2, (limestones::FORMATIONS[0], 2414.5)), // Deseret for all Mississippian limestones
    (4, 1, (ophir::FORMATION, 25.9)), // without effect until class 4 has a rock colour of its own
];

/// Colours and shares as rock-mutual has them in its worktree at 00:15 (not pushed yet), the rest
/// copied from the Tintic. Replace by `mutual::FORMATION`.
const MUTUAL_INTERIM: Formation = Formation {
    name: "Mutual Formation (interim)",
    bed_dip: Some((49.1, 341.9)),
    fresh: [0.165, 0.104, 0.111],
    weathered: [0.356, 0.280, 0.244],
    stained: [0.306, 0.133, 0.085],
    share: Shares { fresh: 0.04, stained: 0.08, varnish: 0.12, lichen_dark: 0.20, lichen_green: 0.06 },
    ..tintic::FORMATION
};

/// Colour of a formation over the mean of its class, so that the class keeps the mean the
/// satellite measured: 1 where there is no row. The rock itself is compared, under one coat of
/// varnish and lichen, the class's mean: the coats are estimates by eleven hands, and their
/// differences would say more than the rocks'.
pub fn tint(class: usize, form: usize) -> [f32; 3] {
    let Some(r) = row(class, form) else { return [1.0; 3] };
    let mean = |v: &dyn Fn(&Formation) -> f32| {
        let of = || ROWS.iter().filter(|x| x.0 == class).map(|x| &x.2);
        of().map(|r| v(&r.0) * r.1).sum::<f32>() / of().map(|r| r.1).sum::<f32>()
    };
    let coat = |f: &Formation| f.share.varnish + f.share.lichen_dark + f.share.lichen_green;
    let clean = 1.0 - mean(&coat);
    std::array::from_fn(|k| {
        let over = mean(&|f| f.mean_rgb()[k] - (1.0 - coat(f)) * f.bare_rgb()[k]);
        (over + clean * r.0.bare_rgb()[k]) / (over + clean * mean(&|f| f.bare_rgb()[k]))
    })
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
            let name = row(class, form).map_or("", |r| r.0.name);
            s += &format!("    float3({r:.3}, {g:.3}, {b:.3}), // {class} {form} {name}").trim_end().replace(" ,", ",");
            s += "\n";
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
    fn rows_are_sound_and_the_class_mean_stays() {
        for (class, form, (f, weight)) in ROWS {
            f.check().unwrap();
            assert!((1..CLASSES).contains(class) && (1..FORMS).contains(form) && *weight > 0.0, "{}", f.name);
            assert_eq!(ROWS.iter().filter(|r| (r.0, r.1) == (*class, *form)).count(), 1, "{}", f.name);
            for k in 0..3 {
                let of = || ROWS.iter().filter(|r| r.0 == *class);
                let mean = of().map(|r| tint(r.0, r.1)[k] * r.2.1).sum::<f32>() / of().map(|r| r.2.1).sum::<f32>();
                assert!((mean - 1.0).abs() < 1e-3, "class {class}: mean tint {mean}");
            }
        }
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
