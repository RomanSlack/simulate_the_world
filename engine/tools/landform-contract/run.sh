#!/bin/sh
# Checks landform generators against the shared contract (contract.rs), with rustc alone, on a pod:
#   tools/remote tools/landform-contract/run.sh layers/terrain/src/landforms/gullies.rs [more.rs ...]
#   tools/remote tools/landform-contract/run.sh --self-test     every broken generator must be caught
# LC_ALL_NUMBERS=1 prints every measured number. Work goes to a new folder under $LC_TMP or /tmp.
here=$(cd "$(dirname "$0")" && pwd)
site=${LC_SITE:-$here/../../layers/terrain/src/landforms/site.rs}
tmp=$(mktemp -d "${LC_TMP:-/tmp}/landform.XXXXXX")
mode=check; [ -n "$LC_ALL_NUMBERS" ] && mode=all
one() {
    name=$1; d=$tmp/$name; mkdir -p "$d"
    cp "$site" "$d/site.rs"; cp "$here/contract.rs" "$here/broken.rs" "$d/"
    if [ "$name" = self-test ]; then cp "$here/self_test.rs" "$d/main.rs"; else
        # Every way a lane may import site.rs becomes one shared module.
        sed -E '/^[[:space:]]*#\[path *= *"(\.\/)?site\.rs"\]/d; s/^([[:space:]]*)(pub(\([a-z]+\))? )?mod site;/\1#[allow(unused_imports)] use crate::site;/' "$2" > "$d/gen.rs"
        raw=None; grep -qE "^ *pub fn raw\([a-z_]+: &Site, *[a-z_]+: \[u32; 4\]\) *-> *f32" "$d/gen.rs" && raw="Some(r#gen::raw)"
        rel="use r#gen::relief;"; grep -q "^ *pub fn relief(" "$d/gen.rs" || rel="fn relief(s: &site::Site, seed: [u32; 4]) -> site::Relief { site::Relief { dh: site::zero_mean(s, |p| r#gen::raw(p, seed)), ..Default::default() } }"
        printf '#![allow(dead_code)]\nmod site;\nmod contract;\nmod r#gen;\n%s\nfn main() { contract::main_for("%s", (relief, r#gen::weight, %s)) }\n' "$rel" "$name" "$raw" > "$d/main.rs"
    fi
    cd "$d" || return 1
    nice -n 10 rustc --edition 2024 -C opt-level=0 -C debug-assertions=on main.rs -o o0 2> err0 & p=$!
    nice -n 10 rustc --edition 2024 -C opt-level=3 main.rs -o o3 2> err3
    r=$?; wait $p || r=1
    if [ $r -ne 0 ]; then echo "$name: DOES NOT COMPILE"; grep -A6 '^error' err0 err3 | head -30; return 1; fi
    ./o0 dump bits > log 2>&1; ./o3 compare bits >> log 2>&1; ./o3 $mode >> log 2>&1
    echo "== $name (raw: ${raw:-})"; cat log
}
if [ "$1" = --self-test ]; then one self-test; exit; fi
for f in "$@"; do one "$(basename "$f" .rs)" "$(realpath "$f")"; done
