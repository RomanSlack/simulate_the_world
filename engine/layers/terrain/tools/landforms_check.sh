#!/bin/bash
# Compiles every generator of src/landforms together without cargo, runs clippy and their tests, and prints
# microseconds per call of raw. On a pod:  tools/remote layers/terrain/tools/landforms_check.sh [quick or a test filter]
set -uo pipefail
D=$PWD/layers/terrain/src/landforms T=/root/l6/port-soil
mkdir -p "$T"
{
  echo "#![allow(dead_code)]"
  echo "#[path = \"$D\"] pub mod landforms {"
  echo "  #[path = \"$D/site.rs\"] #[allow(clippy::precedence)] pub mod site;"
  gens=$(grep -lE '^pub fn raw\(s: &Site, _?seed: \[u32; 4\]\) -> f32' "$D"/*.rs | xargs grep -lE '^pub fn weight\(s: &Site\) -> f32' | xargs -n1 basename -s .rs)
  for x in $gens; do echo "  #[path = \"$D/$x.rs\"] pub mod $x;"; done
  echo "  use site::Site;"
  echo "  pub struct Generator { pub name: &'static str, pub raw: fn(&Site, [u32; 4]) -> f32, pub weight: fn(&Site) -> f32 }"
  echo "  pub const ALL: &[Generator] = &["; for x in $gens; do echo "    Generator { name: \"$x\", raw: $x::raw, weight: $x::weight },"; done; echo "  ];"
  cat <<'R'
  #[cfg(test)]
  mod together {
    use super::{ALL, site::*};
    /// Places on slopes from 0 to 50 degrees, hollows and noses, all grounds, high and low.
    fn places(n: u32) -> Vec<Site> {
      const G: [Ground; 10] = [Ground::Quartzite, Ground::Granite, Ground::Limestone, Ground::Shale, Ground::Till, Ground::Colluvium, Ground::Alluvium, Ground::LakeBeds, Ground::Playa, Ground::Sand];
      (0..n).map(|k| {
        let r = hash([4, 5, 6, 7], 0, 0, k, 0, 1); let q = hash([4, 5, 6, 7], 0, 0, k, 0, 2);
        let (a, g) = (unit(r[0]) * std::f32::consts::TAU, unit(r[1]) * 1.2);
        Site { curv: [(unit(r[2]) - 0.5) * 0.04, (unit(r[3]) - 0.5) * 0.04], elev: 1280.0 + 2200.0 * unit(q[0]), area: 200.0 * (unit(q[1]) * 9.0).exp(),
          above_channel: 60.0 * unit(q[2]), cliff_above: 100.0 * unit(q[3]), rock: unit(q[1] ^ q[2]), 
          ..Site::flat(f64::from(q[0] >> 12), f64::from(q[1] >> 12), [g * a.cos(), g * a.sin()], G[(q[3] % 10) as usize]) }
      }).collect()
    }
    /// Seconds this thread has run on a processor: waiting on a crowded machine does not count.
    fn on_cpu() -> f64 { std::fs::read_to_string("/proc/thread-self/schedstat").unwrap().split(' ').next().unwrap().parse::<f64>().unwrap() * 1e-9 }
    #[test]
    fn cost_and_range() {
      let p = places(20_000);
      println!("{:14} {:>7} {:>9} {:>7} {:>7} {:>8}", "generator", "us/call", "us where w", "share", "rms m", "max m");
      for g in ALL {
        let w: Vec<f32> = p.iter().map(|s| (g.weight)(s)).collect();
        for (s, w) in p.iter().zip(&w) { assert!((0.0..=1.0).contains(w), "{}: weight {w} at {s:?}", g.name); }
        let here: Vec<&Site> = p.iter().zip(&w).filter(|(_, w)| **w > 0.0).map(|(s, _)| s).collect();
        let time = |p: &[&Site]| { let (mut best, mut h) = (f64::MAX, vec![]);
          for _ in 0..7 { let t = on_cpu(); h = p.iter().map(|s| (g.raw)(s, [1, 2, 3, 4])).collect(); best = best.min(on_cpu() - t); }
          (best * 1e6 / p.len().max(1) as f64, h) };
        let (all, _) = time(&p.iter().collect::<Vec<_>>());
        let (some, h) = time(&here);
        for (s, h) in here.iter().zip(&h) { assert!(h.is_finite(), "{}: {h} at {s:?}", g.name); }
        let rms = (h.iter().map(|h| f64::from(h * h)).sum::<f64>() / h.len().max(1) as f64).sqrt();
        println!("{:14} {all:7.2} {some:9.2} {:7.2} {rms:7.2} {:8.2}", g.name, here.len() as f64 / p.len() as f64, h.iter().fold(0.0f32, |a, h| a.max(h.abs())));
      }
    }
  }
}
R
} > "$T/all.rs"
nice -n 15 clippy-driver --edition 2024 --crate-type lib --emit metadata --out-dir "$T" -D warnings "$T/all.rs" > "$T/clippy.txt" 2>&1; echo "clippy lib: exit $?"
nice -n 15 clippy-driver --edition 2024 --test --emit metadata --out-dir "$T" -D warnings "$T/all.rs" > "$T/clippy-test.txt" 2>&1; echo "clippy tests: exit $?"
grep -hE '^(error|warning)|-->' "$T/clippy.txt" "$T/clippy-test.txt" | paste - - | sort | uniq -c | head -60
nice -n 15 rustc --edition 2024 -O --test "$T/all.rs" -o "$T/all" 2>&1 | grep -E '^error|-->' -A3 | head -60
[ "${1:-}" = quick ] || "$T/all" --test-threads 2 "$@" 2>&1 | grep -vE "\.\.\. ok$" | cut -c1-220 | tail -80
"$T/all" --test-threads 1 --nocapture cost_and_range 2>&1 | tail -30
