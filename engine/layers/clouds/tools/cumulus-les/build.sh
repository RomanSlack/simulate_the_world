#!/bin/bash
# Rebuilds the simulated cloud library (ADR 0183) on a GPU machine with python3, torch, numpy, scipy, pillow:
#   layers/clouds/tools/cumulus-les/build.sh WORK_DIR   (about 30 minutes on a shared RTX PRO 4500)
# Two runs: tall cumulus (a) and the same day under a 3 K inversion (b, lower and wider). Continues where it
# stopped when run again. Not yet run from start to end in this form. The flow is chaotic, so another GPU or torch version gives other clouds of the
# same kind, and the picks below must then be looked at again: the built file is the data product (library.sha256).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd); work=$1; mkdir -p "$work"
run() { local r=3; while [ $r = 3 ]; do r=0; nice python3 "$here/les.py" --chunk 100 "$@" || r=$?; done; [ $r = 0 ]; }
run --out "$work/a" --hours 1.375 --save-from 0.75
run --out "$work/b" --hours 1.15 --save-from 0.6 --n 192 --nz 112 --lid 4950 --seed 184
nice python3 "$here/library.py" "$work/a" "$work/a.bin" --step 2 --clouds 14 --sheet "$work/a.jpg"
nice python3 "$here/library.py" "$work/b" "$work/b.bin" --step 2 --clouds 14 --rim 0.22 --sheet "$work/b.jpg"
out=${STW_DATA:-/data/stw}/derived/clouds; mkdir -p "$out"
python3 "$here/join.py" "$out/cumulus-library.bin" "$work/b.bin:0,1,2,3,4,5,6" "$work/a.bin:0,1,2,3,4"
(cd "$out" && sha256sum cumulus-library.bin); cat "$here/library.sha256"
