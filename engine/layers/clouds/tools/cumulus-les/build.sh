#!/bin/bash
# Rebuilds the simulated cloud library (ADR 0183) on a GPU machine with python3, torch, numpy, scipy, pillow:
#   layers/clouds/tools/cumulus-les/build.sh WORK_DIR   (about 20 minutes on a shared RTX PRO 4500)
# Continues where it stopped when run again. The turbulent flow is chaotic, so another GPU or torch version
# gives other clouds of the same kind: the built file is the data product (sha256 in library.sha256).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd); work=$1; mkdir -p "$work"
r=3
while [ $r = 3 ]; do r=0; nice python3 "$here/les.py" --out "$work" --chunk 100 --hours 1.375 --save-from 0.75 || r=$?; done
[ $r = 0 ]
out=${STW_DATA:-/data/stw}/derived/clouds; mkdir -p "$out"
nice python3 "$here/library.py" "$work" "$out/cumulus-library.bin" --step 2 --clouds 14 --sheet "$work/library.jpg"
(cd "$out" && sha256sum cumulus-library.bin); cat "$here/library.sha256" 2>/dev/null || true
