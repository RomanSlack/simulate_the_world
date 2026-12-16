//! The workspace layer id table (ADR 0015).
//!
//! `ObjectKey.layer` and every seed (`LayerSeed::new`, `LayerSeed::placement`,
//! `WorldSeeds::seed4`) take a u16 layer id, so the id decides what the world
//! looks like: renumbering a layer re-rolls all of its noise and moves all of
//! its objects. Rules:
//!
//! - Ids are **frozen and append-only**. An id merged to `main` is never
//!   changed or reused; a removed layer leaves a hole. New layers take the
//!   next free id, appended at the end of [`TABLE`].
//! - 0 means "no layer".
//! - Ids are not LAYERS.md row positions. The first 29 happen to follow the
//!   LAYERS.md order of 2026-12-10 (the provisional world-state table).
//! - Files never contain ids, only names; this table maps names at the edge.

/// (name, id) pairs. Append only; never edit or reorder an existing line.
pub const TABLE: &[(&str, u16)] = &[
    ("core-coords", 1),
    ("render-core", 2),
    ("streaming", 3),
    ("data-pipeline", 4),
    ("bench", 5),
    ("procgen-core", 6),
    ("world-state", 7),
    ("planet-shape", 8),
    ("terrain", 9),
    ("terrain-micro", 10),
    ("geology", 11),
    ("soil", 12),
    ("snow-ice", 13),
    ("water-lakes", 14),
    ("water-rivers", 15),
    ("ocean", 16),
    ("atmosphere", 17),
    ("celestial", 18),
    ("clouds", 19),
    ("weather", 20),
    ("lighting-gi", 21),
    ("materials", 22),
    ("camera-optics", 23),
    ("ecology", 24),
    ("grass", 25),
    ("shrubs", 26),
    ("trees-conifer", 27),
    ("trees-broadleaf", 28),
    ("flowers", 29),
];

const fn str_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// Id of a layer name. `const`, so a crate can write
/// `pub const MY_LAYER: u16 = layer_id("my-layer").unwrap();`
/// (an unknown name is then a compile error).
pub const fn layer_id(name: &str) -> Option<u16> {
    let mut i = 0;
    while i < TABLE.len() {
        if str_eq(TABLE[i].0, name) {
            return Some(TABLE[i].1);
        }
        i += 1;
    }
    None
}

/// Name of a layer id; `None` for 0, holes and unassigned ids.
pub fn layer_name(id: u16) -> Option<&'static str> {
    TABLE.iter().find(|&&(_, i)| i == id).map(|&(n, _)| n)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every id ever merged to `main`. This list only grows: if this test fails
    /// because an existing pair changed, the change is wrong (ADR 0015 point 2),
    /// not the test. Add new pairs at the end when a layer is appended.
    const PINNED: &[(&str, u16)] = &[
        ("core-coords", 1),
        ("render-core", 2),
        ("streaming", 3),
        ("data-pipeline", 4),
        ("bench", 5),
        ("procgen-core", 6),
        ("world-state", 7),
        ("planet-shape", 8),
        ("terrain", 9),
        ("terrain-micro", 10),
        ("geology", 11),
        ("soil", 12),
        ("snow-ice", 13),
        ("water-lakes", 14),
        ("water-rivers", 15),
        ("ocean", 16),
        ("atmosphere", 17),
        ("celestial", 18),
        ("clouds", 19),
        ("weather", 20),
        ("lighting-gi", 21),
        ("materials", 22),
        ("camera-optics", 23),
        ("ecology", 24),
        ("grass", 25),
        ("shrubs", 26),
        ("trees-conifer", 27),
        ("trees-broadleaf", 28),
        ("flowers", 29),
    ];

    #[test]
    fn pinned_ids_never_change() {
        for &(name, id) in PINNED {
            assert_eq!(layer_id(name), Some(id), "{name}");
            assert_eq!(layer_name(id), Some(name), "{id}");
        }
        // Append only: the table starts with the pinned pairs, in order.
        assert!(TABLE.len() >= PINNED.len());
        assert_eq!(&TABLE[..PINNED.len()], PINNED);
    }

    #[test]
    fn ids_and_names_unique_and_nonzero() {
        for (a, &(na, ia)) in TABLE.iter().enumerate() {
            assert_ne!(ia, 0, "{na}: 0 means no layer");
            for &(nb, ib) in &TABLE[a + 1..] {
                assert_ne!(na, nb, "duplicate name");
                assert_ne!(ia, ib, "duplicate id {ia}: {na} and {nb}");
            }
        }
    }

    #[test]
    fn unknown() {
        assert_eq!(layer_name(0), None);
        assert_eq!(layer_name(30), None);
        assert_eq!(layer_id("nope"), None);
        assert_eq!(layer_id("clouds "), None);
        const CLOUDS: u16 = layer_id("clouds").unwrap();
        assert_eq!(CLOUDS, 19);
    }
}
