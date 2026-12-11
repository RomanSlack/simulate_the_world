//! Community id table (`data/community_ids.csv`, built by `tools/community_table.py` from the
//! ecology-0003 tables). The id is the row index of `communities.csv` and is what
//! `CommunityState::ids` holds; it is compiled into the crate, so ids never depend on a field
//! build.

use std::sync::OnceLock;

use crate::NUM_STRATA;

const CSV: &str = include_str!("../data/community_ids.csv");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Community {
    pub id: u16,
    /// LANDFIRE BpS model code, the key into `communities.csv`, `succession.csv` and
    /// `composition.csv`.
    pub model_code: String,
    pub bps_code: u32,
    /// LANDFIRE BpS raster values that map to this community.
    pub raster_values: Vec<u32>,
    pub name: String,
    pub nonvegetated: bool,
    /// Expected cover per stratum, Q16: the BpS succession classes' upper-lifeform cover
    /// midpoints weighted by their reference percentages. Placeholder until ecology-0007
    /// (succession per cell) and ecology-0006/0008 (lower strata); lower strata are 0.
    pub cover_q16: [u16; NUM_STRATA],
}

/// Split one CSV line (RFC 4180 quoting, no embedded newlines).
fn split_csv(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, quoted) {
            ('"', true) if chars.peek() == Some(&'"') => {
                cur.push('"');
                chars.next();
            }
            ('"', _) => quoted = !quoted,
            (',', false) => out.push(std::mem::take(&mut cur)),
            _ => cur.push(c),
        }
    }
    out.push(cur);
    out
}

/// All communities, indexed by id.
pub fn communities() -> &'static [Community] {
    static TABLE: OnceLock<Vec<Community>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut lines = CSV.lines();
        let header = split_csv(lines.next().expect("community_ids.csv header"));
        assert_eq!(header[0], "id");
        assert_eq!(header.len(), 6 + NUM_STRATA);
        lines
            .filter(|l| !l.trim().is_empty())
            .enumerate()
            .map(|(row, l)| {
                let f = split_csv(l);
                let id: u16 = f[0].parse().expect("id");
                assert_eq!(id as usize, row, "community ids must be row indices");
                let mut cover_q16 = [0u16; NUM_STRATA];
                for (k, c) in cover_q16.iter_mut().enumerate() {
                    *c = f[6 + k].parse().expect("cover");
                }
                Community {
                    id,
                    model_code: f[1].clone(),
                    bps_code: f[2].parse().expect("bps_code"),
                    raster_values: f[3]
                        .split(';')
                        .map(|v| v.parse().expect("raster value"))
                        .collect(),
                    name: f[4].clone(),
                    nonvegetated: f[5] == "True",
                    cover_q16,
                }
            })
            .collect()
    })
}

/// Cover table indexed by id, for [`crate::blend_cover`].
pub fn cover_table() -> Vec<[u16; NUM_STRATA]> {
    communities().iter().map(|c| c.cover_q16).collect()
}
