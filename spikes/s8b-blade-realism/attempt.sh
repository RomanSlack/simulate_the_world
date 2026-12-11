#!/usr/bin/env bash
# S8b: measure one climb attempt (everything except GPU cost) with the current
# build. Shared GPU lock only; timings from here are not reported.
#   ./attempt.sh <tag> [extra args for every render, e.g. --opt 15]
# Snapshots the binary to out/s8b/bin/<tag>, renders the matched-scale micro set
# (out/s8b/micro-<tag>), the contact-sheet frames, 1080p shimmer
# (shimmer-full-<tag>.json) and the anatomy grid, then prints the score.
# Cost: /home/roman/simulate_the_world/tools/gpu-lock ./cost.sh <tag> with BIN=out/s8b/bin/<tag>.
set -euo pipefail
cd "$(dirname "$0")"
TAG=$1
shift
X="$*"
O=../../out/s8b
L="/home/roman/simulate_the_world/tools/gpu-lock --shared"
mkdir -p $O/bin
cp target/release/s8b-blade-realism $O/bin/$TAG
B=$O/bin/$TAG
[ -f $O/jobs.txt ] || python3 score.py jobs
# All GPU work in one shared hold: one pass through the gpu-lock queue (about 5 min).
export B O X TAG
$L bash -c '
$B micro --jobs $O/jobs.txt $X > /dev/null 2>&1
for t in 0.4 0.56 0.7 0.84 0.98; do $B at $t --tag $TAG $X > /dev/null 2>&1; done
$B shimmer --tag full-$TAG $X 2>&1 | grep "shimmer at" | awk "{printf \"%s:%s \", \$3, \$8}"
echo
$B anatomy > /dev/null 2>&1
'
rm -rf $O/micro-$TAG
mv $O/micro $O/micro-$TAG
python3 score.py all full-$TAG $TAG | tee $O/score-$TAG.json
