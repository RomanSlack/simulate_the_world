#!/bin/bash
# check_forms.sh build            on the desktop: copies every generator of ALL as pushed to the pod and compiles there
# The generators are taken from origin/swarm/form-* unchanged; only the line that imports site.rs is rewritten.
set -euo pipefail
P=layers/terrain/src/landforms; T=layers/terrain/tools
cd "$(git rev-parse --show-toplevel)/engine"
D=$(mktemp -d /tmp/check-forms.XXXX)
show() { git show "origin/swarm/$1:engine/$P/$2.rs"; }
show bind-seams site > "$D/site.rs"
{ git show "6c77f469c:engine/$P/fields.rs" | sed -E '/twist: f/!s/rock: f\[8\],/rock: f[8], twist: f[13],/; s/^#\[path = "site.rs"\]//; s/^(pub )?mod site;/use crate::site;/; s/^use super::site;/use crate::site;/' ; cat $T/check_forms_fields.rs; } > "$D/fields.rs"
cp $T/check_forms.rs "$D/main.rs"
cp $T/check_forms.py "$D/"
{
  echo 'use crate::site::*;'
  arms=
  for b in $(git branch -r --format='%(refname:short)' | sed -n 's#^origin/swarm/form-##p'); do
    x=${b//-/_}; case $x in place|sum|creeks) continue;; esac
    git cat-file -e "origin/swarm/form-$b:engine/$P/$x.rs" 2>/dev/null || continue
    show "form-$b" "$x" | grep "pub fn weight(s: &Site) -> f32" > /dev/null || { echo "skipped $x: no weight(s)" >&2; continue; }
    show "form-$b" "$x" | sed -E '/^#\[path = "site.rs"\]/d; s/^(pub )?mod site;/use crate::site;/; s/^use super::site;/use crate::site;/' > "$D/$x.rs"
    echo "#[path = \"$x.rs\"] mod $x;"
    if grep -q 'pub fn raw(s: &Site, seed: \[u32; 4\]) -> f32' "$D/$x.rs"; then r="$x::raw"; else r="|s, k| $x::relief(s, k).dh"; fi
    arms="$arms \"$x\" => ($r, $x::weight),"
    echo "$x $(git rev-parse --short "origin/swarm/form-$b")" >> "$D/commits.txt"
  done
  echo 'pub type Raw = fn(&Site, [u32; 4]) -> f32;'
  echo "pub fn get(n: &str) -> (Raw, fn(&Site) -> f32) { match n { $arms _ => panic!(\"no {n}\") } }"
} > "$D/forms.rs"
cat "$D/commits.txt"
S="ssh -F /data/stw/runpod/ssh_config stw-pod8"
rsync -az --mkpath -e "ssh -F /data/stw/runpod/ssh_config" "$D/" stw-pod8:/root/l6/check-forms/src/
$S '. /workspace/env.sh; cd /root/l6/check-forms/src && nice -n 15 rustc --edition 2024 -O -Awarnings -o ../check.new main.rs && mv ../check.new ../check'
