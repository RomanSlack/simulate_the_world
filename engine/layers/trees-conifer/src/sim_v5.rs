//! `trees-conifer/growth@5` behind the world-state `Sim` trait: growth@2's
//! engine, kinds, params and state encoding with growth@5's species table
//! ([`crate::growth::v5`]). Summary as growth@4's (crown-outline radius and
//! leaf area at the measured 0.0334 m^2 per m of shoot, same integer rule).
//!
//! Kinds:
//! - `grow` (process over `years`): params and inputs as growth@1 (`species`
//!   `"abies-lasiocarpa"`, `years` 1..=400, `salt` u32, optional `clear_mm`;
//!   hermetic, optional captured `neighbors`). Genesis event of the tree.
//! - `break-limb` (instantaneous): params `whorl` (stem year the limb sits
//!   on, 1..=400) and `limb` (0..=63, index among that whorl's first-order
//!   limbs in node order, [`Tree::limbs`](crate::growth::v2::Tree::limbs)).
//!   Removes the limb and everything it carries; growth continues without it.
//!   Orphaned if the tree has no such limb at that time.
//! - `remove` (instantaneous, no params): the tree is gone; growth stops and
//!   the summary is empty. Later events on the target are orphans.

use crate::growth::{v2, v5};
use crate::sim::summarize_parts;
use crate::sim_v4::outline_and_foliage;
use stw_world_state::json::Value;
use stw_world_state::replay::CostEstimate;
use stw_world_state::{Event, InputMode, Kind, Orphan, Sim, SimId, SimTime, State, Summary, TICKS_PER_YEAR, Target};

/// `inputs.neighbors`, parsed and bounded as in growth@1.
fn neighbors_of(ev: &Event) -> Result<Vec<v2::Neighbor>, String> {
    Ok(crate::sim::neighbors_of(ev)?
        .into_iter()
        .map(|n| v2::Neighbor { de_um: n.de_um, dn_um: n.dn_um, height_mm: n.height_mm, crown_r_mm: n.crown_r_mm, species: n.species, age_yr: n.age_yr })
        .collect())
}

/// Nothing until `grow`, then the stand and the germination time; `removed`
/// after `remove` (the stand is dropped).
pub struct GrowthStateV5 {
    pub t0: i64,
    pub stand: Option<v2::Stand>,
    pub removed: bool,
}

#[derive(Default)]
pub struct GrowthSimV5;

const KINDS: [Kind; 3] = [Kind::Grow, Kind::BreakLimb, Kind::Remove];

impl GrowthSimV5 {
    pub fn sim_id() -> SimId {
        SimId::new("trees-conifer", "growth", 5)
    }
}

fn state(s: &State) -> &GrowthStateV5 {
    s.downcast_ref::<GrowthStateV5>().expect("growth@5 state")
}

fn only_params(ev: &Event, allowed: &[&str]) -> Result<(), String> {
    match ev.params.keys().find(|k| !allowed.contains(&k.as_str())) {
        Some(k) => Err(format!("unknown param {k}")),
        None => Ok(()),
    }
}

fn limb_of(ev: &Event) -> Result<(u16, usize), String> {
    let whorl = ev.param_int("whorl").filter(|w| (1..=400).contains(w)).ok_or("whorl must be 1..=400")?;
    let limb = ev.param_int("limb").filter(|k| (0..=63).contains(k)).ok_or("limb must be 0..=63")?;
    Ok((whorl as u16, limb as usize))
}

