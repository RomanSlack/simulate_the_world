#!/bin/bash
# Same binary, same poses: crowns of ADR 0094 (a) and crowns grown from the light (b, ADR 0179).
# Pod only: tools/remote layers/trees-broadleaf/tools/light_ab.sh OUT "side near15 ..." ["a b"]
set -uo pipefail
OUT=$1; SETS=${3:-a b}
export BUILD=0
for n in $2; do
  for s in $SETS; do
    STW_LIGHT_TREES=$([ "$s" = b ] && echo 1 || echo 0) layers/trees-broadleaf/tools/tree_set.sh "$OUT/$s" "$n" 2>&1 | grep -v "^ *[0-9]* trees-broadleaf: placed" | cut -c1-260
  done
done
