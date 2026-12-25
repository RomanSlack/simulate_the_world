#!/bin/sh
# Traces on three 10 km tiles, two processes at a time, then the table. On a pod with the lidar under /root/l6.
export OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1
cd "$(dirname "$0")"
P=/root/l6/venv/bin/python
D=/root/l6/form-crests
N=${1:-60}
$P crests_along.py $D/x44y450.npy 439994 4500006 1 "$N" &
$P crests_along.py $D/x44y450.npy 439994 4500006 2 "$N" &
wait
$P crests_along.py $D/x43y451.npy 429994 4510006 3 "$N" &
$P crests_along.py $D/x43y450.npy 429994 4500006 4 "$N" &
wait
$P crests_along.py report $D/x44y450_t1.npz $D/x44y450_t2.npz $D/x43y451_t3.npz $D/x43y450_t4.npz