impl Sim for GrowthSimV5 {
    fn id(&self) -> SimId {
        GrowthSimV5::sim_id()
    }
    fn kinds(&self) -> &[Kind] {
        &KINDS
    }
    fn step_ticks(&self) -> i64 {
        TICKS_PER_YEAR
    }
    fn commutes(&self, a: &Event, b: &Event) -> bool {
        // Breaks in different whorls commute (limb indices are per whorl);
        // anything involving grow or remove, or one whorl twice, conflicts.
        match (a.kind, b.kind) {
            (Kind::BreakLimb, Kind::BreakLimb) => matches!((limb_of(a), limb_of(b)), (Ok((wa, _)), Ok((wb, _))) if wa != wb),
            _ => false,
        }
    }
    fn validate(&self, ev: &Event) -> Result<CostEstimate, String> {
        if !matches!(ev.target, Target::Object(_)) {
            return Err("growth@5 targets one object".into());
        }
        if ev.inputs.mode != InputMode::Hermetic {
            return Err("growth@5 is hermetic".into());
        }
        match ev.kind {
            Kind::Grow => {
                if ev.params.get("species").and_then(Value::as_str) != Some("abies-lasiocarpa") {
                    return Err("growth@5 grows species abies-lasiocarpa only".into());
                }
                let years = ev.param_int("years").filter(|y| (1..=400).contains(y)).ok_or("years must be 1..=400")?;
                ev.param_int("salt").filter(|s| (0..=u32::MAX as i64).contains(s)).ok_or("salt must be a u32")?;
                if let Some(c) = ev.params.get("clear_mm") {
                    c.as_int().filter(|c| (0..=50_000).contains(c)).ok_or("clear_mm must be 0..=50000")?;
                }
                only_params(ev, &["species", "years", "salt", "clear_mm"])?;
                neighbors_of(ev)?;
                // Measured 2026-12-11: about 1 s of one core at 80 years, roughly quadratic in age.
                Ok(CostEstimate { cpu_ms: (1000 * years * years / 6400) as u64 + 1 })
            }
            Kind::BreakLimb => {
                limb_of(ev)?;
                only_params(ev, &["whorl", "limb"])?;
                Ok(CostEstimate { cpu_ms: 1 })
            }
            Kind::Remove => {
                only_params(ev, &[])?;
                Ok(CostEstimate { cpu_ms: 0 })
            }
            k => Err(format!("{} accepts grow, break-limb, remove; not {}", self.id(), k.name())),
        }
    }
    fn process_end(&self, ev: &Event) -> SimTime {
        match ev.kind {
            Kind::Grow => SimTime(ev.t.0.saturating_add(ev.param_int("years").unwrap_or(0).saturating_mul(TICKS_PER_YEAR))),
            _ => ev.t,
        }
    }
    fn init(&self, _target: &Target) -> State {
        Box::new(GrowthStateV5 { t0: 0, stand: None, removed: false })
    }
    fn advance(&self, s: &mut State, to: SimTime) {
        let g = s.downcast_mut::<GrowthStateV5>().expect("growth@5 state");
        let Some(stand) = g.stand.as_mut() else { return };
        let target = (to.0 - g.t0).div_euclid(TICKS_PER_YEAR).clamp(0, stand.years_total as i64) as u16;
        while stand.year < target {
            stand.step();
        }
    }
    fn apply(&self, s: &mut State, ev: &Event) -> Result<(), Orphan> {
        let g = s.downcast_mut::<GrowthStateV5>().expect("growth@5 state");
        if g.removed {
            return Err(Orphan("tree removed".into()));
        }
        match ev.kind {
            Kind::Grow => {
                if g.stand.is_some() {
                    return Err(Orphan("tree already grown".into()));
                }
                let Target::Object(o) = &ev.target else { return Err(Orphan("not an object".into())) };
                let neighbors = neighbors_of(ev).map_err(Orphan)?;
                let key = v2::tree_key(o.cell.words(), o.index, ev.param_int("salt").unwrap_or(0) as u32);
                let years = ev.param_int("years").unwrap_or(0) as u16;
                g.t0 = ev.t.0;
                g.stand = Some(v5::stand(&[(key, key, 0, 0)], neighbors, years));
                Ok(())
            }
            Kind::BreakLimb => {
                let st = g.stand.as_mut().ok_or_else(|| Orphan("tree not grown".into()))?;
                let (whorl, k) = limb_of(ev).map_err(Orphan)?;
                st.trees[0].break_limb(whorl, k).map_err(Orphan)
            }
            Kind::Remove => {
                g.stand = None;
                g.removed = true;
                Ok(())
            }
            k => Err(Orphan(format!("{} not handled by growth@5", k.name()))),
        }
    }
    fn encode(&self, s: &State) -> Vec<u8> {
        let g = state(s);
        let mut v = Vec::new();
        v.extend_from_slice(&g.t0.to_le_bytes());
        match (&g.stand, g.removed) {
            (_, true) => v.push(2),
            (None, false) => v.push(0),
            (Some(st), false) => {
                v.push(1);
                v.extend_from_slice(&v2::encode_state(st));
            }
        }
        v
    }
    fn decode(&self, _target: &Target, b: &[u8]) -> Result<State, String> {
        if b.len() < 9 {
            return Err("short growth state".into());
        }
        let t0 = i64::from_le_bytes(b[..8].try_into().unwrap());
        let (stand, removed) = match b[8] {
            0 if b.len() == 9 => (None, false),
            1 => (Some(v5::decode_state(&b[9..])?), false),
            2 if b.len() == 9 => (None, true),
            _ => return Err("bad growth state tag".into()),
        };
        Ok(Box::new(GrowthStateV5 { t0, stand, removed }))
    }
    fn summary(&self, s: &State) -> Summary {
        match &state(s).stand {
            Some(st) => {
                let t = &st.trees[0];
                let nodes: Vec<([i32; 3], u32, u16, u8)> = t.nodes.iter().map(|n| (n.pos, n.parent, n.born, n.order)).collect();
                let mut sum = summarize_parts(&nodes, st.year, st.sp.needle_years, t.buds.len());
                let (outline_mm, foliage_mm) = outline_and_foliage(&nodes, st.year, st.sp.needle_years);
                sum.crown_radius_mm = outline_mm;
                // 0.0334 m^2 one-sided per m of shoot = 0.334 cm^2 per mm (growth::v3::NEEDLE_AREA_PER_M).
                sum.leaf_area_cm2 = foliage_mm * 334 / 1000;
                sum
            }
            None => Summary::default(),
        }
    }
}
