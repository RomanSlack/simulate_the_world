#!/bin/bash
# clouds-0016: parity (published map vs CPU) then clouds.shadow timing sweep at both hours.
set -uo pipefail
bash layers/clouds/tools/above/shadow_parity.sh 2>&1 | grep -E "error|panic|binary|frac_over|p95|\"max|sun_elev|texel_centre"
for U in ${UTCS:-2012-06-25T21:00 2012-06-26T02:15}; do
  UTC=$U bash layers/clouds/tools/above/shadow_sweep.sh 2>&1 | sed "s/^/$U /"
done
