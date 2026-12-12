#!/bin/bash
# clouds-0015: the standard view set (4 views from 10.3 km, 1 from 7.8 km, the owner view) with one binary.
#   STW=binary [SIZE=1280x720] viewset.sh OUT_DIR
set -euo pipefail
O=$1; L=40.701214,-111.858794; D=$(dirname "$0")
$D/stills.sh "$O" "h115p12:$L,115,-12:50" "h205p10:$L,205,-10:50" "h290p6:$L,290,-6:50" "h115p35:$L,115,-35:50" >/dev/null
EYE=6500 $D/stills.sh "$O" "e65h160p15:$L,160,-15:50" >/dev/null
EYE=1.7 UTC=2012-06-25T21:00 SIZE=1920x1080 $D/stills.sh "$O" "owner:$L,156,2:40" >/dev/null
rmdir "$O"/*/ 2>/dev/null || true
ls "$O"
