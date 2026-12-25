#!/bin/sh
# End-to-end test of the landform generators against hidden lidar. On a pod, from engine/:
#   tools/remote tools/landform-e2e/run.sh NAME      uses the generators in tools/landform-e2e/gen (collect.sh)
# Windows, starts and truth are made once by prep.py in $E2E (default /root/l6/form-port-water/data).
set -e
here=$(cd "$(dirname "$0")" && pwd); root=$here/../..
data=${E2E:-/root/l6/form-port-water/data}; py=/root/l6/venv/bin/python
[ -f "$data/windows.txt" ] || $py "$here/prep.py" /workspace/stw/derived/terrain/v4 "$(dirname "$data")" /workspace/stw/derived/ecology/aoi/nlcd.tif "$data"
b=$(mktemp -d "$(dirname "$data")/build-${1:-run}.XXXX")
cp "$here"/e2e.rs "$b/main.rs"; cp "$here"/gen/*.rs "$b/"
cd "$b"
one='/^[[:space:]]*#\[path *= *"(\.\/)?site\.rs"\]/d; s/^([[:space:]]*)(pub(\([a-z]+\))? )?mod site;/\1#[allow(unused_imports)] use crate::site;/'
for f in *.rs; do case $f in main.rs|site.rs) ;; *) sed -i -E "$one" "$f";; esac; done
rc="nice -n 15 rustc --edition 2024 -C opt-level=3 -C codegen-units=2 -Awarnings"
$rc --crate-type rlib --crate-name stw_procgen_core "$root/layers/procgen-core/src/lib.rs" -o libstw_procgen_core.rlib
mods=; list=
for f in *.rs; do n=${f%.rs}; case $n in main|site|fields) continue;; esac
    printf 'mod site; mod r#%s; pub const G: (fn(&site::Site, [u32; 4]) -> f32, fn(&site::Site) -> f32) = (r#%s::raw, r#%s::weight);\n' $n $n $n > "try_$n.txt"
    if nice -n 15 rustc --edition 2024 -Awarnings --crate-type lib --emit=metadata -o "try_$n.meta" "try_$n.txt" 2> "try_$n.err"; then
        mods="$mods #[path = \"$n.rs\"] pub mod r#$n;"; list="$list (\"$n\", r#$n::raw, r#$n::weight),"
    else echo "LEFT OUT, does not compile: $n: $(grep -m1 '^error' "try_$n.err")"; fi
done
echo "$mods
use crate::site::Site; pub const ALL: &[(&str, fn(&Site, [u32; 4]) -> f32, fn(&Site) -> f32)] = &[$list];" > gens.rs
$rc --extern stw_procgen_core=libstw_procgen_core.rlib main.rs -o e2e
echo "generators:$list" | sed -E 's/, r#[^)]*\)//g'
q=; [ -n "$E2E_QUICK" ] && q=q
score() { for s in A B; do OMP_NUM_THREADS=1 $py "$here/score.py" "$data" $s$q; done > "$1" 2>&1; }
nice -n ${E2E_NICE:-15} ./e2e "$data" | while read -r line; do echo "$line" | tee -a log.txt; case $line in *"start B"*) score partial.txt;; esac; done
score table.txt; cat table.txt
for s in A B; do cp "$data/out$s$q.f32" .; done
echo "build kept in $b"
