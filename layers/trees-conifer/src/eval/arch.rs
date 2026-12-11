//! Architecture statistics of a grown tree, compared in `eval/score.py` with
//! published measurements (port of spike S5c's `arch.rs`; growth@2 has no
//! dead wood, so `dead_nodes` is always 0). Measurement only.

use super::Optics;
use crate::growth::v2::{Node, Species, Tree};
use std::fmt::Write as _;

/// One first-order branch (a branch whose base segment sits on the trunk).
#[derive(Clone, Debug)]
pub struct Branch {
    pub born: u16,
    /// Height of the insertion point above the base, metres.
    pub z_m: f64,
    /// Insertion angle from vertical, degrees, chord over the first 0.25 m of the axis.
    pub base_angle_deg: f64,
    /// Chord angle from vertical, insertion point to the axis tip.
    pub chord_angle_deg: f64,
    /// Horizontal reach of the branch axis, metres.
    pub reach_m: f64,
    pub alive: bool,
    pub foliated: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Arch {
    pub age: u16,
    pub height_m: f64,
    pub dbh_cm: f64,
    /// 95th percentile horizontal distance of foliated shoots from the stem, metres.
    pub crown_radius95_m: f64,
    /// Lowest foliated shoot (excluding shoots lying on the ground), metres.
    pub crown_base_m: f64,
    /// Leader height after each year 1..=age, metres.
    pub height_series_m: Vec<f64>,
    pub branches: Vec<Branch>,
    /// Total length of foliated shoots, metres.
    pub foliated_len_m: f64,
    /// One-sided needle area (projected), m^2, from the species needle model.
    pub needle_area_m2: f64,
    /// Pipe-model sapwood area at breast height: foliated tips x tip area, cm^2.
    pub sapwood_cm2: f64,
    pub nodes: usize,
    pub dead_nodes: usize,
    pub stems_at_bh: usize,
}

fn angle_from_vertical(d: [f64; 3]) -> f64 {
    let h = (d[0] * d[0] + d[1] * d[1]).sqrt();
    h.atan2(d[2]).to_degrees()
}

fn sub(a: [i32; 3], b: [i32; 3]) -> [f64; 3] {
    [(a[0] - b[0]) as f64 / 1e6, (a[1] - b[1]) as f64 / 1e6, (a[2] - b[2]) as f64 / 1e6]
}

/// Foliated at the end of `year`: younger than the needle retention at its
/// depth below the leader tip `tz` (um, [`Tree::top_z`]).
pub fn foliated(nd: &Node, year: u16, sp: &Species, tz: i64) -> bool {
    year.saturating_sub(nd.born) < sp.needle_years_at(tz - nd.pos[2] as i64)
}

/// Crown-outline radius, metres (trees-conifer-0010 proposal for `crown_r_mm`):
/// the radius of the circle with the area of the crown's vertical projection
/// outline, sampled as 16 equal azimuth sectors around the stem, each reaching
/// the farthest foliated shoot end in it (the drip line foresters measure):
/// sqrt(mean over sectors of r_k^2). Same quantity as ecology's crown area
/// target (pi r^2). Empty sectors count 0.
pub fn crown_outline_radius_m(t: &Tree, year: u16, sp: &Species) -> f64 {
    let base = t.nodes[0].pos;
    let tz = t.top_z() as i64;
    let mut rk = [0f64; 16];
    for nd in t.nodes.iter().skip(1) {
        if !foliated(nd, year, sp, tz) {
            continue;
        }
        let r = sub(nd.pos, base);
        let d = (r[0] * r[0] + r[1] * r[1]).sqrt();
        let a = r[1].atan2(r[0]) + std::f64::consts::PI; // 0..2 pi
        let k = ((a / (2.0 * std::f64::consts::PI) * 16.0) as usize).min(15);
        rk[k] = rk[k].max(d);
    }
    (rk.iter().map(|r| r * r).sum::<f64>() / 16.0).sqrt()
}

pub fn measure(t: &Tree, year: u16, sp: &Species, op: &Optics) -> Arch {
    let n = t.nodes.len();
    let base = t.nodes[0].pos;
    let tz = t.top_z() as i64;
    let mut a = Arch { age: year, nodes: n, ..Default::default() };

    // Leader height per year (order-0 nodes never shed).
    let mut hy = vec![0f64; year as usize + 1];
    for nd in &t.nodes {
        if nd.order == 0 {
            let z = (nd.pos[2] - base[2]) as f64 / 1e6;
            let b = (nd.born as usize).min(year as usize);
            if z > hy[b] {
                hy[b] = z;
            }
        }
    }
    for y in 1..hy.len() {
        hy[y] = hy[y].max(hy[y - 1]);
    }
    a.height_series_m = hy[1..].to_vec();
    a.height_m = *hy.last().unwrap();

    // DBH: lowest order-0 node at or above 1.3 m.
    let mut best = i64::MAX;
    for nd in &t.nodes {
        let z = nd.pos[2] as i64 - base[2] as i64;
        if nd.order == 0 && (1_300_000..best).contains(&z) {
            best = z;
            a.dbh_cm = nd.radius as f64 * 200.0;
        }
    }
    // Stems at breast height: segments crossing z = 1.3 m whose order is 0 (forks count).
    for nd in &t.nodes[1..] {
        let p = t.nodes[nd.parent as usize].pos;
        if nd.order == 0 && p[2] - base[2] < 1_300_000 && nd.pos[2] - base[2] >= 1_300_000 {
            a.stems_at_bh += 1;
        }
    }

    // Foliage, crown radius, crown base, sapwood.
    let mut has_child = vec![false; n];
    for nd in &t.nodes[1..] {
        has_child[nd.parent as usize] = true;
    }
    let mut dists = Vec::new();
    let mut crown_base = f64::MAX;
    let mut tips = 0usize;
    for (i, nd) in t.nodes.iter().enumerate().skip(1) {
        if !foliated(nd, year, sp, tz) {
            continue;
        }
        let p = t.nodes[nd.parent as usize].pos;
        let d = sub(nd.pos, p);
        a.foliated_len_m += (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        let r = sub(nd.pos, base);
        dists.push((r[0] * r[0] + r[1] * r[1]).sqrt());
        if r[2] > 0.1 {
            crown_base = crown_base.min(r[2]);
        }
        if !has_child[i] {
            tips += 1;
        }
    }
    dists.sort_by(|x, y| x.partial_cmp(y).unwrap());
    if !dists.is_empty() {
        a.crown_radius95_m = dists[(dists.len() * 95 / 100).min(dists.len() - 1)];
    }
    a.crown_base_m = if crown_base == f64::MAX { a.height_m } else { crown_base };
    a.needle_area_m2 = a.foliated_len_m * op.needle_area_per_m;
    a.sapwood_cm2 = tips as f64 * std::f64::consts::PI * (op.tip_radius_m * 100.0).powi(2);

    // First-order branches: base node = order 1 whose parent is order 0.
    // Walk each branch's main axis (order-1 continuation) to its tip.
    let mut main_child = vec![u32::MAX; n];
    for (i, nd) in t.nodes.iter().enumerate().skip(1) {
        if nd.main && nd.order >= 1 {
            main_child[nd.parent as usize] = i as u32;
        }
    }
    // Liveness of a branch: any node in its subtree (no dead wood); foliated: any foliated node.
    let mut branch_of = vec![u32::MAX; n];
    for (i, nd) in t.nodes.iter().enumerate().skip(1) {
        let p = nd.parent as usize;
        if nd.order == 1 && t.nodes[p].order == 0 {
            branch_of[i] = i as u32;
        } else if nd.order >= 1 {
            branch_of[i] = branch_of[p];
        }
    }
    let mut alive = vec![false; n];
    let mut fol = vec![false; n];
    for (i, nd) in t.nodes.iter().enumerate().skip(1) {
        let b = branch_of[i];
        if b != u32::MAX {
            alive[b as usize] = true;
            if foliated(nd, year, sp, tz) {
                fol[b as usize] = true;
            }
        }
    }
    for (i, nd) in t.nodes.iter().enumerate().skip(1) {
        if branch_of[i] != i as u32 {
            continue;
        }
        let origin = t.nodes[nd.parent as usize].pos;
        let mut k = i;
        let mut len = 0.0;
        let mut base_pt = nd.pos;
        let mut prev = origin;
        let mut got_base = false;
        loop {
            let d = sub(t.nodes[k].pos, prev);
            len += (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
            if !got_base && len >= 0.25 {
                base_pt = t.nodes[k].pos;
                got_base = true;
            }
            prev = t.nodes[k].pos;
            if main_child[k] == u32::MAX {
                break;
            }
            k = main_child[k] as usize;
        }
        if !got_base {
            base_pt = t.nodes[k].pos;
        }
        let chord = sub(t.nodes[k].pos, origin);
        a.branches.push(Branch {
            born: nd.born,
            z_m: (origin[2] - base[2]) as f64 / 1e6,
            base_angle_deg: angle_from_vertical(sub(base_pt, origin)),
            chord_angle_deg: angle_from_vertical(chord),
            reach_m: (chord[0] * chord[0] + chord[1] * chord[1]).sqrt(),
            alive: alive[i],
            foliated: fol[i],
        });
    }
    a
}

impl Arch {
    pub fn to_json(&self) -> String {
        let mut s = String::from("{");
        write!(
            s,
            "\"age\":{},\"height_m\":{:.4},\"dbh_cm\":{:.3},\"crown_radius95_m\":{:.4},\"crown_base_m\":{:.4},\"foliated_len_m\":{:.2},\"needle_area_m2\":{:.3},\"sapwood_cm2\":{:.3},\"nodes\":{},\"dead_nodes\":{},\"stems_at_bh\":{},",
            self.age,
            self.height_m,
            self.dbh_cm,
            self.crown_radius95_m,
            self.crown_base_m,
            self.foliated_len_m,
            self.needle_area_m2,
            self.sapwood_cm2,
            self.nodes,
            self.dead_nodes,
            self.stems_at_bh
        )
        .unwrap();
        let hs: Vec<String> = self.height_series_m.iter().map(|h| format!("{h:.4}")).collect();
        write!(s, "\"height_series_m\":[{}],", hs.join(",")).unwrap();
        let bs: Vec<String> = self
            .branches
            .iter()
            .map(|b| {
                format!(
                    "[{},{:.3},{:.1},{:.1},{:.3},{},{}]",
                    b.born, b.z_m, b.base_angle_deg, b.chord_angle_deg, b.reach_m, b.alive as u8, b.foliated as u8
                )
            })
            .collect();
        write!(s, "\"branch_cols\":[\"born\",\"z_m\",\"base_angle_deg\",\"chord_angle_deg\",\"reach_m\",\"alive\",\"foliated\"],\"branches\":[{}]}}", bs.join(",")).unwrap();
        s
    }
}
