#!/usr/bin/env bash
# celestial-0009: regenerate src/de440_series.rs from DE440 from scratch.
#
#   layers/celestial/tools/regen_de440.sh TAG write   # fit all six coordinates, write the table
#   layers/celestial/tools/regen_de440.sh TAG check   # same fits, then fail unless the result is
#                                                     # byte-identical to the committed table
#   layers/celestial/tools/regen_de440.sh TAG fit     # fits only (then: fit_de440.py write --tag TAG [--check])
#
# Six fits run in parallel under nice -n 10 (21 minutes on the reference
# machine at load 10 to 40, two runs side by side). BLAS thread counts are pinned because the greedy term
# selection is sensitive to the last bits of the least-squares solution:
# results are reproducible on one machine and library build, not guaranteed
# across different BLAS builds. Fitted models go to
# $STW_DATA/scratch/de440_fit/TAG/, logs to $STW_DATA/scratch/de440_fit/TAG/logs/.
set -euo pipefail
TAG=${1:?tag}
MODE=${2:?write, check or fit}
PY=${PY:-/data/stw/tools/venv-moon/bin/python}
HERE=$(cd "$(dirname "$0")" && pwd)
T="$HERE/fit_de440.py"
DATA=${STW_DATA:-/data/stw}
LOGS="$DATA/scratch/de440_fit/$TAG/logs"
mkdir -p "$LOGS"
export OPENBLAS_NUM_THREADS=2 OMP_NUM_THREADS=2 MKL_NUM_THREADS=2
W=(--span 1550.01,2649.9 --lstsq)

run() {  # name, then fit arguments
    local name=$1; shift
    nice -n 10 "$PY" -I "$T" fit "$@" > "$LOGS/$name.json" 2> "$LOGS/$name.log"
}

run moon_lon  --tag "$TAG" --body moon --coord lon  --target 0.3  "${W[@]}" --step 1.75 --max-terms 1100 &
run moon_lat  --tag "$TAG" --body moon --coord lat  --target 0.25 "${W[@]}" --step 1.75 --max-terms 1100 &
run moon_dist --tag "$TAG" --body moon --coord dist --target 0.3  "${W[@]}" --step 1.75 --max-terms 1100 &
run sun_lon   --tag "$TAG" --body sun  --coord lon  --target 0.03 "${W[@]}" --step 3.0 &
run sun_lat   --tag "$TAG" --body sun  --coord lat  --target 0.03 "${W[@]}" --step 3.0 &
run sun_dist_unpruned --tag "${TAG}_raw" --body sun --coord dist --target 25 "${W[@]}" --step 3.0 &
fail=0
for job in $(jobs -p); do wait "$job" || fail=1; done
[ "$fail" = 0 ] || { echo "a fit failed, see $LOGS" >&2; exit 1; }

run sun_dist --tag "$TAG" --from-tag "${TAG}_raw" --body sun --coord dist --target 25 "${W[@]}" --step 3.0 --prune 25 --prune-edge 2

if [ "$MODE" = fit ]; then
    exit 0
elif [ "$MODE" = check ]; then
    "$PY" -I "$T" write --tag "$TAG" --check
else
    "$PY" -I "$T" write --tag "$TAG"
fi
