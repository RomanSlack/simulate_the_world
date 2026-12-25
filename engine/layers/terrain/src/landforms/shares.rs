//! How much of a place each landform gets, from the lanes' own weights (ADR 0351, proposed).
//!
//! Each lane answers "do I belong here" without knowing the others, so on a mountain about four say
//! yes (median sum 4.1 above Little Cottonwood). Divided by the sum, each keeps a quarter of its height and the ground goes
//! smooth. Here the more specific landform goes first and leaves the rest to the next, like paint
//! over paint: share = weight x product of (1 - weight) of all before it. Continuous, no division.
//! Two sheets lie on each other and add up: what the ground is made into, and what is cut into it.
//!
//! Needs only `std`: `rustc --edition 2024 -O --test shares.rs`.

/// What the ground is made into, first come first served. Creep takes what is left.
/// Measured with 21 lanes; springs, flatirons, badlands, karst, rockglaciers, deltas, pediments,
/// troughs, faults and falls are placed by reasoning only.
const SHEET: [&str; 24] = [
    "playa", "dunes", "springs", "ledges", "slabs", "flatirons", "badlands", "karst", "tors", "rockglaciers",
    "taluscones", "scree", "debrisflows", "landslides", "moraines", "deltas", "benches", "pediments", "fans",
    "rivers", "troughs", "cirques", "nivation", "creep",
];
/// What is cut into it or stands out of it.
const CUT: [&str; 7] = ["faults", "falls", "crests", "chutes", "washes", "ribs", "gullies"];
/// Loose ground that water sinks into: no gullies there.
const DRY: [&str; 2] = ["taluscones", "scree"];

/// For each lane (by its place in `names`) those that go before it.
pub fn plan(names: &[&str]) -> Vec<Vec<usize>> {
    let at = |n: &&str| names.iter().position(|m| m == n);
    names.iter().map(|n| {
        let before = |list: &[&str]| list.iter().position(|m| m == n).map(|k| list[..k].iter().filter_map(at).collect::<Vec<_>>());
        let mut b = before(&SHEET).or(before(&CUT)).unwrap_or_default();
        if *n == "gullies" {
            b.extend(DRY.iter().filter_map(at));
        }
        b
    }).collect()
}

/// The share of lane `k`, given all weights (0 to 1) in the order the plan was made for.
pub fn share(plan: &[Vec<usize>], w: &[f32], k: usize) -> f32 {
    plan[k].iter().fold(w[k], |s, &b| s * (1.0 - w[b].clamp(0.0, 1.0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_takes_all_and_the_sheets_add_up() {
        let names = ["creep", "gullies", "ledges", "cirques", "taluscones", "crests"];
        let p = plan(&names);
        let all = |w: [f32; 6]| -> Vec<f32> { (0..6).map(|k| share(&p, &w, k)).collect() };
        assert_eq!(all([1.0, 0.0, 1.0, 1.0, 0.0, 0.0]), [0.0, 0.0, 1.0, 0.0, 0.0, 0.0]);
        assert_eq!(all([1.0, 1.0, 0.0, 0.0, 0.75, 0.0]), [0.25, 0.25, 0.0, 0.0, 0.75, 0.0]);
        // no sheet ever gives away more than there is
        for k in 0..4096u32 {
            let w: [f32; 6] = std::array::from_fn(|b| (k >> (2 * b) & 3) as f32 / 3.0);
            let s = all(w);
            assert!(s[0] + s[2] + s[3] + s[4] < 1.0001 && s[1] + s[5] < 1.0001, "{w:?} {s:?}");
        }
    }

    #[test]
    fn every_lane_of_the_sheet_yields_to_those_before_it() {
        let p = plan(&SHEET);
        assert!((0..SHEET.len()).all(|k| p[k].len() == k));
    }
}
