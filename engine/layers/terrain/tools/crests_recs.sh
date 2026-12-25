#!/bin/sh
# Records of all cached strips, once, detached from the ssh session: crests_recs.sh; result in recs_{fit,test}.npz.
cd "$(dirname "$0")"
export OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1
D=/root/l6/form-crests
for w in fit test; do nice -n 15 /root/l6/venv/bin/python crests_strips.py run $D/crests $w $D/strip_3?.npz; done > $D/recs.log 2>&1
