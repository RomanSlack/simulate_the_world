//! Layer name to u16 id table (spec open question 4).
//!
//! PROVISIONAL. The workspace has no published table yet and `procgen-core`
//! is the natural owner. Event files never contain these numbers: JSON names
//! layers by string, so event ids, logs and `state_hash`es do not depend on
//! this table. Only in-memory `ObjectKey.layer` values and `state_id` (a
//! cache key) do; changing the table invalidates caches, nothing else.
//! Ids follow the row order of LAYERS.md, starting at 1 (0 = none).

const TABLE: &[&str] = &[
    "core-coords",
    "render-core",
    "streaming",
    "data-pipeline",
    "bench",
    "procgen-core",
    "world-state",
    "planet-shape",
    "terrain",
    "terrain-micro",
    "geology",
    "soil",
    "snow-ice",
    "water-lakes",
    "water-rivers",
    "ocean",
    "atmosphere",
    "celestial",
    "clouds",
    "weather",
    "lighting-gi",
    "materials",
    "camera-optics",
    "ecology",
    "grass",
    "shrubs",
    "trees-conifer",
    "trees-broadleaf",
    "flowers",
];

pub fn layer_id(name: &str) -> Option<u16> {
    TABLE.iter().position(|&n| n == name).map(|p| p as u16 + 1)
}

pub fn layer_name(id: u16) -> Option<&'static str> {
    TABLE.get((id as usize).checked_sub(1)?).copied()
}

#[cfg(test)]
mod tests {
    #[test]
    fn round_trip() {
        for id in 1..=29u16 {
            assert_eq!(super::layer_id(super::layer_name(id).unwrap()), Some(id));
        }
        assert_eq!(super::layer_name(0), None);
        assert_eq!(super::layer_id("nope"), None);
    }
}
