#!/bin/bash
# One round on the pod: build in a slot, geology's tests, then views.
# Usage: bench/soil_round.sh OUT "VIEWS" ["VIEWS without the table"] ["VIEWS by another binary" BINARY]
echo "start $(date +%T)"
/root/l2/l2slot env CARGO_BUILD_JOBS=4 bench/soil_build.sh || exit $?
STW_SKIP_GPU=1 cargo test --release -p stw-geology --lib 2>&1 | grep -E "panicked|result|error" | cut -c1-200
echo "render $(date +%T)"
bench/soil_views.sh "$1-new" "$2"
[ -n "${3:-}" ] && STW_SOIL_SHARES=0 bench/soil_views.sh "$1-old" "$3"
[ -n "${4:-}" ] && BIN=$5 bench/soil_views.sh "$1-other" "$4"
echo "end $(date +%T)"
