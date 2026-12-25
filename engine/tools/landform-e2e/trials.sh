#!/bin/sh
# Blend trials on `fit` squares (choose here), from the generators of a finished build:  trials.sh BUILD_DIR
set -e
here=$(cd "$(dirname "$0")" && pwd); r=/root/l6/form-port-water; py=/root/l6/venv/bin/python; b=$here/../../trial-build
mkdir -p "$b"; cp "$1"/*.rs "$1"/*.rlib "$b"/; cp "$here/e2e.rs" "$b/main.rs"
(cd "$b" && nice -n 15 rustc --edition 2024 -C opt-level=2 -C codegen-units=2 -Awarnings --extern stw_procgen_core=libstw_procgen_core.rlib main.rs -o $r/e2e-trial)
[ -f $r/fit/windows.txt ] || E2E_SPLIT=fit $py "$here/prep.py" /workspace/stw/derived/terrain/v4 $r /workspace/stw/derived/ecology/aoi/nlcd.tif $r/fit > $r/fit-prep.log
for m in ${MODES:-0 A B C D}; do
    d=$r/${SET:-fit}-m$m; mkdir -p $d; ln -sf $r/${SET:-fit}/* $d/ 2>/dev/null || true
    if [ $m = C ]; then export E2E_GENS=cirques,fans,moraines,playa,rivers,taluscones; else unset E2E_GENS; fi
    E2E_QUICK=1 E2E_BLEND=$m nice -n 15 $r/e2e-trial $d > $d/log.txt
    for s in Aq Bq; do echo "== blend $m"; OMP_NUM_THREADS=1 $py "$here/score.py" $d $s | grep -E "^START|^all|^front|^foot|^high|noise factor|ONLY"; done
done
