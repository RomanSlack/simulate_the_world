#!/usr/bin/env bash
# Render the cumulus-box reference passes in tiers (see jobs() in cumulus_ref.py; tier 1 is the
# minimal clouds-0008 subset) using only an idle GPU:
# - before each lock hold, wait until nobody waits for or holds tools/gpu-lock (cumulus_ref.py idle);
# - inside the hold, check again before every 32 spp pass and release at once if anyone queues;
# - each hold lasts at most HOLD_S seconds plus one pass (under about 5 minutes, AGENTS.md).
# After each tier completes, masks and finish (CPU) write the EXRs, noise and manifest, so every
# tier is usable on its own. Resumable: rerun to continue.
set -u
HERE="$(cd "$(dirname "$0")" && pwd)"
PY=${PY:-/data/stw/.venv/bin/python}
LOCK="$HERE/../../../../tools/gpu-lock"
HOLD_S=${HOLD_S:-200}
FIN=/data/stw/refs/clouds/cumulus/finished_tier
finish_if_new_tier() {
  local t
  t=$("$PY" "$HERE/cumulus_ref.py" tier)
  if [[ "$t" != "$(cat "$FIN" 2>/dev/null || echo 0)" ]]; then
    "$PY" "$HERE/cumulus_ref.py" masks && "$PY" "$HERE/cumulus_ref.py" finish && echo "$t" > "$FIN" \
      && echo "TIER $t FINISHED $(date -Is)"
  fi
}
until "$PY" "$HERE/cumulus_ref.py" done; do
  until "$PY" "$HERE/cumulus_ref.py" idle; do sleep 30; done
  "$LOCK" --shared "$PY" "$HERE/cumulus_ref.py" render "$HOLD_S" || sleep 30
  finish_if_new_tier
  sleep 5
done
finish_if_new_tier
echo "ALL RENDERS FINISHED $(date -Is)"
