#!/bin/bash
# trees-conifer-0014 climb batch (run on the pod through tools/remote; CPU only, no GPU).
#
#   layers/trees-conifer/eval/climb.sh <specs> [parallel]
#
# <specs>: one config per line, "tag<TAB>base<TAB>set" (set "-" for none; base growth@N).
# Each config grows the 16-tree climb set (addresses 101-116) with `conifer-eval measure`,
# scores it (score.py on S5c's refs: tune and held out) and its crown profile
# (crown_evidence.py), and writes a one-line summary to out/tc0014/<tag>.json in the
# worktree (gitignored) so tools/remote brings it back without the renders.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../../.." && pwd)
SPECS=$1
PAR=${2:-4}
PY=${TC_PY:-/workspace/venv-trees-eval/bin/python}
ADDRS=${TC_ADDRS:-$(seq -s, 101 116)}
OUTD="$ROOT/out/tc0014"
mkdir -p "$OUTD"
cargo build --release -q -p stw-trees-conifer --bin conifer-eval
BIN=${CARGO_TARGET_DIR:-$ROOT/target}/release/conifer-eval
MEAS=${TC_MEASURE:-$STW_DATA/trees-conifer/measure}
run() {
  local tag=$1 base=$2 set=$3
  local extra=()
  [ "$set" != "-" ] && extra=(--set "$set")
  RAYON_NUM_THREADS=16 "$BIN" measure "$tag" --addrs "$ADDRS" --base "$base" "${extra[@]}" 2> "$OUTD/$tag.log"
  (cd "$HERE" && "$PY" score.py score "$tag" > /dev/null && "$PY" crown_evidence.py "$MEAS/$tag/crown.jsonl" --json "$MEAS/$tag/crown_evidence.json" > /dev/null)
  "$PY" "$HERE/climb_summary.py" "$tag" > "$OUTD/$tag.json"
  cat "$OUTD/$tag.json"
}
export -f run
export BIN ADDRS OUTD HERE PY MEAS
grep -v '^#' "$SPECS" | grep -v '^$' | xargs -P "$PAR" -L 1 -d '\n' bash -c 'IFS=$'"'"'\t'"'"' read -r t b s <<< "$0"; run "$t" "$b" "$s"'
