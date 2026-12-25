#!/bin/bash
# The marched steppe (ADR 0103) against the drawn plants (ADR 0168): same binary, pose and pod.
# On the pod: bench/valley_floor_pair.sh RUN views...   Raw frames stay in /root/vfb2-raw/RUN; use a
# new RUN each time, nothing is deleted. MODES="1 2"
set -uo pipefail
run=$1; shift
for m in ${MODES:-1 2}; do
  NOBUILD=1 STW_STEPPE=$m RAW=/root/vfb2-raw/$run/m$m bench/valley_floor.sh out/$run/m$m "$@"
  for v in "$@"; do echo "== mode $m $v"; grep -iE "error|panic|materials|frame p|gpu" /root/vfb2-raw/$run/m$m/$v/log.txt | head -20; done
done
