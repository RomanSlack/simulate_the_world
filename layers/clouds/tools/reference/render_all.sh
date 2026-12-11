#!/usr/bin/env bash
# Render every cumulus-box reference pass under tools/gpu-lock --shared, then build the EXRs,
# noise estimates and manifest (masks and finish run on the CPU). Each lock hold renders for
# HOLD_S seconds (default 15 min) and then releases, so a queued exclusive timing run waits at
# most that long; 4-minute holds re-queued behind every waiter (23 on 2026-12-11) and made no
# progress. Resumable: rerun to continue.
set -u
HERE="$(cd "$(dirname "$0")" && pwd)"
PY=${PY:-/data/stw/.venv/bin/python}
LOCK="$HERE/../../../../tools/gpu-lock"
HOLD_S=${HOLD_S:-900}
until "$PY" "$HERE/cumulus_ref.py" done; do
  "$LOCK" --shared "$PY" "$HERE/cumulus_ref.py" render "$HOLD_S" || sleep 30
  sleep 3
done
"$PY" "$HERE/cumulus_ref.py" masks && "$PY" "$HERE/cumulus_ref.py" finish && echo "ALL RENDERS FINISHED $(date -Is)"
