#!/bin/sh
# Build the generator, lay it on lidar windows (fit or test), print both tables. Usage: crests_check.sh fit|test COUNT
export OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1
cd "$(dirname "$0")"
P=/root/l6/venv/bin/python
D=/root/l6/form-crests
W=${1:-fit}
N=${2:-60}
nice -n 15 rustc --edition 2024 -O --test ../src/landforms/crests.rs -o $D/crests || exit 1
$D/crests 2>&1 | tail -${3:-4}
$P crests_check.py $D/crests $D/x44y450.npy 439994 4500006 11 "$N" a_$W $W &
$P crests_check.py $D/crests $D/x44y450.npy 439994 4500006 12 "$N" b_$W $W &
wait
$P crests_check.py $D/crests $D/x43y451.npy 429994 4510006 13 "$N" c_$W $W &
$P crests_check.py $D/crests $D/x43y450.npy 429994 4500006 14 "$N" d_$W $W &
wait
for k in real made; do echo "== $k"; $P crests_along.py report $D/${k}_a_$W.npz $D/${k}_b_$W.npz $D/${k}_c_$W.npz $D/${k}_d_$W.npz | grep -v " n [0-7]$"; $P crests_fit.py --all $D/${k}_a_$W.npz $D/${k}_b_$W.npz $D/${k}_c_$W.npz $D/${k}_d_$W.npz; done
