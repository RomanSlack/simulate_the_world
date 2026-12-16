//! `trees-conifer/growth@1` behind the world-state `Sim` trait.
//!
//! Accepts `grow` on an object target. Params: `species`
//! (`"abies-lasiocarpa"` only in v1), `years` 1..=400, `salt` (u32),
//! optional `clear_mm` (suppression footprint for base candidates; not used
//! by growth). Inputs: hermetic; optional `neighbors` as
//! `[dE_mm, dN_mm, height_mm, crown_r_mm, species, age_yr]` (at most 64,
//! within 30 m); other captured fields (`anchor`, `ground`, `climate`,
//! provenance notes) are recorded but not read by growth@1, which grows on
//! flat ground (S5's model has no slope).

use crate::growth::v1::{self, Neighbor, Stand};
use stw_world_state::json::Value;
use stw_world_state::replay::CostEstimate;
use stw_world_state::{Event, InputMode, Kind, Orphan, Sim, SimId, SimTime, State, Summary, TICKS_PER_YEAR, Target};

/// The simulation's state: nothing until the `grow` event, then the stand
/// (one tree plus its captured neighbours) and the germination time.
pub struct GrowthState {
    pub t0: i64,
    pub stand: Option<Stand>,
}

#[derive(Default)]
pub struct GrowthSim;

const KINDS: [Kind; 1] = [Kind::Grow];
const SPECIES: [&str; 2] = ["abies-lasiocarpa", "picea-engelmannii"];

impl GrowthSim {
    pub fn sim_id() -> SimId {
        SimId::new("trees-conifer", "growth", 1)
    }
}

/// Parse `inputs.neighbors`.
pub fn neighbors_of(ev: &Event) -> Result<Vec<Neighbor>, String> {
    let Some(v) = ev.inputs.fields.get("neighbors") else { return Ok(Vec::new()) };
    let a = v.as_arr().ok_or("inputs.neighbors must be an array")?;
    if a.len() > 64 {
        return Err("at most 64 captured neighbours".into());
    }
    a.iter()
        .map(|n| {
            let n = n.as_arr().filter(|n| n.len() == 6).ok_or("neighbour must be [dE_mm, dN_mm, height_mm, crown_r_mm, species, age_yr]")?;
            let int = |k: usize, lo: i64, hi: i64, what: &str| n[k].as_int().filter(|x| (lo..=hi).contains(x)).ok_or(format!("neighbour {what} out of range {lo}..={hi}"));
            let species = n[4].as_str().and_then(|s| SPECIES.iter().position(|&x| x == s)).ok_or("neighbour species must be abies-lasiocarpa or picea-engelmannii")?;
            Ok(Neighbor {
                de_um: int(0, -30_000, 30_000, "dE_mm")? * 1000,
                dn_um: int(1, -30_000, 30_000, "dN_mm")? * 1000,
                height_mm: int(2, 1, 60_000, "height_mm")?,
                crown_r_mm: int(3, 1, 15_000, "crown_r_mm")?,
                species: species as u8,
                age_yr: int(5, 1, 1000, "age_yr")? as u32,
            })
        })
        .collect()
}

fn state(s: &State) -> &GrowthState {
    s.downcast_ref::<GrowthState>().expect("growth@1 state")
}

