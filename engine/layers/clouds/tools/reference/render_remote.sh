#!/usr/bin/env bash
# Render the cumulus-box passes on the rented GPU pod (tools/remote), one tools/gpu-lock --shared
# call per chunk of at most CHUNK_S = 300 s (AGENTS.md: holds of about 5 minutes; a pass starts
# only if the previous pass's duration says it ends in time). After the first pass of a chunk it
# releases as soon as an exclusive timing run is waiting. Accumulators are pulled back after every chunk, so a failed chunk
# loses at most one pass. After each completed tier, masks and finish run here on the CPU.
# First run once with STW_PUSH_DATA="refs/clouds bench-refs/clouds/cumulus-box.vol" to seed the
# pod (see the README). Resumable: rerun to continue. Pod venv: /workspace/venv-cloudref
# (python3 -m venv, pip install mitsuba==3.9.1 numpy).
# Stops after tier STW_MAX_TIER (default 2; tier 3 is parked until the lead approves its pod hours).
# For tier 3: STW_MAX_TIER=3 render_remote.sh (passed through to the pod's render call).
set -u
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../../../.." && pwd)"
PY=${PY:-/data/stw/.venv/bin/python}
RPY=/workspace/venv-cloudref/bin/python
CHUNK_S=${CHUNK_S:-300}
export STW_MAX_TIER=${STW_MAX_TIER:-2}
FIN=/data/stw/refs/clouds/cumulus/finished_tier
LOG=/data/stw/refs/clouds/cumulus/remote.log
cd "$ROOT"
fails=0
until "$PY" "$HERE/cumulus_ref.py" done; do
  if STW_PULL_DATA="refs/clouds/cumulus/acc" tools/remote env STW_RENDER_SOLO=0 STW_MAX_TIER="$STW_MAX_TIER" tools/gpu-lock --shared \
      "$RPY" layers/clouds/tools/reference/cumulus_ref.py render "$CHUNK_S" >> "$LOG" 2>&1; then
    fails=0
  else
    fails=$((fails + 1))
    echo "chunk failed ($fails) $(date -Is)" >> "$LOG"
    [ "$fails" -ge 3 ] && { echo "STOPPED after 3 failed chunks" >> "$LOG"; exit 1; }
    sleep 60
  fi
  t=$("$PY" "$HERE/cumulus_ref.py" tier)
  if [[ "$t" != "$(cat "$FIN" 2>/dev/null || echo 0)" ]]; then
    "$PY" "$HERE/cumulus_ref.py" masks && "$PY" "$HERE/cumulus_ref.py" finish && echo "$t" > "$FIN" \
      && echo "TIER $t FINISHED $(date -Is)" >> "$LOG"
  fi
  sleep 10
done
echo "ALL RENDERS FINISHED $(date -Is)" >> "$LOG"
