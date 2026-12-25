#!/bin/bash
# Before (ADR 0098 puffs) and after (ADR 0169 plumes) from one binary at the poses of views.sh.
# tools/remote layers/clouds/tools/photo/ab.sh OUT_DIR names...
OUT=$1; shift
STW_CLOUDS_THERMALS=1 layers/clouds/tools/photo/views.sh "$OUT/new" "$@"
[ -n "${NEW_ONLY:-}" ] || STW_CLOUDS_THERMALS=0 layers/clouds/tools/photo/views.sh "$OUT/old" "$@"