impl Sim for GrowthSim {
    fn id(&self) -> SimId {
        GrowthSim::sim_id()
    }
    fn kinds(&self) -> &[Kind] {
        &KINDS
    }
    fn step_ticks(&self) -> i64 {
        TICKS_PER_YEAR
    }
    fn commutes(&self, _a: &Event, _b: &Event) -> bool {
        false // two grows of one tree conflict
    }
    fn validate(&self, ev: &Event) -> Result<CostEstimate, String> {
        if ev.kind != Kind::Grow {
            return Err(format!("{} accepts grow only", self.id()));
        }
        if !matches!(ev.target, Target::Object(_)) {
            return Err("grow targets one object".into());
        }
        if ev.inputs.mode != InputMode::Hermetic {
            return Err("growth@1 is hermetic".into());
        }
        if ev.params.get("species").and_then(Value::as_str) != Some("abies-lasiocarpa") {
            return Err("growth@1 grows species abies-lasiocarpa only".into());
        }
        let years = ev.param_int("years").filter(|y| (1..=400).contains(y)).ok_or("years must be 1..=400")?;
        ev.param_int("salt").filter(|s| (0..=u32::MAX as i64).contains(s)).ok_or("salt must be a u32")?;
        if let Some(c) = ev.params.get("clear_mm") {
            c.as_int().filter(|c| (0..=50_000).contains(c)).ok_or("clear_mm must be 0..=50000")?;
        }
        for k in ev.params.keys() {
            if !["species", "years", "salt", "clear_mm"].contains(&k.as_str()) {
                return Err(format!("unknown param {k}"));
            }
        }
        neighbors_of(ev)?;
        // S5: 0.39 s at 80 years on one core, cost per year rising with size (about quadratic).
        Ok(CostEstimate { cpu_ms: (390 * years * years / 6400) as u64 + 1 })
    }
    fn process_end(&self, ev: &Event) -> SimTime {
        SimTime(ev.t.0.saturating_add(ev.param_int("years").unwrap_or(0).saturating_mul(TICKS_PER_YEAR)))
    }
    fn init(&self, _target: &Target) -> State {
        Box::new(GrowthState { t0: 0, stand: None })
    }
    fn advance(&self, s: &mut State, to: SimTime) {
        let g = s.downcast_mut::<GrowthState>().expect("growth@1 state");
        let Some(stand) = g.stand.as_mut() else { return };
        let target = (to.0 - g.t0).div_euclid(TICKS_PER_YEAR).clamp(0, stand.years_total as i64) as u16;
        while stand.year < target {
            stand.step();
        }
    }
    fn apply(&self, s: &mut State, ev: &Event) -> Result<(), Orphan> {
        let g = s.downcast_mut::<GrowthState>().expect("growth@1 state");
        if ev.kind != Kind::Grow {
            return Err(Orphan(format!("{} not handled by growth@1", ev.kind.name())));
        }
        if g.stand.is_some() {
            return Err(Orphan("tree already grown".into()));
        }
        let Target::Object(o) = &ev.target else { return Err(Orphan("not an object".into())) };
        let neighbors = neighbors_of(ev).map_err(Orphan)?;
        let key = v1::tree_key(o.cell.words(), o.index, ev.param_int("salt").unwrap_or(0) as u32);
        let years = ev.param_int("years").unwrap_or(0) as u16;
        g.t0 = ev.t.0;
        g.stand = Some(Stand::new(&[(key, key, 0, 0)], neighbors, years));
        Ok(())
    }
    fn encode(&self, s: &State) -> Vec<u8> {
        let g = state(s);
        let mut v = Vec::new();
        v.extend_from_slice(&g.t0.to_le_bytes());
        match &g.stand {
            None => v.push(0),
            Some(st) => {
                v.push(1);
                v.extend_from_slice(&v1::encode_state(st));
            }
        }
        v
    }
    fn decode(&self, _target: &Target, b: &[u8]) -> Result<State, String> {
        if b.len() < 9 {
            return Err("short growth state".into());
        }
        let t0 = i64::from_le_bytes(b[..8].try_into().unwrap());
        let stand = match b[8] {
            0 if b.len() == 9 => None,
            1 => Some(v1::decode_state(&b[9..])?),
            _ => return Err("bad growth state tag".into()),
        };
        Ok(Box::new(GrowthState { t0, stand }))
    }
    fn summary(&self, s: &State) -> Summary {
        match &state(s).stand {
            Some(st) => summarize(st),
            None => Summary::default(),
        }
    }
}

/// Summary of the first tree, millimetres relative to its root.
pub fn summarize(st: &Stand) -> Summary {
    let t = &st.trees[0];
    let nodes: Vec<([i32; 3], u32, u16, u8)> = t.nodes.iter().map(|n| (n.pos, n.parent, n.born, n.order)).collect();
    summarize_parts(&nodes, st.year, st.sp.needle_years, t.buds.len())
}

/// Summary from (pos um, parent, born, order) per node, root first; shared by
/// every growth version (the rule is part of each version's pinned output).
pub fn summarize_parts(nodes: &[([i32; 3], u32, u16, u8)], year: u16, needle_years: u16, buds: usize) -> Summary {
    let base = nodes[0].0;
    let mut bb = [i64::MAX, i64::MAX, i64::MAX, i64::MIN, i64::MIN, i64::MIN];
    let (mut height, mut r2, mut crown_base, mut foliage_mm) = (0i64, 0i64, i64::MAX, 0i64);
    for (k, &(pos, parent, born, order)) in nodes.iter().enumerate() {
        let d = [(pos[0] - base[0]) as i64, (pos[1] - base[1]) as i64, (pos[2] - base[2]) as i64];
        for a in 0..3 {
            bb[a] = bb[a].min(d[a]);
            bb[a + 3] = bb[a + 3].max(d[a]);
        }
        if order == 0 {
            height = height.max(d[2]);
        } else {
            crown_base = crown_base.min(d[2]);
        }
        r2 = r2.max(d[0] * d[0] + d[1] * d[1]);
        if k > 0 && year.saturating_sub(born) < needle_years {
            let p = nodes[parent as usize].0;
            foliage_mm += (((pos[0] - p[0]).unsigned_abs() + (pos[1] - p[1]).unsigned_abs() + (pos[2] - p[2]).unsigned_abs()) / 1000) as i64;
        }
    }
    Summary {
        height_mm: height / 1000,
        crown_radius_mm: r2.isqrt() / 1000,
        crown_base_mm: if crown_base == i64::MAX { 0 } else { crown_base / 1000 },
        // 0.05 m^2 of needle area per m of foliated shoot (S5) = 0.5 cm^2 per mm.
        leaf_area_cm2: foliage_mm / 2,
        bbox_mm: bb.map(|x| x / 1000),
        layer_slots: [nodes.len() as u32 - 1, buds as u32, 0, 0, 0, 0, 0, 0],
    }
}
