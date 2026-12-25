#!/bin/bash
# Pod only: talus_pair.sh OLD_BINARY NEW_BINARY OUT "poses": both builds at each pose, then the difference of their targets.
set -uo pipefail
OLD=$1; NEW=$2; OUT=$3
"$(dirname "$0")/talus_bench.sh" "$OLD" "$OUT/old" "$4" --walk 0.1,100
"$(dirname "$0")/talus_bench.sh" "$NEW" "$OUT/new" "$4" --walk 0.1,100
for v in $4; do echo "diff $v"; "$NEW" --diff "$OUT/old/$v" "$OUT/new/$v" 2>&1 | grep -v backtrace; done
