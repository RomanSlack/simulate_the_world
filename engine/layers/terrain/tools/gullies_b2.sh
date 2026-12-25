#!/bin/sh
# On a pod, in a folder with site.rs, gullies_harness.rs, the python tools and gullies_NAME.rs files:
#   gullies_b2.sh DIR NAME ..     builds each generator, lays it on DIR's windows and judges them side by side.
dir=$1; shift
for g in "$@"; do
    sed "s/gullies\.rs/gullies_$g.rs/" gullies_harness.rs > "harness_$g.rs"
    nice -n 15 rustc --edition 2024 -O "harness_$g.rs" -o "h_$g" 2> "err_$g" || { cat "err_$g"; exit 1; }
    mkdir -p "$dir/$g"
    for f in "$dir"/*_*.f32; do case $f in *.dh.f32) ;; *) echo "$f";; esac; done | nice -n 15 xargs -P 2 -n 6 "./h_$g" > "log_$g" || exit 1
    for f in "$dir"/*.dh.f32; do mv "$f" "$dir/$g/$(basename "$f" .dh.f32).f32"; done
done
/root/l6/venv/bin/python gullies_b2_judge.py "$dir" "$@"
