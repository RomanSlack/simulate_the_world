#!/bin/sh
# Build the generator and lay it on cached crest strips. crests_check.sh cache SECONDS SEED SEED | fit | test
export OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1
cd "$(dirname "$0")"
P=/root/l6/venv/bin/python
D=/root/l6/form-crests
if [ "$1" = cache ]; then
    $P crests_strips.py cache $D/x44y450.npy 439994 4500006 ${3:-31} "$2" &
    $P crests_strips.py cache $D/x43y451.npy 429994 4510006 ${4:-32} "$2" &
    wait
    exit
fi
nice -n 15 rustc --edition 2024 -O --test ../src/landforms/crests.rs -o $D/crests || exit 1
$D/crests --nocapture 2>&1 | grep -E "FAILED|panicked|test result|slope|outside"
$P crests_strips.py run $D/crests "$1" $D/strip_3?.npz || exit 1
for k in real made; do echo "== $k"; $P crests_along.py report $D/${k}_$1.npz | grep -v " n [0-7]$"; $P crests_fit.py --all $D/${k}_$1.npz; done
