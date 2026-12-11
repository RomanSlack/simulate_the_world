#!/usr/bin/env bash
# Render every cumulus-box reference pass under tools/gpu-lock --shared, then build the EXRs,
# noise estimates and manifest (masks and finish run on the CPU). Each lock hold renders for
# HOLD_S seconds (default 200 s; a pass started before the budget runs out finishes, so holds stay
# under about 5 minutes as AGENTS.md asks) and then releases; each new hold re-queues behind
# exclusive timing runs. Resumable: rerun to continue.
set -u
HERE="$(cd "$(dirname "$0")" && pwd)"
PY=${PY:-/data/stw/.venv/bin/python}
LOCK="$HERE/../../../../tools/gpu-lock"
HOLD_S=${HOLD_S:-200}
until "$PY" "$HERE/cumulus_ref.py" done; do
  "$LOCK" --shared "$PY" "$HERE/cumulus_ref.py" render "$HOLD_S" || sleep 30
  sleep 3
done
"$PY" "$HERE/cumulus_ref.py" masks && "$PY" "$HERE/cumulus_ref.py" finish && echo "ALL RENDERS FINISHED $(date -Is)"
