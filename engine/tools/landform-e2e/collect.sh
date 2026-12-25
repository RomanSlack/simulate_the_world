#!/bin/sh
# Collects every lane's generator for run.sh into gen/, from the lanes' own commits (desktop, read-only there).
# A lane's file counts when it has `pub fn raw(s: &Site, seed: [u32; 4])` and `pub fn weight(s: &Site)`.
here=$(cd "$(dirname "$0")" && pwd); base=/data/stw/swarm; g=layers/terrain/src/landforms
mkdir -p "$here/gen"; : > "$here/gen/SOURCES.txt"
put() { # lane file
    if git -C "$base/$1" cat-file -e "HEAD:engine/$g/$2.rs" 2>/dev/null; then git -C "$base/$1" show "HEAD:engine/$g/$2.rs" > "$here/gen/$2.rs"; from=$(git -C "$base/$1" log -1 --format=%h -- "engine/$g/$2.rs")
    elif [ -f "$base/$1/engine/$g/$2.rs" ]; then cp "$base/$1/engine/$g/$2.rs" "$here/gen/$2.rs"; from=uncommitted
    else return; fi
    if [ "$3" = need ] || { grep -qE '^ *pub fn raw\(s: &Site, *_?seed: \[u32; 4\]\)' "$here/gen/$2.rs" && grep -qE '^ *pub fn weight\(_?s: &Site\)' "$here/gen/$2.rs"; }; then
        echo "$2 $1 $from" >> "$here/gen/SOURCES.txt"
    else echo "$2 $1 $from LEFT OUT: no raw(s, seed) and weight(s)" >> "$here/gen/SOURCES.txt"; mv "$here/gen/$2.rs" "$here/gen/$2.left-out"; fi
}
put form-place fields need
cp "$here/../../$g/site.rs" "$here/gen/site.rs"
for l in badlands benches chutes cirques creep crests debrisflows deltas dunes fans faults flatirons gullies hillfoot karst landslides ledges moraines nivation pediments playa ribs rivers rockglaciers scree slabs springs taluscones tors troughs washes; do put form-$l $l; done
cat "$here/gen/SOURCES.txt"
for f in blend take_means_out; do
    cut_() { sed -n "/^\(pub \)\?fn $f/,/^}/p" "$1" | grep -v -E '^ *//|use rayon|mean of the spline' | sed 's/into_par_iter()\.//; s/par_chunks/chunks/' | tr -d ' \n'; }
    [ "$(cut_ "$base/form-sum/engine/$g/mod.rs")" = "$(cut_ "$here/e2e.rs")" ] || echo "NOTE: form-sum's $f differs from the copy in e2e.rs"
done
