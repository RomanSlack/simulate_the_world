//! `stw-world check <manifest.toml> [--json PATH] [--threads N] [--no-replay]`
//!
//! The `stw world check` command until a workspace-level `stw` front end
//! exists. This binary links only the simulations of this crate
//! (`world-state/toy-walk@1`); events of other simulations are merged
//! conservatively and reported as unverified. A front end that links the
//! owning layers calls [`stw_world_state::check::cli`] with a full registry.

use stw_world_state::SimRegistry;
use stw_world_state::toy::ToyWalk;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) != Some("check") {
        eprintln!("usage: stw-world check <manifest.toml> [--json PATH] [--threads N] [--no-replay]");
        std::process::exit(2);
    }
    let mut reg = SimRegistry::new();
    reg.register(Box::new(ToyWalk::default()));
    std::process::exit(stw_world_state::check::cli(&args[1..], &reg));
}
